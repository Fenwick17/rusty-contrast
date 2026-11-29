//! Shared helpers for the CLI integration tests.
//!
//! Fixtures are generated in code so no binary images are committed. Each test
//! binary includes this module with `mod common;` and uses a subset of the
//! helpers, so unused-item warnings are allowed here.

#![allow(dead_code)]

use std::path::Path;
use std::process::Command;

use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};

/// The result of running the `framecheck` binary.
pub struct CliOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Run the `framecheck` binary with the given arguments.
pub fn run_cli(args: &[&str]) -> CliOutput {
    let output = Command::new(env!("CARGO_BIN_EXE_framecheck"))
        .args(args)
        .output()
        .expect("run framecheck");
    CliOutput {
        code: output.status.code().expect("process exited with a code"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// A solid opaque background image.
pub fn solid_background(width: u32, height: u32, rgb: [u8; 3]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba([rgb[0], rgb[1], rgb[2], 255]))
}

/// A fully transparent text layer.
pub fn transparent_layer(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]))
}

/// A transparent text layer with one rectangle of `rgb` at `alpha`.
///
/// `rect` is `(x, y, width, height)`.
pub fn rectangle_text(
    width: u32,
    height: u32,
    rect: (u32, u32, u32, u32),
    rgb: [u8; 3],
    alpha: u8,
) -> RgbaImage {
    let mut image = transparent_layer(width, height);
    let (rx, ry, rw, rh) = rect;
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            image.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], alpha]));
        }
    }
    image
}

/// An anti-aliased black glyph: an opaque interior with a soft alpha ramp.
///
/// `interior` is `(x, y, width, height)`. Pixels inside are fully opaque; the
/// first ring outside is alpha 128, the second ring alpha 64, and the rest are
/// transparent. This mimics a glyph rendered with anti-aliasing.
pub fn anti_aliased_glyph(width: u32, height: u32, interior: (u32, u32, u32, u32)) -> RgbaImage {
    let (ix, iy, iw, ih) = interior;
    let mut image = transparent_layer(width, height);
    for y in 0..height {
        for x in 0..width {
            let inside = x >= ix && x < ix + iw && y >= iy && y < iy + ih;
            let alpha = if inside {
                255
            } else {
                let dx = if x < ix {
                    ix - x
                } else if x >= ix + iw {
                    x - (ix + iw - 1)
                } else {
                    0
                };
                let dy = if y < iy {
                    iy - y
                } else if y >= iy + ih {
                    y - (iy + ih - 1)
                } else {
                    0
                };
                match dx.max(dy) {
                    1 => 128,
                    2 => 64,
                    _ => 0,
                }
            };
            image.put_pixel(x, y, Rgba([0, 0, 0, alpha]));
        }
    }
    image
}

/// Write an RGBA image as a PNG.
pub fn write_rgba(path: &Path, image: &RgbaImage) {
    image.save(path).expect("write rgba png");
}

/// Write a solid 8-bit grayscale PNG.
pub fn write_gray(path: &Path, width: u32, height: u32, value: u8) {
    GrayImage::from_pixel(width, height, Luma([value]))
        .save(path)
        .expect("write gray png");
}

/// Write a solid RGB (no alpha) PNG.
pub fn write_rgb(path: &Path, width: u32, height: u32, rgb: [u8; 3]) {
    RgbImage::from_pixel(width, height, Rgb(rgb))
        .save(path)
        .expect("write rgb png");
}

/// Read a written heatmap PNG as RGBA pixels.
pub fn read_heatmap(path: &Path) -> RgbaImage {
    image::open(path).expect("open heatmap").to_rgba8()
}

/// FNV-1a hash of a file's bytes, for before/after comparisons.
pub fn file_hash(path: &Path) -> u64 {
    let bytes = std::fs::read(path).expect("read file for hashing");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Extract the first number that follows `label` in the CLI summary.
pub fn field_value(stdout: &str, label: &str) -> f64 {
    let line = stdout
        .lines()
        .find(|line| line.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no {label:?} line in stdout:\n{stdout}"));
    let rest = line.trim_start().trim_start_matches(label);
    rest.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .find(|token| !token.is_empty())
        .and_then(|token| token.parse::<f64>().ok())
        .unwrap_or_else(|| panic!("no number after {label:?} in line {line:?}"))
}

/// Extract an integer count that follows `label` in the CLI summary.
pub fn field_count(stdout: &str, label: &str) -> usize {
    field_value(stdout, label) as usize
}

/// Assert a ratio against a hardcoded WCAG reference value within +/- 0.01.
pub fn assert_ratio(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 0.01,
        "expected ratio {expected} +/- 0.01, got {actual}"
    );
}
