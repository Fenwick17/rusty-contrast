//! Serialisable report structures for JSON output.
//!
//! These types derive `serde::Serialize` so the CLI (and, later, the browser)
//! can emit a versioned JSON document without re-implementing the schema. The
//! core crate does not depend on `serde_json`; serialisation to text happens in
//! the CLI.

use serde::Serialize;

use crate::bands::{BAND_FAIL, BAND_PASS, BAND_SEVERE};
use crate::flat::{
    AreaNote, AreaReason, FlatAreaFinding, FlatConfig, FlatResult, GradientPart, Reliability,
    Status, hex_colour,
};
use crate::regions::Region;
use crate::text_finder::{ColourChange, TextColours};
use crate::typed_gradient::{Gradient, GradientDirection};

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
///
/// `x`, `y`, `width` and `height` are the box before it is turned. `angle` turns
/// it about its centre, in degrees, clockwise on screen; at 0 the area is the
/// box. The report leaves `angle` out when it is 0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AreaBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "is_upright")]
    pub angle: f64,
}

/// Whether an angle leaves a box as it is. Serde passes it by reference.
pub(crate) fn is_upright(angle: &f64) -> bool {
    *angle == 0.0
}

/// Whether a flag is left out. Serde passes it by reference.
fn is_false(flag: &bool) -> bool {
    !flag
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
    /// Share of a box above which a given colour's separation is unreliable.
    pub max_text_share: f64,
}

/// Two colours that describe text that is not one colour, as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextColoursReport {
    pub from: String,
    pub to: String,
    pub change: ColourChange,
}

impl From<TextColours> for TextColoursReport {
    fn from(colours: TextColours) -> Self {
        Self {
            from: hex_colour(colours.from),
            to: hex_colour(colours.to),
            change: colours.change,
        }
    }
}

/// The gradient the user gave for an area, with colours as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GradientReport {
    pub from: String,
    pub to: String,
    pub direction: GradientDirection,
    /// The gradient's colours at the two ends of the letters, which may show
    /// only part of it. Omitted when the area was not measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen_to: Option<String>,
    /// The most rows of the area that one letter covers, in image pixels.
    /// Omitted when the box was too small or the text was not matched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tallest_letter_px: Option<u32>,
}

impl GradientReport {
    fn new(gradient: Gradient, finding: &FlatAreaFinding) -> Self {
        let seen = finding.seen_gradient;
        Self {
            from: hex_colour(gradient.from),
            to: hex_colour(gradient.to),
            direction: gradient.direction,
            seen_from: seen.map(|seen| hex_colour(seen.from)),
            seen_to: seen.map(|seen| hex_colour(seen.to)),
            tallest_letter_px: finding.tallest_letter_px,
        }
    }
}

/// Per-area result in a flattened-image report.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatAreaReport {
    pub area: AreaBox,
    /// The text colour. With a `gradient`, the colour it starts with.
    pub colour: String,
    /// The gradient the user gave. Omitted for an area with one colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient: Option<GradientReport>,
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
    /// Machine-readable reason the area could not be verified, when it could
    /// not be measured. Omitted for a measured area.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<AreaReason>,
    /// Human-readable message for `reason`. Omitted for a measured area.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Machine-readable note on a confirmed result. It never changes the result.
    /// Omitted when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<AreaNote>,
    /// True when text marked as outlined has enough contrast next to its letters
    /// and not further out, so that it needs its outline, shadow or glow. It
    /// never changes the result or the message. Omitted when false.
    #[serde(skip_serializing_if = "is_false")]
    pub depends_on_effect: bool,
    /// The colours of text that is not one colour, such as a gradient. Omitted
    /// for text of one colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_colours: Option<TextColoursReport>,
    /// The background next to each third of text that changes colour from end to
    /// end. Omitted for other text; a third without background is left out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gradient_parts: Vec<GradientPart>,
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

/// Build the serialisable report for a flattened-image check.
///
/// This is the single report builder shared by the CLI and the WASM wrapper, so
/// both emit the same JSON schema. `max_regions` truncates each area's region
/// list; the full count is kept in `regions_total` and the omitted count in
/// `regions_omitted`.
#[must_use]
pub fn build_flat_report(
    result: &FlatResult,
    config: &FlatConfig,
    max_regions: usize,
) -> FlatReport {
    let areas = result
        .areas
        .iter()
        .map(|area_result| {
            let finding = &area_result.finding;
            let total = area_result.regions.len();
            let shown = total.min(max_regions);
            FlatAreaReport {
                area: finding.area.bounds(),
                colour: hex_colour(finding.area.colour),
                gradient: (finding.area.gradient)
                    .map(|gradient| GradientReport::new(gradient, finding)),
                text_pixel_count: finding.text_pixel_count,
                background_pixel_count: finding.background_pixel_count,
                worst_ratio: finding.worst_ratio,
                p05_ratio: finding.p05_ratio,
                median_ratio: finding.median_ratio,
                failing_pct: finding.failing_pct,
                failed: finding.failed,
                text_share: finding.text_share,
                reliability: finding.reliability,
                status: finding.status,
                reason: finding.reason,
                message: finding
                    .reason
                    .map(|reason| reason.message_for(&finding.area, config.text_tolerance)),
                note: finding.note,
                depends_on_effect: finding.depends_on_effect,
                text_colours: finding.text_colours.map(TextColoursReport::from),
                gradient_parts: finding.gradient_parts.into_iter().flatten().collect(),
                bands: area_result.bands,
                regions: area_result.regions[..shown].to_vec(),
                regions_total: total,
                regions_omitted: total - shown,
            }
        })
        .collect();

    FlatReport {
        schema_version: SCHEMA_VERSION,
        model: MODEL_WCAG2,
        mode: MODE_FLAT,
        settings: FlatReportSettings {
            threshold: config.threshold,
            max_failing_pct: config.max_failing_pct,
            region_gap: config.region_gap,
            max_regions,
            text_tolerance: config.text_tolerance,
            edge_radius: config.edge_radius,
            max_text_share: config.max_text_share,
        },
        width: result.width,
        height: result.height,
        failed: result.failed,
        status: result.status,
        warnings: result.warnings.clone(),
        areas,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{BAND_FAIL, BAND_SEVERE, Severity};
    use crate::color::Rgb8;
    use crate::flat::{
        AreaNote, AreaReason, FlatArea, FlatAreaFinding, FlatAreaResult, FlatConfig, FlatResult,
        Reliability, Status,
    };
    use crate::regions::Region;
    use crate::text_finder::GradientPlace;
    use crate::typed_gradient::SeenGradient;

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

    fn region(x: u32, y: u32, worst_ratio: f64) -> Region {
        Region {
            x,
            y,
            width: 2,
            height: 3,
            failing_pixels: 4,
            worst_ratio,
            median_ratio: worst_ratio + 0.5,
            severity: Severity::Fail,
        }
    }

    fn area_result(
        area: FlatArea,
        status: Status,
        failed: bool,
        regions: Vec<Region>,
    ) -> FlatAreaResult {
        FlatAreaResult {
            finding: FlatAreaFinding {
                area,
                worst_ratio: 2.25,
                p05_ratio: 2.5,
                median_ratio: 3.75,
                failing_pct: 62.5,
                text_pixel_count: 11,
                background_pixel_count: 22,
                text_share: 0.125,
                reliability: Reliability::Low,
                status,
                failed,
                reason: None,
                note: None,
                depends_on_effect: false,
                text_colours: None,
                gradient_parts: [None; 3],
                seen_gradient: None,
                tallest_letter_px: None,
            },
            regions,
            bands: BandCounts::from_counts(1, 2, 3, 6),
        }
    }

    fn flat_result(areas: Vec<FlatAreaResult>) -> FlatResult {
        FlatResult {
            width: 100,
            height: 50,
            band_map: vec![0; 5000],
            classification_map: vec![0; 5000],
            areas,
            failed: true,
            status: Status::Fail,
            warnings: vec!["area 1: warning".to_string()],
        }
    }

    #[test]
    fn a_typed_gradient_is_reported_with_the_part_that_was_seen() {
        let white = Rgb8::new(255, 255, 255);
        let area = FlatArea::new(3, 4, 5, 6, white);
        let typed = area.with_gradient(Gradient {
            from: white,
            to: Rgb8::new(255, 204, 0),
            direction: GradientDirection::BottomToTop,
        });
        let mut measured = area_result(typed, Status::Pass, false, Vec::new());
        measured.finding.seen_gradient = Some(SeenGradient {
            from: Rgb8::new(255, 250, 240),
            to: Rgb8::new(255, 210, 20),
        });
        measured.finding.tallest_letter_px = Some(64);
        let not_measured = area_result(typed, Status::Unverified, false, Vec::new());
        let plain = area_result(area, Status::Pass, false, Vec::new());
        let result = flat_result(vec![measured, not_measured, plain]);
        let report = build_flat_report(&result, &FlatConfig::default(), 1);
        assert_eq!(report.areas[0].colour, "#ffffff");
        let expected = GradientReport {
            from: "#ffffff".to_string(),
            to: "#ffcc00".to_string(),
            direction: GradientDirection::BottomToTop,
            seen_from: Some("#fffaf0".to_string()),
            seen_to: Some("#ffd214".to_string()),
            tallest_letter_px: Some(64),
        };
        assert_eq!(report.areas[0].gradient, Some(expected.clone()));
        let unseen = GradientReport {
            seen_from: None,
            seen_to: None,
            tallest_letter_px: None,
            ..expected
        };
        assert_eq!(report.areas[1].gradient, Some(unseen));
        assert_eq!(report.areas[2].gradient, None);
    }

    #[test]
    fn build_flat_report_maps_every_field_and_truncates_regions() {
        let area = FlatArea::new(3, 4, 5, 6, Rgb8::new(0x0a, 0x14, 0x1e));
        let result = flat_result(vec![area_result(
            area,
            Status::Unverified,
            false,
            vec![region(1, 2, 2.0), region(3, 4, 2.5), region(5, 6, 2.75)],
        )]);
        let config = FlatConfig {
            threshold: 3.0,
            max_failing_pct: 7.5,
            region_gap: 9,
            text_tolerance: 21,
            edge_radius: 4,
            max_text_share: 0.55,
            ..FlatConfig::default()
        };

        let report = build_flat_report(&result, &config, 2);

        assert_eq!(report.schema_version, SCHEMA_VERSION);
        assert_eq!(report.model, MODEL_WCAG2);
        assert_eq!(report.mode, MODE_FLAT);
        assert_eq!(report.width, 100);
        assert_eq!(report.height, 50);
        assert!(report.failed);
        assert_eq!(report.status, Status::Fail);
        assert_eq!(report.warnings, vec!["area 1: warning".to_string()]);
        assert_eq!(
            report.settings,
            FlatReportSettings {
                threshold: 3.0,
                max_failing_pct: 7.5,
                region_gap: 9,
                max_regions: 2,
                text_tolerance: 21,
                edge_radius: 4,
                max_text_share: 0.55,
            }
        );

        assert_eq!(report.areas.len(), 1);
        let area_report = &report.areas[0];
        assert_eq!(
            area_report.area,
            AreaBox {
                x: 3,
                y: 4,
                width: 5,
                height: 6,
                angle: 0.0,
            }
        );
        assert_eq!(area_report.colour, "#0a141e");
        assert_eq!(area_report.text_pixel_count, 11);
        assert_eq!(area_report.background_pixel_count, 22);
        assert!((area_report.worst_ratio - 2.25).abs() < 1e-12);
        assert!((area_report.p05_ratio - 2.5).abs() < 1e-12);
        assert!((area_report.median_ratio - 3.75).abs() < 1e-12);
        assert!((area_report.failing_pct - 62.5).abs() < 1e-12);
        assert!(!area_report.failed);
        assert!((area_report.text_share - 0.125).abs() < 1e-12);
        assert_eq!(area_report.reliability, Reliability::Low);
        assert_eq!(area_report.status, Status::Unverified);
        assert_eq!(area_report.reason, None);
        assert_eq!(area_report.message, None);
        assert_eq!(area_report.bands, BandCounts::from_counts(1, 2, 3, 6));
        assert_eq!(
            area_report.regions,
            vec![region(1, 2, 2.0), region(3, 4, 2.5)]
        );
        assert_eq!(area_report.regions_total, 3);
        assert_eq!(area_report.regions_omitted, 1);
    }

    #[test]
    fn build_flat_report_carries_the_no_text_reason_and_message() {
        let area = FlatArea::new(1, 2, 3, 4, Rgb8::new(0xfe, 0x00, 0x03));
        let result = flat_result(vec![FlatAreaResult {
            finding: FlatAreaFinding {
                area,
                worst_ratio: 0.0,
                p05_ratio: 0.0,
                median_ratio: 0.0,
                failing_pct: 0.0,
                text_pixel_count: 0,
                background_pixel_count: 0,
                text_share: 0.0,
                reliability: Reliability::Ok,
                status: Status::Unverified,
                failed: false,
                reason: Some(AreaReason::NoTextPixels),
                note: None,
                depends_on_effect: false,
                text_colours: None,
                gradient_parts: [None; 3],
                seen_gradient: None,
                tallest_letter_px: None,
            },
            regions: Vec::new(),
            bands: BandCounts::from_counts(0, 0, 0, 0),
        }]);
        let config = FlatConfig {
            text_tolerance: 12,
            ..FlatConfig::default()
        };

        let report = build_flat_report(&result, &config, 10);

        let area_report = &report.areas[0];
        assert_eq!(area_report.status, Status::Unverified);
        assert_eq!(area_report.reason, Some(AreaReason::NoTextPixels));
        assert_eq!(
            area_report.message.as_deref(),
            Some(
                "No pixels in this area match the text colour #fe0003 within tolerance 12. Check the colour, or raise the text tolerance."
            )
        );
        assert_eq!(area_report.text_pixel_count, 0);
        assert_eq!(area_report.background_pixel_count, 0);
        assert!(!area_report.failed);
    }

    #[test]
    fn build_flat_report_carries_the_note_on_a_fail() {
        let area = FlatArea::new(0, 0, 1, 1, Rgb8::WHITE);
        let mut noted = area_result(area, Status::Fail, true, Vec::new());
        noted.finding.note = Some(AreaNote::ThinTextFail);
        let plain = area_result(area, Status::Fail, true, Vec::new());

        let report = build_flat_report(&flat_result(vec![noted, plain]), &FlatConfig::default(), 5);

        assert_eq!(report.areas[0].note, Some(AreaNote::ThinTextFail));
        assert_eq!(report.areas[0].reason, None);
        assert_eq!(report.areas[0].message, None);
        assert_eq!(report.areas[1].note, None);
    }

    #[test]
    fn build_flat_report_says_when_text_depends_on_its_effect() {
        let area = FlatArea::new(0, 0, 1, 1, Rgb8::WHITE).with_outline();
        let mut plain = area_result(area, Status::Unverified, false, Vec::new());
        plain.finding.reason = Some(AreaReason::OutlinedFillFails);
        let mut needs_it = plain.clone();
        needs_it.finding.depends_on_effect = true;

        let result = flat_result(vec![needs_it, plain]);
        let report = build_flat_report(&result, &FlatConfig::default(), 5);

        // The reason and its message are the same with and without it.
        assert_eq!(report.areas[0].reason, Some(AreaReason::OutlinedFillFails));
        assert_eq!(report.areas[0].reason, report.areas[1].reason);
        assert_eq!(report.areas[0].message, report.areas[1].message);
        assert!(report.areas[0].depends_on_effect);
        assert!(!report.areas[1].depends_on_effect);
    }

    #[test]
    fn build_flat_report_keeps_all_regions_when_under_the_limit() {
        let area = FlatArea::new(0, 0, 1, 1, Rgb8::WHITE);
        let result = flat_result(vec![area_result(
            area,
            Status::Pass,
            false,
            vec![region(1, 2, 2.0), region(3, 4, 2.5)],
        )]);

        let report = build_flat_report(&result, &FlatConfig::default(), 5);

        let area_report = &report.areas[0];
        assert_eq!(area_report.regions.len(), 2);
        assert_eq!(area_report.regions_total, 2);
        assert_eq!(area_report.regions_omitted, 0);
    }

    #[test]
    fn build_flat_report_keeps_all_regions_when_the_limit_is_exact() {
        let area = FlatArea::new(0, 0, 1, 1, Rgb8::WHITE);
        let result = flat_result(vec![area_result(
            area,
            Status::Pass,
            false,
            vec![region(1, 2, 2.0), region(3, 4, 2.5)],
        )]);

        let report = build_flat_report(&result, &FlatConfig::default(), 2);

        let area_report = &report.areas[0];
        assert_eq!(area_report.regions.len(), 2);
        assert_eq!(area_report.regions_total, 2);
        assert_eq!(area_report.regions_omitted, 0);
    }

    #[test]
    fn build_flat_report_handles_no_areas() {
        let result = FlatResult {
            width: 1,
            height: 1,
            band_map: vec![0],
            classification_map: vec![0],
            areas: Vec::new(),
            failed: false,
            status: Status::Pass,
            warnings: Vec::new(),
        };

        let report = build_flat_report(&result, &FlatConfig::default(), 10);

        assert!(report.areas.is_empty());
        assert!(!report.failed);
        assert_eq!(report.status, Status::Pass);
        assert!(report.warnings.is_empty());
        assert_eq!(report.settings.max_regions, 10);
    }

    #[test]
    fn text_colours_are_reported_as_hex() {
        let report = TextColoursReport::from(TextColours {
            from: Rgb8::new(0xff, 0xdd, 0x00),
            to: Rgb8::new(0xff, 0x9e, 0x00),
            change: ColourChange::TopToBottom,
        });
        assert_eq!(report.from, "#ffdd00");
        assert_eq!(report.to, "#ff9e00");
        assert_eq!(report.change, ColourChange::TopToBottom);
    }

    #[test]
    fn gradient_parts_are_reported_in_order_and_left_out_when_there_are_none() {
        let part = |part| GradientPart {
            part,
            median_ratio: 2.5,
            failing_pct: 75.0,
            background_pixel_count: 12,
        };
        let area = FlatArea::new(0, 0, 1, 1, Rgb8::WHITE);
        let mut gradient = area_result(area, Status::Fail, true, Vec::new());
        gradient.finding.gradient_parts = [
            Some(part(GradientPlace::Start)),
            None,
            Some(part(GradientPlace::End)),
        ];
        let plain = area_result(area, Status::Fail, true, Vec::new());
        let result = flat_result(vec![gradient, plain]);
        let report = build_flat_report(&result, &FlatConfig::default(), 5);
        assert_eq!(
            report.areas[0].gradient_parts,
            [part(GradientPlace::Start), part(GradientPlace::End)]
        );
        assert_eq!(report.areas[1].gradient_parts, []);
        assert_eq!(report.schema_version, 1);
    }

    #[test]
    fn only_an_angle_of_0_leaves_a_box_upright() {
        assert!(is_upright(&0.0));
        assert!(is_upright(&-0.0));
        assert!(!is_upright(&30.0));
        assert!(!is_upright(&-90.0));
    }
}
