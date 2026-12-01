//! WCAG 2.x text contrast analysis.
//!
//! The text layer is a separate RGBA buffer of the same dimensions as the
//! background. The layer's *solid opacity* is the 95th percentile of alpha
//! among pixels with alpha > 0. A pixel is "text" when its alpha is at or
//! above [`ContrastConfig::alpha_cutoff`] times the solid opacity. For each
//! text pixel we composite the overlay colour at the solid opacity over the
//! background pixel underneath it and compare the composited colour against
//! that background pixel.
//!
//! Compositing at the solid opacity rather than each pixel's own alpha avoids
//! anti-aliased edge pixels scoring artificially low ratios: an edge pixel is
//! part of the glyph, not a lighter version of it.
//!
//! "Background underneath" is a proxy for the surrounding background a viewer
//! compares the text against. It is exact for flat backgrounds and an
//! approximation for busy ones.
//!
//! The background is assumed opaque; its alpha channel is ignored.

use crate::analyser::{Analyser, Finding};
use crate::bands::{BAND_NON_TEXT, Severity, classify};
use crate::color::{Rgb8, Rgba8, composite_over, contrast_ratio};
use crate::frame::Frame;
use crate::regions::{FailingPixel, Region, group_regions};

/// Tuning for a contrast check.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ContrastConfig {
    /// Minimum acceptable contrast ratio. `4.5` for body text, `3.0` for large text.
    pub threshold: f64,
    /// Alpha at or above which a text-layer pixel counts as text.
    pub alpha_cutoff: f64,
    /// Fail when more than this percentage of text pixels are below `threshold`.
    pub max_failing_pct: f64,
    /// Grid cell size, in pixels, used to group failing pixels into regions.
    pub region_gap: u32,
}

impl Default for ContrastConfig {
    fn default() -> Self {
        Self {
            threshold: 4.5,
            alpha_cutoff: 0.5,
            max_failing_pct: 5.0,
            region_gap: 12,
        }
    }
}

impl ContrastConfig {
    /// The WCAG large-text threshold (3:1) with the default other settings.
    pub fn large_text() -> Self {
        Self {
            threshold: 3.0,
            ..Self::default()
        }
    }
}

/// Summary statistics for one contrast check.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ContrastFinding {
    /// Lowest ratio across text pixels.
    pub worst_ratio: f64,
    /// 5th-percentile ratio (linear interpolation between closest ranks).
    pub p05_ratio: f64,
    /// Median ratio.
    pub median_ratio: f64,
    /// Percentage of text pixels below the threshold.
    pub failing_pct: f64,
    /// Number of pixels treated as text.
    pub text_pixel_count: usize,
    /// Detected solid opacity of the text layer (95th percentile of non-zero alpha).
    pub solid_opacity: f64,
    /// Whether the check failed (`failing_pct > max_failing_pct`).
    pub failed: bool,
}

/// A contrast finding plus the per-pixel data the heatmap and regions need.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ContrastResult {
    pub finding: ContrastFinding,
    pub width: u32,
    pub height: u32,
    /// One byte per pixel: `0` non-text, `1` pass, `2` fail, `3` severe.
    pub band_map: Vec<u8>,
    /// Failing text pixels with their coordinates and ratios.
    pub failing_pixels: Vec<FailingPixel>,
    /// Failing pixels grouped into regions, worst first.
    pub regions: Vec<Region>,
}

/// Why a contrast check could not run.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ContrastError {
    /// The background and text layer are different sizes.
    #[error(
        "background is {background_width}x{background_height} but text layer is {text_width}x{text_height}; dimensions must match (no offset support yet)"
    )]
    DimensionMismatch {
        background_width: u32,
        background_height: u32,
        text_width: u32,
        text_height: u32,
    },
    /// No pixel in the text layer met the alpha cutoff.
    #[error(
        "no text pixels found at or above alpha cutoff {alpha_cutoff:.2}; check the text layer or lower --alpha-cutoff"
    )]
    NoTextPixels { alpha_cutoff: f64 },
}

/// Analyse a background frame against a text layer.
///
/// Returns the summary statistics, a one-byte-per-pixel band map and the list
/// of failing pixels.
///
/// # Errors
///
/// Returns [`ContrastError::DimensionMismatch`] if the background and text
/// layer differ in size, or [`ContrastError::NoTextPixels`] if no pixel in the
/// text layer meets the alpha cutoff.
///
/// # Panics
///
/// In debug builds, panics if the frame has no pixels. [`Frame::new`] rejects
/// empty frames, so this cannot happen through the public API.
pub fn analyse_contrast(
    background: &Frame,
    text: &Frame,
    config: &ContrastConfig,
) -> Result<ContrastResult, ContrastError> {
    let width = background.width();
    let height = background.height();
    if width != text.width() || height != text.height() {
        return Err(ContrastError::DimensionMismatch {
            background_width: width,
            background_height: height,
            text_width: text.width(),
            text_height: text.height(),
        });
    }

    let solid_opacity = match detect_solid_opacity(text) {
        Some(opacity) => opacity,
        None => {
            return Err(ContrastError::NoTextPixels {
                alpha_cutoff: config.alpha_cutoff,
            });
        }
    };

    let text_threshold = config.alpha_cutoff * solid_opacity;
    let solid_alpha = (solid_opacity * 255.0).round().clamp(0.0, 255.0) as u8;

    let pixel_count = (width as usize) * (height as usize);
    let width_usize = width as usize;
    let mut band_map = vec![BAND_NON_TEXT; pixel_count];
    let mut failing_pixels = Vec::new();
    let mut ratios = Vec::with_capacity(pixel_count);
    let mut failing = 0usize;

    let (background_pixels, background_remainder) = background.rgba().as_chunks::<4>();
    let (text_pixels, text_remainder) = text.rgba().as_chunks::<4>();
    debug_assert!(background_remainder.is_empty());
    debug_assert!(text_remainder.is_empty());

    for (index, (bg, tx)) in background_pixels.iter().zip(text_pixels.iter()).enumerate() {
        let alpha = f64::from(tx[3]) / 255.0;
        if alpha < text_threshold {
            continue;
        }
        let background_pixel = Rgb8::new(bg[0], bg[1], bg[2]);
        let overlay_pixel = Rgba8::new(tx[0], tx[1], tx[2], solid_alpha);
        let composited = composite_over(overlay_pixel, background_pixel);
        let ratio = contrast_ratio(composited, background_pixel);
        ratios.push(ratio);
        let severity = classify(ratio, config.threshold);
        band_map[index] = severity.band();
        if severity != Severity::Pass {
            failing += 1;
            let x = (index % width_usize) as u32;
            let y = (index / width_usize) as u32;
            failing_pixels.push(FailingPixel { x, y, ratio });
        }
    }

    if ratios.is_empty() {
        return Err(ContrastError::NoTextPixels {
            alpha_cutoff: config.alpha_cutoff,
        });
    }

    ratios.sort_by(f64::total_cmp);
    let text_pixel_count = ratios.len();
    let worst_ratio = ratios[0];
    let p05_ratio = percentile(&ratios, 0.05);
    let median_ratio = percentile(&ratios, 0.5);
    let failing_pct = 100.0 * failing as f64 / text_pixel_count as f64;
    let failed = failing_pct > config.max_failing_pct;
    let regions = group_regions(&failing_pixels, config.region_gap, config.threshold);

    Ok(ContrastResult {
        finding: ContrastFinding {
            worst_ratio,
            p05_ratio,
            median_ratio,
            failing_pct,
            text_pixel_count,
            solid_opacity,
            failed,
        },
        width,
        height,
        band_map,
        failing_pixels,
        regions,
    })
}

/// Detect the solid opacity of the text layer: the 95th percentile of alpha
/// among pixels with alpha > 0.
///
/// Returns `None` when every pixel is fully transparent.
fn detect_solid_opacity(text: &Frame) -> Option<f64> {
    let (pixels, remainder) = text.rgba().as_chunks::<4>();
    debug_assert!(remainder.is_empty());
    let mut alphas: Vec<f64> = pixels
        .iter()
        .map(|px| f64::from(px[3]) / 255.0)
        .filter(|&alpha| alpha > 0.0)
        .collect();
    if alphas.is_empty() {
        return None;
    }
    alphas.sort_by(f64::total_cmp);
    Some(percentile(&alphas, 0.95))
}

/// Linear-interpolated percentile of an ascending slice.
pub(crate) fn percentile(sorted: &[f64], p: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    debug_assert!((0.0..=1.0).contains(&p));
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = p * (sorted.len() - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    if lower == upper {
        sorted[lower]
    } else {
        let fraction = rank - lower as f64;
        sorted[lower] + fraction * (sorted[upper] - sorted[lower])
    }
}

/// A stateful contrast analyser for the shared pipeline.
///
/// The text layer is fixed for the lifetime of the analyser, so it is copied
/// in at construction. Each call to [`ContrastAnalyser::analyse`] checks one
/// background frame against it.
pub struct ContrastAnalyser {
    text: Vec<u8>,
    width: u32,
    height: u32,
    config: ContrastConfig,
    findings: Vec<ContrastFinding>,
}

impl ContrastAnalyser {
    /// Build an analyser from a text layer.
    pub fn new(text: &Frame, config: ContrastConfig) -> Self {
        Self {
            text: text.rgba().to_vec(),
            width: text.width(),
            height: text.height(),
            config,
            findings: Vec::new(),
        }
    }

    /// Analyse one background frame, returning the summary statistics and the
    /// per-pixel band data.
    ///
    /// # Errors
    ///
    /// Returns [`ContrastError::DimensionMismatch`] if the background frame
    /// differs in size from the text layer, or [`ContrastError::NoTextPixels`]
    /// if no text pixel meets the alpha cutoff.
    ///
    /// # Panics
    ///
    /// Panics if the stored text layer is invalid. It was validated at
    /// construction, so this is a bug-only invariant.
    pub fn analyse(&mut self, background: &Frame) -> Result<ContrastResult, ContrastError> {
        let text = Frame::new(self.width, self.height, &self.text, 0.0)
            .expect("text layer was validated at construction");
        let result = analyse_contrast(background, &text, &self.config)?;
        self.findings.push(result.finding.clone());
        Ok(result)
    }
}

impl Analyser for ContrastAnalyser {
    fn process(&mut self, frame: &Frame) -> Option<Finding> {
        self.analyse(frame)
            .ok()
            .map(|result| Finding::Contrast(result.finding))
    }

    fn finish(&mut self) -> Vec<Finding> {
        std::mem::take(&mut self.findings)
            .into_iter()
            .map(Finding::Contrast)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{BAND_FAIL, BAND_PASS, BAND_SEVERE};
    use crate::color::Rgb8;
    use proptest::prelude::*;

    fn buffer(pixels: &[Rgba8]) -> Vec<u8> {
        pixels.iter().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()
    }

    fn opaque(rgb: Rgb8) -> Rgba8 {
        Rgba8::opaque(rgb)
    }

    fn transparent() -> Rgba8 {
        Rgba8::new(0, 0, 0, 0)
    }

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// Run a one-row analysis over the given pixels.
    fn run(
        background: &[Rgba8],
        text: &[Rgba8],
        config: ContrastConfig,
    ) -> Result<ContrastResult, ContrastError> {
        let bg_buffer = buffer(background);
        let text_buffer = buffer(text);
        let bg = Frame::new(background.len() as u32, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(text.len() as u32, 1, &text_buffer, 0.0).unwrap();
        analyse_contrast(&bg, &tx, &config)
    }

    #[test]
    fn black_text_on_white_passes_at_21() {
        let background = [opaque(Rgb8::WHITE); 2];
        let text = [opaque(Rgb8::BLACK), transparent()];
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert_eq!(result.finding.text_pixel_count, 1);
        assert!(approx_eq(result.finding.worst_ratio, 21.0));
        assert!(approx_eq(result.finding.p05_ratio, 21.0));
        assert!(approx_eq(result.finding.median_ratio, 21.0));
        assert!(approx_eq(result.finding.failing_pct, 0.0));
        assert!(!result.finding.failed);
        assert_eq!(result.band_map, vec![BAND_PASS, BAND_NON_TEXT]);
        assert!(result.failing_pixels.is_empty());
    }

    #[test]
    fn large_text_uses_the_three_to_one_threshold() {
        // WCAG large text is 3:1; body text is 4.5:1.
        assert!(approx_eq(ContrastConfig::large_text().threshold, 3.0));
        assert!(approx_eq(ContrastConfig::default().threshold, 4.5));

        // The other fields keep their defaults.
        let large = ContrastConfig::large_text();
        let default = ContrastConfig::default();
        assert!(approx_eq(large.alpha_cutoff, default.alpha_cutoff));
        assert!(approx_eq(large.max_failing_pct, default.max_failing_pct));
        assert_eq!(large.region_gap, default.region_gap);
        assert_eq!(default.region_gap, 12);
    }

    #[test]
    fn gray_777_text_on_white_fails() {
        let background = [opaque(Rgb8::WHITE)];
        let text = [opaque(Rgb8::new(0x77, 0x77, 0x77))];
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!((result.finding.worst_ratio - 4.48).abs() < 0.01);
        assert!(approx_eq(result.finding.failing_pct, 100.0));
        assert!(result.finding.failed);
        assert_eq!(result.band_map, vec![BAND_FAIL]);
        assert_eq!(result.failing_pixels.len(), 1);
        assert_eq!(result.failing_pixels[0].x, 0);
        assert_eq!(result.failing_pixels[0].y, 0);
        assert!((result.failing_pixels[0].ratio - 4.48).abs() < 0.01);
    }

    #[test]
    fn severe_band_is_used_below_two_thirds_of_the_threshold() {
        // #999999 on white is about 2.85:1, below 4.5 * 2/3 = 3.0.
        let background = [opaque(Rgb8::WHITE)];
        let text = [opaque(Rgb8::new(0x99, 0x99, 0x99))];
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!((result.finding.worst_ratio - 2.85).abs() < 0.01);
        assert_eq!(result.band_map, vec![BAND_SEVERE]);
        assert_eq!(result.failing_pixels.len(), 1);
    }

    #[test]
    fn gray_767676_text_on_white_passes() {
        let background = [opaque(Rgb8::WHITE)];
        let text = [opaque(Rgb8::new(0x76, 0x76, 0x76))];
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!((result.finding.worst_ratio - 4.54).abs() < 0.01);
        assert!(approx_eq(result.finding.failing_pct, 0.0));
        assert!(!result.finding.failed);
    }

    #[test]
    fn half_transparent_text_changes_the_result() {
        // Alpha 128/255 is above the 0.5 cutoff, so this is a text pixel.
        // Black at ~50% over white composites to 127 grey, about 4.00:1.
        let background = [opaque(Rgb8::WHITE)];
        let text = [Rgba8::new(0, 0, 0, 128)];
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!((result.finding.worst_ratio - 4.00).abs() < 0.01);
        assert!(result.finding.failed);
    }

    #[test]
    fn alpha_below_relative_cutoff_is_not_text() {
        // Solid opacity is 1.0 (9 opaque pixels out of 10), so the cutoff is 0.5.
        // The 0.4 pixel is below that and is not text.
        let background = vec![opaque(Rgb8::WHITE); 10];
        let mut text = vec![opaque(Rgb8::BLACK); 10];
        text[0] = Rgba8::new(0, 0, 0, 102); // 102/255 = 0.4
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert_eq!(result.finding.text_pixel_count, 9);
        assert!(approx_eq(result.finding.solid_opacity, 1.0));
    }

    #[test]
    fn alpha_exactly_at_cutoff_is_text() {
        // Solid opacity is 1.0 (three opaque pixels), so the cutoff equals
        // alpha_cutoff exactly. The comparison is strict (`alpha < cutoff`
        // skips), so a pixel whose alpha equals the cutoff is still text.
        let background = vec![opaque(Rgb8::WHITE); 4];
        let text = vec![
            opaque(Rgb8::BLACK),
            opaque(Rgb8::BLACK),
            opaque(Rgb8::BLACK),
            Rgba8::new(0, 0, 0, 128), // 128/255, exactly the cutoff below
        ];
        let config = ContrastConfig {
            alpha_cutoff: 128.0 / 255.0,
            ..ContrastConfig::default()
        };
        let result = run(&background, &text, config).unwrap();

        assert!(approx_eq(result.finding.solid_opacity, 1.0));
        assert_eq!(result.finding.text_pixel_count, 4);
    }

    fn anti_aliased_glyph() -> Vec<Rgba8> {
        vec![
            Rgba8::new(0, 0, 0, 25),  // 0.1
            Rgba8::new(0, 0, 0, 51),  // 0.2
            Rgba8::new(0, 0, 0, 76),  // 0.3
            Rgba8::new(0, 0, 0, 102), // 0.4
            Rgba8::new(0, 0, 0, 128), // 0.5
            Rgba8::new(0, 0, 0, 255), // 1.0
            Rgba8::new(0, 0, 0, 255), // 1.0
            Rgba8::new(0, 0, 0, 255), // 1.0
            Rgba8::new(0, 0, 0, 128), // 0.5
            Rgba8::new(0, 0, 0, 51),  // 0.2
        ]
    }

    #[test]
    fn anti_aliased_glyph_reports_21() {
        let background = vec![opaque(Rgb8::WHITE); 10];
        let text = anti_aliased_glyph();
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!(approx_eq(result.finding.solid_opacity, 1.0));
        assert!(approx_eq(result.finding.worst_ratio, 21.0));
        assert!(approx_eq(result.finding.p05_ratio, 21.0));
        assert!(approx_eq(result.finding.median_ratio, 21.0));
        assert!(!result.finding.failed);
    }

    #[test]
    fn uniform_80_percent_alpha_is_measured_at_80_percent() {
        let background = vec![opaque(Rgb8::WHITE); 2];
        let text = vec![Rgba8::new(0, 0, 0, 204); 2]; // 204/255 = 0.8
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!(approx_eq(result.finding.solid_opacity, 0.8));
        // 80% black over white composites to 51 grey, about 12.63:1.
        assert!((result.finding.worst_ratio - 12.63).abs() < 0.1);
    }

    #[test]
    fn ratios_are_stable_across_alpha_cutoffs() {
        let background = vec![opaque(Rgb8::WHITE); 10];
        let text = anti_aliased_glyph();
        for cutoff in [0.3, 0.5, 0.8] {
            let config = ContrastConfig {
                alpha_cutoff: cutoff,
                ..ContrastConfig::default()
            };
            let result = run(&background, &text, config).unwrap();
            assert!(approx_eq(result.finding.worst_ratio, 21.0));
        }
    }

    #[test]
    fn no_text_pixels_is_an_error() {
        let background = [opaque(Rgb8::WHITE)];
        let text = [transparent()];
        let error = run(&background, &text, ContrastConfig::default()).unwrap_err();
        assert_eq!(error, ContrastError::NoTextPixels { alpha_cutoff: 0.5 });
    }

    #[test]
    fn mismatched_sizes_is_an_error() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 4]);
        let text_buffer = buffer(&[opaque(Rgb8::BLACK)]);
        let bg = Frame::new(2, 2, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(1, 1, &text_buffer, 0.0).unwrap();

        let error = analyse_contrast(&bg, &tx, &ContrastConfig::default()).unwrap_err();
        assert_eq!(
            error,
            ContrastError::DimensionMismatch {
                background_width: 2,
                background_height: 2,
                text_width: 1,
                text_height: 1,
            }
        );
    }

    #[test]
    fn single_dimension_mismatch_is_an_error() {
        // A mismatch in either dimension alone must be rejected, not only when
        // both differ.
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 4]); // 2x2
        let bg = Frame::new(2, 2, &bg_buffer, 0.0).unwrap();

        // Width differs, height matches.
        let text_buffer = buffer(&[opaque(Rgb8::BLACK); 2]); // 1x2
        let tx = Frame::new(1, 2, &text_buffer, 0.0).unwrap();
        assert!(matches!(
            analyse_contrast(&bg, &tx, &ContrastConfig::default()),
            Err(ContrastError::DimensionMismatch { .. })
        ));

        // Height differs, width matches.
        let text_buffer = buffer(&[opaque(Rgb8::BLACK); 2]); // 2x1
        let tx = Frame::new(2, 1, &text_buffer, 0.0).unwrap();
        assert!(matches!(
            analyse_contrast(&bg, &tx, &ContrastConfig::default()),
            Err(ContrastError::DimensionMismatch { .. })
        ));
    }

    #[test]
    fn band_map_covers_every_pixel_of_a_non_square_frame() {
        // 3x2 = 6 pixels. All pass, so the band map is all pass bytes and its
        // length must be width * height (not width / height).
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 6]);
        let text_buffer = buffer(&[opaque(Rgb8::BLACK); 6]);
        let bg = Frame::new(3, 2, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(3, 2, &text_buffer, 0.0).unwrap();

        let result = analyse_contrast(&bg, &tx, &ContrastConfig::default()).unwrap();
        assert_eq!(result.band_map.len(), 6);
        assert_eq!(result.band_map, vec![BAND_PASS; 6]);
        assert_eq!(result.finding.text_pixel_count, 6);
        assert!(result.failing_pixels.is_empty());
    }

    #[test]
    fn failing_pixel_coordinates_are_correct_in_a_non_square_frame() {
        // 3x2 frame; only the pixel at (2,1) is text and it fails. Index 5 is
        // the last pixel, so x = 5 % 3 = 2 and y = 5 / 3 = 1.
        let mut text = vec![transparent(); 6];
        text[5] = opaque(Rgb8::new(0x77, 0x77, 0x77));
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 6]);
        let text_buffer = buffer(&text);
        let bg = Frame::new(3, 2, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(3, 2, &text_buffer, 0.0).unwrap();

        let result = analyse_contrast(&bg, &tx, &ContrastConfig::default()).unwrap();
        assert_eq!(result.failing_pixels.len(), 1);
        let pixel = result.failing_pixels[0];
        assert_eq!(pixel.x, 2);
        assert_eq!(pixel.y, 1);
        assert!((pixel.ratio - 4.48).abs() < 0.01);
    }

    #[test]
    fn ratio_exactly_at_threshold_passes() {
        let ratio = contrast_ratio(Rgb8::new(0x77, 0x77, 0x77), Rgb8::WHITE);
        let config = ContrastConfig {
            threshold: ratio,
            ..ContrastConfig::default()
        };
        let background = [opaque(Rgb8::WHITE)];
        let text = [opaque(Rgb8::new(0x77, 0x77, 0x77))];
        let result = run(&background, &text, config).unwrap();

        assert!(approx_eq(result.finding.failing_pct, 0.0));
        assert!(!result.finding.failed);
    }

    #[test]
    fn failing_percentage_boundary_is_strict() {
        let background = vec![opaque(Rgb8::WHITE); 20];
        let mut text = vec![opaque(Rgb8::BLACK); 20];
        text[0] = opaque(Rgb8::new(0x77, 0x77, 0x77));

        // 1 of 20 failing is exactly 5%, which is not *more* than the 5% limit.
        let result = run(&background, &text, ContrastConfig::default()).unwrap();
        assert!(approx_eq(result.finding.failing_pct, 5.0));
        assert!(!result.finding.failed);

        text[1] = opaque(Rgb8::new(0x77, 0x77, 0x77));
        let result = run(&background, &text, ContrastConfig::default()).unwrap();
        assert!(approx_eq(result.finding.failing_pct, 10.0));
        assert!(result.finding.failed);
    }

    #[test]
    fn percentile_interpolates() {
        let sorted = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert!(approx_eq(percentile(&sorted, 0.0), 1.0));
        assert!((percentile(&sorted, 0.05) - 1.2).abs() < 1e-12);
        assert!(approx_eq(percentile(&sorted, 0.5), 3.0));
        assert!(approx_eq(percentile(&sorted, 1.0), 5.0));
        assert!(approx_eq(percentile(&[7.0], 0.05), 7.0));

        let even = [1.0, 2.0, 3.0, 4.0];
        assert!(approx_eq(percentile(&even, 0.5), 2.5));
    }

    #[test]
    fn ratios_are_finite() {
        let background = [
            opaque(Rgb8::new(10, 20, 30)),
            opaque(Rgb8::new(200, 100, 50)),
        ];
        let text = [opaque(Rgb8::BLACK), Rgba8::new(255, 255, 255, 200)];
        let result = run(&background, &text, ContrastConfig::default()).unwrap();

        assert!(result.finding.worst_ratio.is_finite());
        assert!(result.finding.p05_ratio.is_finite());
        assert!(result.finding.median_ratio.is_finite());
        assert!((1.0..=21.0).contains(&result.finding.worst_ratio));
    }

    #[test]
    fn analyser_accumulates_findings_and_returns_band_data() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 2]);
        let text_buffer = buffer(&[opaque(Rgb8::BLACK), transparent()]);
        let bg = Frame::new(2, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(2, 1, &text_buffer, 0.0).unwrap();

        let mut analyser = ContrastAnalyser::new(&tx, ContrastConfig::default());
        let result = analyser.analyse(&bg).unwrap();
        assert!(!result.finding.failed);
        assert_eq!(result.band_map, vec![BAND_PASS, BAND_NON_TEXT]);

        let findings = analyser.finish();
        assert_eq!(findings.len(), 1);
        assert!(matches!(findings[0], Finding::Contrast(_)));
    }

    #[test]
    fn process_returns_a_finding() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE)]);
        let text_buffer = buffer(&[opaque(Rgb8::BLACK)]);
        let bg = Frame::new(1, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(1, 1, &text_buffer, 0.0).unwrap();

        let mut analyser = ContrastAnalyser::new(&tx, ContrastConfig::default());
        assert!(matches!(analyser.process(&bg), Some(Finding::Contrast(_))));
    }

    proptest! {
        /// On an anti-aliased fixture with an opaque interior, every text pixel
        /// composites at the solid opacity, so the ratio statistics do not
        /// depend on the alpha cutoff within `[0.3, 0.8]`.
        #[test]
        fn solid_opacity_result_is_stable_across_cutoffs(
            edge_alphas in prop::collection::vec(0u8..=255, 1..40),
        ) {
            // An opaque interior of at least 25% of the pixels keeps the 95th
            // percentile (the solid opacity) at 1.0.
            let interior = edge_alphas.len().max(4);
            let mut alphas = vec![255u8; interior];
            alphas.extend_from_slice(&edge_alphas);

            let background = vec![opaque(Rgb8::WHITE); alphas.len()];
            let text: Vec<Rgba8> = alphas
                .iter()
                .map(|&alpha| Rgba8::new(0, 0, 0, alpha))
                .collect();

            let findings: Vec<ContrastFinding> = [0.3, 0.5, 0.8]
                .into_iter()
                .map(|alpha_cutoff| {
                    let config = ContrastConfig {
                        alpha_cutoff,
                        ..ContrastConfig::default()
                    };
                    run(&background, &text, config)
                        .expect("fixture always has text pixels")
                        .finding
                })
                .collect();

            for finding in &findings {
                prop_assert!(approx_eq(finding.worst_ratio, 21.0));
                prop_assert!(approx_eq(finding.p05_ratio, 21.0));
                prop_assert!(approx_eq(finding.median_ratio, 21.0));
                prop_assert!(!finding.failed);
            }
            prop_assert!(
                findings
                    .windows(2)
                    .all(|pair| approx_eq(pair[0].worst_ratio, pair[1].worst_ratio))
            );
        }
    }
}
