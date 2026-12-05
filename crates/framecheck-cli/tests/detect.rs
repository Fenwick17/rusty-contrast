//! Fixture-based tests for automatic text suggestions.
//!
//! The expected values are arithmetic written in the test, never the tool's
//! own output. The fixtures are decoded with the `image` crate here in the CLI
//! crate; `framecheck-core` stays free of image decoding.

use std::path::{Path, PathBuf};

use framecheck_core::{
    Confidence, DetectConfig, Detection, FlatArea, FlatConfig, Frame, MAX_CANDIDATE_COLOURS,
    MIN_CANDIDATE_SHARE, Reliability, Rgb8, Status, analyse_flat, dominant_colours,
    dominant_colours_with_min_share, propose_text_areas,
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

/// The two tight line boxes of `mixed_sizes_400x300.png`, by arithmetic:
/// eight 20x48 glyphs with 30 px gaps start at x 15 and end at x 384 at y 40;
/// twelve 6x12 glyphs with 6 px gaps start at x 40 and end at x 177 at y 200.
const MIXED_SIZES_TIGHT: [(u32, u32, u32, u32); 2] = [(15, 40, 370, 48), (40, 200, 138, 12)];

#[test]
fn mixed_sizes_are_two_proposals_with_their_own_padding() {
    let detection = detect(&generated("mixed_sizes_400x300.png"));
    assert!(detection.flat_graphic);
    assert!(detection.warnings.is_empty());
    assert_eq!(detection.proposals.len(), 2);

    // Padding: headline max(4, round(0.3 * 48)) = 14; caption
    // max(4, round(0.3 * 12)) = 4. The tight boxes are MIXED_SIZES_TIGHT.
    let expected = [
        (15 - 14, 40 - 14, 370 + 2 * 14, 48 + 2 * 14, 8),
        (40 - 4, 200 - 4, 138 + 2 * 4, 12 + 2 * 4, 12),
    ];
    for (index, (proposal, (x, y, width, height, glyphs))) in
        detection.proposals.iter().zip(expected).enumerate()
    {
        assert_eq!(proposal.colour, Rgb8::WHITE, "colour {index}");
        assert_eq!(proposal.x, x, "x {index}");
        assert_eq!(proposal.y, y, "y {index}");
        assert_eq!(proposal.width, width, "width {index}");
        assert_eq!(proposal.height, height, "height {index}");
        assert_eq!(proposal.glyph_count, glyphs, "glyph count {index}");
        assert_eq!(proposal.confidence, Confidence::High, "confidence {index}");
        assert_eq!(proposal.reason, "", "reason {index}");
    }

    // Each padded box contains its tight line box.
    for (proposal, (x, y, width, height)) in detection.proposals.iter().zip(MIXED_SIZES_TIGHT) {
        assert!(proposal.x <= x, "left edge");
        assert!(proposal.y <= y, "top edge");
        assert!(proposal.x + proposal.width >= x + width, "right edge");
        assert!(proposal.y + proposal.height >= y + height, "bottom edge");
    }
}

#[test]
fn a_small_caption_below_the_palette_cut_off_is_still_found() {
    let path = generated("small_caption_1080x1920.png");
    let (buffer, width, height) = load_frame(&path);
    let frame = Frame::new(width, height, &buffer, 0.0).expect("valid frame");

    // Fourteen 6x12 glyphs are 1008 pixels of 2,073,600, a share of 0.000486.
    let share = 1008.0 / (1080.0 * 1920.0);
    assert!(share < 0.001, "share {share} is not below 0.1 percent");
    assert!(
        share > MIN_CANDIDATE_SHARE,
        "share {share} is below the detection minimum"
    );

    // The default palette drops the caption colour; the detection minimum
    // keeps it. This proves the fixture would have been missed before.
    let default = dominant_colours(&frame, MAX_CANDIDATE_COLOURS);
    assert!(
        default
            .colours
            .iter()
            .all(|colour| colour.colour != Rgb8::WHITE),
        "the default palette should drop the caption colour"
    );
    let lowered =
        dominant_colours_with_min_share(&frame, MAX_CANDIDATE_COLOURS, MIN_CANDIDATE_SHARE);
    let white = lowered
        .colours
        .iter()
        .find(|colour| colour.colour == Rgb8::WHITE)
        .expect("the lowered palette should keep the caption colour");
    assert!((white.share - share).abs() < 1e-12);

    let detection = propose_text_areas(&frame, &DetectConfig::default());
    assert!(detection.flat_graphic);
    assert_eq!(detection.proposals.len(), 1);
    let proposal = detection.proposals[0];
    assert_eq!(proposal.colour, Rgb8::WHITE);
    // Tight box: x 40..201 (width 162), y 900..911 (height 12). Padding
    // max(4, round(0.3 * 12)) = 4.
    assert_eq!(proposal.x, 36);
    assert_eq!(proposal.y, 896);
    assert_eq!(proposal.width, 170);
    assert_eq!(proposal.height, 20);
    assert_eq!(proposal.glyph_count, 14);
    assert_eq!(proposal.confidence, Confidence::High);
}

#[test]
fn the_new_fixtures_are_deterministic_and_do_not_overlap() {
    for name in ["mixed_sizes_400x300.png", "small_caption_1080x1920.png"] {
        let path = generated(name);
        let first = detect(&path);
        let second = detect(&path);
        assert_eq!(first, second, "{name} is not deterministic");
        let (_, width, height) = load_frame(&path);
        for proposal in &first.proposals {
            assert!(proposal.x < width, "{name} x");
            assert!(proposal.y < height, "{name} y");
            assert!(proposal.x + proposal.width <= width, "{name} right");
            assert!(proposal.y + proposal.height <= height, "{name} bottom");
        }
        for (index, a) in first.proposals.iter().enumerate() {
            for b in &first.proposals[index + 1..] {
                assert!(!boxes_overlap(a, b), "{name} proposals overlap");
            }
        }
    }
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
