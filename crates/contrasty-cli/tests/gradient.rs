//! Text whose colour changes is measured against the background, not itself.
//!
//! The fixture is `gradient_lines_400x300.png`: three lines of drawn letters on
//! #12343f. Hand-calculated with the WCAG formula: #ffdd00 is 9.82:1 on that
//! background and #ff9e00 is 6.38:1. #406070 is 1.97:1. Its letters are 60 px
//! high, too small for a typed gradient, so `gradient_large_400x200.png` has
//! the first line with letters 120 px high.

mod common;

use std::path::PathBuf;

use common::run_cli;
use serde_json::Value;

fn check(area: &str, colour: &str) -> (i32, Value) {
    check_in("gradient_lines_400x300.png", area, colour)
}

fn check_in(fixture: &str, area: &str, colour: &str) -> (i32, Value) {
    let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/generated")
        .join(fixture);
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
        // The background is one colour, so the contrast falls along the text.
        let parts = area["gradient_parts"].as_array().expect("three parts");
        let names: Vec<&Value> = parts.iter().map(|part| &part["part"]).collect();
        assert_eq!(names, ["start", "middle", "end"]);
        let typical = |index: usize| parts[index]["median_ratio"].as_f64().expect("a number");
        assert!(typical(0) > typical(1) && typical(1) > typical(2));
        let count = |value: &Value| value["background_pixel_count"].as_u64().expect("a count");
        assert_eq!(parts.iter().map(count).sum::<u64>(), count(&area));
        assert!(parts.iter().all(|part| part["failing_pct"] == 0.0));
    }
}

/// The bottom third of these letters is under 4.5:1.
#[test]
fn a_gradient_that_fades_into_the_background_fails() {
    let (code, area) = check("90,110,180,80", "#e0e8ec");
    assert_eq!(code, 1);
    assert_eq!(area["status"], "fail");
    let worst = area["worst_ratio"].as_f64().expect("a number");
    assert!((1.97..4.5).contains(&worst), "{worst}");
}

/// The numbers are right, 13.22:1 down to 5.34:1, but it is never confirmed.
#[test]
fn a_very_steep_gradient_is_measured_but_not_confirmed() {
    let (_, area) = check("90,210,180,80", "#ffffff");
    assert_eq!(area["status"], "unverified");
    assert_eq!(area["reason"], "steep_gradient");
    let worst = area["worst_ratio"].as_f64().expect("a number");
    assert!((5.34..13.22).contains(&worst), "{worst}");
}

/// The same line twice as large, with its two colours given.
#[test]
fn a_typed_gradient_passes_and_is_reported() {
    let (code, area) = check_in(
        "gradient_large_400x200.png",
        "20,10,352,160",
        "#ffdd00:#ff9e00:down",
    );
    assert_eq!(code, 0);
    assert_eq!(area["status"], "pass");
    let worst = area["worst_ratio"].as_f64().expect("a number");
    assert!((6.38..9.82).contains(&worst), "{worst}");
    assert_eq!(area["gradient"]["direction"], "top_to_bottom");
    assert!(area["gradient"]["seen_from"].is_string());
    assert_eq!(area["gradient"]["tallest_letter_px"], 120);
}

/// Letters 60 px high are too small for a typed gradient: nothing is measured.
#[test]
fn a_typed_gradient_on_small_letters_is_not_measured() {
    let (code, area) = check("90,10,180,80", "#ffdd00:#ff9e00:down");
    assert_eq!(code, 1);
    assert_eq!(area["status"], "unverified");
    assert_eq!(area["reason"], "gradient_text_too_small");
    assert_eq!(area["background_pixel_count"], 0);
    assert_eq!(area["gradient"]["tallest_letter_px"], 60);
    // A box under 64 px is refused before the letters are looked at.
    let (_, area) = check("90,15,180,63", "#ffdd00:#ff9e00:down");
    assert_eq!(area["reason"], "gradient_text_too_small");
    let gradient = area["gradient"].as_object().expect("a gradient");
    assert!(!gradient.contains_key("tallest_letter_px"));
}

#[test]
fn a_typed_gradient_the_wrong_way_round_is_not_measured() {
    let (code, area) = check("90,10,180,80", "#ffdd00:#ff9e00:up");
    assert_eq!(code, 1);
    assert_eq!(area["reason"], "gradient_reversed");
    assert_eq!(area["background_pixel_count"], 0);
}

#[test]
fn the_summary_names_the_gradient() {
    let image = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/generated/gradient_lines_400x300.png");
    for (direction, words) in [
        ("down", "top to bottom"),
        ("up", "bottom to top"),
        ("right", "left to right"),
        ("left", "right to left"),
    ] {
        let output = run_cli(&[
            "contrast",
            "--image",
            image.to_str().expect("utf-8 path"),
            "--area",
            &format!("90,10,180,80,#ffdd00:#ff9e00:{direction}"),
        ]);
        let expected = format!("text gradient #ffdd00 to #ff9e00, {words}");
        assert!(output.stdout.contains(&expected), "{}", output.stdout);
    }
}
