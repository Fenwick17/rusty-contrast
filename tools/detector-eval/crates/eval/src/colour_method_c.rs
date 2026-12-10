//! Dev-only Method C experiment: ring-median and blend removal
//! (pre-registered 2026-12-10).
//!
//! This module is evaluation-only. It does not change `framecheck-core` or the
//! web app. The method, the constants and the success rule are written down in
//! `docs/DETECTOR-EVAL.md` before it was run; nothing here is tuned against the
//! corpus.
//!
//! Method C keeps Method A's candidates, scores and stroke test, then removes
//! background-like candidates and likely blends before ranking. The stroke test
//! is the shared copy of `framecheck_core::detect::region_has_accepted_line`.

use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, Rgb8, TEXT_COLOUR_TOLERANCE};

use crate::colour_estimate::{self, Confidence, Estimate, HIGH_MARGIN, HIGH_SCORE};
use crate::colour_method_b::{median_colour, region_has_accepted_line};

/// Remove a candidate within this many units per channel of the ring median.
pub const METHOD_C_RING_MEDIAN_TOLERANCE: u8 = 24;

/// Remove a candidate within this distance of the background-to-text line.
pub const METHOD_C_BLEND_DISTANCE: f64 = 12.0;

/// One valid candidate before removal.
#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub colour: Rgb8,
    pub score: f64,
}

/// One candidate's removal decision, for the diagnostic.
#[derive(Debug, Clone, Copy)]
pub struct Removal {
    pub colour: Rgb8,
    pub score: f64,
    pub background_like: bool,
    pub blend: bool,
}

/// The result of Method C on one box.
#[derive(Debug, Clone)]
pub struct MethodCEstimate {
    pub estimate: Estimate,
    pub ring_median: Rgb8,
    pub candidates: Vec<Removal>,
}

/// Run the pre-registered Method C on one box.
#[must_use]
pub fn method_c(frame: &Frame, area: AreaBox) -> MethodCEstimate {
    let pixels = colour_estimate::box_pixels(frame, area);
    let ring = colour_estimate::ring_pixels(frame, area);
    let ring_median = median_colour(&ring)
        .or_else(|| median_colour(&pixels))
        .unwrap_or(Rgb8::BLACK);

    // Candidates, scores and stroke test exactly as Method A.
    let mut valid: Vec<Candidate> = Vec::new();
    for colour in colour_estimate::candidates(&pixels) {
        if !region_has_accepted_line(frame, area, colour, TEXT_COLOUR_TOLERANCE) {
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
    // Same order as Method A: highest score first, ties by packed colour.
    valid.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| pack(a.colour).cmp(&pack(b.colour)))
    });

    // Removal before ranking. Background-like candidates go first; the blend
    // pass then compares each remaining candidate against the stronger
    // candidates already kept.
    let mut removals: Vec<Removal> = valid
        .iter()
        .map(|candidate| Removal {
            colour: candidate.colour,
            score: candidate.score,
            background_like: within_channel(
                candidate.colour,
                ring_median,
                METHOD_C_RING_MEDIAN_TOLERANCE,
            ),
            blend: false,
        })
        .collect();

    let mut kept: Vec<Candidate> = Vec::new();
    for (index, candidate) in valid.iter().enumerate() {
        if removals[index].background_like {
            continue;
        }
        let is_blend = kept.iter().any(|stronger| {
            distance_to_segment(candidate.colour, ring_median, stronger.colour)
                <= METHOD_C_BLEND_DISTANCE
        });
        if is_blend {
            removals[index].blend = true;
            continue;
        }
        kept.push(*candidate);
    }

    let estimate = match kept.as_slice() {
        [] => Estimate {
            colour: None,
            confidence: Confidence::None,
            score: 0.0,
            runner_up: 0.0,
        },
        [best, rest @ ..] => {
            let runner_up = rest.first().map_or(0.0, |candidate| candidate.score);
            Estimate {
                colour: Some(best.colour),
                confidence: confidence_for(best.score, runner_up),
                score: best.score,
                runner_up,
            }
        }
    };

    MethodCEstimate {
        estimate,
        ring_median,
        candidates: removals,
    }
}

fn confidence_for(score: f64, runner_up: f64) -> Confidence {
    if score >= HIGH_SCORE && score >= HIGH_MARGIN * runner_up {
        Confidence::High
    } else {
        Confidence::Low
    }
}

fn count_matches(pixels: &[[u8; 3]], colour: Rgb8) -> usize {
    pixels
        .iter()
        .filter(|pixel| {
            pixel[0].abs_diff(colour.r) <= TEXT_COLOUR_TOLERANCE
                && pixel[1].abs_diff(colour.g) <= TEXT_COLOUR_TOLERANCE
                && pixel[2].abs_diff(colour.b) <= TEXT_COLOUR_TOLERANCE
        })
        .count()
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
        return colour_estimate::distance(point, start);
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

const fn pack(colour: Rgb8) -> u32 {
    (colour.r as u32) * 0x1_0000 + (colour.g as u32) * 0x100 + colour.b as u32
}
