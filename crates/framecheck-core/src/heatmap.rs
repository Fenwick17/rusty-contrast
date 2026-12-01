//! Pure heatmap rendering for contrast failures.
//!
//! The heatmap starts from the composited frame (the text layer composited over
//! the background, which is what a viewer sees) and tints failing text pixels.
//! Passing and non-text pixels are left byte-identical to the composited frame,
//! so the heatmap is also useful for confirming a pass visually.
//!
//! This module performs no IO and does not depend on the `image` crate. The CLI
//! encodes the returned RGBA buffer to PNG.

use crate::bands::{BAND_FAIL, BAND_SEVERE};
use crate::color::{Rgb8, Rgba8, composite_over};
use crate::frame::Frame;

/// Target colour for the fail band.
pub const FAIL_TINT_COLOUR: Rgb8 = Rgb8::new(255, 0, 0);

/// How strongly fail-band pixels are blended toward [`FAIL_TINT_COLOUR`].
///
/// `0.65` keeps the underlying text readable while making failures obvious on
/// both light and dark backgrounds. A black pixel becomes a dark red; a white
/// pixel becomes a light red/pink.
pub const HEATMAP_STRENGTH: f64 = 0.65;

/// Target colour for the severe band.
pub const SEVERE_TINT_COLOUR: Rgb8 = Rgb8::new(255, 0, 0);

/// How strongly severe-band pixels are blended toward [`SEVERE_TINT_COLOUR`].
///
/// `0.9` is deliberately stronger than [`HEATMAP_STRENGTH`] so severe pixels
/// read as a deeper, more saturated red than fail pixels. The fail tint is
/// unchanged from Slice 2.
pub const SEVERE_HEATMAP_STRENGTH: f64 = 0.9;

/// Why a heatmap could not be rendered.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum HeatmapError {
    /// The background and text layer are different sizes.
    #[error(
        "background is {background_width}x{background_height} but text layer is {text_width}x{text_height}; dimensions must match"
    )]
    DimensionMismatch {
        background_width: u32,
        background_height: u32,
        text_width: u32,
        text_height: u32,
    },
    /// The band map length does not match the pixel count.
    #[error("band map has {actual} bytes but {expected} pixels were expected")]
    BandMapLengthMismatch { expected: usize, actual: usize },
}

/// Render a heatmap from a background frame, a text layer, and a band map.
///
/// The output is an RGBA buffer of the same dimensions as the inputs. Fail-band
/// pixels are blended toward [`FAIL_TINT_COLOUR`] at [`HEATMAP_STRENGTH`];
/// severe-band pixels are blended toward [`SEVERE_TINT_COLOUR`] at
/// [`SEVERE_HEATMAP_STRENGTH`]; all other pixels are the composited frame
/// unchanged.
///
/// # Errors
///
/// Returns [`HeatmapError::DimensionMismatch`] if the background and text layer
/// differ in size, or [`HeatmapError::BandMapLengthMismatch`] if the band map
/// length does not equal `width * height`.
pub fn render_heatmap(
    background: &Frame,
    text: &Frame,
    band_map: &[u8],
) -> Result<Vec<u8>, HeatmapError> {
    let width = background.width();
    let height = background.height();
    if width != text.width() || height != text.height() {
        return Err(HeatmapError::DimensionMismatch {
            background_width: width,
            background_height: height,
            text_width: text.width(),
            text_height: text.height(),
        });
    }

    let pixel_count = (width as usize) * (height as usize);
    if band_map.len() != pixel_count {
        return Err(HeatmapError::BandMapLengthMismatch {
            expected: pixel_count,
            actual: band_map.len(),
        });
    }

    let (background_pixels, background_remainder) = background.rgba().as_chunks::<4>();
    let (text_pixels, text_remainder) = text.rgba().as_chunks::<4>();
    debug_assert!(background_remainder.is_empty());
    debug_assert!(text_remainder.is_empty());

    let mut output = Vec::with_capacity(pixel_count * 4);
    for (index, (bg, tx)) in background_pixels.iter().zip(text_pixels.iter()).enumerate() {
        let background_pixel = Rgb8::new(bg[0], bg[1], bg[2]);
        let overlay_pixel = Rgba8::new(tx[0], tx[1], tx[2], tx[3]);
        let composited = composite_over(overlay_pixel, background_pixel);
        let (r, g, b) = match band_map[index] {
            BAND_FAIL => tint_fail(composited),
            BAND_SEVERE => tint_severe(composited),
            _ => (composited.r, composited.g, composited.b),
        };
        output.extend_from_slice(&[r, g, b, 255]);
    }

    Ok(output)
}

/// Blend a colour toward a target at the given strength.
fn blend_toward(colour: Rgb8, target: Rgb8, strength: f64) -> (u8, u8, u8) {
    let blend = |channel: u8, target: u8| -> u8 {
        let value = f64::from(channel) * (1.0 - strength) + f64::from(target) * strength;
        value.round().clamp(0.0, 255.0) as u8
    };
    (
        blend(colour.r, target.r),
        blend(colour.g, target.g),
        blend(colour.b, target.b),
    )
}

/// Blend a colour toward [`FAIL_TINT_COLOUR`] at [`HEATMAP_STRENGTH`].
fn tint_fail(colour: Rgb8) -> (u8, u8, u8) {
    blend_toward(colour, FAIL_TINT_COLOUR, HEATMAP_STRENGTH)
}

/// Blend a colour toward [`SEVERE_TINT_COLOUR`] at [`SEVERE_HEATMAP_STRENGTH`].
fn tint_severe(colour: Rgb8) -> (u8, u8, u8) {
    blend_toward(colour, SEVERE_TINT_COLOUR, SEVERE_HEATMAP_STRENGTH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{BAND_NON_TEXT, BAND_PASS};
    use crate::color::{Rgb8, Rgba8};

    fn buffer(pixels: &[Rgba8]) -> Vec<u8> {
        pixels.iter().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()
    }

    fn opaque(rgb: Rgb8) -> Rgba8 {
        Rgba8::opaque(rgb)
    }

    fn transparent() -> Rgba8 {
        Rgba8::new(0, 0, 0, 0)
    }

    #[test]
    fn heatmap_has_same_dimensions() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 2]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK), transparent()]);
        let bg = Frame::new(2, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(2, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_FAIL, BAND_NON_TEXT];

        let output = render_heatmap(&bg, &tx, &band_map).unwrap();
        assert_eq!(output.len(), 2 * 4);
    }

    #[test]
    fn heatmap_handles_a_non_square_frame() {
        // 3x2 = 6 pixels. The mask length must be width * height, not
        // width / height.
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 6]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK); 6]);
        let bg = Frame::new(3, 2, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(3, 2, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_NON_TEXT; 6];

        let output = render_heatmap(&bg, &tx, &band_map).unwrap();
        assert_eq!(output.len(), 6 * 4);
    }

    #[test]
    fn failing_pixels_are_red_tinted() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE)]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK)]);
        let bg = Frame::new(1, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(1, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_FAIL];

        let output = render_heatmap(&bg, &tx, &band_map).unwrap();
        // Black composited over white is black. Tinted toward red at 0.65:
        // r = 0.35*0 + 0.65*255 = 166, g = 0, b = 0.
        assert_eq!(output, vec![166, 0, 0, 255]);
    }

    #[test]
    fn severe_pixels_are_strongly_tinted() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE)]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK)]);
        let bg = Frame::new(1, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(1, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_SEVERE];

        let output = render_heatmap(&bg, &tx, &band_map).unwrap();
        // Black composited over white is black. Tinted toward red at 0.9:
        // r = 0.1*0 + 0.9*255 = 229.5 -> 230, g = 0, b = 0.
        assert_eq!(output, vec![230, 0, 0, 255]);
    }

    #[test]
    fn tint_fail_blends_known_colour_toward_pure_red() {
        // HEATMAP_STRENGTH = 0.65, so each channel keeps 0.35 of its value and
        // takes 0.65 of the target:
        //   r = 101 * 0.35 + 255 * 0.65 = 35.35 + 165.75 = 201.10 -> 201
        //   g = 151 * 0.35 +   0 * 0.65 = 52.85 +   0.00 =  52.85 ->  53
        //   b = 201 * 0.35 +   0 * 0.65 = 70.35 +   0.00 =  70.35 ->  70
        assert_eq!(tint_fail(Rgb8::new(101, 151, 201)), (201, 53, 70));
    }

    #[test]
    fn tint_severe_blends_known_colour_toward_pure_red() {
        // SEVERE_HEATMAP_STRENGTH = 0.9, so each channel keeps 0.1 of its value
        // and takes 0.9 of the target:
        //   r = 101 * 0.1 + 255 * 0.9 = 10.1 + 229.5 = 239.6 -> 240
        //   g = 151 * 0.1 +   0 * 0.9 = 15.1 +   0.0 =  15.1 ->  15
        //   b = 201 * 0.1 +   0 * 0.9 = 20.1 +   0.0 =  20.1 ->  20
        assert_eq!(tint_severe(Rgb8::new(101, 151, 201)), (240, 15, 20));
    }

    #[test]
    fn fail_and_severe_tints_differ() {
        let colour = Rgb8::new(101, 151, 201);
        assert_ne!(tint_fail(colour), tint_severe(colour));
    }

    #[test]
    fn passing_pixels_are_byte_identical_to_composited_frame() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE)]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK)]);
        let bg = Frame::new(1, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(1, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_PASS];

        let output = render_heatmap(&bg, &tx, &band_map).unwrap();
        // Black composited over white is black, unchanged.
        assert_eq!(output, vec![0, 0, 0, 255]);
    }

    #[test]
    fn passing_check_has_no_red_tinted_pixels() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 2]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK), transparent()]);
        let bg = Frame::new(2, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(2, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_PASS, BAND_NON_TEXT];

        let output = render_heatmap(&bg, &tx, &band_map).unwrap();
        // First pixel: black over white = black. Second: transparent over white = white.
        assert_eq!(output, vec![0, 0, 0, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn dimension_mismatch_is_an_error() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 2]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK)]);
        let bg = Frame::new(2, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(1, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_NON_TEXT; 2];

        let error = render_heatmap(&bg, &tx, &band_map).unwrap_err();
        assert!(matches!(error, HeatmapError::DimensionMismatch { .. }));
    }

    #[test]
    fn band_map_length_mismatch_is_an_error() {
        let bg_buffer = buffer(&[opaque(Rgb8::WHITE); 2]);
        let tx_buffer = buffer(&[opaque(Rgb8::BLACK); 2]);
        let bg = Frame::new(2, 1, &bg_buffer, 0.0).unwrap();
        let tx = Frame::new(2, 1, &tx_buffer, 0.0).unwrap();
        let band_map = [BAND_FAIL];

        let error = render_heatmap(&bg, &tx, &band_map).unwrap_err();
        assert_eq!(
            error,
            HeatmapError::BandMapLengthMismatch {
                expected: 2,
                actual: 1
            }
        );
    }
}
