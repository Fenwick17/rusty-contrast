//! Workspace automation for the browser workflow and the test tooling.
//!
//! Run through the cargo aliases:
//!
//! - `cargo web` builds the WASM package in release mode and serves `web/` on
//!   localhost.
//! - `cargo web --dev` builds the WASM package in debug mode before serving it.
//!   Debug builds compile faster but analyse full-size images far more slowly.
//! - `cargo site` builds the WASM package in release mode and copies only the
//!   files visitors need into `dist/`, ready for a static host.
//! - `cargo web-test` builds the WASM package in debug mode, runs the Node unit
//!   tests, and then runs the Playwright tests. `--release` opts into a release
//!   build. The WASM build is skipped when nothing it depends on changed.
//! - `cargo mutate` runs mutation testing on the `contrasty-core` files that
//!   changed against `main`. `--full` runs every mutant and `--file <path>`
//!   runs one file. It runs in the background on a quarter of the cores;
//!   `--fast` uses the whole machine and `--shard k/n` runs one part of the
//!   mutants, for CI.
//! - `cargo check-fast` runs fmt, clippy and the unit tests for the crates that
//!   changed against `main`. It is a slice-time shortcut, not the full
//!   definition of done.
//!
//! The aliases live in `.cargo/config.toml`; this binary only orchestrates the
//! external tools.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The most mutant workers to run. Each worker owns a copy of the source tree
/// and a target directory, so more workers trade memory and disk for time.
const MAX_MUTANT_JOBS: usize = 4;

/// The most mutant workers in a background run, which has a quarter of the
/// cores.
const MAX_BACKGROUND_MUTANT_JOBS: usize = 2;

/// Seconds before a mutant counts as hanging. A timeout counts as caught, so
/// this is far above the 0.5 s the core tests take: a slowed-down run must not
/// time out on a mutant the tests would have missed.
const MUTANT_TEST_TIMEOUT_SECONDS: &str = "20";

/// A conservative memory budget per mutant worker. The measured peak was about
/// 1 GiB per worker; 2 GiB leaves room for a larger build.
const MEMORY_PER_MUTANT_JOB_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The crates in the workspace, in the order used for a workspace-wide check.
const WORKSPACE_CRATES: [&str; 5] = [
    "contrasty-cli",
    "contrasty-core",
    "contrasty-heic",
    "contrasty-wasm",
    "contrasty-xtask",
];

/// Root files that affect every crate, so a change to one runs the whole
/// workspace in `check-fast`.
const ROOT_CONFIG_FILES: [&str; 6] = [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "clippy.toml",
    ".cargo/config.toml",
    ".cargo/mutants.toml",
];

/// Files outside the mutated code that can change the result for every mutant:
/// the exclusions, the compiler, the CI job and the test letters that several
/// core files share.
const MUTATE_EVERYTHING_FILES: [&str; 4] = [
    ".cargo/mutants.toml",
    ".github/workflows/mutants.yml",
    "crates/contrasty-core/src/test_letters.rs",
    "rust-toolchain.toml",
];

/// The onnxruntime-web files copied into `web/vendor/` for the served app.
/// The model itself is committed under `web/models/`.
const VENDOR_FILES: [(&str, &str, &str); 3] = [
    (
        "runtime-main",
        "node_modules/onnxruntime-web/dist/ort.wasm.min.mjs",
        "vendor/ort.wasm.min.mjs",
    ),
    (
        "runtime-loader",
        "node_modules/onnxruntime-web/dist/ort-wasm-simd-threaded.mjs",
        "vendor/ort-wasm-simd-threaded.mjs",
    ),
    (
        "runtime-wasm",
        "node_modules/onnxruntime-web/dist/ort-wasm-simd-threaded.wasm",
        "vendor/ort-wasm-simd-threaded.wasm",
    ),
];

/// The committed model, served from `web/models/`.
const MODEL_FILE: (&str, &str) = ("model", "models/PP-OCRv6_tiny_det.onnx");

/// The onnxruntime-web MIT licence, copied next to the runtime files.
const ONNXRUNTIME_LICENCE: (&str, &str) = (
    "third-party/onnxruntime-web.LICENSE.txt",
    "vendor/onnxruntime-web.LICENSE.txt",
);

/// The WASM modules the page loads: the crate, its folder in `web/` and the name
/// of its files. The HEIC reader is separate so that only a visitor who chooses a
/// HEIC photo downloads it.
const WASM_MODULES: [(&str, &str, &str); 2] = [
    ("crates/contrasty-wasm", "pkg", "contrasty_wasm"),
    ("crates/contrasty-heic", "pkg-heic", "contrasty_heic"),
];

/// The folder `cargo site` writes. Generated, never committed.
const SITE_DIR: &str = "dist";

/// What the site needs besides the page's own modules, relative to `web/`.
/// The notices and licences must travel with the files they cover.
const SITE_FILES: [&str; 20] = [
    "404.html",
    "index.html",
    "robots.txt",
    "styles.css",
    "THIRD-PARTY-NOTICES.md",
    "fonts/lexend-latin.woff2",
    "models/LICENSE-APACHE-2.0.txt",
    "models/NOTICE",
    "models/PP-OCRv6_tiny_det.onnx",
    "pkg/contrasty_wasm.js",
    "pkg/contrasty_wasm_bg.wasm",
    "pkg-heic/contrasty_heic.js",
    "pkg-heic/contrasty_heic_bg.wasm",
    "third-party/Lexend.OFL.txt",
    "third-party/heic-rs.LICENSE.txt",
    "third-party/onnxruntime-web.LICENSE.txt",
    "vendor/manifest.json",
    "vendor/ort-wasm-simd-threaded.mjs",
    "vendor/ort-wasm-simd-threaded.wasm",
    "vendor/ort.wasm.min.mjs",
];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let root = workspace_root()?;
    let mut args = std::env::args().skip(1);
    let command = args.next();
    match command.as_deref() {
        Some("web") => web(&root, parse_profile(Profile::Release, args)?),
        Some("site") => {
            if let Some(arg) = args.next() {
                return Err(format!("`site` takes no arguments, but got {arg:?}"));
            }
            site(&root)
        }
        Some("web-test") => {
            let (files, flags): (Vec<_>, Vec<_>) = args.partition(|arg| !arg.starts_with('-'));
            web_test(&root, parse_profile(Profile::Dev, flags)?, &files)
        }
        Some("mutate") => mutate(&root, args),
        Some("check-fast") => check_fast(&root, args),
        Some(other) => Err(format!(
            "unknown xtask command {other:?}; expected `web`, `site`, `web-test`, `mutate` or `check-fast`"
        )),
        None => Err(
            "missing xtask command; expected `web`, `site`, `web-test`, `mutate` or `check-fast`"
                .to_string(),
        ),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    Release,
    Dev,
}

impl Profile {
    fn wasm_pack_flag(self) -> &'static str {
        match self {
            Profile::Release => "--release",
            Profile::Dev => "--dev",
        }
    }

    fn built_message(self) -> &'static str {
        match self {
            Profile::Release => "Built WASM (release)",
            Profile::Dev => "Built WASM (dev: analysis will be slow on large images)",
        }
    }

    fn marker(self) -> &'static str {
        match self {
            Profile::Release => "release",
            Profile::Dev => "dev",
        }
    }
}

fn parse_profile(
    default: Profile,
    args: impl IntoIterator<Item = String>,
) -> Result<Profile, String> {
    let mut profile = None;
    for arg in args {
        let requested = match arg.as_str() {
            "--release" => Profile::Release,
            "--dev" => Profile::Dev,
            other => {
                return Err(format!(
                    "unknown argument {other:?}; expected `--release` or `--dev`"
                ));
            }
        };
        if profile.is_some_and(|previous| previous != requested) {
            return Err("`--release` and `--dev` cannot be used together".to_string());
        }
        profile = Some(requested);
    }
    Ok(profile.unwrap_or(default))
}

fn web(root: &Path, profile: Profile) -> Result<(), String> {
    require_tool("wasm-pack", "cargo install wasm-pack --locked")?;
    require_tool(
        "node",
        "install Node.js 20 or newer from https://nodejs.org/",
    )?;
    build_wasm(root, profile)?;
    copy_vendor(root)?;
    println!("{}", profile.built_message());
    run_in("node", &["web/serve.mjs"], root)
}

/// Build the site for a static host into `dist/`.
fn site(root: &Path) -> Result<(), String> {
    require_tool("wasm-pack", "cargo install wasm-pack --locked")?;
    build_wasm(root, Profile::Release)?;
    copy_vendor(root)?;

    let web = root.join("web");
    let site = root.join(SITE_DIR);
    // Start empty, so a file removed from the page is not published.
    if site.exists() {
        std::fs::remove_dir_all(&site)
            .map_err(|error| format!("could not empty {}: {error}", site.display()))?;
    }
    let names = std::fs::read_dir(&web)
        .map_err(|error| format!("could not read {}: {error}", web.display()))?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok());
    let mut files: Vec<String> = SITE_FILES.map(str::to_string).to_vec();
    files.extend(names.filter(|name| is_page_module(name)));
    for file in &files {
        let target = site.join(file);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
        }
        std::fs::copy(web.join(file), &target)
            .map_err(|error| format!("could not copy web/{file}: {error}"))?;
    }
    println!("Built the site in {SITE_DIR}/ ({} files)", files.len());
    Ok(())
}

/// True for a file directly in `web/` that the page loads, not a tool's config.
fn is_page_module(name: &str) -> bool {
    name.ends_with(".js") && !name.ends_with(".config.js")
}

/// Run the browser tests: all of them, or only the Playwright files whose path
/// contains one of `files`.
fn web_test(root: &Path, profile: Profile, files: &[String]) -> Result<(), String> {
    require_tool("wasm-pack", "cargo install wasm-pack --locked")?;
    require_tool(
        "node",
        "install Node.js 20 or newer from https://nodejs.org/",
    )?;
    require_tool(
        "npm",
        "install Node.js 20 or newer from https://nodejs.org/",
    )?;
    require_tool(
        "npx",
        "install Node.js 20 or newer from https://nodejs.org/",
    )?;
    if wasm_is_current(root, profile) {
        println!("WASM unchanged: skipping rebuild");
    } else {
        build_wasm(root, profile)?;
    }

    copy_vendor(root)?;
    let web_dir = root.join("web");
    run_unit_tests(&web_dir)?;
    std::fs::create_dir_all(root.join("target/web-test"))
        .map_err(|error| format!("could not create target/web-test: {error}"))?;
    let mut playwright = ["--no-install", "playwright", "test"]
        .map(str::to_string)
        .to_vec();
    playwright.extend_from_slice(files);
    run_in_owned("npx", &playwright, &web_dir)
}

fn run_unit_tests(web_dir: &Path) -> Result<(), String> {
    let unit_dir = web_dir.join("tests/unit");
    let mut files = std::fs::read_dir(&unit_dir)
        .map_err(|error| format!("could not read {}: {error}", unit_dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".test.js"))
        })
        .collect::<Vec<_>>();
    files.sort();
    if files.is_empty() {
        return Err(format!(
            "no *.test.js files found in {}; add unit tests for the web model",
            unit_dir.display()
        ));
    }

    let mut command = Command::new("node");
    command.arg("--test");
    for file in &files {
        command.arg(file);
    }
    let status = command
        .current_dir(web_dir)
        .status()
        .map_err(|error| format!("could not run node: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("node --test exited with {status}"))
    }
}

fn build_wasm(root: &Path, profile: Profile) -> Result<(), String> {
    for (crate_dir, folder, name) in WASM_MODULES {
        run_in(
            "wasm-pack",
            &[
                "build",
                ".",
                profile.wasm_pack_flag(),
                "--target",
                "web",
                "--out-dir",
                &format!("../../web/{folder}"),
                "--out-name",
                name,
            ],
            &root.join(crate_dir),
        )?;
        let marker = root.join(format!("web/{folder}/.contrasty-profile"));
        std::fs::write(&marker, profile.marker())
            .map_err(|error| format!("could not write {}: {error}", marker.display()))?;
    }
    Ok(())
}

/// Copy the onnxruntime-web files the app needs into `web/vendor/` and write
/// the manifest from the real bytes.
///
/// The vendor folder is generated, never committed. The model is committed
/// under `web/models/`. If `npm ci` has not been run, the runtime files are
/// missing and this fails with a message that says what to do.
fn copy_vendor(root: &Path) -> Result<(), String> {
    let web = root.join("web");
    let dist = web.join("node_modules/onnxruntime-web/dist");
    if !dist.join("ort-wasm-simd-threaded.wasm").is_file() {
        return Err(
            "web/node_modules/onnxruntime-web is missing; run `npm ci` in web/ before `cargo web` or `cargo web-test`"
                .to_string(),
        );
    }
    let vendor = web.join("vendor");
    std::fs::create_dir_all(&vendor)
        .map_err(|error| format!("could not create {}: {error}", vendor.display()))?;

    let mut entries = Vec::new();
    for (role, source, target) in VENDOR_FILES {
        let source_path = web.join(source);
        let target_path = web.join(target);
        std::fs::copy(&source_path, &target_path)
            .map_err(|error| format!("could not copy {}: {error}", source_path.display()))?;
        entries.push(manifest_entry(role, &format!("/{target}"), &target_path)?);
    }

    let (licence_source, licence_target) = ONNXRUNTIME_LICENCE;
    let licence_source = web.join(licence_source);
    let licence_target = web.join(licence_target);
    std::fs::copy(&licence_source, &licence_target)
        .map_err(|error| format!("could not copy {}: {error}", licence_source.display()))?;

    let (role, model) = MODEL_FILE;
    let model_path = web.join(model);
    entries.push(manifest_entry(role, &format!("/{model}"), &model_path)?);

    let total: u64 = entries.iter().map(|entry| entry.bytes).sum();
    let mut json = String::from("{\n  \"version\": 1,\n  \"files\": [\n");
    for (index, entry) in entries.iter().enumerate() {
        let comma = if index + 1 < entries.len() { "," } else { "" };
        json.push_str(&format!(
            "    {{ \"role\": \"{}\", \"url\": \"{}\", \"bytes\": {}, \"sha256\": \"{}\" }}{comma}\n",
            entry.role, entry.url, entry.bytes, entry.sha256
        ));
    }
    json.push_str(&format!("  ],\n  \"totalBytes\": {total}\n}}\n"));
    let manifest_path = vendor.join("manifest.json");
    std::fs::write(&manifest_path, json)
        .map_err(|error| format!("could not write {}: {error}", manifest_path.display()))?;
    println!(
        "Copied the detector files to web/vendor ({} files, {total} bytes)",
        entries.len()
    );
    Ok(())
}

struct ManifestEntry {
    role: &'static str,
    url: String,
    bytes: u64,
    sha256: String,
}

fn manifest_entry(role: &'static str, url: &str, path: &Path) -> Result<ManifestEntry, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = format!("{:x}", hasher.finalize());
    Ok(ManifestEntry {
        role,
        url: url.to_string(),
        bytes: bytes.len() as u64,
        sha256,
    })
}

/// True when every WASM module was built from the current sources with the requested
/// profile. The check is mtime based: a source file newer than the package
/// forces a rebuild, and a missing or mismatched profile marker forces one too.
fn wasm_is_current(root: &Path, profile: Profile) -> bool {
    WASM_MODULES
        .iter()
        .all(|(_, folder, name)| module_is_current(root, profile, folder, name))
}

fn module_is_current(root: &Path, profile: Profile, folder: &str, name: &str) -> bool {
    let pkg = root.join(format!("web/{folder}/{name}_bg.wasm"));
    let Ok(pkg_time) = std::fs::metadata(&pkg).and_then(|meta| meta.modified()) else {
        return false;
    };
    let marker = root.join(format!("web/{folder}/.contrasty-profile"));
    let Ok(built) = std::fs::read_to_string(&marker) else {
        return false;
    };
    if built.trim() != profile.marker() {
        return false;
    }

    let mut inputs = vec![
        root.join("Cargo.toml"),
        root.join("Cargo.lock"),
        root.join("rust-toolchain.toml"),
        root.join("crates/contrasty-wasm/Cargo.toml"),
        root.join("crates/contrasty-core/Cargo.toml"),
        root.join("crates/contrasty-heic/Cargo.toml"),
    ];
    collect_files(&root.join("crates/contrasty-wasm/src"), &mut inputs);
    collect_files(&root.join("crates/contrasty-core/src"), &mut inputs);
    collect_files(&root.join("crates/contrasty-heic/src"), &mut inputs);
    inputs.iter().all(|path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| time <= pkg_time)
    })
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum MutateMode {
    /// Mutate every line of the core files that changed against the base ref.
    Changed,
    /// Mutate every line in `contrasty-core`.
    Full,
    /// Mutate one file.
    File(String),
}

/// What to mutate and how hard to work the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MutateOptions {
    mode: MutateMode,
    /// Use the whole machine instead of running in the background.
    fast: bool,
    /// Run only part `k` of `n`, written `k/n`.
    shard: Option<String>,
}

fn parse_mutate_options(args: impl IntoIterator<Item = String>) -> Result<MutateOptions, String> {
    let mut mode = None;
    let mut fast = false;
    let mut shard = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let requested = match arg.as_str() {
            "--full" => MutateMode::Full,
            "--file" => {
                let path = args
                    .next()
                    .ok_or_else(|| "`--file` needs a path".to_string())?;
                MutateMode::File(path)
            }
            "--fast" => {
                fast = true;
                continue;
            }
            "--shard" => {
                shard = Some(
                    args.next()
                        .ok_or_else(|| "`--shard` needs a value such as `0/4`".to_string())?,
                );
                continue;
            }
            other => {
                return Err(format!(
                    "unknown argument {other:?}; expected `--full`, `--file <path>`, `--fast` or `--shard <k/n>`"
                ));
            }
        };
        if mode.as_ref().is_some_and(|previous| previous != &requested) {
            return Err("`--full` and `--file` cannot be used together".to_string());
        }
        mode = Some(requested);
    }
    Ok(MutateOptions {
        mode: mode.unwrap_or(MutateMode::Changed),
        fast,
        shard,
    })
}

/// The CPUs for a background run: the last quarter of the physical cores, at
/// least one, with every hardware thread of each.
///
/// `siblings` has one entry per CPU: the CPUs that share its core.
fn background_cpus(siblings: &[String]) -> Vec<String> {
    let mut cores: Vec<String> = Vec::new();
    for core in siblings {
        if !cores.contains(core) {
            cores.push(core.clone());
        }
    }
    let keep = (cores.len() / 4).max(1);
    cores.split_off(cores.len().saturating_sub(keep))
}

/// The hardware threads that share each CPU's core, as Linux lists them.
fn cpu_siblings() -> Vec<String> {
    (0..)
        .map_while(|cpu| {
            std::fs::read_to_string(format!(
                "/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list"
            ))
            .ok()
        })
        .map(|list| list.trim().to_string())
        .collect()
}

/// The command prefix that keeps a run out of the way of other programs.
///
/// A systemd scope confines the run to a few cores and gives it only the CPU
/// time nothing else wants. `nice` alone is not enough on a desktop, because
/// Linux shares CPU time between applications before it looks at niceness, so
/// it is only the fallback.
fn background_prefix() -> Vec<String> {
    let cpus = background_cpus(&cpu_siblings()).join(",");
    let scope: Vec<String> = [
        "systemd-run",
        "--user",
        "--scope",
        "--quiet",
        "-p",
        "CPUWeight=idle",
        "-p",
        &format!("AllowedCPUs={cpus}"),
    ]
    .map(str::to_string)
    .to_vec();
    let works = !cpus.is_empty()
        && Command::new(&scope[0])
            .args(&scope[1..])
            .arg("true")
            .output()
            .is_ok_and(|output| output.status.success());
    if works {
        println!("Background run on CPUs {cpus} at idle priority; `--fast` uses the whole machine");
        scope
    } else {
        println!("Background run with `nice`; `--fast` uses normal priority");
        ["nice", "-n", "19"].map(str::to_string).to_vec()
    }
}

/// Half the available cores, clamped to 1..=`max_jobs`, then lowered when the available
/// memory cannot cover the per-worker budget.
fn choose_jobs(cores: usize, available_memory_bytes: u64, max_jobs: usize) -> usize {
    let by_cores = (cores / 2).clamp(1, max_jobs);
    let by_memory = usize::try_from(available_memory_bytes / MEMORY_PER_MUTANT_JOB_BYTES)
        .unwrap_or(usize::MAX)
        .max(1);
    by_cores.min(by_memory)
}

fn available_memory_bytes() -> u64 {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return u64::MAX;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemAvailable:")
            && let Some(kib) = rest
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u64>().ok())
        {
            return kib.saturating_mul(1024);
        }
    }
    u64::MAX
}

/// Which core files a mutation run covers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MutationScope {
    Nothing,
    Files(Vec<String>),
    Everything,
}

/// The core files to mutate for a set of changed paths.
///
/// A whole file is mutated, not only its changed lines: its unit tests are in
/// the same file, so this also covers a test that was weakened or removed. A
/// change to anything the results of every file depend on selects them all.
fn mutation_scope(paths: &[String]) -> MutationScope {
    let mut files = Vec::new();
    for path in paths {
        let in_core = path.strip_prefix("crates/contrasty-core/");
        if MUTATE_EVERYTHING_FILES.contains(&path.as_str()) {
            return MutationScope::Everything;
        }
        match in_core {
            Some(rest) if rest.starts_with("src/") => files.push(path.clone()),
            // The manifest, the integration tests and their fixtures.
            Some(_) => return MutationScope::Everything,
            None => {}
        }
    }
    if files.is_empty() {
        MutationScope::Nothing
    } else {
        MutationScope::Files(files)
    }
}

/// The crates affected by the changed paths. A root config file affects every
/// crate; a `tests/` change affects the CLI manifest suite.
fn changed_crates(paths: &[String]) -> Vec<String> {
    let mut crates = Vec::new();
    let mut all = false;
    for path in paths {
        if ROOT_CONFIG_FILES.contains(&path.as_str()) {
            all = true;
        } else if let Some(rest) = path.strip_prefix("crates/") {
            if let Some((name, _)) = rest.split_once('/')
                && WORKSPACE_CRATES.contains(&name)
            {
                crates.push(name.to_string());
            }
        } else if path.starts_with("tests/") {
            crates.push("contrasty-cli".to_string());
        }
    }
    if all {
        return WORKSPACE_CRATES
            .iter()
            .map(|name| (*name).to_string())
            .collect();
    }
    crates.sort();
    crates.dedup();
    crates
}

/// The `cargo` arguments for a run over `files`, or over all of core when there
/// are none.
fn mutants_args(files: &[String], shard: Option<&str>, jobs: usize) -> Vec<String> {
    let mut args = vec![
        "mutants".to_string(),
        "-p".to_string(),
        "contrasty-core".to_string(),
        "-j".to_string(),
        jobs.to_string(),
        "--profile".to_string(),
        "mutants".to_string(),
        "--minimum-test-timeout".to_string(),
        MUTANT_TEST_TIMEOUT_SECONDS.to_string(),
    ];
    for file in files {
        args.extend(["--file".to_string(), file.clone()]);
    }
    if let Some(shard) = shard {
        // Round-robin gives every part the same mix of slow and fast files.
        args.extend(["--shard", shard, "--sharding", "round-robin"].map(str::to_string));
    }
    // Every test target, but not the doc-test pass: core has no doc tests and
    // the empty pass costs time on every mutant.
    args.extend(["--", "--lib", "--tests"].map(str::to_string));
    args
}

/// The counts from a mutation run, read from the `cargo mutants` output files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct MutationCounts {
    caught: usize,
    timed_out: usize,
    unviable: usize,
    missed: usize,
}

/// Whether a mutation run should fail the command.
///
/// Timeouts are counted as caught: a mutant that makes the code hang is
/// detected by the test suite, so it is not a missed mutant. Only missed
/// mutants and errors fail the run.
fn mutation_failed(counts: MutationCounts, error: Option<&str>) -> bool {
    error.is_some() || counts.missed > 0
}

/// Read one of the `cargo mutants` list files, one mutant name per line.
fn read_mutant_list(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn mutate(root: &Path, args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let options = parse_mutate_options(args)?;
    require_mutants()?;
    let scope = match &options.mode {
        MutateMode::Changed => {
            // A deleted file has nothing to mutate.
            let mut paths = changed_paths(root, &base_ref(root)?)?;
            paths.retain(|path| root.join(path).exists());
            mutation_scope(&paths)
        }
        MutateMode::Full => MutationScope::Everything,
        MutateMode::File(path) => MutationScope::Files(vec![path.clone()]),
    };
    let files = match scope {
        MutationScope::Nothing => {
            println!("contrasty-core unchanged: mutation testing skipped");
            return Ok(());
        }
        MutationScope::Files(files) => {
            println!("Mutating {}", files.join(", "));
            files
        }
        MutationScope::Everything => {
            println!("Mutating all of contrasty-core");
            Vec::new()
        }
    };

    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let memory = available_memory_bytes();
    let max_jobs = if options.fast {
        MAX_MUTANT_JOBS
    } else {
        MAX_BACKGROUND_MUTANT_JOBS
    };
    let jobs = choose_jobs(cores, memory, max_jobs);
    if memory == u64::MAX {
        println!("Running cargo mutants with {jobs} job(s)");
    } else {
        println!(
            "Running cargo mutants with {jobs} job(s) ({} GiB available)",
            memory / (1024 * 1024 * 1024)
        );
    }

    // With no mutants to test, cargo-mutants leaves the lists of the last run.
    let output_dir = root.join("mutants.out");
    for list in ["caught", "timeout", "unviable", "missed"] {
        let _ = std::fs::remove_file(output_dir.join(format!("{list}.txt")));
    }

    let mut command = if options.fast {
        Vec::new()
    } else {
        background_prefix()
    };
    command.push("cargo".to_string());
    command.extend(mutants_args(&files, options.shard.as_deref(), jobs));
    let status = Command::new(&command[0])
        .args(&command[1..])
        .current_dir(root)
        .status()
        .map_err(|error| format!("could not run cargo mutants: {error}"))?;

    let caught = read_mutant_list(&output_dir.join("caught.txt"));
    let timed_out = read_mutant_list(&output_dir.join("timeout.txt"));
    let unviable = read_mutant_list(&output_dir.join("unviable.txt"));
    let missed = read_mutant_list(&output_dir.join("missed.txt"));
    let counts = MutationCounts {
        caught: caught.len(),
        timed_out: timed_out.len(),
        unviable: unviable.len(),
        missed: missed.len(),
    };

    // cargo-mutants exits 0 on success, 2 when mutants were missed and 3 when
    // tests timed out. Timeouts are counted as caught, so only those three
    // codes are normal outcomes; anything else is an error.
    let error = match status.code() {
        Some(0 | 2 | 3) => None,
        _ => Some(format!("cargo mutants exited with {status}")),
    };

    if !missed.is_empty() {
        eprintln!("\nMissed mutants:");
        for line in &missed {
            eprintln!("  {line}");
        }
    }
    if !timed_out.is_empty() {
        eprintln!(
            "\n{} timed out, counted as caught: {}",
            timed_out.len(),
            timed_out.join(", ")
        );
    }
    println!(
        "{} caught, {} timed out, {} unviable, {} missed",
        counts.caught, counts.timed_out, counts.unviable, counts.missed
    );

    if mutation_failed(counts, error.as_deref()) {
        if let Some(error) = error {
            return Err(error);
        }
        return Err(format!("{} mutant(s) were missed", counts.missed));
    }
    Ok(())
}

fn check_fast(root: &Path, args: impl IntoIterator<Item = String>) -> Result<(), String> {
    if let Some(arg) = args.into_iter().next() {
        return Err(format!(
            "unknown argument {arg:?}; `check-fast` takes no arguments"
        ));
    }
    let base = base_ref(root)?;
    let paths = changed_paths(root, &base)?;
    let crates = changed_crates(&paths);

    run_in("cargo", &["fmt", "--all", "--", "--check"], root)?;
    if paths.iter().any(|path| path.starts_with("web/")) {
        println!("web/ changed: run `cargo web-test` for the browser tests.");
    }
    if crates.is_empty() {
        println!("No Rust crates changed: fmt check only.");
        return Ok(());
    }

    let mut clippy = vec!["clippy".to_string()];
    for name in &crates {
        clippy.push("-p".to_string());
        clippy.push(name.clone());
    }
    clippy.extend([
        "--all-targets".to_string(),
        "--".to_string(),
        "-D".to_string(),
        "warnings".to_string(),
    ]);
    run_in_owned("cargo", &clippy, root)?;

    let mut test = vec!["test".to_string()];
    for name in &crates {
        test.push("-p".to_string());
        test.push(name.clone());
    }
    run_in_owned("cargo", &test, root)
}

fn require_mutants() -> Result<(), String> {
    let available = Command::new("cargo")
        .args(["mutants", "--version"])
        .output()
        .is_ok_and(|output| output.status.success());
    if available {
        Ok(())
    } else {
        Err(
            "cargo-mutants is required but was not found; install it with: \
             cargo install cargo-mutants --locked"
                .to_string(),
        )
    }
}

/// The commit this branch started from, so that later work on `main` does not
/// count as a change here.
fn base_ref(root: &Path) -> Result<String, String> {
    for candidate in ["main", "origin/main", "HEAD"] {
        if let Ok(commit) = git_lines(root, &["merge-base", "HEAD", candidate])
            && let Some(commit) = commit.into_iter().next()
        {
            return Ok(commit);
        }
    }
    Err("could not find a base ref (tried main, origin/main, HEAD)".to_string())
}

fn changed_paths(root: &Path, base: &str) -> Result<Vec<String>, String> {
    let mut paths = git_lines(root, &["diff", "--name-only", base, "--"])?;
    paths.extend(git_lines(
        root,
        &["ls-files", "--others", "--exclude-standard", "--"],
    )?);
    paths.sort();
    paths.dedup();
    Ok(paths)
}

fn git_output(root: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn git_lines(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    Ok(String::from_utf8_lossy(&git_output(root, args)?.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

fn require_tool(name: &str, install_hint: &str) -> Result<(), String> {
    let available = Command::new(name)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if available {
        Ok(())
    } else {
        Err(format!(
            "{name} is required but was not found.\nInstall it with:\n  {install_hint}"
        ))
    }
}

fn run_in(program: &str, args: &[&str], cwd: &Path) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

fn run_in_owned(program: &str, args: &[String], cwd: &Path) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .join("../..")
        .canonicalize()
        .map_err(|error| format!("could not find the workspace root: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_MUTANT_JOBS, MutateMode, MutateOptions, MutationCounts, MutationScope, Profile,
        background_cpus, changed_crates, choose_jobs, is_page_module, mutants_args,
        mutation_failed, mutation_scope, parse_mutate_options, parse_profile,
    };

    fn parse(default: Profile, args: &[&str]) -> Result<Profile, String> {
        parse_profile(default, args.iter().map(|arg| (*arg).to_string()))
    }

    fn parse_mode(args: &[&str]) -> Result<MutateMode, String> {
        parse_options(args).map(|options| options.mode)
    }

    fn parse_options(args: &[&str]) -> Result<MutateOptions, String> {
        parse_mutate_options(args.iter().map(|arg| (*arg).to_string()))
    }

    fn options(mode: MutateMode) -> MutateOptions {
        MutateOptions {
            mode,
            fast: false,
            shard: None,
        }
    }

    fn paths(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn web_defaults_to_release() {
        assert_eq!(parse(Profile::Release, &[]), Ok(Profile::Release));
    }

    #[test]
    fn the_site_has_the_page_modules_and_not_the_tools() {
        for name in ["main.js", "core-worker.js", "detector-worker.js"] {
            assert!(is_page_module(name), "{name}");
        }
        for name in ["playwright.config.js", "serve.mjs", "package.json", "tests"] {
            assert!(!is_page_module(name), "{name}");
        }
    }

    #[test]
    fn web_test_defaults_to_dev() {
        assert_eq!(parse(Profile::Dev, &[]), Ok(Profile::Dev));
    }

    #[test]
    fn dev_flag_selects_dev() {
        assert_eq!(parse(Profile::Release, &["--dev"]), Ok(Profile::Dev));
    }

    #[test]
    fn release_flag_selects_release() {
        assert_eq!(parse(Profile::Dev, &["--release"]), Ok(Profile::Release));
    }

    #[test]
    fn conflicting_flags_are_rejected() {
        assert!(parse(Profile::Release, &["--release", "--dev"]).is_err());
    }

    #[test]
    fn unknown_flags_are_rejected() {
        assert!(parse(Profile::Release, &["--fast"]).is_err());
    }

    #[test]
    fn mutate_defaults_to_changed() {
        assert_eq!(parse_mode(&[]), Ok(MutateMode::Changed));
    }

    #[test]
    fn full_flag_selects_full() {
        assert_eq!(parse_mode(&["--full"]), Ok(MutateMode::Full));
    }

    #[test]
    fn file_flag_carries_the_path() {
        assert_eq!(
            parse_mode(&["--file", "crates/contrasty-core/src/detect.rs"]),
            Ok(MutateMode::File(
                "crates/contrasty-core/src/detect.rs".to_string()
            ))
        );
    }

    #[test]
    fn file_flag_needs_a_path() {
        assert!(parse_mode(&["--file"]).is_err());
    }

    #[test]
    fn full_and_file_conflict() {
        assert!(parse_mode(&["--full", "--file", "x.rs"]).is_err());
    }

    #[test]
    fn unknown_mutate_flags_are_rejected() {
        assert!(parse_mode(&["--quick"]).is_err());
    }

    #[test]
    fn fast_and_shard_combine_with_a_mode() {
        assert_eq!(
            parse_options(&["--full", "--fast", "--shard", "1/4"]),
            Ok(MutateOptions {
                mode: MutateMode::Full,
                fast: true,
                shard: Some("1/4".to_string()),
            })
        );
        assert_eq!(parse_options(&[]), Ok(options(MutateMode::Changed)));
        assert!(parse_options(&["--shard"]).is_err());
    }

    #[test]
    fn a_background_run_gets_the_last_quarter_of_the_cores() {
        let cpus = |lists: &[&str]| background_cpus(&paths(lists));
        // 8 cores with 2 threads each: 2 cores, so 4 threads.
        let sixteen: Vec<String> = (0..16)
            .map(|cpu| format!("{},{}", cpu % 8, cpu % 8 + 8))
            .collect();
        assert_eq!(background_cpus(&sixteen), ["6,14", "7,15"]);
        // Fewer than 4 cores still leaves one.
        assert_eq!(cpus(&["0", "1"]), ["1"]);
        assert!(cpus(&[]).is_empty());
    }

    #[test]
    fn jobs_use_half_the_cores_capped_at_four() {
        let plenty = 64 * 1024 * 1024 * 1024;
        assert_eq!(choose_jobs(16, plenty, MAX_MUTANT_JOBS), 4);
        assert_eq!(choose_jobs(8, plenty, MAX_MUTANT_JOBS), 4);
        assert_eq!(choose_jobs(6, plenty, MAX_MUTANT_JOBS), 3);
        assert_eq!(choose_jobs(4, plenty, MAX_MUTANT_JOBS), 2);
        assert_eq!(choose_jobs(2, plenty, MAX_MUTANT_JOBS), 1);
        assert_eq!(choose_jobs(1, plenty, MAX_MUTANT_JOBS), 1);
        assert_eq!(choose_jobs(16, plenty, 2), 2);
    }

    #[test]
    fn jobs_are_lowered_when_memory_is_short() {
        let gib = 1024 * 1024 * 1024;
        assert_eq!(choose_jobs(16, 3 * gib, MAX_MUTANT_JOBS), 1);
        assert_eq!(choose_jobs(16, 5 * gib, MAX_MUTANT_JOBS), 2);
        assert_eq!(choose_jobs(16, 0, MAX_MUTANT_JOBS), 1);
    }

    #[test]
    fn mutation_scope_is_nothing_without_a_core_change() {
        for path in [
            "docs/TESTING.md",
            "Cargo.toml",
            "crates/contrasty-cli/src/main.rs",
            "crates/contrasty-xtask/src/main.rs",
        ] {
            assert_eq!(mutation_scope(&paths(&[path])), MutationScope::Nothing);
        }
        assert_eq!(mutation_scope(&[]), MutationScope::Nothing);
    }

    #[test]
    fn mutation_scope_is_the_changed_core_files() {
        assert_eq!(
            mutation_scope(&paths(&[
                "crates/contrasty-cli/src/main.rs",
                "crates/contrasty-core/src/color.rs",
                "crates/contrasty-core/src/flat.rs",
                "web/state.js",
            ])),
            MutationScope::Files(paths(&[
                "crates/contrasty-core/src/color.rs",
                "crates/contrasty-core/src/flat.rs",
            ]))
        );
    }

    #[test]
    fn mutation_scope_is_everything_when_every_result_could_change() {
        for path in [
            ".cargo/mutants.toml",
            ".github/workflows/mutants.yml",
            "rust-toolchain.toml",
            "crates/contrasty-core/Cargo.toml",
            "crates/contrasty-core/src/test_letters.rs",
            "crates/contrasty-core/tests/text_model_parity.rs",
        ] {
            assert_eq!(
                mutation_scope(&paths(&["crates/contrasty-core/src/color.rs", path])),
                MutationScope::Everything,
                "{path}"
            );
        }
    }

    #[test]
    fn changed_crates_maps_paths_to_crates() {
        assert_eq!(
            changed_crates(&paths(&["crates/contrasty-core/src/lib.rs"])),
            vec!["contrasty-core"]
        );
        assert_eq!(
            changed_crates(&paths(&[
                "crates/contrasty-cli/src/main.rs",
                "crates/contrasty-core/src/lib.rs",
            ])),
            vec!["contrasty-cli", "contrasty-core"]
        );
        assert_eq!(
            changed_crates(&paths(&["tests/cases.toml"])),
            vec!["contrasty-cli"]
        );
        assert!(changed_crates(&paths(&["docs/TESTING.md"])).is_empty());
        assert!(changed_crates(&paths(&["web/state.js"])).is_empty());
    }

    #[test]
    fn a_root_config_file_selects_every_crate() {
        assert_eq!(
            changed_crates(&paths(&["Cargo.toml"])),
            vec![
                "contrasty-cli",
                "contrasty-core",
                "contrasty-heic",
                "contrasty-wasm",
                "contrasty-xtask",
            ]
        );
    }

    #[test]
    fn mutants_args_without_files_cover_all_of_core() {
        assert_eq!(
            mutants_args(&[], Some("1/4"), 2),
            vec![
                "mutants",
                "-p",
                "contrasty-core",
                "-j",
                "2",
                "--profile",
                "mutants",
                "--minimum-test-timeout",
                "20",
                "--shard",
                "1/4",
                "--sharding",
                "round-robin",
                "--",
                "--lib",
                "--tests",
            ]
        );
    }

    #[test]
    fn mutants_args_name_each_file() {
        assert_eq!(
            mutants_args(&paths(&["src/a.rs", "src/b.rs"]), None, 2),
            vec![
                "mutants",
                "-p",
                "contrasty-core",
                "-j",
                "2",
                "--profile",
                "mutants",
                "--minimum-test-timeout",
                "20",
                "--file",
                "src/a.rs",
                "--file",
                "src/b.rs",
                "--",
                "--lib",
                "--tests",
            ]
        );
    }

    #[test]
    fn missed_mutants_fail_the_run() {
        let counts = MutationCounts {
            caught: 10,
            timed_out: 0,
            unviable: 2,
            missed: 1,
        };
        assert!(mutation_failed(counts, None));
    }

    #[test]
    fn timeouts_alone_do_not_fail_the_run() {
        let counts = MutationCounts {
            caught: 10,
            timed_out: 2,
            unviable: 2,
            missed: 0,
        };
        assert!(!mutation_failed(counts, None));
    }

    #[test]
    fn errors_fail_the_run() {
        let counts = MutationCounts {
            caught: 10,
            timed_out: 0,
            unviable: 0,
            missed: 0,
        };
        assert!(mutation_failed(
            counts,
            Some("cargo mutants exited with exit status: 4")
        ));
    }
}
