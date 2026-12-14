//! Heatmap output: dimensions, red tinting of failures, and byte-identical
//! preservation of passing pixels.

mod common;

use std::path::Path;

use common::{CliOutput, read_heatmap, rectangle_text, run_cli, solid_background, write_rgba};
use image::RgbaImage;

const WHITE: [u8; 3] = [255, 255, 255];

fn run_with_heatmap(bg: &Path, text: &Path, heatmap: &Path) -> CliOutput {
    run_cli(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--heatmap",
        heatmap.to_str().unwrap(),
    ])
}

#[test]
fn heatmap_matches_input_dimensions_and_tints_only_failures() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    let heatmap_path = dir.path().join("heatmap.png");

    // Non-square 7x5 background; a 3x2 rectangle of #777 fails at 4.48:1.
    write_rgba(&bg_path, &solid_background(7, 5, WHITE));
    write_rgba(
        &text_path,
        &rectangle_text(7, 5, (1, 1, 3, 2), [0x77, 0x77, 0x77], 255),
    );

    let output = run_with_heatmap(&bg_path, &text_path, &heatmap_path);
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    assert!(heatmap_path.exists());

    let heatmap = read_heatmap(&heatmap_path);
    assert_eq!(heatmap.dimensions(), (7, 5));

    // Failing text pixels are tinted toward pure red at 0.65 strength:
    // r = 0.35*0x77 + 0.65*255 = 207, g = b = 0.35*0x77 = 42.
    for y in 1..3 {
        for x in 1..4 {
            assert_eq!(
                heatmap.get_pixel(x, y).0,
                [207, 42, 42, 255],
                "text pixel ({x},{y})"
            );
        }
    }

    // Every other pixel is the composited frame, which is the white background.
    for y in 0..5 {
        for x in 0..7 {
            if (1..3).contains(&y) && (1..4).contains(&x) {
                continue;
            }
            assert_eq!(
                heatmap.get_pixel(x, y).0,
                [255, 255, 255, 255],
                "background pixel ({x},{y})"
            );
        }
    }
}

#[test]
fn failing_check_keeps_passing_text_pixels_unchanged() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    let heatmap_path = dir.path().join("heatmap.png");

    // 4x1: two black (pass) and two #777 (fail) text pixels over white.
    write_rgba(&bg_path, &solid_background(4, 1, WHITE));
    let mut text = RgbaImage::from_pixel(4, 1, image::Rgba([0, 0, 0, 255]));
    text.put_pixel(2, 0, image::Rgba([0x77, 0x77, 0x77, 255]));
    text.put_pixel(3, 0, image::Rgba([0x77, 0x77, 0x77, 255]));
    write_rgba(&text_path, &text);

    let output = run_with_heatmap(&bg_path, &text_path, &heatmap_path);
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);

    let heatmap = read_heatmap(&heatmap_path);
    assert_eq!(heatmap.dimensions(), (4, 1));
    // Passing text pixels stay byte-identical to the composited frame (black).
    assert_eq!(heatmap.get_pixel(0, 0).0, [0, 0, 0, 255]);
    assert_eq!(heatmap.get_pixel(1, 0).0, [0, 0, 0, 255]);
    // Failing text pixels are red-tinted.
    assert_eq!(heatmap.get_pixel(2, 0).0, [207, 42, 42, 255]);
    assert_eq!(heatmap.get_pixel(3, 0).0, [207, 42, 42, 255]);
}

#[test]
fn passing_check_heatmap_has_no_red_tint() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    let heatmap_path = dir.path().join("heatmap.png");

    write_rgba(&bg_path, &solid_background(7, 5, WHITE));
    write_rgba(
        &text_path,
        &rectangle_text(7, 5, (1, 1, 3, 2), [0, 0, 0], 255),
    );

    let output = run_with_heatmap(&bg_path, &text_path, &heatmap_path);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert!(heatmap_path.exists());

    let heatmap = read_heatmap(&heatmap_path);
    assert_eq!(heatmap.dimensions(), (7, 5));
    // Black text on white is grayscale; any red tint would break r == g == b.
    for (x, y, pixel) in heatmap.enumerate_pixels() {
        let [r, g, b, _] = pixel.0;
        assert!(r == g && g == b, "red-tinted pixel at ({x},{y}): {pixel:?}");
    }
}
