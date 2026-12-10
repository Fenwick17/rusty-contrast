//! Dev-only prototypes of the two text-colour estimators (Slice 5c.2-3a).
//!
//! These are the pre-registered Method A (palette and stroke) and Method B
//! (two clusters). They are measured on the labelled corpus before either is
//! shipped. The chosen method is implemented in `framecheck-core`; the other
//! stays here. The definitions match `docs/DECISIONS.md` exactly.

use std::collections::BTreeMap;

use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, Rgb8};

/// How many palette candidates are considered.
pub const MAX_CANDIDATES: usize = 8;

/// Bits kept per channel when quantising the box.
pub const BUCKET_BITS: u32 = 5;

/// Buckets along one channel (`2^BUCKET_BITS`).
const BUCKETS_PER_CHANNEL: usize = 1 << BUCKET_BITS;

/// Minimum score for a high-confidence estimate.
pub const HIGH_SCORE: f64 = 0.05;

/// The best score must be at least this many times the runner-up.
pub const HIGH_MARGIN: f64 = 2.0;

/// Every RGB channel must be within this of the truth to count as correct.
pub const CORRECT_CHANNEL_TOLERANCE: u8 = 16;

/// Ring padding as a fraction of the box height.
pub const RING_FRACTION: f64 = 0.3;

/// Minimum ring padding in pixels.
pub const RING_MIN: u32 = 4;

/// Fixed two-means iteration count.
pub const KMEANS_ITERATIONS: usize = 10;

/// How much an estimate can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    High,
    Low,
    None,
}

impl Confidence {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
            Self::None => "none",
        }
    }
}

/// One estimate and the diagnostics that produced it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub colour: Option<Rgb8>,
    pub confidence: Confidence,
    pub score: f64,
    pub runner_up: f64,
}

impl Estimate {
    const fn none() -> Self {
        Self {
            colour: None,
            confidence: Confidence::None,
            score: 0.0,
            runner_up: 0.0,
        }
    }
}

const fn pack(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

const fn unpack(packed: u32) -> Rgb8 {
    Rgb8::new((packed >> 16) as u8, (packed >> 8) as u8, packed as u8)
}

const fn bucket_index(r: u8, g: u8, b: u8) -> usize {
    ((r >> BUCKET_BITS) as usize) * BUCKETS_PER_CHANNEL * BUCKETS_PER_CHANNEL
        + ((g >> BUCKET_BITS) as usize) * BUCKETS_PER_CHANNEL
        + (b >> BUCKET_BITS) as usize
}

pub(crate) fn box_pixels(frame: &Frame, area: AreaBox) -> Vec<[u8; 3]> {
    let mut pixels = Vec::with_capacity(area.width as usize * area.height as usize);
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let pixel = frame.pixel(x, y).expect("area is inside the frame");
            pixels.push([pixel.r, pixel.g, pixel.b]);
        }
    }
    pixels
}

pub(crate) fn ring_pixels(frame: &Frame, area: AreaBox) -> Vec<[u8; 3]> {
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
            let pixel = frame.pixel(x, y).expect("ring is clipped to the frame");
            pixels.push([pixel.r, pixel.g, pixel.b]);
        }
    }
    pixels
}

/// The top 8 colours on a 5-bit grid, with no neighbour merging.
pub(crate) fn candidates(pixels: &[[u8; 3]]) -> Vec<Rgb8> {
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
    ranked.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(MAX_CANDIDATES)
        .map(|(_, (count, sum_r, sum_g, sum_b))| {
            let mean = |sum: u64| ((sum + count / 2) / count) as u8;
            Rgb8::new(mean(sum_r), mean(sum_g), mean(sum_b))
        })
        .collect()
}

fn most_common(pixels: &[[u8; 3]]) -> Rgb8 {
    let mut counts: BTreeMap<u32, u64> = BTreeMap::new();
    for pixel in pixels {
        *counts
            .entry(pack(pixel[0], pixel[1], pixel[2]))
            .or_insert(0) += 1;
    }
    let (&packed, _) = counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .expect("a non-empty pixel list has a most common colour");
    unpack(packed)
}

fn squared_distance(a: Rgb8, b: Rgb8) -> u32 {
    let dr = i32::from(a.r) - i32::from(b.r);
    let dg = i32::from(a.g) - i32::from(b.g);
    let db = i32::from(a.b) - i32::from(b.b);
    (dr * dr + dg * dg + db * db) as u32
}

pub(crate) fn distance(a: Rgb8, b: Rgb8) -> f64 {
    f64::from(squared_distance(a, b)).sqrt()
}

/// Method A: the shipped `framecheck_core::estimate_text_colour`.
///
/// The prototype used to carry its own copy. It now calls the core function so
/// the evaluation measures exactly what the app will ship.
#[must_use]
pub fn method_a(frame: &Frame, area: AreaBox) -> Estimate {
    match framecheck_core::estimate_text_colour(frame, area) {
        Ok(estimate) => {
            let confidence = match estimate.confidence {
                framecheck_core::TextColourConfidence::High => Confidence::High,
                framecheck_core::TextColourConfidence::Low => Confidence::Low,
                _ => Confidence::None,
            };
            Estimate {
                colour: estimate.colour,
                confidence,
                score: estimate.score,
                runner_up: estimate.runner_up,
            }
        }
        Err(_) => Estimate::none(),
    }
}

/// Method B: fixed two-means, text cluster furthest from the ring colour.
#[must_use]
pub fn method_b(frame: &Frame, area: AreaBox) -> Estimate {
    let pixels = box_pixels(frame, area);
    if pixels.is_empty() {
        return Estimate::none();
    }
    let ring = ring_pixels(frame, area);
    let seed0 = most_common(&pixels);
    let mut seed1 = seed0;
    let mut best_distance = 0;
    for colour in candidates(&pixels) {
        let distance = squared_distance(colour, seed0);
        let packed = pack(colour.r, colour.g, colour.b);
        if distance > best_distance
            || (distance == best_distance && packed < pack(seed1.r, seed1.g, seed1.b))
        {
            best_distance = distance;
            seed1 = colour;
        }
    }

    let mut mean0 = seed0;
    let mut mean1 = seed1;
    let mut counts = [0u64; 2];
    for _ in 0..KMEANS_ITERATIONS {
        let mut sums = [(0u64, 0u64, 0u64, 0u64); 2];
        for pixel in &pixels {
            let colour = Rgb8::new(pixel[0], pixel[1], pixel[2]);
            let cluster =
                usize::from(squared_distance(colour, mean0) > squared_distance(colour, mean1));
            sums[cluster].0 += 1;
            sums[cluster].1 += u64::from(pixel[0]);
            sums[cluster].2 += u64::from(pixel[1]);
            sums[cluster].3 += u64::from(pixel[2]);
        }
        counts = [sums[0].0, sums[1].0];
        let mean = |sum: (u64, u64, u64, u64)| {
            if sum.0 == 0 {
                None
            } else {
                let channel = |value: u64| ((value + sum.0 / 2) / sum.0) as u8;
                Some(Rgb8::new(channel(sum.1), channel(sum.2), channel(sum.3)))
            }
        };
        if let Some(mean) = mean(sums[0]) {
            mean0 = mean;
        }
        if let Some(mean) = mean(sums[1]) {
            mean1 = mean;
        }
    }
    if counts[0] == 0 || counts[1] == 0 || mean0 == mean1 {
        return Estimate::none();
    }

    let ring_colour = if ring.is_empty() {
        most_common(&pixels)
    } else {
        most_common(&ring)
    };
    let (text, other) = if distance(mean0, ring_colour) >= distance(mean1, ring_colour) {
        (mean0, mean1)
    } else {
        (mean1, mean0)
    };
    let maximum = (3.0_f64).sqrt() * 255.0;
    let score = distance(text, ring_colour) / maximum;
    let runner_up = distance(other, ring_colour) / maximum;
    let confidence = if score >= HIGH_SCORE && score >= HIGH_MARGIN * runner_up {
        Confidence::High
    } else {
        Confidence::Low
    };
    Estimate {
        colour: Some(text),
        confidence,
        score,
        runner_up,
    }
}

/// Whether an estimate is exact-correct against a truth colour.
#[must_use]
pub fn is_correct(estimate: &Estimate, truth: Rgb8) -> bool {
    estimate.colour.is_some_and(|colour| {
        colour.r.abs_diff(truth.r) <= CORRECT_CHANNEL_TOLERANCE
            && colour.g.abs_diff(truth.g) <= CORRECT_CHANNEL_TOLERANCE
            && colour.b.abs_diff(truth.b) <= CORRECT_CHANNEL_TOLERANCE
    })
}
