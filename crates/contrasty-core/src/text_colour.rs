//! Estimate the text colour inside a detected box (Slice 5c.2-3a, Method C in
//! Slice 5c.2-5a).
//!
//! This is the pre-registered Method C (ring-median and blend removal) from
//! `docs/DECISIONS.md`. It keeps Method A's candidates, scores and stroke test,
//! then removes background-like candidates and likely blends before ranking.
//! It is pure and deterministic: the same frame and area always produce the
//! same estimate. It reuses the flat-graphic detector's component and
//! fill-ratio tests, so a candidate colour is only considered text when it
//! forms at least one accepted text line inside the box.
//!
//! The estimator never guesses when it is unsure. A box with no remaining
//! candidate returns no colour and [`TextColourConfidence::None`]; a close
//! race between two remaining candidates is [`TextColourConfidence::Low`]. The
//! caller decides whether to show a colour.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::color::Rgb8;
use crate::detect::{region_has_accepted_line, within};
use crate::flat::{ANGLES, DEFAULT_TEXT_TOLERANCE};
use crate::frame::Frame;
use crate::report::AreaBox;
use crate::rotated::{Picture, Upright};
use crate::text_finder::TextColours;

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

/// Remove a candidate within this many units per channel of the ring median.
pub const TEXT_COLOUR_RING_MEDIAN_TOLERANCE: u8 = 24;

/// Remove a candidate within this Euclidean RGB distance of the line from the
/// ring median to a stronger remaining candidate.
pub const TEXT_COLOUR_BLEND_DISTANCE: f64 = 12.0;

/// How much a text-colour estimate can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum TextColourConfidence {
    /// The best candidate clears both the score floor and the margin.
    High,
    /// A candidate is valid, but the score or margin is too small.
    Low,
    /// No candidate remained after the stroke test and removals.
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

/// Why an estimate is less certain than the text it comes from suggests.
///
/// It is about the estimate and never part of a check or a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EstimateReason {
    /// The strokes are so thin that blur may have changed all of their pixels.
    VeryThinText,
}

impl EstimateReason {
    /// The code used in JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VeryThinText => "very_thin_text",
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
    /// The area's angle is not a number of degrees from -180 to 180.
    #[error("text colour area angle must be a number of degrees from -180 to 180")]
    InvalidAngle,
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

/// One candidate that survived Method C's removals.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct TextColourCandidate {
    /// The candidate colour.
    pub colour: Rgb8,
    /// The candidate's `inside share - ring share`. It is 0 for the colours of
    /// [`EstimateReason::VeryThinText`], which are not scored.
    pub score: f64,
}

/// The estimated text colour and the evidence behind it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TextColourEstimate {
    /// The estimated fill colour, or `None` when no candidate remained.
    pub colour: Option<Rgb8>,
    /// How much the estimate can be trusted.
    pub confidence: TextColourConfidence,
    /// The best candidate's `inside share - ring share`.
    pub score: f64,
    /// The second-best remaining candidate's score, or `0` when there is none.
    pub runner_up: f64,
    /// Up to two highest-scoring candidates that survived the removals, in
    /// descending score order. Ties are broken by colour value, ascending.
    /// Empty when no candidate remained. For [`EstimateReason::VeryThinText`]
    /// they are the strongest and the commonest colour of the text instead.
    pub candidates: Vec<TextColourCandidate>,
    /// Why a clear answer was lowered to [`TextColourConfidence::Low`].
    pub reason: Option<EstimateReason>,
    /// Two colours that describe the text, when it was found and is not one
    /// colour. Only [`crate::estimate_area_colour`] gives them.
    pub text_colours: Option<TextColours>,
}

impl TextColourEstimate {
    const fn none() -> Self {
        Self {
            colour: None,
            confidence: TextColourConfidence::None,
            score: 0.0,
            runner_up: 0.0,
            candidates: Vec::new(),
            reason: None,
            text_colours: None,
        }
    }
}

/// Estimate the text colour inside `area`.
///
/// Candidates are the top [`TEXT_COLOUR_MAX_CANDIDATES`] colours on the grid
/// defined by [`TEXT_COLOUR_BUCKET_BITS`]. A candidate is valid only
/// when its mask, inside `area`, passes the same component and fill-ratio
/// tests as [`crate::detect::propose_text_areas`]. Valid candidates are scored
/// by their inside share minus their share in the ring around the box, then
/// two removals are applied before ranking:
///
/// 1. A candidate whose red, green and blue channels are each within
///    [`TEXT_COLOUR_RING_MEDIAN_TOLERANCE`] of the ring median is removed as
///    background-like.
/// 2. In descending score order, a candidate within
///    [`TEXT_COLOUR_BLEND_DISTANCE`] of the line segment between the ring
///    median and a stronger remaining candidate is removed as a blend.
///
/// The remaining candidates are ranked by their score. The best candidate is
/// [`TextColourConfidence::High`] when its score is at least
/// [`TEXT_COLOUR_HIGH_SCORE`] and at least [`TEXT_COLOUR_HIGH_MARGIN`] times
/// the runner-up, otherwise [`TextColourConfidence::Low`]. With no remaining
/// candidate the result has no colour and [`TextColourConfidence::None`].
///
/// The result also carries up to two of the remaining candidates in
/// [`TextColourEstimate::candidates`], in descending score order, so a caller
/// can offer the top two as suggestions when the estimate is uncertain.
///
/// A turned area is read from its upright copy (`docs/ROTATION-DESIGN.md`):
/// the box, the ring round it in its own frame and the stroke test all use the
/// copy, and pixels from outside the image are left out of each. The stroke
/// test's height limit is still relative to the image's height.
///
/// # Errors
///
/// Returns [`TextColourError::EmptyArea`] when `area` has zero width or height,
/// and [`TextColourError::AreaOutsideFrame`] when `area`, before it is turned,
/// is not fully inside the frame.
pub fn estimate_text_colour(
    frame: &Frame,
    area: AreaBox,
) -> Result<TextColourEstimate, TextColourError> {
    validate_area(frame, area)?;
    if area.angle == 0.0 {
        return Ok(estimate_in(frame, frame.height(), area));
    }
    let upright = Upright::new(frame, area);
    Ok(estimate_in(&upright, frame.height(), upright.area))
}

/// [`estimate_text_colour`] for an upright box inside `picture`.
fn estimate_in(picture: &impl Picture, image_height: u32, area: AreaBox) -> TextColourEstimate {
    let pixels = box_pixels(picture, area);
    debug_assert!(
        !pixels.is_empty(),
        "a validated area has at least one pixel in the image"
    );
    let ring = ring_pixels(picture, area);
    let ring_median = median_colour(&ring)
        .or_else(|| median_colour(&pixels))
        .unwrap_or(Rgb8::BLACK);

    let mut valid: Vec<Candidate> = Vec::new();
    for colour in candidate_colours(&pixels) {
        if !region_has_accepted_line(picture, image_height, area, colour, TEXT_COLOUR_TOLERANCE) {
            continue;
        }
        let inside = count_matches(&pixels, colour) as f64 / pixels.len() as f64;
        let ring_share = if ring.is_empty() {
            0.0
        } else {
            count_matches(&ring, colour) as f64 / ring.len() as f64
        };
        valid.push(Candidate {
            colour,
            score: inside - ring_share,
        });
    }

    // Highest score first; an exact tie keeps the lower packed colour so the
    // result does not depend on iteration order.
    valid.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| pack(a.colour).cmp(&pack(b.colour)))
    });

    // Removal before ranking. Background-like candidates go first; the blend
    // pass then compares each remaining candidate against the stronger
    // candidates already kept.
    let mut kept: Vec<Candidate> = Vec::new();
    for candidate in &valid {
        if within_channel(
            candidate.colour,
            ring_median,
            TEXT_COLOUR_RING_MEDIAN_TOLERANCE,
        ) {
            continue;
        }
        let is_blend = kept.iter().any(|stronger| {
            distance_to_segment(candidate.colour, ring_median, stronger.colour)
                <= TEXT_COLOUR_BLEND_DISTANCE
        });
        if is_blend {
            continue;
        }
        kept.push(*candidate);
    }

    let candidates = kept
        .iter()
        .take(2)
        .map(|candidate| TextColourCandidate {
            colour: candidate.colour,
            score: candidate.score,
        })
        .collect();

    match kept.as_slice() {
        [] => TextColourEstimate::none(),
        [best, rest @ ..] => {
            let runner_up = rest.first().map_or(0.0, |candidate| candidate.score);
            TextColourEstimate {
                colour: Some(best.colour),
                confidence: confidence_for(best.score, runner_up),
                score: best.score,
                runner_up,
                candidates,
                reason: None,
                text_colours: None,
            }
        }
    }
}

/// One valid candidate before removal.
#[derive(Clone, Copy)]
struct Candidate {
    colour: Rgb8,
    score: f64,
}

fn validate_area(frame: &Frame, area: AreaBox) -> Result<(), TextColourError> {
    if area.width == 0 || area.height == 0 {
        return Err(TextColourError::EmptyArea);
    }
    if !ANGLES.contains(&area.angle) {
        return Err(TextColourError::InvalidAngle);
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

/// The pixels of the box that are in the image.
fn box_pixels(picture: &impl Picture, area: AreaBox) -> Vec<[u8; 3]> {
    let mut pixels = Vec::with_capacity(area.width as usize * area.height as usize);
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            pixels.extend(picture.at(x, y));
        }
    }
    pixels
}

/// How far the ring reaches out from the box.
fn ring_padding(area: AreaBox) -> u32 {
    ((TEXT_COLOUR_RING_FRACTION * f64::from(area.height)).round() as u32).max(TEXT_COLOUR_RING_MIN)
}

/// The pixels round the box that are in the image.
fn ring_pixels(picture: &impl Picture, area: AreaBox) -> Vec<[u8; 3]> {
    let pad = ring_padding(area);
    let left = area.x.saturating_sub(pad);
    let top = area.y.saturating_sub(pad);
    let right = (u64::from(area.x) + u64::from(area.width) + u64::from(pad))
        .min(u64::from(picture.width())) as u32;
    let bottom = (u64::from(area.y) + u64::from(area.height) + u64::from(pad))
        .min(u64::from(picture.height())) as u32;
    let box_right = area.x + area.width;
    let box_bottom = area.y + area.height;

    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            let in_box = x >= area.x && x < box_right && y >= area.y && y < box_bottom;
            if in_box {
                continue;
            }
            pixels.extend(picture.at(x, y));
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

/// The per-channel median of `pixels`, or `None` when there are no pixels.
///
/// For an even count the median is the average of the two middle values,
/// rounded half up.
fn median_colour(pixels: &[[u8; 3]]) -> Option<Rgb8> {
    if pixels.is_empty() {
        return None;
    }
    let mut red: Vec<u8> = pixels.iter().map(|pixel| pixel[0]).collect();
    let mut green: Vec<u8> = pixels.iter().map(|pixel| pixel[1]).collect();
    let mut blue: Vec<u8> = pixels.iter().map(|pixel| pixel[2]).collect();
    Some(Rgb8::new(
        median(&mut red),
        median(&mut green),
        median(&mut blue),
    ))
}

fn median(values: &mut [u8]) -> u8 {
    values.sort_unstable();
    let length = values.len();
    if length % 2 == 1 {
        values[length / 2]
    } else {
        let low = u16::from(values[length / 2 - 1]);
        let high = u16::from(values[length / 2]);
        (low + high).div_ceil(2) as u8
    }
}

fn within_channel(a: Rgb8, b: Rgb8, tolerance: u8) -> bool {
    a.r.abs_diff(b.r) <= tolerance
        && a.g.abs_diff(b.g) <= tolerance
        && a.b.abs_diff(b.b) <= tolerance
}

/// Euclidean RGB distance from `point` to the segment `start`-`end`.
fn distance_to_segment(point: Rgb8, start: Rgb8, end: Rgb8) -> f64 {
    let vx = f64::from(end.r) - f64::from(start.r);
    let vy = f64::from(end.g) - f64::from(start.g);
    let vz = f64::from(end.b) - f64::from(start.b);
    let length_squared = vx * vx + vy * vy + vz * vz;
    if length_squared == 0.0 {
        return distance(point, start);
    }
    let px = f64::from(point.r) - f64::from(start.r);
    let py = f64::from(point.g) - f64::from(start.g);
    let pz = f64::from(point.b) - f64::from(start.b);
    let t = ((px * vx + py * vy + pz * vz) / length_squared).clamp(0.0, 1.0);
    let cx = f64::from(start.r) + t * vx;
    let cy = f64::from(start.g) + t * vy;
    let cz = f64::from(start.b) + t * vz;
    let dx = f64::from(point.r) - cx;
    let dy = f64::from(point.g) - cy;
    let dz = f64::from(point.b) - cz;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn distance(a: Rgb8, b: Rgb8) -> f64 {
    let dr = i32::from(a.r) - i32::from(b.r);
    let dg = i32::from(a.g) - i32::from(b.g);
    let db = i32::from(a.b) - i32::from(b.b);
    f64::from((dr * dr + dg * dg + db * db) as u32).sqrt()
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
        let frame = Frame::new(width, height, buffer).expect("valid frame");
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
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!((result.score - 0.5).abs() < 1e-12, "score {}", result.score);
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn a_turned_box_limits_letter_height_by_the_image_not_the_copy() {
        // Design section 5, "Height cap". A 60 x 100 white image with two black
        // bars, x 15 to 34 and y 37 to 40 and 49 to 52. The box x=10 y=40 w=30
        // h=20 turned 90 degrees has its centre at (25, 50), and its upright
        // copy's pixel (i, j) of the box is image pixel (34 - j, 35 + i). So
        // in the copy the bars are two 4 x 20 glyphs in columns 2 to 5 and 14
        // to 17, 8 apart, the full height of the box.
        //
        // Each is 20 high. The limit is 60% of the image's height, 60, so they
        // make a line: 160 black of the 320 pixels round them, a fill of 0.5.
        // The ring is 6 out (0.3 x 20) and reads image rows 29 to 34 and 65 to
        // 70 and columns 9 to 14 and 35 to 40, all white. Black is the only
        // candidate, with a score of 160 / 600 and no runner-up: High.
        let white = Rgb8::WHITE;
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            60,
            100,
            white,
            &[(15, 37, 20, 4, black), (15, 49, 20, 4, black)],
        );
        let area = AreaBox {
            x: 10,
            y: 40,
            width: 30,
            height: 20,
            angle: 90.0,
        };
        let result = estimate(&buffer, 60, 100, area);
        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        let expected = 160.0 / 600.0;
        assert!(
            (result.score - expected).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert_eq!(result.runner_up, 0.0);

        // A copy just big enough for the box and its ring is 20 + 2 x 6 = 32
        // high, and 60% of that is 19, so its height would reject both glyphs
        // and leave no colour.
        let frame = Frame::new(60, 100, &buffer).expect("valid frame");
        let upright = Upright::new(&frame, area);
        let copy_height = estimate_in(&upright, 32, upright.area);
        assert_eq!(copy_height.colour, None);
    }

    #[test]
    fn an_angle_must_be_degrees_from_minus_180_to_180() {
        let buffer = frame_with(20, 20, Rgb8::WHITE, &[]);
        let frame = Frame::new(20, 20, &buffer).expect("valid frame");
        let area = |angle| AreaBox {
            x: 5,
            y: 5,
            width: 4,
            height: 4,
            angle,
        };
        for angle in [-180.0, 45.0, 180.0] {
            assert!(estimate_text_colour(&frame, area(angle)).is_ok(), "{angle}");
        }
        for angle in [-180.5, 181.0, f64::NEG_INFINITY, f64::NAN] {
            assert_eq!(
                estimate_text_colour(&frame, area(angle)),
                Err(TextColourError::InvalidAngle),
                "{angle}"
            );
        }
    }

    #[test]
    fn a_turned_box_reads_only_the_pixels_in_the_image() {
        // The 3 x 22 box at (10, 0) turned 90 degrees, in a 20 x 11 image. In
        // its upright copy, pixel (i, j) of the box is image pixel
        // (22 - j, 10 + i), which is in the image for i from -10 to 0 and j
        // from 3 to 22. The box has 19 of them (i = 0, j = 3 to 21). The ring
        // is 7 out (0.3 x 22, rounded), so it reaches i = -7 to 9 and j = -7 to
        // 28: 8 x 20 = 160 in the image, less the box's 19, is 141.
        let buffer = frame_with(20, 11, Rgb8::WHITE, &[]);
        let frame = Frame::new(20, 11, &buffer).expect("valid frame");
        let area = AreaBox {
            x: 10,
            y: 0,
            width: 3,
            height: 22,
            angle: 90.0,
        };
        let upright = Upright::new(&frame, area);
        assert_eq!(box_pixels(&upright, upright.area).len(), 19);
        assert_eq!(ring_pixels(&upright, upright.area).len(), 141);
    }

    #[test]
    fn two_close_candidates_are_low_confidence() {
        // 60x40 white. The box is 40x30 = 1200 pixels and holds two rows of
        // two glyphs: black at y 8 and red at y 22. Each colour has 96 pixels,
        // so each inside share is 96 / 1200 = 0.08. The ring is white, so both
        // scores are 0.08. Neither colour is within 24 of the white ring median
        // and red is far from the white-to-black line, so Method C removes
        // neither. The margin is 1x, below the 2x high threshold, and the tie
        // goes to the lower packed colour, black.
        let white = Rgb8::WHITE;
        let black = Rgb8::BLACK;
        let red = Rgb8::new(255, 0, 0);
        let buffer = frame_with(
            60,
            40,
            white,
            &[
                (12, 8, 4, 12, black),
                (24, 8, 4, 12, black),
                (12, 22, 4, 12, red),
                (24, 22, 4, 12, red),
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
                angle: 0.0,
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
    fn a_background_like_candidate_is_removed() {
        // The frame background is the ring colour 100. The box background is
        // 80 and the glyphs are 120 and black. The ring median is 100. The 120
        // candidate is within 24 per channel of it, so it is removed as
        // background-like; black is not, so it is kept and wins.
        let ring = Rgb8::new(100, 100, 100);
        let box_background = Rgb8::new(80, 80, 80);
        let near = Rgb8::new(120, 120, 120);
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            60,
            40,
            ring,
            &[
                (10, 14, 4, 12, near),
                (22, 14, 4, 12, near),
                (34, 14, 4, 12, black),
                (46, 14, 4, 12, black),
                (10, 10, 44, 20, box_background),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 44,
                height: 20,
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!(
            (result.score - 96.0 / 880.0).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn a_blend_candidate_is_removed() {
        // 60x40 white. The box is 40x30 = 1200 pixels and holds two rows of
        // two glyphs: black at y 8 and grey 0x40 at y 22. Each colour has 96
        // pixels, so each score is 0.08. Grey lies on the line from the white
        // ring median to black, so it is removed as a blend. Black remains and
        // is High because its runner-up is now 0.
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
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!(
            (result.score - 0.08).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn a_distinct_candidate_is_kept() {
        // The ring median is 100 and the only valid candidate is 200. It is
        // neither within 24 of the ring median nor a blend, so it is kept.
        let ring = Rgb8::new(100, 100, 100);
        let box_background = Rgb8::new(80, 80, 80);
        let distinct = Rgb8::new(200, 200, 200);
        let buffer = frame_with(
            60,
            40,
            ring,
            &[
                (10, 14, 4, 12, distinct),
                (22, 14, 4, 12, distinct),
                (10, 10, 44, 20, box_background),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 44,
                height: 20,
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(distinct));
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert!(
            (result.score - 96.0 / 880.0).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert_eq!(result.runner_up, 0.0);
    }

    #[test]
    fn nothing_is_removed_when_ring_and_candidates_differ() {
        // The ring median is 100 and the two valid candidates are 50 and 200.
        // Both are far from the ring median and neither lies on the line from
        // 100 to the other, so both remain. The tie goes to the lower packed
        // colour, 50, and the equal runner-up makes the answer Low.
        let ring = Rgb8::new(100, 100, 100);
        let box_background = Rgb8::new(80, 80, 80);
        let low = Rgb8::new(50, 50, 50);
        let high = Rgb8::new(200, 200, 200);
        let buffer = frame_with(
            60,
            40,
            ring,
            &[
                (10, 14, 4, 12, low),
                (22, 14, 4, 12, low),
                (34, 14, 4, 12, high),
                (46, 14, 4, 12, high),
                (10, 10, 44, 20, box_background),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 44,
                height: 20,
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(low));
        assert_eq!(result.confidence, TextColourConfidence::Low);
        assert!(
            (result.score - 96.0 / 880.0).abs() < 1e-12,
            "score {}",
            result.score
        );
        assert!(
            (result.runner_up - 96.0 / 880.0).abs() < 1e-12,
            "runner-up {}",
            result.runner_up
        );
    }

    #[test]
    fn two_stroke_candidates_are_returned_in_score_order() {
        // The ring median is 100 and the box background is 80. Black has two
        // 4x12 glyphs (96 pixels) and red has two 4x6 glyphs (48 pixels), so
        // their scores are 96/880 and 48/880. Neither is background-like or a
        // blend, so both survive and are returned highest score first.
        let ring = Rgb8::new(100, 100, 100);
        let box_background = Rgb8::new(80, 80, 80);
        let black = Rgb8::BLACK;
        let red = Rgb8::new(200, 0, 0);
        let buffer = frame_with(
            60,
            40,
            ring,
            &[
                (12, 14, 4, 12, black),
                (24, 14, 4, 12, black),
                (32, 14, 4, 6, red),
                (44, 14, 4, 6, red),
                (10, 10, 44, 20, box_background),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 44,
                height: 20,
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(black));
        // 96/880 is exactly twice 48/880, so the margin rule makes it High.
        assert_eq!(result.confidence, TextColourConfidence::High);
        assert_eq!(result.candidates.len(), 2);
        assert_eq!(result.candidates[0].colour, black);
        assert!(
            (result.candidates[0].score - 96.0 / 880.0).abs() < 1e-12,
            "first score {}",
            result.candidates[0].score
        );
        assert_eq!(result.candidates[1].colour, red);
        assert!(
            (result.candidates[1].score - 48.0 / 880.0).abs() < 1e-12,
            "second score {}",
            result.candidates[1].score
        );
    }

    #[test]
    fn a_removed_background_candidate_is_not_returned() {
        // The 120 candidate is within 24 per channel of the 100 ring median,
        // so Method C removes it. Only black survives and is returned.
        let ring = Rgb8::new(100, 100, 100);
        let box_background = Rgb8::new(80, 80, 80);
        let near = Rgb8::new(120, 120, 120);
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            60,
            40,
            ring,
            &[
                (10, 14, 4, 12, near),
                (22, 14, 4, 12, near),
                (34, 14, 4, 12, black),
                (46, 14, 4, 12, black),
                (10, 10, 44, 20, box_background),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 44,
                height: 20,
                angle: 0.0,
            },
        );

        assert_eq!(result.colour, Some(black));
        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.candidates[0].colour, black);
    }

    #[test]
    fn a_single_candidate_is_returned_once() {
        // The white gap inside the box is one component, so white is not a
        // valid text line; black is the only candidate.
        let black = Rgb8::BLACK;
        let buffer = frame_with(
            40,
            40,
            Rgb8::WHITE,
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
                angle: 0.0,
            },
        );

        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.candidates[0].colour, black);
        assert!((result.candidates[0].score - 0.5).abs() < 1e-12);
    }

    #[test]
    fn no_candidate_returns_an_empty_list() {
        // The only candidate is the background, and its mask is one component.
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
                angle: 0.0,
            },
        );

        assert_eq!(result.confidence, TextColourConfidence::None);
        assert!(result.candidates.is_empty());
    }

    #[test]
    fn a_tie_is_ordered_by_colour() {
        // The two candidates have equal scores. The lower packed colour, 50,
        // comes first, so the order does not depend on iteration order.
        let ring = Rgb8::new(100, 100, 100);
        let box_background = Rgb8::new(80, 80, 80);
        let low = Rgb8::new(50, 50, 50);
        let high = Rgb8::new(200, 200, 200);
        let buffer = frame_with(
            60,
            40,
            ring,
            &[
                (10, 14, 4, 12, low),
                (22, 14, 4, 12, low),
                (34, 14, 4, 12, high),
                (46, 14, 4, 12, high),
                (10, 10, 44, 20, box_background),
            ],
        );
        let result = estimate(
            &buffer,
            60,
            40,
            AreaBox {
                x: 10,
                y: 10,
                width: 44,
                height: 20,
                angle: 0.0,
            },
        );

        assert_eq!(result.candidates.len(), 2);
        assert_eq!(result.candidates[0].colour, low);
        assert_eq!(result.candidates[1].colour, high);
        assert!(
            (result.candidates[0].score - result.candidates[1].score).abs() < 1e-12,
            "the scores must tie"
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
                angle: 0.0,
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
                angle: 0.0,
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
                angle: 0.0,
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
                angle: 0.0,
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
                angle: 0.0,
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
                angle: 0.0,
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
    fn median_is_hand_computed() {
        // Odd lengths take the middle value. The length-3 case distinguishes
        // the odd branch from the even branch, and the length-5 case
        // distinguishes the middle index from the remainder.
        assert_eq!(median(&mut [7]), 7);
        assert_eq!(median(&mut [1, 100, 101]), 100);
        assert_eq!(median(&mut [1, 2, 100, 101, 102]), 100);
        // Even lengths average the two middle values, rounded half up.
        assert_eq!(median(&mut [1, 2]), 2);
        assert_eq!(median(&mut [1, 2, 3, 4]), 3);
        assert_eq!(median(&mut [1, 2, 100, 101]), 51);
    }

    #[test]
    fn within_channel_is_hand_computed() {
        // All three channels must be within tolerance; a single channel over
        // the tolerance is enough to reject the colour.
        assert!(within_channel(
            Rgb8::new(10, 20, 30),
            Rgb8::new(34, 44, 54),
            24
        ));
        assert!(!within_channel(
            Rgb8::new(10, 20, 30),
            Rgb8::new(34, 45, 54),
            24
        ));
    }

    #[test]
    fn distance_is_hand_computed() {
        // (4, 5, 1) - (1, 1, 1) = (3, 4, 0), whose length is 5.
        assert!((distance(Rgb8::new(4, 5, 1), Rgb8::new(1, 1, 1)) - 5.0).abs() < 1e-12);
        // (4, 5, 6) - (1, 1, 1) = (3, 4, 5), whose squared length is 50.
        assert!(
            (distance(Rgb8::new(4, 5, 6), Rgb8::new(1, 1, 1)) - (50.0_f64).sqrt()).abs() < 1e-12
        );
        assert_eq!(distance(Rgb8::new(1, 2, 3), Rgb8::new(1, 2, 3)), 0.0);
    }

    #[test]
    fn distance_to_segment_is_hand_computed() {
        // The midpoint of a 3D segment is on the segment.
        assert!(
            distance_to_segment(
                Rgb8::new(12, 22, 32),
                Rgb8::new(10, 20, 30),
                Rgb8::new(14, 24, 34),
            )
            .abs()
                < 1e-12
        );
        // A point beyond either end is clamped to that end.
        assert!(
            (distance_to_segment(Rgb8::new(20, 0, 0), Rgb8::new(0, 0, 0), Rgb8::new(10, 0, 0),)
                - 10.0)
                .abs()
                < 1e-12
        );
        assert!(
            (distance_to_segment(Rgb8::new(0, 0, 0), Rgb8::new(10, 0, 0), Rgb8::new(20, 0, 0),)
                - 10.0)
                .abs()
                < 1e-12
        );
        // A perpendicular point is its distance from the line.
        assert!(
            (distance_to_segment(Rgb8::new(5, 3, 0), Rgb8::new(0, 0, 0), Rgb8::new(10, 0, 0),)
                - 3.0)
                .abs()
                < 1e-12
        );
        // A point off the line in two axes has a non-zero blue difference.
        assert!(
            (distance_to_segment(Rgb8::new(5, 3, 4), Rgb8::new(0, 0, 0), Rgb8::new(10, 0, 0),)
                - 5.0)
                .abs()
                < 1e-12
        );
        // A zero-length segment falls back to the point distance.
        assert!(
            (distance_to_segment(Rgb8::new(4, 5, 1), Rgb8::new(1, 1, 1), Rgb8::new(1, 1, 1),)
                - 5.0)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn confidence_labels_are_stable() {
        assert_eq!(TextColourConfidence::High.label(), "high");
        assert_eq!(TextColourConfidence::Low.label(), "low");
        assert_eq!(TextColourConfidence::None.label(), "none");
    }

    #[test]
    fn the_estimate_reason_code_is_stable() {
        // The code the page looks for, from `docs/THIN-FIX-DESIGN.md`.
        assert_eq!(EstimateReason::VeryThinText.label(), "very_thin_text");
    }

    #[test]
    fn ring_padding_uses_the_box_height() {
        // 200x200 white frame, area (50, 50, 20, 100). The pad is
        // max(4, round(0.3 * 100)) = 30, so the ring is x 20..100, y 20..180
        // minus the 20x100 box: 80 * 160 - 2000 = 10,800 pixels.
        let buffer = frame_with(200, 200, Rgb8::WHITE, &[]);
        let frame = Frame::new(200, 200, &buffer).expect("valid frame");
        let area = AreaBox {
            x: 50,
            y: 50,
            width: 20,
            height: 100,
            angle: 0.0,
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
        let frame = Frame::new(10, 10, &buffer).expect("valid frame");

        for area in [
            AreaBox {
                x: 0,
                y: 0,
                width: 0,
                height: 1,
                angle: 0.0,
            },
            AreaBox {
                x: 0,
                y: 0,
                width: 1,
                height: 0,
                angle: 0.0,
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
        let frame = Frame::new(10, 10, &buffer).expect("valid frame");

        let area = AreaBox {
            x: 5,
            y: 5,
            width: 6,
            height: 1,
            angle: 0.0,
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
            angle: 0.0,
        };
        assert!(matches!(
            estimate_text_colour(&frame, area),
            Err(TextColourError::AreaOutsideFrame { .. })
        ));
    }

    #[test]
    fn an_area_touching_the_right_and_bottom_edges_is_allowed() {
        let buffer = frame_with(10, 10, Rgb8::WHITE, &[]);
        let frame = Frame::new(10, 10, &buffer).expect("valid frame");
        let area = AreaBox {
            x: 5,
            y: 5,
            width: 5,
            height: 5,
            angle: 0.0,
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
            angle: 0.0,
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
            let frame = Frame::new(frame_width, frame_height, &buffer)
                .expect("valid frame");
            let area = AreaBox {
                x: x % frame_width,
                y: y % frame_height,
                width: (width % (frame_width - x % frame_width)) + 1,
                height: (height % (frame_height - y % frame_height)) + 1,
                angle: 0.0,
            };

            let first = estimate_text_colour(&frame, area).expect("area is inside");
            let second = estimate_text_colour(&frame, area).expect("area is inside");
            prop_assert_eq!(&first, &second);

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
            let frame = Frame::new(frame_width, frame_height, &buffer)
                .expect("valid frame");
            let area = AreaBox { x, y, width, height, angle: 0.0 };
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
