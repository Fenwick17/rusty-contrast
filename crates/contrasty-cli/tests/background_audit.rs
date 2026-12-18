//! Background audit: defects in which pixels count as background
//! (`docs/BACKGROUND-AUDIT.md`).
//!
//! Each `should_panic` test fails today because of a recorded defect that is not
//! fixed. It reports when the defect is fixed; take the mark off then.
//!
//! The drawn letters are Ts, 20 px into the picture: a bar of the full text
//! colour, and under it a stem 2 px wide that covers only part of each pixel, as
//! the thin strokes of small text do. Expected results come from the WCAG
//! formula on the drawn colours: white on #183540 is 12.95:1 (`hidden_letters.rs`)
//! and white on black is 21:1, so nothing behind the letters is below 4.5:1.

use std::path::PathBuf;

use contrasty_core::{FlatArea, FlatConfig, FlatResult, Frame, Rgb8, Status, analyse_flat};

const LETTERS: u32 = 8;
const PITCH: u32 = 12;
const HEIGHT: u32 = 24;
const BAR: u32 = 4;
const WIDTH: u32 = LETTERS * PITCH + 40;
const BEHIND: [u8; 3] = [0x18, 0x35, 0x40];

/// How much of a pixel the letters cover.
fn cover(x: u32, y: u32, stem: f64) -> f64 {
    let across = (20..20 + LETTERS * PITCH).contains(&x);
    let down = (20..20 + HEIGHT).contains(&y);
    if !across || !down {
        return 0.0;
    }
    let (column, row) = ((x - 20) % PITCH, y - 20);
    if row < BAR {
        f64::from(u8::from(column < 8))
    } else if (3..5).contains(&column) {
        stem
    } else {
        0.0
    }
}

/// Check the letters in white, with a black strip of some height 6 px below.
fn check_letters(stem: f64, strip: u32) -> FlatResult {
    let height = HEIGHT + 40 + strip;
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..WIDTH {
            let in_strip = (HEIGHT + 26..HEIGHT + 26 + strip).contains(&y);
            let behind = if in_strip { [0; 3] } else { BEHIND };
            let part = cover(x, y, stem);
            for channel in behind {
                let mixed = f64::from(channel) * (1.0 - part) + 255.0 * part;
                rgba.push(mixed.round() as u8);
            }
            rgba.push(255);
        }
    }
    let frame = Frame::new(WIDTH, height, &rgba).expect("frame");
    let area = FlatArea::new(12, 12, WIDTH - 24, height - 24, Rgb8::WHITE);
    analyse_flat(&frame, &[area], &FlatConfig::default()).expect("checked")
}

#[test]
fn fully_covered_letters_pass_with_and_without_the_strip() {
    for strip in [0, 8] {
        let finding = check_letters(1.0, strip).areas[0].finding;
        assert_eq!(finding.status, Status::Pass, "strip {strip}");
        assert!((finding.worst_ratio - 12.95).abs() < 0.01);
    }
}

#[test]
#[should_panic(expected = "background compared with a blurred stroke")]
fn background_is_compared_with_the_typed_colour() {
    let finding = check_letters(0.35, 0).areas[0].finding;
    assert!(
        finding.worst_ratio > 12.9,
        "background compared with a blurred stroke: worst {:.2}, {:?}",
        finding.worst_ratio,
        finding.status
    );
}

#[test]
#[should_panic(expected = "strokes counted as background")]
fn the_strokes_of_a_letter_are_not_background() {
    let finding = check_letters(0.35, 8).areas[0].finding;
    assert_ne!(
        finding.status,
        Status::Fail,
        "strokes counted as background: {:.2}% failing",
        finding.failing_pct
    );
}

/// Solid text of one typed colour: a box inside another box cannot hold more of
/// the text. `photo-contrast-small.jpg` line 2, its labelled box and 80% of it.
#[test]
#[should_panic(expected = "background counted as text")]
fn a_smaller_box_does_not_hold_more_text() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/real/photo-contrast-small.jpg");
    let image = image::open(path).expect("corpus image").to_rgba8();
    let (width, height) = image.dimensions();
    let frame = Frame::new(width, height, image.as_raw()).expect("frame");
    let check = |x, y, width, height| {
        let area = FlatArea::new(x, y, width, height, Rgb8::new(0xff, 0xfd, 0xff));
        let result = analyse_flat(&frame, &[area], &FlatConfig::default()).expect("checked");
        result.areas[0].finding
    };
    let whole = check(350, 128, 136, 38);
    let smaller = check(364, 132, 108, 30);
    assert!(
        smaller.text_pixel_count <= whole.text_pixel_count,
        "background counted as text: {} px in the box, {} px in the smaller one ({:?})",
        whole.text_pixel_count,
        smaller.text_pixel_count,
        smaller.status
    );
}
