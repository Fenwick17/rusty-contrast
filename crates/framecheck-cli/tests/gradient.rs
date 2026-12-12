//! Text whose colour changes is measured against the background, not itself.
//!
//! The fixture is `gradient_lines_400x200.png`: two lines of drawn letters on
//! #12343f. Hand-calculated with the WCAG formula: #ffdd00 is 9.82:1 on that
//! background and #ff9e00 is 6.38:1. White is 13.2:1 and #406070 is 1.97:1.

mod common;

use std::path::PathBuf;

use common::run_cli;
use serde_json::Value;

fn check(area: &str, colour: &str) -> (i32, Value) {
    let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/generated/gradient_lines_400x200.png");
    let output = run_cli(&[
        "contrast",
        "--image",
        image.to_str().expect("utf-8 path"),
        "--area",
        &format!("{area},{colour}"),
        "--format",
        "json",
    ]);
    let report: Value = serde_json::from_str(&output.stdout)
        .unwrap_or_else(|error| panic!("not JSON ({error}): {}", output.stderr));
    (output.code, report["areas"][0].clone())
}

/// Any one of the text's colours finds all of it.
#[test]
fn a_readable_gradient_passes_from_either_end() {
    for colour in ["#ffdd00", "#ffbe00", "#ff9e00"] {
        let (code, area) = check("90,10,180,80", colour);
        assert_eq!(code, 0, "{colour}");
        assert_eq!(area["status"], "pass", "{colour}");
        let worst = area["worst_ratio"].as_f64().expect("a number");
        assert!((6.38..9.82).contains(&worst), "{colour}: {worst}");
        assert_eq!(area["text_colours"]["change"], "top_to_bottom");
    }
}

/// The bottom third of these letters is under 4.5:1.
#[test]
fn a_gradient_that_fades_into_the_background_fails() {
    let (code, area) = check("90,110,180,80", "#ffffff");
    assert_eq!(code, 1);
    assert_eq!(area["status"], "fail");
    let worst = area["worst_ratio"].as_f64().expect("a number");
    assert!((1.97..4.5).contains(&worst), "{worst}");
}
