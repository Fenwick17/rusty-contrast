//! sRGB colour maths for WCAG 2.x contrast.
//!
//! All maths is done in `f64`. Rounding to `f32` early can turn a ratio of
//! 4.499 into 4.5 and make tests flaky, so the conversion happens only at the
//! display boundary.
//!
//! Only sRGB is supported. HDR and wide-gamut input are out of scope.

/// An opaque 8-bit sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// An 8-bit sRGB colour with straight (non-premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Wrap an opaque colour with full alpha.
    pub const fn opaque(rgb: Rgb8) -> Self {
        Self {
            r: rgb.r,
            g: rgb.g,
            b: rgb.b,
            a: 255,
        }
    }

    /// Drop the alpha channel, keeping the straight colour.
    pub const fn rgb(self) -> Rgb8 {
        Rgb8 {
            r: self.r,
            g: self.g,
            b: self.b,
        }
    }
}

/// Convert one 8-bit sRGB channel to linear light in `[0, 1]`.
///
/// This is the piecewise transfer function from the sRGB specification, not a
/// naive `2.2` gamma. WCAG relative luminance depends on it.
fn srgb_channel_to_linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.x relative luminance of an opaque sRGB colour, in `[0, 1]`.
///
/// Black is `0.0`, white is `1.0`.
#[must_use]
pub fn relative_luminance(rgb: Rgb8) -> f64 {
    0.2126 * srgb_channel_to_linear(rgb.r)
        + 0.7152 * srgb_channel_to_linear(rgb.g)
        + 0.0722 * srgb_channel_to_linear(rgb.b)
}

/// WCAG 2.x contrast ratio between two opaque colours, in `[1, 21]`.
///
/// The ratio is symmetric: `contrast_ratio(a, b) == contrast_ratio(b, a)`.
/// Black on white is exactly `21.0`; a colour against itself is `1.0`.
#[must_use]
pub fn contrast_ratio(a: Rgb8, b: Rgb8) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Composite `over` onto an opaque `under` background using straight alpha.
///
/// This is what a viewer actually sees when a semi-transparent overlay sits on
/// top of an image. Contrast must be measured against the composited result,
/// not the overlay's raw colour.
pub fn composite_over(over: Rgba8, under: Rgb8) -> Rgb8 {
    let alpha = f64::from(over.a) / 255.0;
    let blend = |o: u8, u: u8| -> u8 {
        let value = f64::from(o) * alpha + f64::from(u) * (1.0 - alpha);
        value.round().clamp(0.0, 255.0) as u8
    };
    Rgb8 {
        r: blend(over.r, under.r),
        g: blend(over.g, under.g),
        b: blend(over.b, under.b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected} +/- {tolerance}, got {actual}"
        );
    }

    #[test]
    fn black_on_white_is_21() {
        assert_close(contrast_ratio(Rgb8::BLACK, Rgb8::WHITE), 21.0, 1e-12);
    }

    #[test]
    fn white_on_black_is_21() {
        assert_close(contrast_ratio(Rgb8::WHITE, Rgb8::BLACK), 21.0, 1e-12);
    }

    #[test]
    fn a_colour_against_itself_is_1() {
        assert_close(
            contrast_ratio(Rgb8::new(12, 200, 99), Rgb8::new(12, 200, 99)),
            1.0,
            1e-12,
        );
    }

    #[test]
    fn luminance_endpoints() {
        assert_close(relative_luminance(Rgb8::BLACK), 0.0, 1e-12);
        assert_close(relative_luminance(Rgb8::WHITE), 1.0, 1e-12);
    }

    #[test]
    fn gray_777_on_white_is_about_4_48() {
        // Published WCAG example: #777777 on white is ~4.48:1.
        assert_close(
            contrast_ratio(Rgb8::new(0x77, 0x77, 0x77), Rgb8::WHITE),
            4.48,
            0.01,
        );
    }

    #[test]
    fn gray_767676_on_white_is_about_4_54() {
        // The classic AA boundary colour: #767676 on white is ~4.54:1.
        assert_close(
            contrast_ratio(Rgb8::new(0x76, 0x76, 0x76), Rgb8::WHITE),
            4.54,
            0.01,
        );
    }

    #[test]
    fn gray_949494_on_white_is_about_3_03() {
        // Near the large-text (3:1) boundary.
        assert_close(
            contrast_ratio(Rgb8::new(0x94, 0x94, 0x94), Rgb8::WHITE),
            3.03,
            0.01,
        );
    }

    #[test]
    fn linear_segment_matches_srgb_transfer_function() {
        // Channels 5 and 10 are below the 0.04045 knee, so the transfer
        // function is c / 12.92 (not c % 12.92 or c * 12.92).
        //
        // channel 5:  c = 5/255 = 0.0196078; linear = c/12.92 = 0.00151763;
        //   grey luminance = 0.00151763; ratio vs black =
        //   (0.00151763 + 0.05) / 0.05 = 1.0303527.
        // channel 10: c = 10/255 = 0.0392157; linear = c/12.92 = 0.00303527;
        //   ratio vs black = (0.00303527 + 0.05) / 0.05 = 1.0607054.
        assert_close(
            contrast_ratio(Rgb8::new(5, 5, 5), Rgb8::BLACK),
            1.030_352_698_354_883_9,
            1e-9,
        );
        assert_close(
            contrast_ratio(Rgb8::new(10, 10, 10), Rgb8::BLACK),
            1.060_705_396_709_767_5,
            1e-9,
        );
    }

    #[test]
    fn fully_opaque_overlay_replaces_background() {
        let over = Rgba8::new(10, 20, 30, 255);
        assert_eq!(composite_over(over, Rgb8::WHITE), Rgb8::new(10, 20, 30));
    }

    #[test]
    fn fully_transparent_overlay_keeps_background() {
        let over = Rgba8::new(10, 20, 30, 0);
        assert_eq!(composite_over(over, Rgb8::WHITE), Rgb8::WHITE);
    }

    #[test]
    fn half_transparent_black_over_white_is_127() {
        // Alpha 128/255 leaves 127/255 of the white background: 255 * 127/255 = 127.
        let over = Rgba8::new(0, 0, 0, 128);
        assert_eq!(composite_over(over, Rgb8::WHITE), Rgb8::new(127, 127, 127));
    }

    #[test]
    fn compositing_rounds_to_nearest() {
        // 1 * 128/255 + 255 * 127/255 = 127.50196, which rounds to 128.
        let over = Rgba8::new(1, 1, 1, 128);
        assert_eq!(composite_over(over, Rgb8::WHITE), Rgb8::new(128, 128, 128));
    }

    proptest! {
        #[test]
        fn ratio_is_always_in_range(a in any::<u8>(), b in any::<u8>(), c in any::<u8>(),
                                    d in any::<u8>(), e in any::<u8>(), f in any::<u8>()) {
            let ratio = contrast_ratio(Rgb8::new(a, b, c), Rgb8::new(d, e, f));
            prop_assert!((1.0..=21.0).contains(&ratio), "ratio {ratio} out of range");
        }

        #[test]
        fn ratio_is_symmetric(a in any::<u8>(), b in any::<u8>(), c in any::<u8>(),
                              d in any::<u8>(), e in any::<u8>(), f in any::<u8>()) {
            let x = Rgb8::new(a, b, c);
            let y = Rgb8::new(d, e, f);
            prop_assert_eq!(contrast_ratio(x, y), contrast_ratio(y, x));
        }
    }
}
