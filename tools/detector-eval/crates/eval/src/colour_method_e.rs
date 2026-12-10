//! Dev-only Method E experiment: Method C + D1 + D3' (pre-registered
//! 2026-12-10).
//!
//! This module is evaluation-only. It does not change `framecheck-core`, the
//! web app, or Methods A, B, C and D. The method, the constants and the success
//! rule are written down in `docs/DETECTOR-EVAL.md` before it was run; nothing
//! here is tuned against the corpus.
//!
//! Method E is Method C plus D1 (the ring clean-up registered for Method D) and
//! D3' (enclosure measured over the 2-to-4 pixel band instead of the first two
//! pixels). D2 is dropped.

use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, Rgb8, TEXT_COLOUR_TOLERANCE};

use crate::colour_estimate::{
    self, Confidence, Estimate, HIGH_MARGIN, HIGH_SCORE, RING_FRACTION, RING_MIN,
};
use crate::colour_method_b::{median_colour, region_has_accepted_line};
use crate::colour_method_c::{METHOD_C_BLEND_DISTANCE, METHOD_C_RING_MEDIAN_TOLERANCE};

/// Fraction of the D3' band outside `X` that must lie in `Y` for `X` to be
/// enclosed by `Y`.
pub const METHOD_E_ENCLOSURE_TAU: f64 = 0.8;

/// Inner Chebyshev distance of the D3' band, in pixels. The first pixel
/// outside the mask (distance 1) is skipped.
pub const METHOD_E_BAND_INNER: u32 = 2;

/// Outer Chebyshev distance of the D3' band, in pixels.
pub const METHOD_E_BAND_OUTER: u32 = 4;

/// Fraction of the D3' band outside an outline that must be "neither" for the
/// candidate to count as an outline.
pub const METHOD_E_OUTLINE_BACKGROUND_SHARE: f64 = 0.30;

/// Per-channel tolerance for the "neither" test. This is the pre-registered
/// 16, not the 12 used to build the masks.
pub const METHOD_E_NEITHER_TOLERANCE: u8 = 16;

/// Which additions are enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    pub d1: bool,
    pub d3_prime: bool,
}

impl Variant {
    /// D1 only.
    pub const D1: Self = Self {
        d1: true,
        d3_prime: false,
    };
    /// D3' only.
    pub const D3_PRIME: Self = Self {
        d1: false,
        d3_prime: true,
    };
    /// D1 + D3', the variant reported as Method E.
    pub const E: Self = Self {
        d1: true,
        d3_prime: true,
    };
}

/// One valid candidate before removal.
#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub colour: Rgb8,
    pub score: f64,
}

/// One candidate's removal decisions, for the diagnostic.
#[derive(Debug, Clone, Copy)]
pub struct CandidateDecision {
    pub colour: Rgb8,
    pub score: f64,
    pub background_like: bool,
    pub blend: bool,
    pub outline: bool,
}

/// The result of Method E on one box.
#[derive(Debug, Clone)]
pub struct MethodEEstimate {
    pub estimate: Estimate,
    pub ring_median: Rgb8,
    pub candidates: Vec<CandidateDecision>,
    pub removed_by_d3_prime: Vec<Rgb8>,
}

/// The enclosure diagnostic for one line. Explanation only.
#[derive(Debug, Clone, Copy)]
pub struct EnclosureDiagnostic {
    pub candidate: Rgb8,
    pub outline: Option<Rgb8>,
    pub enclosure_d3: f64,
    pub enclosure_d3_prime: f64,
    pub neither_d3_prime: f64,
}

/// Run the pre-registered Method E on one box.
#[must_use]
pub fn method_e(
    frame: &Frame,
    area: AreaBox,
    other_boxes: &[AreaBox],
    variant: Variant,
) -> MethodEEstimate {
    let pixels = colour_estimate::box_pixels(frame, area);
    let ring = if variant.d1 {
        ring_pixels_excluding(frame, area, other_boxes)
    } else {
        colour_estimate::ring_pixels(frame, area)
    };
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

    let mut decisions: Vec<CandidateDecision> = valid
        .iter()
        .map(|candidate| CandidateDecision {
            colour: candidate.colour,
            score: candidate.score,
            background_like: within_channel(
                candidate.colour,
                ring_median,
                METHOD_C_RING_MEDIAN_TOLERANCE,
            ),
            blend: false,
            outline: false,
        })
        .collect();

    // Method C's removals: background-like first, then blends.
    let mut kept: Vec<Candidate> = Vec::new();
    for (index, candidate) in valid.iter().enumerate() {
        if decisions[index].background_like {
            continue;
        }
        let is_blend = kept.iter().any(|stronger| {
            distance_to_segment(candidate.colour, ring_median, stronger.colour)
                <= METHOD_C_BLEND_DISTANCE
        });
        if is_blend {
            decisions[index].blend = true;
            continue;
        }
        kept.push(*candidate);
    }

    // D3': remove outline candidates from the kept list, then rank what remains.
    let mut removed_by_d3_prime = Vec::new();
    if variant.d3_prime {
        let outlines = outline_candidates_prime(frame, area, &kept);
        for (index, candidate) in valid.iter().enumerate() {
            if outlines.contains(&candidate.colour) {
                decisions[index].outline = true;
                removed_by_d3_prime.push(candidate.colour);
            }
        }
        kept.retain(|candidate| !outlines.contains(&candidate.colour));
    }

    MethodEEstimate {
        estimate: rank(&kept),
        ring_median,
        candidates: decisions,
        removed_by_d3_prime,
    }
}

/// The enclosure diagnostic for the truth-colour candidate among `kept`.
///
/// The truth-colour candidate is the kept colour closest to `truth`. The
/// reported outline is the other kept colour with the largest D3' enclosure of
/// that candidate. The diagnostic is explanation only.
#[must_use]
pub fn enclosure_diagnostic(
    frame: &Frame,
    area: AreaBox,
    kept: &[Rgb8],
    truth: Rgb8,
) -> Option<EnclosureDiagnostic> {
    if kept.is_empty() {
        return None;
    }
    let masks: Vec<Vec<bool>> = kept
        .iter()
        .map(|&colour| candidate_mask(frame, area, colour))
        .collect();
    let (candidate_index, candidate) = kept
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            colour_estimate::distance(**a, truth).total_cmp(&colour_estimate::distance(**b, truth))
        })
        .map(|(index, &colour)| (index, colour))?;
    let band_d3 = band(frame, &masks[candidate_index], 1, 2);
    let band_d3_prime = band(
        frame,
        &masks[candidate_index],
        METHOD_E_BAND_INNER,
        METHOD_E_BAND_OUTER,
    );
    let width = frame.width() as usize;

    let mut best: Option<(Rgb8, f64, f64, f64)> = None;
    for (outline_index, &outline) in kept.iter().enumerate() {
        if outline_index == candidate_index {
            continue;
        }
        let enclosure_d3 = fraction_in(&band_d3, &masks[outline_index]);
        let enclosure_d3_prime = fraction_in(&band_d3_prime, &masks[outline_index]);
        let outline_band = band(
            frame,
            &masks[outline_index],
            METHOD_E_BAND_INNER,
            METHOD_E_BAND_OUTER,
        );
        let neither_d3_prime = if outline_band.is_empty() {
            0.0
        } else {
            outline_band
                .iter()
                .filter(|&&index| {
                    let x = (index % width) as u32;
                    let y = (index / width) as u32;
                    let pixel = frame.pixel(x, y).expect("band is clipped to the frame");
                    !within(
                        pixel.r,
                        pixel.g,
                        pixel.b,
                        candidate,
                        METHOD_E_NEITHER_TOLERANCE,
                    ) && !within(
                        pixel.r,
                        pixel.g,
                        pixel.b,
                        outline,
                        METHOD_E_NEITHER_TOLERANCE,
                    )
                })
                .count() as f64
                / outline_band.len() as f64
        };
        if best.is_none_or(|(_, _, best_enclosure, _)| enclosure_d3_prime > best_enclosure) {
            best = Some((outline, enclosure_d3, enclosure_d3_prime, neither_d3_prime));
        }
    }

    Some(match best {
        Some((outline, enclosure_d3, enclosure_d3_prime, neither_d3_prime)) => {
            EnclosureDiagnostic {
                candidate,
                outline: Some(outline),
                enclosure_d3,
                enclosure_d3_prime,
                neither_d3_prime,
            }
        }
        None => EnclosureDiagnostic {
            candidate,
            outline: None,
            enclosure_d3: 0.0,
            enclosure_d3_prime: 0.0,
            neither_d3_prime: 0.0,
        },
    })
}

fn rank(kept: &[Candidate]) -> Estimate {
    match kept {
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
    }
}

fn confidence_for(score: f64, runner_up: f64) -> Confidence {
    if score >= HIGH_SCORE && score >= HIGH_MARGIN * runner_up {
        Confidence::High
    } else {
        Confidence::Low
    }
}

/// Build the ring as Method C does, then drop every pixel inside another
/// detected line box. If nothing is left, fall back to the uncleaned ring.
fn ring_pixels_excluding(frame: &Frame, area: AreaBox, other_boxes: &[AreaBox]) -> Vec<[u8; 3]> {
    let pad = ((RING_FRACTION * f64::from(area.height)).round() as u32).max(RING_MIN);
    let left = area.x.saturating_sub(pad);
    let top = area.y.saturating_sub(pad);
    let right = (area.x + area.width + pad).min(frame.width());
    let bottom = (area.y + area.height + pad).min(frame.height());
    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            let in_box =
                x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height;
            if in_box {
                continue;
            }
            let in_other = other_boxes.iter().any(|other| {
                x >= other.x
                    && x < other.x + other.width
                    && y >= other.y
                    && y < other.y + other.height
            });
            if in_other {
                continue;
            }
            let pixel = frame.pixel(x, y).expect("ring is clipped to the frame");
            pixels.push([pixel.r, pixel.g, pixel.b]);
        }
    }
    if pixels.is_empty() {
        colour_estimate::ring_pixels(frame, area)
    } else {
        pixels
    }
}

/// The candidate's mask: box pixels within `TEXT_COLOUR_TOLERANCE` of the
/// candidate colour.
fn candidate_mask(frame: &Frame, area: AreaBox, colour: Rgb8) -> Vec<bool> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let mut mask = vec![false; width * height];
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let pixel = frame.pixel(x, y).expect("area is inside the frame");
            if within(pixel.r, pixel.g, pixel.b, colour, TEXT_COLOUR_TOLERANCE) {
                mask[y as usize * width + x as usize] = true;
            }
        }
    }
    mask
}

/// The outline candidates among the kept list, using the D3' band.
fn outline_candidates_prime(frame: &Frame, area: AreaBox, kept: &[Candidate]) -> Vec<Rgb8> {
    let masks: Vec<Vec<bool>> = kept
        .iter()
        .map(|candidate| candidate_mask(frame, area, candidate.colour))
        .collect();
    let bands: Vec<Vec<usize>> = masks
        .iter()
        .map(|mask| band(frame, mask, METHOD_E_BAND_INNER, METHOD_E_BAND_OUTER))
        .collect();
    let width = frame.width() as usize;
    let mut outlines = Vec::new();
    for (outline_index, outline) in kept.iter().enumerate() {
        let mut is_outline = false;
        for (fill_index, fill) in kept.iter().enumerate() {
            if fill_index == outline_index {
                continue;
            }
            let fill_band = &bands[fill_index];
            if fill_band.is_empty() {
                continue;
            }
            let enclosed = fraction_in(fill_band, &masks[outline_index]);
            if enclosed < METHOD_E_ENCLOSURE_TAU {
                continue;
            }
            let outline_band = &bands[outline_index];
            if outline_band.is_empty() {
                continue;
            }
            let neither = outline_band
                .iter()
                .filter(|&&index| {
                    let x = (index % width) as u32;
                    let y = (index / width) as u32;
                    let pixel = frame.pixel(x, y).expect("band is clipped to the frame");
                    !within(
                        pixel.r,
                        pixel.g,
                        pixel.b,
                        fill.colour,
                        METHOD_E_NEITHER_TOLERANCE,
                    ) && !within(
                        pixel.r,
                        pixel.g,
                        pixel.b,
                        outline.colour,
                        METHOD_E_NEITHER_TOLERANCE,
                    )
                })
                .count() as f64
                / outline_band.len() as f64;
            if neither >= METHOD_E_OUTLINE_BACKGROUND_SHARE {
                is_outline = true;
                break;
            }
        }
        if is_outline {
            outlines.push(outline.colour);
        }
    }
    outlines
}

/// The band just outside a mask whose nearest-mask Chebyshev distance is in
/// `inner..=outer`, as frame pixel indices.
fn band(frame: &Frame, mask: &[bool], inner: u32, outer: u32) -> Vec<usize> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut any = false;
    for y in 0..height {
        for x in 0..width {
            if mask[y * width + x] {
                any = true;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    if !any {
        return Vec::new();
    }
    let radius = i64::from(outer);
    let left = (min_x as i64 - radius).max(0) as usize;
    let top = (min_y as i64 - radius).max(0) as usize;
    let right = (max_x as i64 + radius).min(width as i64 - 1) as usize;
    let bottom = (max_y as i64 + radius).min(height as i64 - 1) as usize;
    let mut band = Vec::new();
    for y in top..=bottom {
        for x in left..=right {
            let index = y * width + x;
            if mask[index] {
                continue;
            }
            if nearest_mask_distance(mask, width, height, x, y, radius)
                .is_some_and(|distance| distance >= inner && distance <= outer)
            {
                band.push(index);
            }
        }
    }
    band
}

/// The Chebyshev distance from `(x, y)` to the nearest mask pixel, searched
/// within `radius`. `None` when no mask pixel is within `radius`.
fn nearest_mask_distance(
    mask: &[bool],
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    radius: i64,
) -> Option<u32> {
    let mut nearest: Option<u32> = None;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let nx = x as i64 + dx;
            let ny = y as i64 + dy;
            if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                continue;
            }
            if mask[ny as usize * width + nx as usize] {
                let distance = dx.unsigned_abs().max(dy.unsigned_abs()) as u32;
                nearest = Some(nearest.map_or(distance, |current| current.min(distance)));
            }
        }
    }
    nearest
}

fn fraction_in(band: &[usize], mask: &[bool]) -> f64 {
    if band.is_empty() {
        return 0.0;
    }
    band.iter().filter(|&&index| mask[index]).count() as f64 / band.len() as f64
}

fn count_matches(pixels: &[[u8; 3]], colour: Rgb8) -> usize {
    pixels
        .iter()
        .filter(|pixel| within(pixel[0], pixel[1], pixel[2], colour, TEXT_COLOUR_TOLERANCE))
        .count()
}

fn within(r: u8, g: u8, b: u8, colour: Rgb8, tolerance: u8) -> bool {
    r.abs_diff(colour.r) <= tolerance
        && g.abs_diff(colour.g) <= tolerance
        && b.abs_diff(colour.b) <= tolerance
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
