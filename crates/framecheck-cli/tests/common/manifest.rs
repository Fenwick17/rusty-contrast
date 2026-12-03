//! Manifest loading and expectation checking shared by the test runner and the
//! visual check.
//!
//! This module is included directly by `tests/manifest.rs` and by
//! `examples/visual_check.rs`, so it must stay self-contained. Each consumer
//! uses a different subset of the items, so unused-item warnings are allowed
//! here, matching `tests/common/mod.rs`.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The whole manifest.
#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub case: Vec<Case>,
}

/// One test case.
#[derive(Debug, Deserialize)]
pub struct Case {
    pub name: String,
    pub description: String,
    pub provenance: String,
    pub args: Vec<String>,
    /// Optional per-channel text tolerances to compare in the visual check.
    /// The runner ignores this; it is display-only.
    #[serde(default)]
    pub sweep_tolerances: Option<Vec<u8>>,
    pub expect: Expect,
}

/// What the runner checks for a case.
#[derive(Debug, Deserialize)]
pub struct Expect {
    pub exit_code: i32,
    #[serde(default)]
    pub stderr_contains: Option<String>,
    #[serde(default)]
    pub no_output_files: bool,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub result: Option<ResultExpect>,
    #[serde(default)]
    pub bands: Option<BandsExpect>,
    #[serde(default)]
    pub regions_total: Option<CountExpect>,
    #[serde(default)]
    pub regions: Option<Vec<RegionExpect>>,
    #[serde(default)]
    pub areas: Option<Vec<AreaExpect>>,
    #[serde(default)]
    pub heatmap_probes: Option<Vec<HeatmapProbe>>,
}

/// Expectations for one flat-mode area.
#[derive(Debug, Deserialize)]
pub struct AreaExpect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub colour: String,
    #[serde(default)]
    pub pass: Option<bool>,
    #[serde(default)]
    pub reliability: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    pub text_pixels: CountExpect,
    pub background_pixels: CountExpect,
    pub failing_pct: RangeExpect,
    #[serde(default)]
    pub worst_ratio: Option<RatioExpect>,
    #[serde(default)]
    pub p05_ratio: Option<RatioExpect>,
    #[serde(default)]
    pub median_ratio: Option<RatioExpect>,
    #[serde(default)]
    pub bands: Option<BandsExpect>,
    #[serde(default)]
    pub band_share: Option<BandShareExpect>,
    #[serde(default)]
    pub regions_total: Option<CountExpect>,
    #[serde(default)]
    pub regions: Option<Vec<RegionExpect>>,
}

/// Expectations for the overall result.
#[derive(Debug, Deserialize)]
pub struct ResultExpect {
    pub pass: bool,
    pub worst_ratio: RatioExpect,
    #[serde(default)]
    pub median_ratio: Option<RatioExpect>,
    pub failing_pct: RangeExpect,
    pub solid_opacity: RatioExpect,
    pub text_pixels: CountExpect,
}

/// A value with an absolute tolerance.
#[derive(Debug, Deserialize)]
pub struct RatioExpect {
    pub value: f64,
    pub tolerance: f64,
}

/// An inclusive range.
#[derive(Debug, Deserialize)]
pub struct RangeExpect {
    pub min: f64,
    pub max: f64,
}

/// An exact count or an inclusive range.
#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(untagged)]
pub enum CountExpect {
    Exact { value: usize },
    Range { min: usize, max: usize },
}

impl CountExpect {
    #[must_use]
    pub fn matches(self, actual: usize) -> bool {
        match self {
            Self::Exact { value } => actual == value,
            Self::Range { min, max } => (min..=max).contains(&actual),
        }
    }

    #[must_use]
    pub fn describe(self) -> String {
        match self {
            Self::Exact { value } => format!("{value}"),
            Self::Range { min, max } => format!("{min}..={max}"),
        }
    }
}

/// Expectations for the band breakdown.
#[derive(Debug, Deserialize)]
pub struct BandsExpect {
    pub pass: CountExpect,
    pub fail: CountExpect,
    pub severe: CountExpect,
}

/// Expectations for each band's share of the measured pixels, as a percentage.
///
/// This is additive: cases that assert exact band counts keep using
/// [`BandsExpect`], while cases with coarse, hand-verified expectations can
/// assert a share without knowing the measured pixel count.
#[derive(Debug, Deserialize)]
pub struct BandShareExpect {
    #[serde(default)]
    pub pass: Option<RangeExpect>,
    #[serde(default)]
    pub fail: Option<RangeExpect>,
    #[serde(default)]
    pub severe: Option<RangeExpect>,
}

/// Expectations for one region.
#[derive(Debug, Deserialize)]
pub struct RegionExpect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub severity: String,
}

/// A heatmap pixel probe.
#[derive(Debug, Deserialize)]
pub struct HeatmapProbe {
    pub x: u32,
    pub y: u32,
    #[serde(default)]
    pub unchanged: bool,
    #[serde(default)]
    pub rgba: Option<[u8; 4]>,
    #[serde(default)]
    pub tolerance: u8,
}

/// Load the manifest from `tests/cases.toml`.
#[must_use]
pub fn load_manifest() -> Manifest {
    let path = manifest_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
    toml::from_str(&text)
        .unwrap_or_else(|error| panic!("could not parse {}: {error}", path.display()))
}

/// Path to `tests/cases.toml`.
#[must_use]
pub fn manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases.toml")
}

/// Path to `tests/fixtures/`.
#[must_use]
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// Resolve a manifest-relative fixture path.
#[must_use]
pub fn resolve_fixture(fixtures_dir: &Path, relative: &str) -> PathBuf {
    fixtures_dir.join(relative)
}

/// The value that follows `flag` in `args`, if present.
#[must_use]
pub fn arg_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|window| window[0] == flag)
        .map(|window| window[1].as_str())
}

/// Build a `ContrastConfig` from the CLI-style args in the manifest.
#[must_use]
pub fn build_config(args: &[String]) -> framecheck_core::ContrastConfig {
    let mut config = if args.iter().any(|arg| arg == "--large-text") {
        framecheck_core::ContrastConfig::large_text()
    } else {
        framecheck_core::ContrastConfig::default()
    };
    if let Some(value) = arg_value(args, "--alpha-cutoff") {
        config.alpha_cutoff = value.parse().expect("alpha cutoff");
    }
    if let Some(value) = arg_value(args, "--max-failing-pct") {
        config.max_failing_pct = value.parse().expect("max failing pct");
    }
    if let Some(value) = arg_value(args, "--threshold") {
        config.threshold = value.parse().expect("threshold");
    }
    if let Some(value) = arg_value(args, "--region-gap") {
        config.region_gap = value.parse().expect("region gap");
    }
    config
}

/// Build a `FlatConfig` from the CLI-style args in the manifest.
#[must_use]
pub fn build_flat_config(args: &[String]) -> framecheck_core::FlatConfig {
    let mut config = if args.iter().any(|arg| arg == "--large-text") {
        framecheck_core::FlatConfig::large_text()
    } else {
        framecheck_core::FlatConfig::default()
    };
    if let Some(value) = arg_value(args, "--max-failing-pct") {
        config.max_failing_pct = value.parse().expect("max failing pct");
    }
    if let Some(value) = arg_value(args, "--threshold") {
        config.threshold = value.parse().expect("threshold");
    }
    if let Some(value) = arg_value(args, "--region-gap") {
        config.region_gap = value.parse().expect("region gap");
    }
    if let Some(value) = arg_value(args, "--text-tolerance") {
        config.text_tolerance = value.parse().expect("text tolerance");
    }
    if let Some(value) = arg_value(args, "--edge-radius") {
        config.edge_radius = value.parse().expect("edge radius");
    }
    config
}

/// All values supplied for a repeatable flag.
#[must_use]
pub fn arg_values<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
    args.windows(2)
        .filter(|window| window[0] == flag)
        .map(|window| window[1].as_str())
        .collect()
}

/// Check every report expectation present in the case.
#[must_use]
pub fn check_report(case: &Case, report: &serde_json::Value) -> Vec<String> {
    let mut failures = Vec::new();
    if let Some(mode) = &case.expect.mode {
        check_str(&mut failures, case, "mode", mode, report["mode"].as_str());
    }
    if let Some(status) = &case.expect.status {
        check_str(
            &mut failures,
            case,
            "status",
            status,
            report["status"].as_str(),
        );
    }
    if let Some(result) = &case.expect.result {
        check_bool(
            &mut failures,
            case,
            "result.failed",
            !result.pass,
            report["result"]["failed"].as_bool(),
        );
        check_ratio(
            &mut failures,
            case,
            "result.worst_ratio",
            &result.worst_ratio,
            report["result"]["worst_ratio"].as_f64(),
        );
        if let Some(median) = &result.median_ratio {
            check_ratio(
                &mut failures,
                case,
                "result.median_ratio",
                median,
                report["result"]["median_ratio"].as_f64(),
            );
        }
        check_range(
            &mut failures,
            case,
            "result.failing_pct",
            &result.failing_pct,
            report["result"]["failing_pct"].as_f64(),
        );
        check_ratio(
            &mut failures,
            case,
            "solid_opacity",
            &result.solid_opacity,
            report["solid_opacity"].as_f64(),
        );
        check_count(
            &mut failures,
            case,
            "result.text_pixel_count",
            result.text_pixels,
            report["result"]["text_pixel_count"].as_u64(),
        );
    }
    if let Some(bands) = &case.expect.bands {
        check_count(
            &mut failures,
            case,
            "bands.pass.pixels",
            bands.pass,
            report["bands"]["pass"]["pixels"].as_u64(),
        );
        check_count(
            &mut failures,
            case,
            "bands.fail.pixels",
            bands.fail,
            report["bands"]["fail"]["pixels"].as_u64(),
        );
        check_count(
            &mut failures,
            case,
            "bands.severe.pixels",
            bands.severe,
            report["bands"]["severe"]["pixels"].as_u64(),
        );
    }
    if let Some(total) = case.expect.regions_total {
        check_count(
            &mut failures,
            case,
            "regions_total",
            total,
            report["regions_total"].as_u64(),
        );
    }
    if let Some(regions) = &case.expect.regions {
        check_regions(&mut failures, case, "regions", regions, &report["regions"]);
    }
    if let Some(areas) = &case.expect.areas {
        let actual = report["areas"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        if actual.len() != areas.len() {
            failures.push(format!(
                "{}: areas length expected {}, got {}",
                case.name,
                areas.len(),
                actual.len()
            ));
        } else {
            for (index, expected) in areas.iter().enumerate() {
                check_area(&mut failures, case, index, expected, &actual[index]);
            }
        }
    }
    failures
}

fn check_area(
    failures: &mut Vec<String>,
    case: &Case,
    index: usize,
    expected: &AreaExpect,
    actual: &serde_json::Value,
) {
    check_u32(
        failures,
        case,
        &format!("areas[{index}].area.x"),
        expected.x,
        actual["area"]["x"].as_u64(),
    );
    check_u32(
        failures,
        case,
        &format!("areas[{index}].area.y"),
        expected.y,
        actual["area"]["y"].as_u64(),
    );
    check_u32(
        failures,
        case,
        &format!("areas[{index}].area.width"),
        expected.width,
        actual["area"]["width"].as_u64(),
    );
    check_u32(
        failures,
        case,
        &format!("areas[{index}].area.height"),
        expected.height,
        actual["area"]["height"].as_u64(),
    );
    check_str(
        failures,
        case,
        &format!("areas[{index}].colour"),
        &expected.colour,
        actual["colour"].as_str(),
    );
    if let Some(pass) = expected.pass {
        check_bool(
            failures,
            case,
            &format!("areas[{index}].failed"),
            !pass,
            actual["failed"].as_bool(),
        );
    }
    if let Some(reliability) = &expected.reliability {
        check_str(
            failures,
            case,
            &format!("areas[{index}].reliability"),
            reliability,
            actual["reliability"].as_str(),
        );
    }
    if let Some(status) = &expected.status {
        check_str(
            failures,
            case,
            &format!("areas[{index}].status"),
            status,
            actual["status"].as_str(),
        );
    }
    check_count(
        failures,
        case,
        &format!("areas[{index}].text_pixel_count"),
        expected.text_pixels,
        actual["text_pixel_count"].as_u64(),
    );
    check_count(
        failures,
        case,
        &format!("areas[{index}].background_pixel_count"),
        expected.background_pixels,
        actual["background_pixel_count"].as_u64(),
    );
    check_range(
        failures,
        case,
        &format!("areas[{index}].failing_pct"),
        &expected.failing_pct,
        actual["failing_pct"].as_f64(),
    );
    if let Some(ratio) = &expected.worst_ratio {
        check_ratio(
            failures,
            case,
            &format!("areas[{index}].worst_ratio"),
            ratio,
            actual["worst_ratio"].as_f64(),
        );
    }
    if let Some(ratio) = &expected.p05_ratio {
        check_ratio(
            failures,
            case,
            &format!("areas[{index}].p05_ratio"),
            ratio,
            actual["p05_ratio"].as_f64(),
        );
    }
    if let Some(ratio) = &expected.median_ratio {
        check_ratio(
            failures,
            case,
            &format!("areas[{index}].median_ratio"),
            ratio,
            actual["median_ratio"].as_f64(),
        );
    }
    if let Some(bands) = &expected.bands {
        check_bands(
            failures,
            case,
            &format!("areas[{index}].bands"),
            bands,
            &actual["bands"],
        );
    }
    if let Some(shares) = &expected.band_share {
        check_band_share(
            failures,
            case,
            &format!("areas[{index}].bands"),
            shares,
            &actual["bands"],
        );
    }
    if let Some(total) = expected.regions_total {
        check_count(
            failures,
            case,
            &format!("areas[{index}].regions_total"),
            total,
            actual["regions_total"].as_u64(),
        );
    }
    if let Some(regions) = &expected.regions {
        check_regions(
            failures,
            case,
            &format!("areas[{index}].regions"),
            regions,
            &actual["regions"],
        );
    }
}

fn check_bands(
    failures: &mut Vec<String>,
    case: &Case,
    prefix: &str,
    bands: &BandsExpect,
    actual: &serde_json::Value,
) {
    check_count(
        failures,
        case,
        &format!("{prefix}.pass.pixels"),
        bands.pass,
        actual["pass"]["pixels"].as_u64(),
    );
    check_count(
        failures,
        case,
        &format!("{prefix}.fail.pixels"),
        bands.fail,
        actual["fail"]["pixels"].as_u64(),
    );
    check_count(
        failures,
        case,
        &format!("{prefix}.severe.pixels"),
        bands.severe,
        actual["severe"]["pixels"].as_u64(),
    );
}

fn check_band_share(
    failures: &mut Vec<String>,
    case: &Case,
    prefix: &str,
    shares: &BandShareExpect,
    actual: &serde_json::Value,
) {
    if let Some(range) = &shares.pass {
        check_range(
            failures,
            case,
            &format!("{prefix}.pass.percent"),
            range,
            actual["pass"]["percent"].as_f64(),
        );
    }
    if let Some(range) = &shares.fail {
        check_range(
            failures,
            case,
            &format!("{prefix}.fail.percent"),
            range,
            actual["fail"]["percent"].as_f64(),
        );
    }
    if let Some(range) = &shares.severe {
        check_range(
            failures,
            case,
            &format!("{prefix}.severe.percent"),
            range,
            actual["severe"]["percent"].as_f64(),
        );
    }
}

fn check_regions(
    failures: &mut Vec<String>,
    case: &Case,
    prefix: &str,
    regions: &[RegionExpect],
    actual_value: &serde_json::Value,
) {
    let actual = actual_value.as_array().map(Vec::as_slice).unwrap_or(&[]);
    if actual.len() != regions.len() {
        failures.push(format!(
            "{}: {prefix} length expected {}, got {}",
            case.name,
            regions.len(),
            actual.len()
        ));
        return;
    }
    for (index, expected) in regions.iter().enumerate() {
        let actual = &actual[index];
        check_u32(
            failures,
            case,
            &format!("{prefix}[{index}].x"),
            expected.x,
            actual["x"].as_u64(),
        );
        check_u32(
            failures,
            case,
            &format!("{prefix}[{index}].y"),
            expected.y,
            actual["y"].as_u64(),
        );
        check_u32(
            failures,
            case,
            &format!("{prefix}[{index}].width"),
            expected.width,
            actual["width"].as_u64(),
        );
        check_u32(
            failures,
            case,
            &format!("{prefix}[{index}].height"),
            expected.height,
            actual["height"].as_u64(),
        );
        check_str(
            failures,
            case,
            &format!("{prefix}[{index}].severity"),
            &expected.severity,
            actual["severity"].as_str(),
        );
    }
}

/// Check every heatmap probe present in the case.
#[must_use]
pub fn check_heatmap_probes(
    case: &Case,
    heatmap: &image::RgbaImage,
    composited: &image::RgbaImage,
) -> Vec<String> {
    let mut failures = Vec::new();
    let Some(probes) = &case.expect.heatmap_probes else {
        return failures;
    };
    for probe in probes {
        let Some(actual) = heatmap.get_pixel_checked(probe.x, probe.y) else {
            failures.push(format!(
                "{}: heatmap probe ({}, {}) is outside the image",
                case.name, probe.x, probe.y
            ));
            continue;
        };
        let expected = if probe.unchanged {
            composited
                .get_pixel_checked(probe.x, probe.y)
                .map(|pixel| pixel.0)
        } else {
            probe.rgba
        };
        let Some(expected) = expected else {
            failures.push(format!(
                "{}: heatmap probe ({}, {}) has no expected value",
                case.name, probe.x, probe.y
            ));
            continue;
        };
        let actual = actual.0;
        let close = actual
            .iter()
            .zip(expected.iter())
            .all(|(a, e)| a.abs_diff(*e) <= probe.tolerance);
        if !close {
            failures.push(format!(
                "{}: heatmap probe ({}, {}) expected {:?} +/- {}, got {:?}",
                case.name, probe.x, probe.y, expected, probe.tolerance, actual
            ));
        }
    }
    failures
}

/// Composite the text layer over the background, matching the CLI's heatmap
/// input.
#[must_use]
pub fn composite_frame(bg: &image::RgbaImage, text: &image::RgbaImage) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(bg.width(), bg.height());
    for (x, y, bg_pixel) in bg.enumerate_pixels() {
        let tx = text.get_pixel(x, y);
        let composited = framecheck_core::composite_over(
            framecheck_core::Rgba8::new(tx[0], tx[1], tx[2], tx[3]),
            framecheck_core::Rgb8::new(bg_pixel[0], bg_pixel[1], bg_pixel[2]),
        );
        out.put_pixel(
            x,
            y,
            image::Rgba([composited.r, composited.g, composited.b, 255]),
        );
    }
    out
}

fn check_bool(
    failures: &mut Vec<String>,
    case: &Case,
    field: &str,
    expected: bool,
    actual: Option<bool>,
) {
    match actual {
        Some(actual) if actual == expected => {}
        Some(actual) => failures.push(format!(
            "{}: {field} expected {expected}, got {actual}",
            case.name
        )),
        None => failures.push(format!(
            "{}: {field} expected {expected}, got missing",
            case.name
        )),
    }
}

fn check_ratio(
    failures: &mut Vec<String>,
    case: &Case,
    field: &str,
    expected: &RatioExpect,
    actual: Option<f64>,
) {
    match actual {
        Some(actual) if (actual - expected.value).abs() <= expected.tolerance => {}
        Some(actual) => failures.push(format!(
            "{}: {field} expected {} +/- {}, got {actual}",
            case.name, expected.value, expected.tolerance
        )),
        None => failures.push(format!(
            "{}: {field} expected {} +/- {}, got missing",
            case.name, expected.value, expected.tolerance
        )),
    }
}

fn check_range(
    failures: &mut Vec<String>,
    case: &Case,
    field: &str,
    expected: &RangeExpect,
    actual: Option<f64>,
) {
    match actual {
        Some(actual) if (expected.min..=expected.max).contains(&actual) => {}
        Some(actual) => failures.push(format!(
            "{}: {field} expected {}..={}, got {actual}",
            case.name, expected.min, expected.max
        )),
        None => failures.push(format!(
            "{}: {field} expected {}..={}, got missing",
            case.name, expected.min, expected.max
        )),
    }
}

fn check_count(
    failures: &mut Vec<String>,
    case: &Case,
    field: &str,
    expected: CountExpect,
    actual: Option<u64>,
) {
    match actual {
        Some(actual) if expected.matches(actual as usize) => {}
        Some(actual) => failures.push(format!(
            "{}: {field} expected {}, got {actual}",
            case.name,
            expected.describe()
        )),
        None => failures.push(format!(
            "{}: {field} expected {}, got missing",
            case.name,
            expected.describe()
        )),
    }
}

fn check_u32(
    failures: &mut Vec<String>,
    case: &Case,
    field: &str,
    expected: u32,
    actual: Option<u64>,
) {
    match actual {
        Some(actual) if actual == u64::from(expected) => {}
        Some(actual) => failures.push(format!(
            "{}: {field} expected {expected}, got {actual}",
            case.name
        )),
        None => failures.push(format!(
            "{}: {field} expected {expected}, got missing",
            case.name
        )),
    }
}

fn check_str(
    failures: &mut Vec<String>,
    case: &Case,
    field: &str,
    expected: &str,
    actual: Option<&str>,
) {
    match actual {
        Some(actual) if actual == expected => {}
        Some(actual) => failures.push(format!(
            "{}: {field} expected {expected:?}, got {actual:?}",
            case.name
        )),
        None => failures.push(format!(
            "{}: {field} expected {expected:?}, got missing",
            case.name
        )),
    }
}
