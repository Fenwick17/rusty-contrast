//! Generate the deterministic synthetic corpus.
//!
//! Usage: `cargo run -p detector-eval-corpus --bin gen-synthetic`
//!
//! The repository root is found from this crate's manifest directory
//! (`tools/detector-eval/crates/corpus`), so the command works from anywhere.

use std::path::PathBuf;

use anyhow::{Context, Result};

fn main() -> Result<()> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .ancestors()
        .nth(4)
        .context("finding the repository root from the corpus crate")?
        .to_path_buf();
    detector_eval_corpus::generate_synthetic(&repo_root)?;
    println!(
        "wrote synthetic corpus to {}",
        repo_root.join("tests/corpus/synthetic").display()
    );
    Ok(())
}
