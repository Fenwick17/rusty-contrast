//! Band breakdown and region findings in text output.

mod common;

use std::path::Path;

use common::{CliOutput, run_cli, solid_background, write_rgba};
use image::{Rgba, RgbaImage};

const WHITE: [u8; 3] = [255, 255, 255];

/// A rectangle as `(x, y, width, height)` plus its RGB colour.
type Rectangle = ((u32, u32, u32, u32), [u8; 3]);

fn text_layer(width: u32, height: u32, rectangles: &[Rectangle]) -> RgbaImage {
    let mut image = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    for &((x, y, w, h), rgb) in rectangles {
        for py in y..y + h {
            for px in x..x + w {
                image.put_pixel(px, py, Rgba([rgb[0], rgb[1], rgb[2], 255]));
            }
        }
    }
    image
}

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
fn text_output_includes_band_breakdown_and_regions() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");

    write_rgba(&bg_path, &solid_background(20, 20, WHITE));
    write_rgba(
        &text_path,
        &text_layer(
            20,
            20,
            &[
                ((2, 2, 2, 2), [0x77, 0x77, 0x77]),  // fail
                ((12, 2, 2, 2), [0x99, 0x99, 0x99]), // severe
                ((2, 12, 2, 2), [0, 0, 0]),          // pass
            ],
        ),
    );

    let output = run_contrast(&bg_path, &text_path, &["--region-gap", "2"]);
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);

    // Band breakdown: 4 pass, 4 fail, 4 severe out of 12 text pixels.
    assert!(
        output.stdout.contains("pass 4 (33.33%)"),
        "stdout:\n{}",
        output.stdout
    );
    assert!(
        output.stdout.contains("fail 4 (33.33%)"),
        "stdout:\n{}",
        output.stdout
    );
    assert!(
        output.stdout.contains("severe 4 (33.33%)"),
        "stdout:\n{}",
        output.stdout
    );

    // Two regions, worst first: severe at (12,2), then fail at (2,2).
    // Ratios are cut down to two decimals: #999999 on white is 2.8490:1 and
    // #777777 is 4.4781:1 (WCAG relative luminance by hand).
    assert!(
        output.stdout.contains("2 of 2 shown"),
        "stdout:\n{}",
        output.stdout
    );
    assert!(
        output
            .stdout
            .contains("bbox (12, 2) 2x2, worst 2.84:1, severe, 4 pixels"),
        "stdout:\n{}",
        output.stdout
    );
    assert!(
        output
            .stdout
            .contains("bbox (2, 2) 2x2, worst 4.47:1, fail, 4 pixels"),
        "stdout:\n{}",
        output.stdout
    );
}

#[test]
fn text_output_states_omitted_regions() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");

    write_rgba(&bg_path, &solid_background(30, 10, WHITE));
    write_rgba(
        &text_path,
        &text_layer(
            30,
            10,
            &[
                ((2, 2, 2, 2), [0x77, 0x77, 0x77]),
                ((12, 2, 2, 2), [0x77, 0x77, 0x77]),
                ((22, 2, 2, 2), [0x77, 0x77, 0x77]),
            ],
        ),
    );

    let output = run_contrast(
        &bg_path,
        &text_path,
        &["--region-gap", "2", "--max-regions", "2"],
    );
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    assert!(
        output.stdout.contains("2 of 3 shown"),
        "stdout:\n{}",
        output.stdout
    );
    assert!(
        output.stdout.contains("1 more regions omitted"),
        "stdout:\n{}",
        output.stdout
    );
}
