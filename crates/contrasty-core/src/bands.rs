//! Severity bands for contrast findings.
//!
//! Bands are relative to the active threshold:
//!
//! - **pass**: ratio >= threshold
//! - **fail**: threshold x 2/3 <= ratio < threshold
//! - **severe**: ratio < threshold x 2/3
//!
//! At the default 4.5:1 threshold the boundaries are 3.0 and 4.5; with
//! `--large-text` (3.0:1) they are 2.0 and 3.0. A custom threshold uses the
//! same rule.
//!
//! The band-map bytes are stable so the heatmap and the browser can share one
//! representation. They are deliberately not the same as the enum's discriminant
//! order: `0` means "not text", so a zero-filled map is a valid no-text map.

use serde::Serialize;

/// Band-map byte for a pixel that is not text.
pub const BAND_NON_TEXT: u8 = 0;
/// Band-map byte for a passing text pixel.
pub const BAND_PASS: u8 = 1;
/// Band-map byte for a failing text pixel.
pub const BAND_FAIL: u8 = 2;
/// Band-map byte for a severely failing text pixel.
pub const BAND_SEVERE: u8 = 3;

/// The severity of a text pixel relative to the active threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Severity {
    /// Ratio at or above the threshold.
    Pass,
    /// Ratio below the threshold but at or above two-thirds of it.
    Fail,
    /// Ratio below two-thirds of the threshold.
    Severe,
}

impl Severity {
    /// The band-map byte for this severity.
    #[must_use]
    pub const fn band(self) -> u8 {
        match self {
            Self::Pass => BAND_PASS,
            Self::Fail => BAND_FAIL,
            Self::Severe => BAND_SEVERE,
        }
    }

    /// The lowercase label used in text and JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Severe => "severe",
        }
    }
}

/// Classify a contrast ratio against the active threshold.
///
/// A ratio exactly at the threshold passes; a ratio exactly at two-thirds of
/// the threshold is still a fail. The comparison is strict only at the lower
/// boundary, so `ratio < threshold * 2/3` is severe.
#[must_use]
pub fn classify(ratio: f64, threshold: f64) -> Severity {
    let fail_floor = threshold * 2.0 / 3.0;
    if ratio >= threshold {
        Severity::Pass
    } else if ratio >= fail_floor {
        Severity::Fail
    } else {
        Severity::Severe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn band_bytes_are_distinct_and_stable() {
        assert_eq!(BAND_NON_TEXT, 0);
        assert_eq!(BAND_PASS, 1);
        assert_eq!(BAND_FAIL, 2);
        assert_eq!(BAND_SEVERE, 3);
        assert_ne!(BAND_NON_TEXT, BAND_PASS);
        assert_ne!(BAND_PASS, BAND_FAIL);
        assert_ne!(BAND_FAIL, BAND_SEVERE);
    }

    #[test]
    fn default_threshold_boundaries() {
        // 4.5:1 threshold; two-thirds is 3.0.
        assert_eq!(classify(4.5, 4.5), Severity::Pass);
        assert_eq!(classify(4.499_999, 4.5), Severity::Fail);
        assert_eq!(classify(3.0, 4.5), Severity::Fail);
        assert_eq!(classify(2.999_999, 4.5), Severity::Severe);
        assert_eq!(classify(21.0, 4.5), Severity::Pass);
        assert_eq!(classify(1.0, 4.5), Severity::Severe);
    }

    #[test]
    fn large_text_threshold_boundaries() {
        // 3.0:1 threshold; two-thirds is 2.0.
        assert_eq!(classify(3.0, 3.0), Severity::Pass);
        assert_eq!(classify(2.999_999, 3.0), Severity::Fail);
        assert_eq!(classify(2.0, 3.0), Severity::Fail);
        assert_eq!(classify(1.999_999, 3.0), Severity::Severe);
    }

    #[test]
    fn custom_threshold_boundaries() {
        // 7.0:1 threshold; two-thirds is 4.666666666666667.
        let threshold = 7.0;
        let two_thirds = threshold * 2.0 / 3.0;
        assert!(approx_eq(two_thirds, 4.666_666_666_666_667));
        assert_eq!(classify(7.0, threshold), Severity::Pass);
        assert_eq!(classify(6.999_999, threshold), Severity::Fail);
        assert_eq!(classify(two_thirds, threshold), Severity::Fail);
        assert_eq!(classify(two_thirds - 1e-9, threshold), Severity::Severe);
    }

    #[test]
    fn band_and_label_round_trip() {
        assert_eq!(Severity::Pass.band(), BAND_PASS);
        assert_eq!(Severity::Fail.band(), BAND_FAIL);
        assert_eq!(Severity::Severe.band(), BAND_SEVERE);
        assert_eq!(Severity::Pass.label(), "pass");
        assert_eq!(Severity::Fail.label(), "fail");
        assert_eq!(Severity::Severe.label(), "severe");
    }
}
