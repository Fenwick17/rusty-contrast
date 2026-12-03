//! Workspace automation for the browser workflow.
//!
//! Run through the cargo aliases:
//!
//! - `cargo web` builds the WASM package and serves `web/` on localhost.
//! - `cargo web-test` builds the WASM package and runs the Playwright test.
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
    let command = std::env::args().nth(1);
    match command.as_deref() {
        Some("web") => web(&root),
        Some("web-test") => web_test(&root),
        Some(other) => Err(format!(
            "unknown xtask command {other:?}; expected `web` or `web-test`"
        )),
        None => Err("missing xtask command; expected `web` or `web-test`".to_string()),
    }
}

fn web(root: &Path) -> Result<(), String> {
    require_tool("wasm-pack", "cargo install wasm-pack --locked")?;
    require_tool(
        "node",
        "install Node.js 20 or newer from https://nodejs.org/",
    )?;
    build_wasm(root)?;
    run_in("node", &["web/serve.mjs"], root)
}

fn web_test(root: &Path) -> Result<(), String> {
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
    build_wasm(root)?;

    let web_dir = root.join("web");
    if !web_dir.join("node_modules").is_dir() {
        run_in("npm", &["install"], &web_dir)?;
    }
    std::fs::create_dir_all(root.join("target/web-test"))
        .map_err(|error| format!("could not create target/web-test: {error}"))?;
    run_in("npx", &["--no-install", "playwright", "test"], &web_dir)
}

fn build_wasm(root: &Path) -> Result<(), String> {
    let crate_dir = root.join("crates/framecheck-wasm");
    run_in(
        "wasm-pack",
        &[
            "build",
            ".",
            "--dev",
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
