//! Estimate the text colour inside a detected box (Slice 5c.2-3a).
//!
//! This is the pre-registered Method A (palette and stroke) from
//! `docs/DECISIONS.md`. It is pure and deterministic: the same frame and area
//! always produce the same estimate. It reuses the flat-graphic detector's
//! component and fill-ratio tests, so a candidate colour is only considered
//! text when it forms at least one accepted text line inside the box.
//!
//! The estimator never guesses when it is unsure. A box with no valid
//! candidate returns no colour and [`TextColourConfidence::None`]; a close
//! race between two valid candidates is [`TextColourConfidence::Low`]. The
//! caller decides whether to show a colour.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::color::Rgb8;
use crate::detect::{region_has_accepted_line, within};
use crate::flat::DEFAULT_TEXT_TOLERANCE;
use crate::frame::Frame;
use crate::report::AreaBox;

/// Per-channel tolerance for a pixel to match a candidate colour.
pub const TEXT_COLOUR_TOLERANCE: u8 = DEFAULT_TEXT_TOLERANCE;

/// How many palette candidates are considered.
pub const TEXT_COLOUR_MAX_CANDIDATES: usize = 8;

/// Right shift applied to each channel when quantising the box.
///
/// This is the pre-registered prototype's `BUCKET_BITS`. It is kept exactly so
/// the measured selection and figures stay reproducible.
pub const TEXT_COLOUR_BUCKET_BITS: u32 = 5;

/// Buckets along one channel (`2^TEXT_COLOUR_BUCKET_BITS`).
const BUCKETS_PER_CHANNEL: usize = 1 << TEXT_COLOUR_BUCKET_BITS;

/// Minimum score for a high-confidence estimate.
pub const TEXT_COLOUR_HIGH_SCORE: f64 = 0.05;

/// The best score must be at least this many times the runner-up.
pub const TEXT_COLOUR_HIGH_MARGIN: f64 = 2.0;

/// Ring padding as a fraction of the box height.
pub const TEXT_COLOUR_RING_FRACTION: f64 = 0.3;

/// Minimum ring padding in pixels.
pub const TEXT_COLOUR_RING_MIN: u32 = 4;

/// How much a text-colour estimate can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum TextColourConfidence {
    /// The best candidate clears both the score floor and the margin.
    High,
    /// A candidate is valid, but the score or margin is too small.
    Low,
    /// No candidate formed an accepted text line inside the box.
    None,
}

impl TextColourConfidence {
    /// The lowercase label used in JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
            Self::None => "none",
        }
    }
}

/// Why a text colour could not be estimated.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TextColourError {
    /// The area has zero width or height.
    #[error("text colour area has zero width or height")]
    EmptyArea,
    /// The area is not fully inside the frame.
    #[error(
        "text colour area ({x}, {y}, {width}x{height}) is outside the \
         {frame_width}x{frame_height} image"
    )]
    AreaOutsideFrame {
        /// Left edge of the requested area.
        x: u32,
        /// Top edge of the requested area.
        y: u32,
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
        /// Frame width.
        frame_width: u32,
        /// Frame height.
        frame_height: u32,
    },
}

/// The estimated text colour and the evidence behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct TextColourEstimate {
    /// The estimated fill colour, or `None` when no candidate was valid.
    pub colour: Option<Rgb8>,
    /// How much the estimate can be trusted.
    pub confidence: TextColourConfidence,
    /// The best candidate's `inside share - ring share`.
    pub score: f64,
    /// The second-best valid candidate's score, or `0` when there is one.
    pub runner_up: f64,
}

impl TextColourEstimate {
    const fn none() -> Self {
        Self {
            colour: None,
            confidence: TextColourConfidence::None,
            score: 0.0,
            runner_up: 0.0,
        }
    }
}

/// Estimate the text colour inside `area`.
///
/// Candidates are the top [`TEXT_COLOUR_MAX_CANDIDATES`] colours on the grid
/// defined by [`TEXT_COLOUR_BUCKET_BITS`]. A candidate is valid only
/// when its mask, inside `area`, passes the same component and fill-ratio
/// tests as [`crate::detect::propose_text_areas`]. Valid candidates are ranked
/// by their inside share minus their share in the ring around the box. The
/// best candidate is [`TextColourConfidence::High`] when its score is at least
/// [`TEXT_COLOUR_HIGH_SCORE`] and at least [`TEXT_COLOUR_HIGH_MARGIN`] times
/// the runner-up, otherwise [`TextColourConfidence::Low`]. With no valid
/// candidate the result has no colour and [`TextColourConfidence::None`].
///
/// # Errors
///
/// Returns [`TextColourError::EmptyArea`] when `area` has zero width or height,
/// and [`TextColourError::AreaOutsideFrame`] when `area` is not fully inside
/// the frame.
pub fn estimate_text_colour(
    frame: &Frame,
    area: AreaBox,
) -> Result<TextColourEstimate, TextColourError> {
    validate_area(frame, area)?;

    let pixels = box_pixels(frame, area);
    debug_assert!(
        !pixels.is_empty(),
        "a validated area has at least one pixel"
    );
    let ring = ring_pixels(frame, area);

    let mut valid: Vec<(Rgb8, f64)> = Vec::new();
    for colour in candidate_colours(&pixels) {
        if !region_has_accepted_line(frame, area, colour, TEXT_COLOUR_TOLERANCE) {
            continue;
        }
        let inside = count_matches(&pixels, colour) as f64 / pixels.len() as f64;
        let ring_share = if ring.is_empty() {
            0.0
        } else {
            count_matches(&ring, colour) as f64 / ring.len() as f64
        };
        valid.push((colour, inside - ring_share));
    }

    // Highest score first; an exact tie keeps the lower packed colour so the
    // result does not depend on iteration order.
    valid.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| pack(a.0).cmp(&pack(b.0))));

    match valid.as_slice() {
        [] => Ok(TextColourEstimate::none()),
        [(colour, score), rest @ ..] => {
            let runner_up = rest.first().map_or(0.0, |(_, score)| *score);
            Ok(TextColourEstimate {
                colour: Some(*colour),
                confidence: confidence_for(*score, runner_up),
                score: *score,
                runner_up,
            })
        }
    }
}

fn validate_area(frame: &Frame, area: AreaBox) -> Result<(), TextColourError> {
    if area.width == 0 || area.height == 0 {
        return Err(TextColourError::EmptyArea);
    }
    let right = u64::from(area.x) + u64::from(area.width);
    let bottom = u64::from(area.y) + u64::from(area.height);
    if right > u64::from(frame.width()) || bottom > u64::from(frame.height()) {
        return Err(TextColourError::AreaOutsideFrame {
            x: area.x,
            y: area.y,
            width: area.width,
            height: area.height,
            frame_width: frame.width(),
            frame_height: frame.height(),
        });
    }
    Ok(())
}

fn box_pixels(frame: &Frame, area: AreaBox) -> Vec<[u8; 3]> {
    let mut pixels = Vec::with_capacity(area.width as usize * area.height as usize);
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let pixel = frame
                .pixel(x, y)
                .expect("a validated area is inside the frame");
            pixels.push([pixel.r, pixel.g, pixel.b]);
        }
    }
    pixels
}

fn ring_pixels(frame: &Frame, area: AreaBox) -> Vec<[u8; 3]> {
    let pad = ((TEXT_COLOUR_RING_FRACTION * f64::from(area.height)).round() as u32)
        .max(TEXT_COLOUR_RING_MIN);
    let left = area.x.saturating_sub(pad);
    let top = area.y.saturating_sub(pad);
    let right = (u64::from(area.x) + u64::from(area.width) + u64::from(pad))
        .min(u64::from(frame.width())) as u32;
    let bottom = (u64::from(area.y) + u64::from(area.height) + u64::from(pad))
        .min(u64::from(frame.height())) as u32;
    let box_right = area.x + area.width;
    let box_bottom = area.y + area.height;

    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            let in_box = x >= area.x && x < box_right && y >= area.y && y < box_bottom;
            if in_box {
                continue;
            }
            let pixel = frame.pixel(x, y).expect("the ring is clipped to the frame");
            pixels.push([pixel.r, pixel.g, pixel.b]);
        }
    }
    pixels
}

/// The top candidates on the quantised grid, with no neighbour merging.
fn candidate_colours(pixels: &[[u8; 3]]) -> Vec<Rgb8> {
    let mut buckets: BTreeMap<usize, (u64, u64, u64, u64)> = BTreeMap::new();
    for pixel in pixels {
        let entry = buckets
            .entry(bucket_index(pixel[0], pixel[1], pixel[2]))
            .or_insert((0, 0, 0, 0));
        entry.0 += 1;
        entry.1 += u64::from(pixel[0]);
        entry.2 += u64::from(pixel[1]);
        entry.3 += u64::from(pixel[2]);
    }

    let mut ranked: Vec<(usize, (u64, u64, u64, u64))> = buckets.into_iter().collect();
    // Most pixels first; an exact tie keeps the lower bucket index.
    ranked.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(TEXT_COLOUR_MAX_CANDIDATES)
        .map(|(_, (count, sum_r, sum_g, sum_b))| {
            let mean = |sum: u64| ((sum + count / 2) / count) as u8;
            Rgb8::new(mean(sum_r), mean(sum_g), mean(sum_b))
        })
        .collect()
}

const fn bucket_index(r: u8, g: u8, b: u8) -> usize {
    ((r >> TEXT_COLOUR_BUCKET_BITS) as usize) * BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL
        + ((g >> TEXT_COLOUR_BUCKET_BITS) as usize) * BUCKETS_PER_CHANNEL
        + (b >> TEXT_COLOUR_BUCKET_BITS) as usize
}

fn count_matches(pixels: &[[u8; 3]], colour: Rgb8) -> usize {
    pixels
        .iter()
        .filter(|pixel| within(pixel[0], pixel[1], pixel[2], colour, TEXT_COLOUR_TOLERANCE))
        .count()
}

const fn pack(colour: Rgb8) -> u32 {
    // The channels occupy disjoint byte lanes, so this is the same value as
    // `(r << 16) | (g << 8) | b`. Arithmetic avoids the equivalent `|`/`^`
    // mutants that no functional test can distinguish.
    (colour.r as u32) * 0x1_0000 + (colour.g as u32) * 0x100 + colour.b as u32
}

fn confidence_for(score: f64, runner_up: f64) -> TextColourConfidence {
    if score >= TEXT_COLOUR_HIGH_SCORE && score >= TEXT_COLOUR_HIGH_MARGIN * runner_up {
        TextColourConfidence::High
    } else {
        TextColourConfidence::Low
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Build a frame from a background colour and a list of solid rectangles.
    fn frame_with(
        width: u32,
        height: u32,
        background: Rgb8,
        rects: &[(u32, u32, u32, u32, Rgb8)],
    ) -> Vec<u8> {
        let mut buffer = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let colour = rects
                    .iter()
                    .find(|&&(rx, ry, rw, rh, _)| x >= rx && x < rx + rw && y >= ry && y < ry + rh)
                    .map_or(background, |&(_, _, _, _, colour)| colour);
                buffer.extend_from_slice(&[colour.r, colour.g, colour.b, 255]);
            }
        }
        buffer
    }

    fn estimate(buffer: &[u8], width: u32, height: u32, area: AreaBox) -> TextColourEstimate {
        let frame = Frame::new(width, height, buffer, 0.0).expect("valid frame");
        estimate_text_colour(&frame, area).expect("valid area")
    }

    #[test]
    fn one_dominant_candidate_is_high_confidence() {
        // 40x40 white, two black 4x12 glyphs with an 8 px gap. The box is
        // 16x12 = 192 pixels, 96 of them black, so the inside share is 0.5.
        // The ring is white, so the black ring share is 0 and the score is 0.5.
        // The white gap inside the box is one component, so white is not a
        // valid text line; black is the only valid candidate.
        let white = Rgb8::WHITE;
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            40,
            40,
            white,
            &[(10, 10, 4, 12, black), (22, 10, 4, 12, black)],
        );
        let result = estimate(
            &buffer,
            40,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 16,
                height: 12,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!((result.score - 0.5).abs() < 1e-12, "score {}", result.score);
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn two_close_candidates_are_low_confidence() {
        // 60x40 white. The box is 40x30 = 1200 pixels and holds two rows of
        // two glyphs: black at y 8 and grey at y 22. Each colour has 96 pixels,
        // so each inside share is 96 / 1200 = 0.08. The ring is white, so both
        // scores are 0.08. The margin is 1x, below the 2x high threshold, and
        // the tie goes to the lower packed colour, black.
        let white = Rgb8::WHITE;
        let black = Rgb8::BLACK;
        let grey = Rgb8::new(0x40, 0x40, 0x40);
        let buffer = frame_with(
            60,
            40,
            white,
            &[
                (12, 8, 4, 12, black),
                (24, 8, 4, 12, black),
                (12, 22, 4, 12, grey),
                (24, 22, 4, 12, grey),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 5,
                width: 40,
                height: 30,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::Low);
        assert!(
            (result.score - 0.08).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert!(
            (result.runner_up - 0.08).abs() < 1e-12,
            "runner-up {}",
            result.runner_up
        );
    }

    #[test]
    fn a_uniform_box_has_no_estimate() {
        // The only candidate is the background, and its mask is one component.
        // A text line needs at least MIN_LINE_COMPONENTS components.
        let buffer = frame_with(40, 40, Rgb8::WHITE, &[]);
        let result = estimate(
            &buffer,
            40,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 20,
                height: 20,
            },
        );

        assert_eq!(result.colour, None);
        assert_eq!(result.confidence, TextColourConfidence::None);
        assert_eq!(result.score, 0.0);
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn one_glyph_is_not_a_text_line() {
        // A single component fails MIN_LINE_COMPONENTS, so there is no estimate.
        let black = Rgb8::BLACK;
        let buffer = frame_with(40, 40, Rgb8::WHITE, &[(10, 10, 4, 12, black)]);
        let result = estimate(
            &buffer,
            40,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 4,
                height: 12,
            },
        );

        assert_eq!(result.colour, None);
        assert_eq!(result.confidence, TextColourConfidence::None);
    }

    #[test]
    fn a_valid_candidate_below_the_score_floor_is_low_confidence() {
        // The box is 80x80 = 6400 pixels and the two black glyphs are 96
        // pixels, so the score is 96 / 6400 = 0.015, below 0.05. The line is
        // still valid (two components and a 0.5 fill ratio), so it is Low.
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            100,
            100,
            Rgb8::WHITE,
            &[(20, 20, 4, 12, black), (32, 20, 4, 12, black)],
        );
        let result = estimate(
            &buffer,
            100,
            100,
            AreaBox {
                x: 10,
                y: 10,
                width: 80,
                height: 80,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::Low);
        assert!(
            (result.score - 0.015).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn a_box_covering_the_whole_image_has_an_empty_ring() {
        // The ring is clipped away, so an empty ring contributes a share of 0.
        // The frame is 16x24 and the glyphs are 12 tall, below the detector's
        // 60 percent component-height cap. The box is the whole 384 pixels and
        // the two glyphs are 96 of them, so the score is 0.25.
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            16,
            24,
            Rgb8::WHITE,
            &[(0, 0, 4, 12, black), (12, 0, 4, 12, black)],
        );
        let result = estimate(
            &buffer,
            16,
            24,
            AreaBox {
                x: 0,
                y: 0,
                width: 16,
                height: 24,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!(
            (result.score - 0.25).abs() < 1e-12,
            "score {}",
            result.score
        );
    }

    #[test]
    fn a_box_at_the_edge_clips_the_ring() {
        // The ring extends past the left and top edges; clipping it must not
        // change the estimate or panic.
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            20,
            20,
            Rgb8::WHITE,
            &[(0, 0, 4, 12, black), (12, 0, 4, 12, black)],
        );
        let result = estimate(
            &buffer,
            20,
            20,
            AreaBox {
                x: 0,
                y: 0,
                width: 16,
                height: 12,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!((result.score - 0.5).abs() < 1e-12, "score {}", result.score);
    }

    #[test]
    fn text_colour_in_the_ring_lowers_the_score() {
        // The same black glyph row, plus a 4x12 black rectangle in the ring.
        // The ring is 288 pixels and the rectangle covers 48 of them, so the
        // ring share is 48 / 288 = 1/6. The score is 0.5 - 1/6 = 1/3.
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            40,
            40,
            Rgb8::WHITE,
            &[
                (10, 10, 4, 12, black),
                (22, 10, 4, 12, black),
                (6, 10, 4, 12, black),
            ],
        );
        let result = estimate(
            &buffer,
            40,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 16,
                height: 12,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!(
            (result.score - 1.0 / 3.0).abs() < 1e-12,
            "score {}",
            result.score
        );
    }

    #[test]
    fn bucket_index_is_hand_computed() {
        // The prototype shifts each channel right by TEXT_COLOUR_BUCKET_BITS,
        // so one bucket spans 32 channel values. The index is
        // r * 32^2 + g * 32 + b.
        assert_eq!(bucket_index(0, 0, 0), 0);
        assert_eq!(bucket_index(0, 0, 32), 1);
        assert_eq!(bucket_index(0, 32, 0), 32);
        assert_eq!(bucket_index(32, 0, 0), 32 * 32);
        assert_eq!(bucket_index(255, 255, 255), 7 * 32 * 32 + 7 * 32 + 7);
    }

    #[test]
    fn pack_is_hand_computed() {
        assert_eq!(pack(Rgb8::BLACK), 0);
        assert_eq!(pack(Rgb8::new(0, 0, 1)), 1);
        assert_eq!(pack(Rgb8::new(0, 1, 0)), 256);
        assert_eq!(pack(Rgb8::new(1, 0, 0)), 65_536);
        assert_eq!(pack(Rgb8::new(0x12, 0x34, 0x56)), 0x12_34_56);
    }

    #[test]
    fn confidence_labels_are_stable() {
        assert_eq!(TextColourConfidence::High.label(), "high");
        assert_eq!(TextColourConfidence::Low.label(), "low");
        assert_eq!(TextColourConfidence::None.label(), "none");
    }

    #[test]
    fn ring_padding_uses_the_box_height() {
        // 200x200 white frame, area (50, 50, 20, 100). The pad is
        // max(4, round(0.3 * 100)) = 30, so the ring is x 20..100, y 20..180
        // minus the 20x100 box: 80 * 160 - 2000 = 10,800 pixels.
        let buffer = frame_with(200, 200, Rgb8::WHITE, &[]);
        let frame = Frame::new(200, 200, &buffer, 0.0).expect("valid frame");
        let area = AreaBox {
            x: 50,
            y: 50,
            width: 20,
            height: 100,
        };
        assert_eq!(ring_pixels(&frame, area).len(), 10_800);
    }

    #[test]
    fn candidates_use_the_rounded_bucket_mean() {
        // Four pixels land in bucket 0: three black and one (8, 8, 8). The
        // rounded mean is (8 + 4/2) / 4 = 2. Two white pixels land in the top
        // bucket and average 255.
        let pixels = [
            [0, 0, 0],
            [0, 0, 0],
            [0, 0, 0],
            [8, 8, 8],
            [255, 255, 255],
            [255, 255, 255],
        ];
        assert_eq!(
            candidate_colours(&pixels),
            vec![Rgb8::new(2, 2, 2), Rgb8::WHITE]
        );
    }

    #[test]
    fn candidate_ties_keep_the_lower_bucket() {
        let pixels = [[255, 255, 255], [0, 0, 0]];
        assert_eq!(candidate_colours(&pixels), vec![Rgb8::BLACK, Rgb8::WHITE]);
    }

    #[test]
    fn confidence_boundaries_are_inclusive() {
        // Exactly at the score floor with one candidate is High.
        assert_eq!(
            confidence_for(TEXT_COLOUR_HIGH_SCORE, 0.0),
            TextColourConfidence::High
        );
        // Just below the floor is Low.
        assert_eq!(confidence_for(0.049_999, 0.0), TextColourConfidence::Low);
        // Exactly twice the runner-up is High.
        assert_eq!(confidence_for(0.1, 0.05), TextColourConfidence::High);
        // Just above twice the runner-up is Low.
        assert_eq!(confidence_for(0.1, 0.050_001), TextColourConfidence::Low);
        // Below twice the runner-up is Low.
        assert_eq!(confidence_for(0.09, 0.05), TextColourConfidence::Low);
        // A zero score is Low, not None: the candidate was valid.
        assert_eq!(confidence_for(0.0, 0.0), TextColourConfidence::Low);
    }

    #[test]
    fn zero_sized_areas_are_errors() {
        let buffer = frame_with(10, 10, Rgb8::WHITE, &[]);
        let frame = Frame::new(10, 10, &buffer, 0.0).expect("valid frame");

        for area in [
            AreaBox {
                x: 0,
                y: 0,
                width: 0,
                height: 1,
            },
            AreaBox {
                x: 0,
                y: 0,
                width: 1,
                height: 0,
            },
        ] {
            assert_eq!(
                estimate_text_colour(&frame, area),
                Err(TextColourError::EmptyArea)
            );
        }
    }

    #[test]
    fn areas_outside_the_frame_are_errors() {
        let buffer = frame_with(10, 10, Rgb8::WHITE, &[]);
        let frame = Frame::new(10, 10, &buffer, 0.0).expect("valid frame");

        let area = AreaBox {
            x: 5,
            y: 5,
            width: 6,
            height: 1,
        };
        assert_eq!(
            estimate_text_colour(&frame, area),
            Err(TextColourError::AreaOutsideFrame {
                x: 5,
                y: 5,
                width: 6,
                height: 1,
                frame_width: 10,
                frame_height: 10,
            })
        );

        // A sum that would overflow u32 is still classified as outside.
        let area = AreaBox {
            x: u32::MAX,
            y: 0,
            width: 2,
            height: 1,
        };
        assert!(matches!(
            estimate_text_colour(&frame, area),
            Err(TextColourError::AreaOutsideFrame { .. })
        ));
    }

    #[test]
    fn an_area_touching_the_right_and_bottom_edges_is_allowed() {
        let buffer = frame_with(10, 10, Rgb8::WHITE, &[]);
        let frame = Frame::new(10, 10, &buffer, 0.0).expect("valid frame");
        let area = AreaBox {
            x: 5,
            y: 5,
            width: 5,
            height: 5,
        };
        assert!(estimate_text_colour(&frame, area).is_ok());
    }

    #[test]
    fn the_estimate_is_deterministic() {
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            40,
            40,
            Rgb8::WHITE,
            &[(10, 10, 4, 12, black), (22, 10, 4, 12, black)],
        );
        let area = AreaBox {
            x: 10,
            y: 10,
            width: 16,
            height: 12,
        };
        let first = estimate(&buffer, 40, 40, area);
        let second = estimate(&buffer, 40, 40, area);
        assert_eq!(first, second);
    }

    proptest! {
        #[test]
        fn estimates_are_consistent(
            pixels in proptest::collection::vec(any::<[u8; 3]>(), 1..400),
            x in any::<u32>(),
            y in any::<u32>(),
            width in any::<u32>(),
            height in any::<u32>(),
        ) {
            let frame_width = 20;
            let frame_height = 20;
            let mut buffer = Vec::with_capacity((frame_width * frame_height * 4) as usize);
            for index in 0..(frame_width * frame_height) as usize {
                let pixel = pixels[index % pixels.len()];
                buffer.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
            let frame = Frame::new(frame_width, frame_height, &buffer, 0.0)
                .expect("valid frame");
            let area = AreaBox {
                x: x % frame_width,
                y: y % frame_height,
                width: (width % (frame_width - x % frame_width)) + 1,
                height: (height % (frame_height - y % frame_height)) + 1,
            };

            let first = estimate_text_colour(&frame, area).expect("area is inside");
            let second = estimate_text_colour(&frame, area).expect("area is inside");
            prop_assert_eq!(first, second);

            match first.colour {
                None => {
                    prop_assert_eq!(first.confidence, TextColourConfidence::None);
                    prop_assert_eq!(first.score, 0.0);
                    prop_assert_eq!(first.runner_up, 0.0);
                }
                Some(_) => {
                    prop_assert!(first.confidence != TextColourConfidence::None);
                    prop_assert!(first.score.is_finite());
                    prop_assert!(first.runner_up.is_finite());
                    match first.confidence {
                        TextColourConfidence::High => {
                            prop_assert!(first.score >= TEXT_COLOUR_HIGH_SCORE);
                            prop_assert!(first.score >= TEXT_COLOUR_HIGH_MARGIN * first.runner_up);
                        }
                        TextColourConfidence::Low => {
                            prop_assert!(
                                first.score < TEXT_COLOUR_HIGH_SCORE
                                    || first.score < TEXT_COLOUR_HIGH_MARGIN * first.runner_up
                            );
                        }
                        TextColourConfidence::None => unreachable!(),
                    }
                }
            }
        }

        #[test]
        fn area_validation_matches_the_frame_bounds(
            x in any::<u32>(),
            y in any::<u32>(),
            width in any::<u32>(),
            height in any::<u32>(),
        ) {
            let frame_width = 10;
            let frame_height = 10;
            let buffer = vec![255; (frame_width * frame_height * 4) as usize];
            let frame = Frame::new(frame_width, frame_height, &buffer, 0.0)
                .expect("valid frame");
            let area = AreaBox { x, y, width, height };
            let result = estimate_text_colour(&frame, area);

            if width == 0 || height == 0 {
                prop_assert_eq!(result, Err(TextColourError::EmptyArea));
            } else if u64::from(x) + u64::from(width) > u64::from(frame_width)
                || u64::from(y) + u64::from(height) > u64::from(frame_height)
            {
                let outside = matches!(result, Err(TextColourError::AreaOutsideFrame { .. }));
                prop_assert!(outside);
            } else {
                prop_assert!(result.is_ok());
            }
        }
    }
}
