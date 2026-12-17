//! Ratio audit: relative luminance, contrast ratio and the pass rule against
//! hand-computed values (`docs/RATIO-AUDIT.md`).
//!
//! Every expected value comes from the published sRGB and WCAG 2.x formulas
//! worked by hand, not from this code: for a grey `v`, `c = v / 255`, linear
//! `c / 12.92` when `c <= 0.04045`, else `((c + 0.055) / 1.055)^2.4`, and the
//! ratio is `(L1 + 0.05) / (L2 + 0.05)`.

use contrasty_core::{
    FlatArea, FlatConfig, Frame, Rgb8, Severity, Status, analyse_flat, classify, contrast_ratio,
    relative_luminance,
};

fn grey(value: u8) -> Rgb8 {
    Rgb8::new(value, value, value)
}

fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
    (actual - expected).abs() <= tolerance
}

#[test]
fn black_on_white_is_twenty_one() {
    // L(white) = 0.2126 + 0.7152 + 0.0722 = 1, L(black) = 0: 1.05 / 0.05 = 21.
    let ratio = contrast_ratio(Rgb8::BLACK, Rgb8::WHITE);
    assert!(close(ratio, 21.0, 1e-12), "{ratio}");
    assert!(close(contrast_ratio(Rgb8::WHITE, Rgb8::BLACK), 21.0, 1e-12));
}

#[test]
fn grey_777777_on_white_is_4_478_and_fails_aa() {
    // c = 119/255 = 0.466667; ((c + 0.055) / 1.055)^2.4 = 0.184475;
    // 1.05 / 0.234475 = 4.478089.
    assert!(close(relative_luminance(grey(0x77)), 0.184_475, 1e-6));
    let ratio = contrast_ratio(grey(0x77), Rgb8::WHITE);
    assert!(close(ratio, 4.478_089, 1e-6), "{ratio}");
    assert_eq!(classify(ratio, 4.5), Severity::Fail);
}

#[test]
fn grey_767676_on_white_is_4_542_and_passes_aa() {
    // c = 118/255 = 0.462745; linear 0.181164; 1.05 / 0.231164 = 4.542225.
    assert!(close(relative_luminance(grey(0x76)), 0.181_164, 1e-6));
    let ratio = contrast_ratio(grey(0x76), Rgb8::WHITE);
    assert!(close(ratio, 4.542_225, 1e-6), "{ratio}");
    assert_eq!(classify(ratio, 4.5), Severity::Pass);
}

#[test]
fn srgb_switches_formula_at_0_04045() {
    // 10/255 = 0.039216 <= 0.04045: 0.039216 / 12.92 = 0.003035270.
    // 11/255 = 0.043137 > 0.04045: ((0.043137 + 0.055) / 1.055)^2.4 = 0.003346536.
    // A grey's luminance equals its linear channel (the weights sum to 1).
    assert!(close(relative_luminance(grey(10)), 0.003_035_270, 1e-9));
    assert!(close(relative_luminance(grey(11)), 0.003_346_536, 1e-9));
}

#[test]
fn a_ratio_just_under_the_threshold_does_not_pass() {
    assert_eq!(classify(4.4999, 4.5), Severity::Fail);
    assert_eq!(classify(4.499_999_999, 4.5), Severity::Fail);
    assert_eq!(classify(4.5, 4.5), Severity::Pass);
}

#[test]
fn large_text_threshold_is_three() {
    let config = FlatConfig::large_text();
    assert!(close(config.threshold, 3.0, 0.0));
    assert_eq!(classify(2.9999, 3.0), Severity::Fail);
    assert_eq!(classify(3.0, 3.0), Severity::Pass);
    // #949494 on white: linear 0.296138, 1.05 / 0.346138 = 3.033470.
    // #959595 on white: linear 0.300544, 1.05 / 0.350544 = 2.995346.
    let pass = contrast_ratio(grey(0x94), Rgb8::WHITE);
    let fail = contrast_ratio(grey(0x95), Rgb8::WHITE);
    assert!(close(pass, 3.033_470, 1e-6), "{pass}");
    assert!(close(fail, 2.995_346, 1e-6), "{fail}");
    assert_eq!(classify(pass, 3.0), Severity::Pass);
    assert_eq!(classify(fail, 3.0), Severity::Fail);
    assert_eq!(classify(pass, 4.5), Severity::Fail);
}

/// A 40x20 frame of `background` with a white 4x10 bar in the middle.
fn bar_on(background: Rgb8) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(40 * 20 * 4);
    for y in 0..20 {
        for x in 0..40 {
            let colour = if (18..22).contains(&x) && (5..15).contains(&y) {
                Rgb8::WHITE
            } else {
                background
            };
            rgba.extend_from_slice(&[colour.r, colour.g, colour.b, 255]);
        }
    }
    rgba
}

fn status_on(background: Rgb8, config: &FlatConfig) -> Status {
    let rgba = bar_on(background);
    let frame = Frame::new(40, 20, &rgba).unwrap();
    let area = FlatArea::new(0, 0, 40, 20, Rgb8::WHITE);
    let result = analyse_flat(&frame, &[area], config).unwrap();
    result.areas[0].finding.status
}

#[test]
fn white_text_on_the_boundary_greys_through_the_whole_check() {
    let normal = FlatConfig::default();
    assert_eq!(status_on(grey(0x77), &normal), Status::Fail);
    assert_eq!(status_on(grey(0x76), &normal), Status::Pass);
    let large = FlatConfig::large_text();
    assert_eq!(status_on(grey(0x95), &large), Status::Fail);
    assert_eq!(status_on(grey(0x94), &large), Status::Pass);
}
