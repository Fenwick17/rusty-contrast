//! Dev-only Method D experiment: ring clean-up, edge crispness and enclosure
//! (pre-registered 2026-12-10).
//!
//! This module is evaluation-only. It does not change `framecheck-core`, the
//! web app, or Methods A, B and C. The method, the constants and the success
//! rule are written down in `docs/DETECTOR-EVAL.md` before it was run; nothing
//! here is tuned against the corpus.
//!
//! Method D is Method C plus three additions:
//!
//! - D1 excludes the other detected line boxes from the ring.
//! - D2 removes candidates whose mask boundary is not crisp.
//! - D3 removes outline candidates that enclose a fill candidate.

use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, Rgb8, TEXT_COLOUR_TOLERANCE};

use crate::colour_estimate::{
    self, Confidence, Estimate, HIGH_MARGIN, HIGH_SCORE, RING_FRACTION, RING_MIN,
};
use crate::colour_method_b::{median_colour, region_has_accepted_line};
use crate::colour_method_c::{METHOD_C_BLEND_DISTANCE, METHOD_C_RING_MEDIAN_TOLERANCE};

/// Remove a candidate whose median 10-90 transition width exceeds this many
/// pixels.
pub const METHOD_D_EDGE_WIDTH: f64 = 3.0;

/// Fraction of the band outside `X` that must lie in `Y` for `X` to be
/// enclosed by `Y`.
pub const METHOD_D_ENCLOSURE_TAU: f64 = 0.8;

/// Width of the band just outside a mask, in pixels.
pub const METHOD_D_BAND: u32 = 2;

/// Fraction of the band outside an outline that must be background.
pub const METHOD_D_OUTLINE_BACKGROUND_SHARE: f64 = 0.30;

/// Farthest sample along the transition ray, in pixels.
const EDGE_SAMPLE_MAX: u32 = 8;

/// Minimum Euclidean colour change for a transition to be measurable.
const EDGE_MIN_CHANGE: f64 = 16.0;

/// Which additions are enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    pub d1: bool,
    pub d2: bool,
    pub d3: bool,
}

impl Variant {
    /// D1 only.
    pub const D1: Self = Self {
        d1: true,
        d2: false,
        d3: false,
    };
    /// D2 only.
    pub const D2: Self = Self {
        d1: false,
        d2: true,
        d3: false,
    };
    /// D3 only.
    pub const D3: Self = Self {
        d1: false,
        d2: false,
        d3: true,
    };
    /// D1 + D2 + D3, the variant reported as Method D.
    pub const ALL: Self = Self {
        d1: true,
        d2: true,
        d3: true,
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
    pub blurry: bool,
    pub outline: bool,
}

/// The result of Method D on one box.
#[derive(Debug, Clone)]
pub struct MethodDEstimate {
    pub estimate: Estimate,
    pub ring_median: Rgb8,
    pub candidates: Vec<CandidateDecision>,
    pub removed_by_d2: Vec<Rgb8>,
    pub removed_by_d3: Vec<Rgb8>,
}

/// Run the pre-registered Method D on one box.
#[must_use]
pub fn method_d(
    frame: &Frame,
    area: AreaBox,
    other_boxes: &[AreaBox],
    variant: Variant,
) -> MethodDEstimate {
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
            blurry: false,
            outline: false,
        })
        .collect();

    // D2: remove candidates whose mask boundary is not crisp. Applied before
    // Method C's removals, so a removed candidate cannot act as a stronger
    // candidate in the blend pass.
    let mut removed_by_d2 = Vec::new();
    if variant.d2 {
        for (index, candidate) in valid.iter().enumerate() {
            if let Some(width) = median_edge_width(frame, area, candidate.colour)
                && width > METHOD_D_EDGE_WIDTH
            {
                decisions[index].blurry = true;
                removed_by_d2.push(candidate.colour);
            }
        }
    }

    // Method C's removals: background-like first, then blends.
    let mut kept: Vec<Candidate> = Vec::new();
    for (index, candidate) in valid.iter().enumerate() {
        if decisions[index].blurry || decisions[index].background_like {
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

    // D3: remove outline candidates from the kept list, then rank what remains.
    let mut removed_by_d3 = Vec::new();
    if variant.d3 {
        let outlines = outline_candidates(frame, area, &kept);
        for (index, candidate) in valid.iter().enumerate() {
            if outlines.contains(&candidate.colour) {
                decisions[index].outline = true;
                removed_by_d3.push(candidate.colour);
            }
        }
        kept.retain(|candidate| !outlines.contains(&candidate.colour));
    }

    MethodDEstimate {
        estimate: rank(&kept),
        ring_median,
        candidates: decisions,
        removed_by_d2,
        removed_by_d3,
    }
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

/// Median 10-90 transition width over the candidate's boundary pixels.
fn median_edge_width(frame: &Frame, area: AreaBox, colour: Rgb8) -> Option<f64> {
    let mask = candidate_mask(frame, area, colour);
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let mut widths = Vec::new();
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let index = y as usize * width + x as usize;
            if !mask[index] {
                continue;
            }
            let mut direction_x = 0.0;
            let mut direction_y = 0.0;
            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let nx = i64::from(x) + dx;
                let ny = i64::from(y) + dy;
                if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                    continue;
                }
                let neighbour = ny as usize * width + nx as usize;
                if !mask[neighbour] {
                    direction_x += dx as f64;
                    direction_y += dy as f64;
                }
            }
            let length = direction_x.hypot(direction_y);
            if length == 0.0 {
                continue;
            }
            if let Some(value) = transition_width(
                frame,
                f64::from(x),
                f64::from(y),
                direction_x / length,
                direction_y / length,
                colour,
            ) {
                widths.push(value);
            }
        }
    }
    median_f64(&mut widths)
}

/// The 10-90 width along the outward ray from one boundary pixel.
fn transition_width(
    frame: &Frame,
    start_x: f64,
    start_y: f64,
    direction_x: f64,
    direction_y: f64,
    colour: Rgb8,
) -> Option<f64> {
    let mut samples = Vec::with_capacity(EDGE_SAMPLE_MAX as usize + 1);
    for step in 0..=EDGE_SAMPLE_MAX {
        let distance = f64::from(step);
        let x = start_x + direction_x * distance;
        let y = start_y + direction_y * distance;
        samples.push(bilinear(frame, x, y)?);
    }
    let end = samples[EDGE_SAMPLE_MAX as usize];
    let change = distance_rgb(colour, end);
    if change < EDGE_MIN_CHANGE {
        return None;
    }
    let unit_r = (end[0] - f64::from(colour.r)) / change;
    let unit_g = (end[1] - f64::from(colour.g)) / change;
    let unit_b = (end[2] - f64::from(colour.b)) / change;
    let profile: Vec<f64> = samples
        .iter()
        .map(|sample| {
            let projection = (sample[0] - f64::from(colour.r)) * unit_r
                + (sample[1] - f64::from(colour.g)) * unit_g
                + (sample[2] - f64::from(colour.b)) * unit_b;
            (projection / change).clamp(0.0, 1.0)
        })
        .collect();
    let t10 = crossing(&profile, 0.10)?;
    let t90 = crossing(&profile, 0.90)?;
    Some(t90 - t10)
}

/// Bilinear sample of the frame at a fractional position.
fn bilinear(frame: &Frame, x: f64, y: f64) -> Option<[f64; 3]> {
    let max_x = f64::from(frame.width() - 1);
    let max_y = f64::from(frame.height() - 1);
    if x < 0.0 || y < 0.0 || x > max_x || y > max_y {
        return None;
    }
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(frame.width() - 1);
    let y1 = (y0 + 1).min(frame.height() - 1);
    let fx = x - f64::from(x0);
    let fy = y - f64::from(y0);
    let p00 = frame.pixel(x0, y0)?;
    let p10 = frame.pixel(x1, y0)?;
    let p01 = frame.pixel(x0, y1)?;
    let p11 = frame.pixel(x1, y1)?;
    let lerp = |a: u8, b: u8, c: u8, d: u8| {
        let top = f64::from(a) * (1.0 - fx) + f64::from(b) * fx;
        let bottom = f64::from(c) * (1.0 - fx) + f64::from(d) * fx;
        top * (1.0 - fy) + bottom * fy
    };
    Some([
        lerp(p00.r, p10.r, p01.r, p11.r),
        lerp(p00.g, p10.g, p01.g, p11.g),
        lerp(p00.b, p10.b, p01.b, p11.b),
    ])
}

fn distance_rgb(a: Rgb8, b: [f64; 3]) -> f64 {
    let dr = f64::from(a.r) - b[0];
    let dg = f64::from(a.g) - b[1];
    let db = f64::from(a.b) - b[2];
    (dr * dr + dg * dg + db * db).sqrt()
}

/// First position at which the profile reaches `level`, interpolated.
fn crossing(profile: &[f64], level: f64) -> Option<f64> {
    if profile.first().is_some_and(|value| *value >= level) {
        return Some(0.0);
    }
    for (index, pair) in profile.windows(2).enumerate() {
        let previous = pair[0];
        let current = pair[1];
        if current >= level {
            let span = current - previous;
            if span <= 0.0 {
                return Some((index + 1) as f64);
            }
            let fraction = (level - previous) / span;
            return Some(index as f64 + fraction);
        }
    }
    None
}

fn median_f64(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let length = values.len();
    if length % 2 == 1 {
        Some(values[length / 2])
    } else {
        Some((values[length / 2 - 1] + values[length / 2]) / 2.0)
    }
}

/// The outline candidates among the kept list.
fn outline_candidates(frame: &Frame, area: AreaBox, kept: &[Candidate]) -> Vec<Rgb8> {
    let masks: Vec<Vec<bool>> = kept
        .iter()
        .map(|candidate| candidate_mask(frame, area, candidate.colour))
        .collect();
    let bands: Vec<Vec<usize>> = masks.iter().map(|mask| band(frame, mask, area)).collect();
    let mut outlines = Vec::new();
    for (outline_index, outline) in kept.iter().enumerate() {
        let mut is_outline = false;
        for (fill_index, _) in kept.iter().enumerate() {
            if fill_index == outline_index {
                continue;
            }
            let fill_band = &bands[fill_index];
            if fill_band.is_empty() {
                continue;
            }
            let enclosed = fill_band
                .iter()
                .filter(|&&index| masks[outline_index][index])
                .count() as f64
                / fill_band.len() as f64;
            if enclosed < METHOD_D_ENCLOSURE_TAU {
                continue;
            }
            let outline_band = &bands[outline_index];
            if outline_band.is_empty() {
                continue;
            }
            let background = outline_band
                .iter()
                .filter(|&&index| !masks[fill_index][index] && !masks[outline_index][index])
                .count() as f64
                / outline_band.len() as f64;
            if background >= METHOD_D_OUTLINE_BACKGROUND_SHARE {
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

/// The 2-pixel band just outside a mask, as frame pixel indices.
fn band(frame: &Frame, mask: &[bool], area: AreaBox) -> Vec<usize> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut any = false;
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            if mask[y as usize * width + x as usize] {
                any = true;
                min_x = min_x.min(x as usize);
                max_x = max_x.max(x as usize);
                min_y = min_y.min(y as usize);
                max_y = max_y.max(y as usize);
            }
        }
    }
    if !any {
        return Vec::new();
    }
    let radius = i64::from(METHOD_D_BAND);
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
            if near_mask(mask, width, height, x, y, radius) {
                band.push(index);
            }
        }
    }
    band
}

fn near_mask(mask: &[bool], width: usize, height: usize, x: usize, y: usize, radius: i64) -> bool {
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let nx = x as i64 + dx;
            let ny = y as i64 + dy;
            if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                continue;
            }
            if mask[ny as usize * width + nx as usize] {
                return true;
            }
        }
    }
    false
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
