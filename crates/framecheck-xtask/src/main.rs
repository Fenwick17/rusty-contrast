//! Workspace automation for the browser workflow.
//!
//! Run through the cargo aliases:
//!
//! - `cargo web` builds the WASM package in release mode and serves `web/` on
//!   localhost.
//! - `cargo web --dev` builds the WASM package in debug mode before serving it.
//!   Debug builds compile faster but analyse full-size images far more slowly.
//! - `cargo web-test` builds the WASM package in debug mode, runs the Node unit
//!   tests, and then runs the Playwright tests. `--release` opts into a release
//!   build.
//!
//! The aliases live in `.cargo/config.toml`; this binary only orchestrates the
//! external tools.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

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
        Some("web-test") => web_test(&root, parse_profile(Profile::Dev, args)?),
        Some(other) => Err(format!(
            "unknown xtask command {other:?}; expected `web` or `web-test`"
        )),
        None => Err("missing xtask command; expected `web` or `web-test`".to_string()),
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
    println!("{}", profile.built_message());
    run_in("node", &["web/serve.mjs"], root)
}

fn web_test(root: &Path, profile: Profile) -> Result<(), String> {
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
    build_wasm(root, profile)?;

    let web_dir = root.join("web");
    run_unit_tests(&web_dir)?;
    if !web_dir.join("node_modules").is_dir() {
        run_in("npm", &["install"], &web_dir)?;
    }
    std::fs::create_dir_all(root.join("target/web-test"))
        .map_err(|error| format!("could not create target/web-test: {error}"))?;
    run_in("npx", &["--no-install", "playwright", "test"], &web_dir)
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
    let crate_dir = root.join("crates/framecheck-wasm");
    run_in(
        "wasm-pack",
        &[
            "build",
            ".",
            profile.wasm_pack_flag(),
            "--target",
            "web",
            "--out-dir",
            "../../web/pkg",
            "--out-name",
            "framecheck_wasm",
        ],
        &crate_dir,
    )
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

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .join("../..")
        .canonicalize()
        .map_err(|error| format!("could not find the workspace root: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{Profile, parse_profile};

    fn parse(default: Profile, args: &[&str]) -> Result<Profile, String> {
        parse_profile(default, args.iter().map(|arg| (*arg).to_string()))
    }

    #[test]
    fn web_defaults_to_release() {
        assert_eq!(parse(Profile::Release, &[]), Ok(Profile::Release));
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
}
