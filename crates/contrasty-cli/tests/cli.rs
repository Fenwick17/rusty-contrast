//! End-to-end exit-code tests for the `contrast` command.
//!
//! Fixtures are generated in code so no binary images are committed.

use std::path::Path;
use std::process::{Command, Output};

use image::{Rgba, RgbaImage};

fn write_png(path: &Path, width: u32, height: u32, pixels: &[[u8; 4]]) {
    let mut image = RgbaImage::new(width, height);
    for (index, pixel) in pixels.iter().enumerate() {
        let x = index as u32 % width;
        let y = index as u32 / width;
        image.put_pixel(x, y, Rgba(*pixel));
    }
    image.save(path).expect("write png");
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_contrasty"))
        .args(args)
        .output()
        .expect("run contrasty")
}

#[test]
fn exit_codes_cover_pass_fail_and_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let pass = dir.path().join("pass.png");
    let fail = dir.path().join("fail.png");
    let none = dir.path().join("none.png");
    let small = dir.path().join("small.png");

    // 2x2 opaque white background.
    write_png(&bg, 2, 2, &[[255, 255, 255, 255]; 4]);
    // Two opaque black text pixels, two transparent.
    write_png(
        &pass,
        2,
        2,
        &[[0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 0], [0, 0, 0, 0]],
    );
    // Two opaque #777 text pixels: ~4.48:1, below 4.5.
    write_png(
        &fail,
        2,
        2,
        &[
            [0x77, 0x77, 0x77, 255],
            [0x77, 0x77, 0x77, 255],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
        ],
    );
    // Fully transparent text layer: no text pixels.
    write_png(&none, 2, 2, &[[0, 0, 0, 0]; 4]);
    // Wrong size for the background.
    write_png(&small, 1, 1, &[[0, 0, 0, 255]]);

    let bg = bg.to_str().unwrap();
    let pass = pass.to_str().unwrap();
    let fail = fail.to_str().unwrap();
    let none = none.to_str().unwrap();
    let small = small.to_str().unwrap();

    let output = run(&["contrast", "--bg", bg, "--text", pass]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("PASS"));

    let output = run(&["contrast", "--bg", bg, "--text", fail]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("FAIL"));

    let output = run(&["contrast", "--bg", bg, "--text", small]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("2x2"), "stderr: {stderr}");
    assert!(stderr.contains("1x1"), "stderr: {stderr}");

    let output = run(&["contrast", "--bg", bg, "--text", none]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no text pixels"));
}

#[test]
fn heatmap_is_written_on_pass_and_fail() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let pass = dir.path().join("pass.png");
    let fail = dir.path().join("fail.png");
    let heatmap_pass = dir.path().join("heatmap_pass.png");
    let heatmap_fail = dir.path().join("heatmap_fail.png");

    write_png(&bg, 2, 2, &[[255, 255, 255, 255]; 4]);
    write_png(
        &pass,
        2,
        2,
        &[[0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 0], [0, 0, 0, 0]],
    );
    write_png(
        &fail,
        2,
        2,
        &[
            [0x77, 0x77, 0x77, 255],
            [0x77, 0x77, 0x77, 255],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
        ],
    );

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        pass.to_str().unwrap(),
        "--heatmap",
        heatmap_pass.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(heatmap_pass.exists());
    let heatmap = image::open(&heatmap_pass).expect("open heatmap").to_rgba8();
    assert_eq!(heatmap.dimensions(), (2, 2));
    // Passing pixels are unchanged: black text over white.
    assert_eq!(heatmap.get_pixel(0, 0).0, [0, 0, 0, 255]);
    assert_eq!(heatmap.get_pixel(1, 0).0, [0, 0, 0, 255]);
    // Transparent pixels are white.
    assert_eq!(heatmap.get_pixel(0, 1).0, [255, 255, 255, 255]);
    assert_eq!(heatmap.get_pixel(1, 1).0, [255, 255, 255, 255]);

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        fail.to_str().unwrap(),
        "--heatmap",
        heatmap_fail.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(heatmap_fail.exists());
    let heatmap = image::open(&heatmap_fail).expect("open heatmap").to_rgba8();
    assert_eq!(heatmap.dimensions(), (2, 2));
    // Failing pixels are red-tinted: #777 over white at 0.65 strength.
    assert_eq!(heatmap.get_pixel(0, 0).0, [207, 42, 42, 255]);
    assert_eq!(heatmap.get_pixel(1, 0).0, [207, 42, 42, 255]);
    // Transparent pixels are white.
    assert_eq!(heatmap.get_pixel(0, 1).0, [255, 255, 255, 255]);
    assert_eq!(heatmap.get_pixel(1, 1).0, [255, 255, 255, 255]);
}

#[test]
fn threshold_override_changes_pass_fail() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let fail = dir.path().join("fail.png");
    let heatmap = dir.path().join("heatmap.png");

    write_png(&bg, 2, 2, &[[255, 255, 255, 255]; 4]);
    write_png(
        &fail,
        2,
        2,
        &[
            [0x77, 0x77, 0x77, 255],
            [0x77, 0x77, 0x77, 255],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
        ],
    );

    // #777 on white is ~4.48:1. A 4.6 threshold fails; a 4.4 threshold passes.
    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        fail.to_str().unwrap(),
        "--threshold",
        "4.6",
    ]);
    assert_eq!(output.status.code(), Some(1));

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        fail.to_str().unwrap(),
        "--threshold",
        "4.4",
        "--heatmap",
        heatmap.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(heatmap.exists());
    let heatmap = image::open(&heatmap).expect("open heatmap").to_rgba8();
    // Passing pixels are unchanged: #777 over white.
    assert_eq!(heatmap.get_pixel(0, 0).0, [0x77, 0x77, 0x77, 255]);
    assert_eq!(heatmap.get_pixel(1, 0).0, [0x77, 0x77, 0x77, 255]);
}

#[test]
fn threshold_out_of_range_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");

    write_png(&bg, 1, 1, &[[255, 255, 255, 255]]);
    write_png(&text, 1, 1, &[[0, 0, 0, 255]]);

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--threshold",
        "0.5",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--threshold"));

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--threshold",
        "22",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--threshold"));
}

#[test]
fn threshold_conflicts_with_large_text() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");

    write_png(&bg, 1, 1, &[[255, 255, 255, 255]]);
    write_png(&text, 1, 1, &[[0, 0, 0, 255]]);

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--threshold",
        "4.5",
        "--large-text",
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot be used with") || stderr.contains("conflict"),
        "stderr: {stderr}"
    );
}

#[test]
fn heatmap_path_equal_to_input_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");

    write_png(&bg, 1, 1, &[[255, 255, 255, 255]]);
    write_png(&text, 1, 1, &[[0, 0, 0, 255]]);

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--heatmap",
        bg.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("same file"));

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--heatmap",
        text.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("same file"));
}

#[test]
fn unsupported_heatmap_extension_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    let heatmap = dir.path().join("heatmap.jpg");

    write_png(&bg, 1, 1, &[[255, 255, 255, 255]]);
    write_png(&text, 1, 1, &[[0, 0, 0, 255]]);

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        text.to_str().unwrap(),
        "--heatmap",
        heatmap.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains(".png"));
}

#[test]
fn no_heatmap_file_after_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let none = dir.path().join("none.png");
    let heatmap = dir.path().join("heatmap.png");

    write_png(&bg, 1, 1, &[[255, 255, 255, 255]]);
    write_png(&none, 1, 1, &[[0, 0, 0, 0]]);

    let output = run(&[
        "contrast",
        "--bg",
        bg.to_str().unwrap(),
        "--text",
        none.to_str().unwrap(),
        "--heatmap",
        heatmap.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!heatmap.exists());
}

/// White fills 56.25% of the box, over the 40% limit, and the measured result
/// would otherwise pass (`tests/cases.toml`, `flat_reliability_low_unverified`).
/// The text output says CAN'T CONFIRM, the word the page uses. The `status:`
/// line keeps the JSON status code.
#[test]
fn an_unreliable_pass_prints_cant_confirm() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/generated/flat_white_text_on_e8e8e8_400x200.png");
    let output = run(&[
        "contrast",
        "--image",
        fixture.to_str().expect("utf-8 path"),
        "--area",
        "0,0,400,200,#ffffff",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in [
        "Flat contrast check: CAN'T CONFIRM",
        "    status:       unverified",
        "    result:       CAN'T CONFIRM",
        "    note:         the measured result would pass, but the separation is unreliable; \
         this area cannot be confirmed",
        "Overall: CAN'T CONFIRM (0 failed, 1 can't confirm, 1 areas)",
        "CAN'T CONFIRM: the measured result would pass, but the text/background separation \
         is unreliable, so the result cannot be confirmed.",
    ] {
        assert!(
            stdout.lines().any(|l| l == line),
            "missing {line:?} in\n{stdout}"
        );
    }
    assert!(!stdout.contains("UNVERIFIED"), "{stdout}");
    assert!(!stdout.contains("Unverified"), "{stdout}");
}
