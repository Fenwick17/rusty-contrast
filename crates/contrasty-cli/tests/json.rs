//! JSON report output.

mod common;

use std::path::Path;

use common::{CliOutput, run_cli, solid_background, write_rgba};
use image::{Rgba, RgbaImage};
use serde_json::Value;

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

fn parse_json(output: &CliOutput) -> Value {
    serde_json::from_str(&output.stdout)
        .unwrap_or_else(|error| panic!("stdout is not JSON ({error}):\n{}", output.stdout))
}

#[test]
fn json_output_parses_and_has_expected_fields() {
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

    let output = run_contrast(
        &bg_path,
        &text_path,
        &["--region-gap", "2", "--format", "json"],
    );
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    assert!(
        !output.stdout.contains("Contrast check:"),
        "stdout:\n{}",
        output.stdout
    );

    let json = parse_json(&output);
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["model"], "wcag2");
    assert_eq!(json["settings"]["threshold"], 4.5);
    assert_eq!(json["settings"]["region_gap"], 2);
    assert_eq!(json["settings"]["max_regions"], 10);
    assert_eq!(json["result"]["failed"], true);
    assert_eq!(json["result"]["text_pixel_count"], 12);
    assert_eq!(json["solid_opacity"], 1.0);
    assert_eq!(json["bands"]["pass"]["pixels"], 4);
    assert_eq!(json["bands"]["fail"]["pixels"], 4);
    assert_eq!(json["bands"]["severe"]["pixels"], 4);
    assert_eq!(json["regions_total"], 2);
    assert_eq!(json["regions_omitted"], 0);

    let regions = json["regions"].as_array().expect("regions array");
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0]["severity"], "severe");
    assert_eq!(regions[0]["x"], 12);
    assert_eq!(regions[0]["y"], 2);
    assert_eq!(regions[0]["width"], 2);
    assert_eq!(regions[0]["height"], 2);
    assert_eq!(regions[0]["failing_pixels"], 4);
    let worst = regions[0]["worst_ratio"].as_f64().expect("worst ratio");
    assert!((worst - 2.85).abs() < 0.01, "worst ratio {worst}");
    assert_eq!(regions[1]["severity"], "fail");
}

#[test]
fn json_and_text_exit_codes_match() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let pass_path = dir.path().join("pass.png");
    let fail_path = dir.path().join("fail.png");

    write_rgba(&bg_path, &solid_background(4, 4, WHITE));
    write_rgba(&pass_path, &text_layer(4, 4, &[((1, 1, 2, 2), [0, 0, 0])]));
    write_rgba(
        &fail_path,
        &text_layer(4, 4, &[((1, 1, 2, 2), [0x77, 0x77, 0x77])]),
    );

    for (path, expected) in [(&pass_path, 0), (&fail_path, 1)] {
        let text = run_contrast(&bg_path, path, &[]);
        let json = run_contrast(&bg_path, path, &["--format", "json"]);
        assert_eq!(text.code, expected, "text stderr: {}", text.stderr);
        assert_eq!(json.code, expected, "json stderr: {}", json.stderr);
        let _ = parse_json(&json);
    }
}

#[test]
fn json_truncates_regions_to_max_regions() {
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
        &[
            "--region-gap",
            "2",
            "--max-regions",
            "2",
            "--format",
            "json",
        ],
    );
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);

    let json = parse_json(&output);
    assert_eq!(json["regions_total"], 3);
    assert_eq!(json["regions_omitted"], 1);
    assert_eq!(json["regions"].as_array().expect("regions").len(), 2);
}

#[test]
fn json_heatmap_is_still_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bg_path = dir.path().join("bg.png");
    let text_path = dir.path().join("text.png");
    let heatmap_path = dir.path().join("heatmap.png");

    write_rgba(&bg_path, &solid_background(4, 4, WHITE));
    write_rgba(
        &text_path,
        &text_layer(4, 4, &[((1, 1, 2, 2), [0x77, 0x77, 0x77])]),
    );

    let output = run_contrast(
        &bg_path,
        &text_path,
        &[
            "--format",
            "json",
            "--heatmap",
            heatmap_path.to_str().unwrap(),
        ],
    );
    assert_eq!(output.code, 1, "stderr: {}", output.stderr);
    assert!(heatmap_path.exists());
    let _ = parse_json(&output);
}
