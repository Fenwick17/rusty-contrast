//! Golden real-world fixture test.
//!
//! TODO: commit a small real-text PNG pair at `tests/fixtures/bg.png` and
//! `tests/fixtures/text.png`. This test skips with a notice until they exist.
//! Once committed, replace the smoke assertions below with hardcoded expected
//! values (worst ratio, text pixel count, pass/fail) taken from a manual WCAG
//! check of the fixture.

mod common;

use std::path::PathBuf;

use common::run_cli;

#[test]
fn golden_real_text_fixture() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let bg = fixtures.join("bg.png");
    let text = fixtures.join("text.png");

    if !bg.exists() || !text.exists() {
        eprintln!(
            "SKIP: golden fixture not present at {} (commit bg.png and text.png)",
            fixtures.display()
        );
        return;
    }

    let output = run_cli(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
    ]);

    // TODO: replace with the fixture's hardcoded expected verdict and ratios.
    assert!(
        output.code == 0 || output.code == 1,
        "golden fixture should pass or produce findings, got {}: {}",
        output.code,
        output.stderr
    );
    assert!(
        output.stdout.contains("Contrast check:"),
        "stdout: {}",
        output.stdout
    );
}
