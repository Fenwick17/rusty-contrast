//! Fixture-based tests for automatic text suggestions.
//!
//! The expected values are arithmetic written in the test, never the tool's
//! own output. The fixtures are decoded with the `image` crate here in the CLI
//! crate; `framecheck-core` stays free of image decoding.

use std::path::{Path, PathBuf};

use framecheck_core::{
    Confidence, DetectConfig, Detection, FlatArea, FlatConfig, Frame, Reliability, Rgb8, Status,
    analyse_flat, propose_text_areas,
};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn load_frame(path: &Path) -> (Vec<u8>, u32, u32) {
    let image = image::open(path)
        .unwrap_or_else(|error| panic!("could not open {}: {error}", path.display()))
        .to_rgba8();
    let (width, height) = image.dimensions();
    (image.into_raw(), width, height)
}

fn detect(path: &Path) -> Detection {
    let (buffer, width, height) = load_frame(path);
    let frame = Frame::new(width, height, &buffer, 0.0).expect("valid frame");
    propose_text_areas(&frame, &DetectConfig::default())
}

fn generated(name: &str) -> PathBuf {
    fixtures_dir().join("generated").join(name)
}

fn real(name: &str) -> PathBuf {
    fixtures_dir().join("real").join(name)
}

fn channel_distance(a: Rgb8, b: Rgb8) -> u8 {
    a.r.abs_diff(b.r)
        .max(a.g.abs_diff(b.g))
        .max(a.b.abs_diff(b.b))
}

/// The three tight line boxes of `text_rows_400x200.png`, by arithmetic:
/// six 12x24 glyphs with 10 px gaps start at x 40 and end at x 161, and the
/// rows start at y 30, 90 and 150.
const TEXT_ROWS_TIGHT: [(u32, u32, u32, u32); 3] =
    [(40, 30, 122, 24), (40, 90, 122, 24), (40, 150, 122, 24)];

/// Padding for a 24 px line: max(4, round(0.3 * 24)) = 7.
const TEXT_ROWS_PADDING: u32 = 7;

#[test]
fn text_rows_png_has_three_high_confidence_proposals() {
    let detection = detect(&generated("text_rows_400x200.png"));
    assert!(detection.flat_graphic);
    assert!(detection.warnings.is_empty());
    assert_eq!(detection.proposals.len(), 3);

    let expected_colours = [Rgb8::WHITE, Rgb8::WHITE, Rgb8::new(0xf2, 0xc4, 0x00)];
    for (index, (proposal, (x, y, width, height))) in
        detection.proposals.iter().zip(TEXT_ROWS_TIGHT).enumerate()
    {
        assert_eq!(proposal.colour, expected_colours[index], "colour {index}");
        assert_eq!(proposal.x, x - TEXT_ROWS_PADDING, "x {index}");
        assert_eq!(proposal.y, y - TEXT_ROWS_PADDING, "y {index}");
        assert_eq!(
            proposal.width,
            width + 2 * TEXT_ROWS_PADDING,
            "width {index}"
        );
        assert_eq!(
            proposal.height,
            height + 2 * TEXT_ROWS_PADDING,
            "height {index}"
        );
        assert_eq!(proposal.glyph_count, 6, "glyph count {index}");
        assert_eq!(proposal.confidence, Confidence::High, "confidence {index}");
        assert_eq!(proposal.reason, "", "reason {index}");
    }

    // Sorted top to bottom, then left to right.
    for pair in detection.proposals.windows(2) {
        assert!(
            (pair[0].y, pair[0].x) < (pair[1].y, pair[1].x),
            "proposals are not in reading order"
        );
    }
    // No two proposals overlap.
    for (index, first) in detection.proposals.iter().enumerate() {
        for second in &detection.proposals[index + 1..] {
            assert!(
                !boxes_overlap(first, second),
                "proposals {index} and {} overlap",
                index + 1
            );
        }
    }
}

#[test]
fn text_rows_jpeg_matches_the_png_within_tolerance() {
    let png = detect(&generated("text_rows_400x200.png"));
    for name in ["text_rows_q75_400x200.jpg", "text_rows_q85_400x200.jpg"] {
        let jpeg = detect(&generated(name));
        assert_eq!(
            jpeg.proposals.len(),
            png.proposals.len(),
            "{name}: proposal count"
        );
        for (index, (actual, expected)) in jpeg.proposals.iter().zip(&png.proposals).enumerate() {
            assert!(
                actual.x.abs_diff(expected.x) <= 3,
                "{name}: x {index} is {} not within 3 of {}",
                actual.x,
                expected.x
            );
            assert!(
                actual.y.abs_diff(expected.y) <= 3,
                "{name}: y {index} is {} not within 3 of {}",
                actual.y,
                expected.y
            );
            assert!(
                actual.width.abs_diff(expected.width) <= 3,
                "{name}: width {index} is {} not within 3 of {}",
                actual.width,
                expected.width
            );
            assert!(
                actual.height.abs_diff(expected.height) <= 3,
                "{name}: height {index} is {} not within 3 of {}",
                actual.height,
                expected.height
            );
            assert!(
                channel_distance(actual.colour, expected.colour) <= 12,
                "{name}: colour {index} is {:?} not within 12 of {:?}",
                actual.colour,
                expected.colour
            );
        }
    }
}

#[test]
fn negative_fixtures_yield_no_proposals() {
    // A solid panel, an underline and a single blob are not text.
    for name in [
        "detect_logo_400x200.png",
        "detect_underline_400x200.png",
        "detect_blob_400x200.png",
    ] {
        let detection = detect(&generated(name));
        assert!(
            detection.proposals.is_empty(),
            "{name} should yield no proposals"
        );
        assert!(detection.warnings.is_empty(), "{name} should not warn");
    }

    // A gradient and a photo-like image are not flat graphics: no proposals,
    // and the photographic warning.
    for name in ["palette_gradient_400x200.png", "palette_photo_400x200.png"] {
        let detection = detect(&generated(name));
        assert!(!detection.flat_graphic, "{name} should not be flat");
        assert!(
            detection.proposals.is_empty(),
            "{name} should yield nothing"
        );
        assert_eq!(detection.warnings.len(), 1, "{name} should warn once");
        assert!(
            detection.warnings[0].contains("looks photographic"),
            "{name}: {}",
            detection.warnings[0]
        );
    }
}

#[test]
fn the_blind_spot_yields_no_proposals() {
    // White text on #F0F0F0 is a known limit: the palette merges white and
    // #F0F0F0 into one 4-bit bucket, so the background's share hides the text.
    // This test documents the limit; it is not a pass.
    let detection = detect(&generated("detect_blind_spot_400x200.png"));
    assert!(detection.flat_graphic);
    assert!(
        detection.proposals.is_empty(),
        "the blind spot is expected to yield no proposals"
    );
}

#[test]
fn the_mixed_fixture_has_high_and_low_confidence() {
    let detection = detect(&generated("detect_mixed_400x200.png"));
    assert_eq!(detection.proposals.len(), 2);
    assert_eq!(detection.proposals[0].confidence, Confidence::High);
    assert_eq!(detection.proposals[1].confidence, Confidence::Low);
    assert_eq!(detection.proposals[1].reason, "fewer than 3 glyphs");
}

/// The measured tight text boxes of the real image, inclusive, top to bottom.
const REAL_TIGHT: [(u32, u32, u32, u32); 3] = [
    (130, 642, 797, 841),
    (133, 888, 751, 1037),
    (133, 1135, 947, 1277),
];

#[test]
fn the_real_image_has_three_proposals_that_contain_the_text() {
    let detection = detect(&real("colour-contrast-test.jpg"));
    assert!(detection.flat_graphic);
    assert_eq!(detection.proposals.len(), 3);

    for (index, (proposal, (x0, y0, x1, y1))) in
        detection.proposals.iter().zip(REAL_TIGHT).enumerate()
    {
        assert!(
            channel_distance(proposal.colour, Rgb8::WHITE) <= 12,
            "proposal {index} colour {:?} is not within 12 of white",
            proposal.colour
        );
        // The box contains the measured tight text box.
        assert!(proposal.x <= x0, "proposal {index} left edge");
        assert!(proposal.y <= y0, "proposal {index} top edge");
        assert!(
            proposal.x + proposal.width > x1,
            "proposal {index} right edge"
        );
        assert!(
            proposal.y + proposal.height > y1,
            "proposal {index} bottom edge"
        );
        // It extends at most 40 px beyond the tight box on each side.
        assert!(x0 - proposal.x <= 40, "proposal {index} left padding");
        assert!(y0 - proposal.y <= 40, "proposal {index} top padding");
        assert!(
            (proposal.x + proposal.width) - x1 <= 40,
            "proposal {index} right padding"
        );
        assert!(
            (proposal.y + proposal.height) - y1 <= 40,
            "proposal {index} bottom padding"
        );
    }
}

#[test]
fn the_real_image_proposals_fail_in_the_pale_half() {
    let (buffer, width, height) = load_frame(&real("colour-contrast-test.jpg"));
    let frame = Frame::new(width, height, &buffer, 0.0).expect("valid frame");
    let detection = propose_text_areas(&frame, &DetectConfig::default());
    let areas: Vec<FlatArea> = detection
        .proposals
        .iter()
        .map(|proposal| {
            FlatArea::new(
                proposal.x,
                proposal.y,
                proposal.width,
                proposal.height,
                proposal.colour,
            )
        })
        .collect();

    let result = analyse_flat(&frame, &areas, &FlatConfig::default()).expect("valid areas");
    assert_eq!(result.areas.len(), 3);
    for (index, area) in result.areas.iter().enumerate() {
        let finding = &area.finding;
        assert_eq!(finding.status, Status::Fail, "area {index} status");
        assert!(
            finding.failing_pct > 5.0 && finding.failing_pct < 100.0,
            "area {index} failing_pct {} is not strictly between 5 and 100",
            finding.failing_pct
        );
        assert_eq!(
            finding.reliability,
            Reliability::Ok,
            "area {index} reliability"
        );
        assert!(!area.regions.is_empty(), "area {index} has no regions");
        // The pale half starts at x = 540; the navy half passes.
        for region in &area.regions {
            assert!(
                region.x >= 540,
                "area {index} region starts at x {} which is in the navy half",
                region.x
            );
        }
    }
}

fn boxes_overlap(a: &framecheck_core::Proposal, b: &framecheck_core::Proposal) -> bool {
    let a_right = a.x + a.width;
    let a_bottom = a.y + a.height;
    let b_right = b.x + b.width;
    let b_bottom = b.y + b.height;
    a.x < b_right && b.x < a_right && a.y < b_bottom && b.y < a_bottom
}
