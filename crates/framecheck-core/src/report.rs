//! Serialisable report structures for JSON output.
//!
//! These types derive `serde::Serialize` so the CLI (and, later, the browser)
//! can emit a versioned JSON document without re-implementing the schema. The
//! core crate does not depend on `serde_json`; serialisation to text happens in
//! the CLI.

use serde::Serialize;

use crate::bands::{BAND_FAIL, BAND_PASS, BAND_SEVERE};
use crate::flat::{Reliability, Status};
use crate::regions::Region;

/// Version of the JSON schema. Bump this when the shape changes incompatibly.
pub const SCHEMA_VERSION: u32 = 1;

/// Identifier of the contrast model used for the report.
pub const MODEL_WCAG2: &str = "wcag2";

/// Mode identifier for the separate-text-layer check.
pub const MODE_TEXT_LAYER: &str = "text-layer";

/// Mode identifier for the flattened-image check.
pub const MODE_FLAT: &str = "flat";

/// Pixel counts and percentages for one severity band.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BandCount {
    /// Number of text pixels in this band.
    pub pixels: usize,
    /// Percentage of all text pixels in this band.
    pub percent: f64,
}

/// Band breakdown for a contrast check.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BandCounts {
    pub pass: BandCount,
    pub fail: BandCount,
    pub severe: BandCount,
}

impl BandCounts {
    /// Count band-map bytes and express each band as a percentage of text pixels.
    ///
    /// The band map uses `0` for non-text pixels and the band constants for text
    /// pixels. Non-text pixels are ignored.
    #[must_use]
    pub fn from_band_map(band_map: &[u8], text_pixel_count: usize) -> Self {
        let mut pass = 0usize;
        let mut fail = 0usize;
        let mut severe = 0usize;
        for &band in band_map {
            match band {
                BAND_PASS => pass += 1,
                BAND_FAIL => fail += 1,
                BAND_SEVERE => severe += 1,
                _ => {}
            }
        }
        Self::from_counts(pass, fail, severe, text_pixel_count)
    }

    /// Build band counts from pixel counts.
    ///
    /// `measured` is the denominator for the percentages: text pixels in the
    /// text-layer mode, measured background pixels in the flat mode.
    #[must_use]
    pub fn from_counts(pass: usize, fail: usize, severe: usize, measured: usize) -> Self {
        let percent = |count: usize| -> f64 {
            if measured == 0 {
                0.0
            } else {
                100.0 * count as f64 / measured as f64
            }
        };
        Self {
            pass: BandCount {
                pixels: pass,
                percent: percent(pass),
            },
            fail: BandCount {
                pixels: fail,
                percent: percent(fail),
            },
            severe: BandCount {
                pixels: severe,
                percent: percent(severe),
            },
        }
    }
}

/// Settings used for a contrast check.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ReportSettings {
    pub threshold: f64,
    pub alpha_cutoff: f64,
    pub max_failing_pct: f64,
    pub region_gap: u32,
    pub max_regions: usize,
}

/// Overall result of a contrast check.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ReportResult {
    pub failed: bool,
    pub worst_ratio: f64,
    pub p05_ratio: f64,
    pub median_ratio: f64,
    pub failing_pct: f64,
    pub text_pixel_count: usize,
    pub width: u32,
    pub height: u32,
}

/// A versioned JSON report for one text-layer contrast check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub model: &'static str,
    pub mode: &'static str,
    pub settings: ReportSettings,
    pub result: ReportResult,
    pub solid_opacity: f64,
    pub bands: BandCounts,
    pub regions: Vec<Region>,
    pub regions_total: usize,
    pub regions_omitted: usize,
}

/// The pixel box of one flat-mode area, in full-image coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AreaBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Settings used for a flattened-image check.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FlatReportSettings {
    pub threshold: f64,
    pub max_failing_pct: f64,
    pub region_gap: u32,
    pub max_regions: usize,
    pub text_tolerance: u8,
    pub edge_radius: u32,
}

/// Per-area result in a flattened-image report.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatAreaReport {
    pub area: AreaBox,
    pub colour: String,
    pub text_pixel_count: usize,
    pub background_pixel_count: usize,
    pub worst_ratio: f64,
    pub p05_ratio: f64,
    pub median_ratio: f64,
    pub failing_pct: f64,
    pub failed: bool,
    pub text_share: f64,
    pub reliability: Reliability,
    pub status: Status,
    pub bands: BandCounts,
    pub regions: Vec<Region>,
    pub regions_total: usize,
    pub regions_omitted: usize,
}

/// A versioned JSON report for one flattened-image check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatReport {
    pub schema_version: u32,
    pub model: &'static str,
    pub mode: &'static str,
    pub settings: FlatReportSettings,
    pub width: u32,
    pub height: u32,
    pub failed: bool,
    pub status: Status,
    pub warnings: Vec<String>,
    pub areas: Vec<FlatAreaReport>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{BAND_FAIL, BAND_SEVERE};

    #[test]
    fn band_counts_ignore_non_text_pixels() {
        let band_map = [0, BAND_PASS, BAND_PASS, BAND_FAIL, BAND_SEVERE];
        let counts = BandCounts::from_band_map(&band_map, 4);
        assert_eq!(counts.pass.pixels, 2);
        assert_eq!(counts.fail.pixels, 1);
        assert_eq!(counts.severe.pixels, 1);
        assert!((counts.pass.percent - 50.0).abs() < 1e-12);
        assert!((counts.fail.percent - 25.0).abs() < 1e-12);
        assert!((counts.severe.percent - 25.0).abs() < 1e-12);
    }

    #[test]
    fn band_counts_with_zero_text_pixels_are_zero_percent() {
        let counts = BandCounts::from_band_map(&[0, 0], 0);
        assert_eq!(counts.pass.pixels, 0);
        assert_eq!(counts.fail.pixels, 0);
        assert_eq!(counts.severe.pixels, 0);
        assert!(counts.pass.percent.abs() < 1e-12);
        assert!(counts.fail.percent.abs() < 1e-12);
        assert!(counts.severe.percent.abs() < 1e-12);
    }

    #[test]
    fn band_counts_from_counts_use_the_measured_denominator() {
        let counts = BandCounts::from_counts(3, 1, 0, 8);
        assert_eq!(counts.pass.pixels, 3);
        assert_eq!(counts.fail.pixels, 1);
        assert_eq!(counts.severe.pixels, 0);
        assert!((counts.pass.percent - 37.5).abs() < 1e-12);
        assert!((counts.fail.percent - 12.5).abs() < 1e-12);
        assert!(counts.severe.percent.abs() < 1e-12);
    }
}
