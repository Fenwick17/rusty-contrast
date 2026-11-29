//! Input-format coverage: grayscale and RGB backgrounds, and text layers that
//! have no alpha channel.

mod common;

use std::path::Path;

use common::{
    CliOutput, field_count, field_value, rectangle_text, run_cli, solid_background, write_gray,
    write_rgb, write_rgba,
};

const WHITE: [u8; 3] = [255, 255, 255];

fn run_contrast(bg: &Path, text: &Path) -> CliOutput {
    run_cli(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
    ])
}

#[test]
fn grayscale_and_rgb_backgrounds_match_rgba() {
    let dir = tempfile::tempdir().expect("temp dir");
    let text_path = dir.path().join("text.png");
    write_rgba(
        &text_path,
        &rectangle_text(6, 6, (1, 1, 3, 3), [0x77, 0x77, 0x77], 255),
    );

    let rgba_bg = dir.path().join("bg_rgba.png");
    write_rgba(&rgba_bg, &solid_background(6, 6, WHITE));
    let gray_bg = dir.path().join("bg_gray.png");
    write_gray(&gray_bg, 6, 6, 255);
    let rgb_bg = dir.path().join("bg_rgb.png");
    write_rgb(&rgb_bg, 6, 6, WHITE);

    let rgba = run_contrast(&rgba_bg, &text_path);
    let gray = run_contrast(&gray_bg, &text_path);
    let rgb = run_contrast(&rgb_bg, &text_path);

    assert_eq!(rgba.code, 1, "stderr: {}", rgba.stderr);
    assert_eq!(gray.code, rgba.code, "gray stderr: {}", gray.stderr);
    assert_eq!(rgb.code, rgba.code, "rgb stderr: {}", rgb.stderr);

    let expected = field_value(&rgba.stdout, "worst ratio:");
    let gray_ratio = field_value(&gray.stdout, "worst ratio:");
    let rgb_ratio = field_value(&rgb.stdout, "worst ratio:");
    assert!((gray_ratio - expected).abs() <= 0.01, "gray {gray_ratio}");
    assert!((rgb_ratio - expected).abs() <= 0.01, "rgb {rgb_ratio}");
    assert_eq!(field_count(&gray.stdout, "text pixels:"), 9);
    assert_eq!(field_count(&rgb.stdout, "text pixels:"), 9);
}

#[test]
fn text_layer_without_alpha_treats_every_pixel_as_text() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    write_rgba(&bg_path, &solid_background(4, 4, WHITE));

    // An RGB text layer has no alpha channel, so it decodes as fully opaque.
    // Every pixel therefore counts as text, not just a rectangle.
    let text_path = dir.path().join("text_rgb.png");
    write_rgb(&text_path, 4, 4, [0, 0, 0]);

    let output = run_contrast(&bg_path, &text_path);
    assert_eq!(output.code, 0, "stderr: {}", output.stderr);
    assert_eq!(field_count(&output.stdout, "text pixels:"), 16);
    let ratio = field_value(&output.stdout, "worst ratio:");
    assert!((ratio - 21.0).abs() <= 0.01, "worst ratio {ratio}");
}
