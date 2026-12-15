//! A rotated `--area` end to end (`docs/ROTATION-DESIGN.md`, section 5,
//! "45-degree measurement").
//!
//! The fixture is generated in code. In a 20 x 20 image the box (4, 4, 12, 12)
//! at 45 degrees holds the pixels whose centres have |dx| + |dy| <= 6√2 about
//! (10, 10): 36 per quadrant, 144 in all. The 4 centre pixels are black text,
//! the other pixels inside are white, and the pixels outside are #777777. With
//! the default edge radius 2 the edges are the 6 x 6 block round the text less
//! the text, 32 pixels, which leaves 144 - 4 - 32 = 108 white background
//! pixels. White on black is (1 + 0.05) / (0 + 0.05) = 21:1.
//!
//! #777777 has a luminance of about 0.1845, so against black it gives
//! (0.1845 + 0.05) / 0.05 ≈ 4.69:1. The upright box contains 6 of those
//! corner pixels in each corner, so its worst ratio drops from 21 to 4.69.

use std::path::Path;
use std::process::{Command, Output};

use image::{Rgba, RgbaImage};
use serde_json::Value;

fn write_diamond(path: &Path) {
    let limit = 6.0 * 2.0_f64.sqrt();
    let image = RgbaImage::from_fn(20, 20, |x, y| {
        let (dx, dy) = (f64::from(x) + 0.5 - 10.0, f64::from(y) + 0.5 - 10.0);
        if dx.abs() + dy.abs() > limit {
            Rgba([0x77, 0x77, 0x77, 255])
        } else if (9..=10).contains(&x) && (9..=10).contains(&y) {
            Rgba([0, 0, 0, 255])
        } else {
            Rgba([255; 4])
        }
    });
    image.save(path).expect("write png");
}

fn run(image: &Path, area: &str, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_contrasty"))
        .arg("contrast")
        .arg("--image")
        .arg(image)
        .args(["--area", area])
        .args(extra)
        .output()
        .expect("run contrasty")
}

fn json_area(output: &Output) -> Value {
    let report: Value = serde_json::from_slice(&output.stdout).expect("JSON report");
    report["areas"][0].clone()
}

#[test]
fn a_45_degree_area_is_measured_on_its_own_pixels() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("diamond.png");
    write_diamond(&image);

    let output = run(&image, "4,4,12,12,#000000,45", &["--format", "json"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let area = json_area(&output);
    assert_eq!(area["area"]["angle"], 45.0);
    assert_eq!(area["text_pixel_count"], 4);
    assert_eq!(area["background_pixel_count"], 108);
    let worst = area["worst_ratio"].as_f64().expect("worst ratio");
    let median = area["median_ratio"].as_f64().expect("median ratio");
    assert!((worst - 21.0).abs() < 1e-9, "worst {worst}");
    assert!((median - 21.0).abs() < 1e-9, "median {median}");
}

#[test]
fn the_same_box_upright_picks_up_the_grey_corners() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("diamond.png");
    write_diamond(&image);

    // 4.69:1 is still above the 4.5 threshold, so this passes too; only the
    // worst ratio tells the two boxes apart.
    let output = run(&image, "4,4,12,12,#000000", &["--format", "json"]);
    assert_eq!(output.status.code(), Some(0));
    let area = json_area(&output);
    assert!(area["area"].get("angle").is_none(), "{}", area["area"]);
    let worst = area["worst_ratio"].as_f64().expect("worst ratio");
    // (0.1845 + 0.05) / 0.05 ≈ 4.69, to two decimals.
    assert!((worst - 4.69).abs() < 0.005, "worst {worst}");
}

#[test]
fn the_text_report_names_the_angle_only_when_turned() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("diamond.png");
    write_diamond(&image);

    let turned = run(&image, "4,4,12,12,#000000,45", &[]);
    let stdout = String::from_utf8_lossy(&turned.stdout);
    assert!(
        stdout.contains("area 1: box (4, 4) 12x12, turned 45 degrees, text colour #000000"),
        "{stdout}"
    );

    let upright = run(&image, "4,4,12,12,#000000,0", &[]);
    let stdout = String::from_utf8_lossy(&upright.stdout);
    assert!(
        stdout.contains("area 1: box (4, 4) 12x12, text colour #000000"),
        "{stdout}"
    );
}

#[test]
fn a_bad_angle_is_a_usage_error_naming_the_field() {
    let dir = tempfile::tempdir().expect("temp dir");
    let image = dir.path().join("diamond.png");
    write_diamond(&image);

    for (field, shown) in [("abc", "\"abc\""), ("200", "\"200\"")] {
        let output = run(&image, &format!("4,4,12,12,#000000,{field}"), &[]);
        assert_eq!(output.status.code(), Some(2), "{field}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!(
                "angle must be a number of degrees from -180 to 180, got {shown}"
            )),
            "{stderr}"
        );
    }
}
