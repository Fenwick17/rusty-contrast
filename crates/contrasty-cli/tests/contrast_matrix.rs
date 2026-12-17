//! Contrast pass/fail matrix: WCAG reference values, anti-aliased glyphs,
//! translucent layers, and exit-code boundaries.
//!
//! Expected ratios are hardcoded from published WCAG references, never
//! computed with the code under test.

mod common;

use std::path::Path;

use common::{
    CliOutput, anti_aliased_glyph, assert_ratio, field_count, field_value, rectangle_text, run_cli,
    solid_background, write_rgba,
};
use image::{Rgba, RgbaImage};

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];

fn run_contrast(bg: &Path, text: &Path, extra: &[&str]) -> CliOutput {
    let mut args = vec![
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    run_cli(&args)
}

#[test]
fn solid_rectangle_matches_wcag_reference_values() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    write_rgba(&bg_path, &solid_background(10, 10, WHITE));

    // A 4x3 rectangle is 12 text pixels.
    let rect = (2, 2, 4, 3);
    let area = (rect.2 * rect.3) as usize;

    let cases = [
        (BLACK, 0, 21.00),
        // 4.4781:1 by hand, shown cut down to two decimals.
        ([0x77, 0x77, 0x77], 1, 4.47),
        ([0x76, 0x76, 0x76], 0, 4.54),
        // 2.8490:1 by hand, shown cut down to two decimals.
        ([0x99, 0x99, 0x99], 1, 2.84),
    ];

    for (rgb, expected_code, expected_ratio) in cases {
        let text_path = dir.path().join(format!(
            "text_{:02x}{:02x}{:02x}.png",
            rgb[0], rgb[1], rgb[2]
        ));
        write_rgba(&text_path, &rectangle_text(10, 10, rect, rgb, 255));

        let output = run_contrast(&bg_path, &text_path, &[]);
        assert_eq!(
            output.code, expected_code,
            "rgb {rgb:?}: stderr {}",
            output.stderr
        );
        assert_eq!(field_count(&output.stdout, "text pixels:"), area);
        assert_ratio(field_value(&output.stdout, "worst ratio:"), expected_ratio);
    }
}

#[test]
fn large_text_and_threshold_override_change_verdict() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    write_rgba(&bg_path, &solid_background(10, 10, WHITE));
    write_rgba(
        &text_path,
        &rectangle_text(10, 10, (2, 2, 4, 3), [0x77, 0x77, 0x77], 255),
    );

    // Default 4.5 threshold: 4.48 fails.
    let output = run_contrast(&bg_path, &text_path, &[]);
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("FAIL"));

    // Large-text threshold is 3.0, so 4.48 passes.
    let output = run_contrast(&bg_path, &text_path, &["--large-text"]);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("PASS"));

    // An explicit 4.4 threshold also passes.
    let output = run_contrast(&bg_path, &text_path, &["--threshold", "4.4"]);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("PASS"));
}

#[test]
fn anti_aliased_glyph_passes_at_21_for_all_cutoffs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("glyph.png");
    write_rgba(&bg_path, &solid_background(16, 16, WHITE));
    write_rgba(&text_path, &anti_aliased_glyph(16, 16, (4, 4, 8, 8)));

    for cutoff in ["0.3", "0.5", "0.8", "0.9"] {
        let output = run_contrast(&bg_path, &text_path, &["--alpha-cutoff", cutoff]);
        assert_eq!(output.code, 0, "cutoff {cutoff}: stderr {}", output.stderr);
        assert!(
            output.stdout.contains("PASS"),
            "cutoff {cutoff}: {}",
            output.stdout
        );
        assert_ratio(field_value(&output.stdout, "worst ratio:"), 21.0);
    }
}

#[test]
fn small_anti_aliased_glyph_still_passes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("glyph.png");
    write_rgba(&bg_path, &solid_background(8, 8, WHITE));
    // A 4x4 opaque core with two rings of soft edge pixels: mostly edge.
    write_rgba(&text_path, &anti_aliased_glyph(8, 8, (2, 2, 4, 4)));

    let output = run_contrast(&bg_path, &text_path, &[]);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("PASS"));
    assert_ratio(field_value(&output.stdout, "worst ratio:"), 21.0);
}

#[test]
fn translucent_layer_reports_solid_opacity_and_ratio() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    write_rgba(&bg_path, &solid_background(4, 4, WHITE));

    // Uniform 0.5 alpha black: solid opacity 0.50, ratio 4.00, fails.
    let half = dir.path().join("half.png");
    write_rgba(&half, &rectangle_text(4, 4, (0, 0, 4, 4), BLACK, 128));
    let output = run_contrast(&bg_path, &half, &[]);
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    let opacity = field_value(&output.stdout, "solid opacity:");
    assert!((opacity - 0.50).abs() <= 0.01, "solid opacity {opacity}");
    assert_ratio(field_value(&output.stdout, "worst ratio:"), 4.00);

    // Uniform 0.8 alpha black: solid opacity 0.80, ratio 12.63, passes.
    let eighty = dir.path().join("eighty.png");
    write_rgba(&eighty, &rectangle_text(4, 4, (0, 0, 4, 4), BLACK, 204));
    let output = run_contrast(&bg_path, &eighty, &[]);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    let opacity = field_value(&output.stdout, "solid opacity:");
    assert!((opacity - 0.80).abs() <= 0.01, "solid opacity {opacity}");
    assert_ratio(field_value(&output.stdout, "worst ratio:"), 12.63);
}

#[test]
fn ratio_exactly_at_threshold_passes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    write_rgba(&bg_path, &solid_background(4, 4, WHITE));
    write_rgba(&text_path, &rectangle_text(4, 4, (0, 0, 4, 4), BLACK, 255));

    // Black on white is exactly 21.0; a threshold of 21.0 must pass.
    let output = run_contrast(&bg_path, &text_path, &["--threshold", "21.0"]);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("PASS"));
    assert_ratio(field_value(&output.stdout, "worst ratio:"), 21.0);
}

#[test]
fn max_failing_pct_boundary_is_strict() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    write_rgba(&bg_path, &solid_background(20, 1, WHITE));

    // 20 text pixels: one #777 (failing) and 19 black (passing).
    let mut text = RgbaImage::from_pixel(20, 1, Rgba([0, 0, 0, 255]));
    text.put_pixel(0, 0, Rgba([0x77, 0x77, 0x77, 255]));
    write_rgba(&text_path, &text);

    // 1/20 = 5% is not more than the default 5% limit, so it passes.
    let output = run_contrast(&bg_path, &text_path, &[]);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("PASS"));

    // 2/20 = 10% is more than 5%, so it fails.
    let mut text = RgbaImage::from_pixel(20, 1, Rgba([0, 0, 0, 255]));
    text.put_pixel(0, 0, Rgba([0x77, 0x77, 0x77, 255]));
    text.put_pixel(1, 0, Rgba([0x77, 0x77, 0x77, 255]));
    write_rgba(&text_path, &text);

    let output = run_contrast(&bg_path, &text_path, &[]);
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    assert!(output.stdout.contains("FAIL"));
}
