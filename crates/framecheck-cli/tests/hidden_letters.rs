//! A letter in front of something of its own colour cannot be read.
//!
//! The fixture is `hidden_letter_400x200.png`: white letters on #183540, which is
//! 12.95:1 by the WCAG formula, and again with a nearly white block over the T.

mod common;

use std::path::PathBuf;

use common::run_cli;
use serde_json::Value;

fn check(area: &str) -> (i32, Value) {
    let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/generated/hidden_letter_400x200.png");
    let output = run_cli(&[
        "contrast",
        "--image",
        image.to_str().expect("utf-8 path"),
        "--area",
        &format!("{area},#ffffff"),
        "--format",
        "json",
    ]);
    let report: Value = serde_json::from_str(&output.stdout)
        .unwrap_or_else(|error| panic!("not JSON ({error}): {}", output.stderr));
    (output.code, report["areas"][0].clone())
}

#[test]
fn letters_that_can_all_be_read_pass() {
    let (code, area) = check("90,10,180,80");
    assert_eq!(code, 0);
    assert_eq!(area["status"], "pass");
    let worst = area["worst_ratio"].as_f64().expect("a number");
    assert!((worst - 12.95).abs() < 0.01, "{worst}");
}

#[test]
fn a_hidden_letter_is_never_a_pass() {
    let (code, area) = check("90,110,180,80");
    assert_eq!(code, 1);
    assert_eq!(area["status"], "unverified");
    assert_eq!(area["reason"], "letters_may_be_hidden");
    assert_eq!(area["failed"], false);
}
