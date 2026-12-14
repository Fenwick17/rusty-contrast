//! Error handling: every usage or IO failure exits 2 with a useful message and
//! no PASS/FAIL summary, leaves no heatmap behind, and does not modify inputs.

mod common;

use common::{
    CliOutput, file_hash, rectangle_text, run_cli, solid_background, transparent_layer, write_rgba,
};

const WHITE: [u8; 3] = [255, 255, 255];

fn assert_exit_2(output: &CliOutput) {
    assert_eq!(output.code, 2, "expected exit 2, stderr: {}", output.stderr);
    assert!(!output.stdout.contains("PASS"), "stdout: {}", output.stdout);
    assert!(!output.stdout.contains("FAIL"), "stdout: {}", output.stdout);
    assert!(!output.stderr.is_empty(), "expected an error message");
}

fn contrast_args<'a>(bg: &'a str, text: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["contrast", "--bg", bg, "--text", text];
    args.extend_from_slice(extra);
    args
}

#[test]
fn dimension_mismatch_is_exit_2_with_both_sizes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    let heatmap = dir.path().join("heatmap.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    write_rgba(&text, &rectangle_text(2, 2, (0, 0, 1, 1), [0, 0, 0], 255));

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    let output = run_cli(&contrast_args(
        bg.to_str().unwrap(),
        text.to_str().unwrap(),
        &["--heatmap", heatmap.to_str().unwrap()],
    ));
    assert_exit_2(&output);
    assert!(output.stderr.contains("4x4"), "stderr: {}", output.stderr);
    assert!(output.stderr.contains("2x2"), "stderr: {}", output.stderr);
    assert!(!heatmap.exists());
    assert_eq!(file_hash(&bg), bg_hash);
    assert_eq!(file_hash(&text), text_hash);
}

#[test]
fn fully_transparent_text_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    let heatmap = dir.path().join("heatmap.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    write_rgba(&text, &transparent_layer(4, 4));

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    let output = run_cli(&contrast_args(
        bg.to_str().unwrap(),
        text.to_str().unwrap(),
        &["--heatmap", heatmap.to_str().unwrap()],
    ));
    assert_exit_2(&output);
    assert!(
        output.stderr.contains("no text pixels"),
        "stderr: {}",
        output.stderr
    );
    assert!(!heatmap.exists());
    assert_eq!(file_hash(&bg), bg_hash);
    assert_eq!(file_hash(&text), text_hash);
}

#[test]
fn threshold_out_of_range_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    let heatmap = dir.path().join("heatmap.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    write_rgba(&text, &rectangle_text(4, 4, (0, 0, 2, 2), [0, 0, 0], 255));

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    for value in ["0.5", "21.5"] {
        let output = run_cli(&contrast_args(
            bg.to_str().unwrap(),
            text.to_str().unwrap(),
            &["--threshold", value, "--heatmap", heatmap.to_str().unwrap()],
        ));
        assert_exit_2(&output);
        assert!(
            output.stderr.contains("--threshold"),
            "value {value}: stderr {}",
            output.stderr
        );
        assert!(!heatmap.exists());
        assert_eq!(file_hash(&bg), bg_hash);
        assert_eq!(file_hash(&text), text_hash);
    }
}

#[test]
fn threshold_with_large_text_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    let heatmap = dir.path().join("heatmap.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    write_rgba(&text, &rectangle_text(4, 4, (0, 0, 2, 2), [0, 0, 0], 255));

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    let output = run_cli(&contrast_args(
        bg.to_str().unwrap(),
        text.to_str().unwrap(),
        &[
            "--threshold",
            "4.5",
            "--large-text",
            "--heatmap",
            heatmap.to_str().unwrap(),
        ],
    ));
    assert_exit_2(&output);
    assert!(
        output.stderr.contains("cannot be used with") || output.stderr.contains("conflict"),
        "stderr: {}",
        output.stderr
    );
    assert!(!heatmap.exists());
    assert_eq!(file_hash(&bg), bg_hash);
    assert_eq!(file_hash(&text), text_hash);
}

#[test]
fn heatmap_jpg_extension_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    let heatmap = dir.path().join("heatmap.jpg");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    write_rgba(&text, &rectangle_text(4, 4, (0, 0, 2, 2), [0, 0, 0], 255));

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    let output = run_cli(&contrast_args(
        bg.to_str().unwrap(),
        text.to_str().unwrap(),
        &["--heatmap", heatmap.to_str().unwrap()],
    ));
    assert_exit_2(&output);
    assert!(output.stderr.contains(".png"), "stderr: {}", output.stderr);
    assert!(!heatmap.exists());
    assert_eq!(file_hash(&bg), bg_hash);
    assert_eq!(file_hash(&text), text_hash);
}

#[test]
fn heatmap_path_equal_to_input_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("text.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    write_rgba(&text, &rectangle_text(4, 4, (0, 0, 2, 2), [0, 0, 0], 255));

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    for target in [&bg, &text] {
        let output = run_cli(&contrast_args(
            bg.to_str().unwrap(),
            text.to_str().unwrap(),
            &["--heatmap", target.to_str().unwrap()],
        ));
        assert_exit_2(&output);
        assert!(
            output.stderr.contains("same file"),
            "stderr: {}",
            output.stderr
        );
        assert_eq!(file_hash(&bg), bg_hash);
        assert_eq!(file_hash(&text), text_hash);
    }
}

#[test]
fn missing_file_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let missing = dir.path().join("missing.png");
    let heatmap = dir.path().join("heatmap.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));

    let bg_hash = file_hash(&bg);

    let output = run_cli(&contrast_args(
        bg.to_str().unwrap(),
        missing.to_str().unwrap(),
        &["--heatmap", heatmap.to_str().unwrap()],
    ));
    assert_exit_2(&output);
    assert!(
        output.stderr.contains("could not read image"),
        "stderr: {}",
        output.stderr
    );
    assert!(!heatmap.exists());
    assert_eq!(file_hash(&bg), bg_hash);
}

#[test]
fn corrupt_png_is_exit_2() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg = dir.path().join("bg.png");
    let text = dir.path().join("corrupt.png");
    let heatmap = dir.path().join("heatmap.png");
    write_rgba(&bg, &solid_background(4, 4, WHITE));
    std::fs::write(&text, b"this is not a png").expect("write corrupt file");

    let bg_hash = file_hash(&bg);
    let text_hash = file_hash(&text);

    let output = run_cli(&contrast_args(
        bg.to_str().unwrap(),
        text.to_str().unwrap(),
        &["--heatmap", heatmap.to_str().unwrap()],
    ));
    assert_exit_2(&output);
    assert!(
        output.stderr.contains("could not read image"),
        "stderr: {}",
        output.stderr
    );
    assert!(!heatmap.exists());
    assert_eq!(file_hash(&bg), bg_hash);
    assert_eq!(file_hash(&text), text_hash);
}
