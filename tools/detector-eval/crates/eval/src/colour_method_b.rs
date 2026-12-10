//! Dev-only Method B experiment: distance-median (pre-registered 2026-12-10).
//!
//! This module is evaluation-only. It does not change `framecheck-core` or the
//! web app. The method is written down in `docs/DETECTOR-EVAL.md` before it was
//! run; nothing here is tuned against the corpus.
//!
//! The stroke/fill-ratio test is a copy of
//! `framecheck_core::detect::region_has_accepted_line`, which is crate-private.
//! The copy uses the public core constants so it cannot drift on a constant.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use framecheck_core::report::AreaBox;
use framecheck_core::{
    Frame, HORIZONTAL_EXPAND_FRACTION, HORIZONTAL_EXPAND_MIN, MAX_COMPONENT_HEIGHT_PERCENT,
    MAX_COMPONENTS_PER_COLOUR, MAX_FILL_RATIO, MIN_COMPONENT_AREA, MIN_COMPONENT_HEIGHT,
    MIN_FILL_RATIO, MIN_LINE_COMPONENTS, MIN_LINE_HEIGHT, Rgb8, TEXT_COLOUR_TOLERANCE,
    VERTICAL_EXPAND_FRACTION,
};

use crate::colour_estimate::{self, CORRECT_CHANNEL_TOLERANCE, Confidence, Estimate};

/// The two pre-registered variants: top 3% and top 10% by distance.
pub const METHOD_B_FRACTIONS: [f64; 2] = [0.03, 0.10];

/// Both variants must agree within the correctness tolerance to be High.
pub const METHOD_B_AGREE_TOLERANCE: u8 = CORRECT_CHANNEL_TOLERANCE;

/// One variant's background, candidate and stroke-test result.
#[derive(Debug, Clone, Copy)]
pub struct VariantEstimate {
    pub fraction: f64,
    pub background: Rgb8,
    pub candidate: Option<Rgb8>,
    pub accepted: bool,
    pub considered: usize,
}

impl VariantEstimate {
    const fn empty(fraction: f64) -> Self {
        Self {
            fraction,
            background: Rgb8::BLACK,
            candidate: None,
            accepted: false,
            considered: 0,
        }
    }
}

/// The combined Method B answer.
#[derive(Debug, Clone, Copy)]
pub struct MethodBEstimate {
    pub colour: Option<Rgb8>,
    pub confidence: Confidence,
    pub variants: [VariantEstimate; 2],
}

impl MethodBEstimate {
    /// Adapt to the shared estimate type used by the evaluation counters.
    #[must_use]
    pub fn as_estimate(self) -> Estimate {
        Estimate {
            colour: self.colour,
            confidence: self.confidence,
            score: 0.0,
            runner_up: 0.0,
        }
    }
}

/// One of Method A's top candidates, with the evidence the diagnostic needs.
#[derive(Debug, Clone, Copy)]
pub struct CandidateDiagnostic {
    pub colour: Rgb8,
    pub inside_share: f64,
    pub ring_share: f64,
    pub score: f64,
    pub stroke_accepted: bool,
    pub distance_to_truth: f64,
    pub truth_match: bool,
}

/// Run the pre-registered Method B on one box.
#[must_use]
pub fn method_b(frame: &Frame, area: AreaBox) -> MethodBEstimate {
    let pixels = colour_estimate::box_pixels(frame, area);
    let mut variants = [
        VariantEstimate::empty(METHOD_B_FRACTIONS[0]),
        VariantEstimate::empty(METHOD_B_FRACTIONS[1]),
    ];
    if pixels.is_empty() {
        return MethodBEstimate {
            colour: None,
            confidence: Confidence::None,
            variants,
        };
    }

    let ring = colour_estimate::ring_pixels(frame, area);
    let background = median_colour(&ring)
        .or_else(|| median_colour(&pixels))
        .expect("a non-empty pixel list has a median colour");

    for (index, fraction) in METHOD_B_FRACTIONS.iter().enumerate() {
        let considered = ((fraction * pixels.len() as f64).round() as usize)
            .max(1)
            .min(pixels.len());
        let mut ranked = pixels.clone();
        ranked.sort_by(|a, b| {
            let a_distance = squared_distance(*a, background);
            let b_distance = squared_distance(*b, background);
            b_distance
                .cmp(&a_distance)
                .then_with(|| pack(*a).cmp(&pack(*b)))
        });
        let candidate = median_colour(&ranked[..considered])
            .expect("the selected slice has at least one pixel");
        let accepted = region_has_accepted_line(frame, area, candidate, TEXT_COLOUR_TOLERANCE);
        variants[index] = VariantEstimate {
            fraction: *fraction,
            background,
            candidate: Some(candidate),
            accepted,
            considered,
        };
    }

    let (colour, confidence) = combine(&variants);
    MethodBEstimate {
        colour,
        confidence,
        variants,
    }
}

/// The top eight Method A candidates for one box, with the diagnostic fields.
#[must_use]
pub fn method_a_candidates(frame: &Frame, area: AreaBox, truth: Rgb8) -> Vec<CandidateDiagnostic> {
    let pixels = colour_estimate::box_pixels(frame, area);
    if pixels.is_empty() {
        return Vec::new();
    }
    let ring = colour_estimate::ring_pixels(frame, area);
    colour_estimate::candidates(&pixels)
        .into_iter()
        .map(|colour| {
            let inside_share = count_matches(&pixels, colour) as f64 / pixels.len() as f64;
            let ring_share = if ring.is_empty() {
                0.0
            } else {
                count_matches(&ring, colour) as f64 / ring.len() as f64
            };
            CandidateDiagnostic {
                colour,
                inside_share,
                ring_share,
                score: inside_share - ring_share,
                stroke_accepted: region_has_accepted_line(
                    frame,
                    area,
                    colour,
                    TEXT_COLOUR_TOLERANCE,
                ),
                distance_to_truth: colour_estimate::distance(colour, truth),
                truth_match: within(
                    colour.r,
                    colour.g,
                    colour.b,
                    truth,
                    CORRECT_CHANNEL_TOLERANCE,
                ),
            }
        })
        .collect()
}

fn combine(variants: &[VariantEstimate; 2]) -> (Option<Rgb8>, Confidence) {
    let three = &variants[0];
    let ten = &variants[1];
    match (three.accepted, ten.accepted) {
        (false, false) => (None, Confidence::None),
        (true, false) => (three.candidate, Confidence::Low),
        (false, true) => (ten.candidate, Confidence::Low),
        (true, true) => {
            let agree = match (three.candidate, ten.candidate) {
                (Some(a), Some(b)) => within_tolerance(a, b, METHOD_B_AGREE_TOLERANCE),
                _ => false,
            };
            (
                three.candidate,
                if agree {
                    Confidence::High
                } else {
                    Confidence::Low
                },
            )
        }
    }
}

fn within_tolerance(a: Rgb8, b: Rgb8, tolerance: u8) -> bool {
    a.r.abs_diff(b.r) <= tolerance
        && a.g.abs_diff(b.g) <= tolerance
        && a.b.abs_diff(b.b) <= tolerance
}

pub(crate) fn median_colour(pixels: &[[u8; 3]]) -> Option<Rgb8> {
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

fn squared_distance(pixel: [u8; 3], colour: Rgb8) -> u32 {
    let dr = i32::from(pixel[0]) - i32::from(colour.r);
    let dg = i32::from(pixel[1]) - i32::from(colour.g);
    let db = i32::from(pixel[2]) - i32::from(colour.b);
    (dr * dr + dg * dg + db * db) as u32
}

const fn pack(pixel: [u8; 3]) -> u32 {
    (pixel[0] as u32) * 0x1_0000 + (pixel[1] as u32) * 0x100 + pixel[2] as u32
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

// --- Copy of framecheck_core::detect::region_has_accepted_line -------------

#[derive(Debug, Clone, Copy)]
struct Component {
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
    area: usize,
}

impl Component {
    fn height(self) -> u32 {
        self.max_y - self.min_y + 1
    }
}

pub(crate) fn region_has_accepted_line(
    frame: &Frame,
    area: AreaBox,
    colour: Rgb8,
    tolerance: u8,
) -> bool {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let right = u64::from(area.x) + u64::from(area.width);
    let bottom = u64::from(area.y) + u64::from(area.height);
    if right > u64::from(frame.width()) || bottom > u64::from(frame.height()) {
        return false;
    }
    let (pixels, remainder) = frame.rgba().as_chunks::<4>();
    debug_assert!(remainder.is_empty());

    let mut mask = vec![false; width * height];
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let index = y as usize * width + x as usize;
            let pixel = pixels[index];
            if within(pixel[0], pixel[1], pixel[2], colour, tolerance) {
                mask[index] = true;
            }
        }
    }

    let mut component_id = vec![u32::MAX; width * height];
    let mut processed = vec![false; width * height];
    let mut components: Vec<Component> = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || component_id[start] != u32::MAX {
            continue;
        }
        if components.len() >= MAX_COMPONENTS_PER_COLOUR {
            return false;
        }
        let id = components.len() as u32;
        components.push(flood_fill(
            &mask,
            &mut component_id,
            &mut processed,
            width,
            height,
            start,
            id,
        ));
    }

    let max_height = (u64::from(frame.height()) * MAX_COMPONENT_HEIGHT_PERCENT / 100) as u32;
    let kept: Vec<usize> = components
        .iter()
        .enumerate()
        .filter(|(_, component)| {
            let height = component.height();
            height >= MIN_COMPONENT_HEIGHT
                && component.area >= MIN_COMPONENT_AREA
                && height <= max_height
        })
        .map(|(index, _)| index)
        .collect();
    if kept.len() < MIN_LINE_COMPONENTS {
        return false;
    }

    for group in group_components(&components, &kept) {
        if group.len() < MIN_LINE_COMPONENTS {
            continue;
        }
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0;
        let mut max_y = 0;
        let mut mask_pixels = 0usize;
        for &index in &group {
            let component = components[kept[index]];
            min_x = min_x.min(component.min_x);
            min_y = min_y.min(component.min_y);
            max_x = max_x.max(component.max_x);
            max_y = max_y.max(component.max_y);
            mask_pixels += component.area;
        }
        let line_height = max_y - min_y + 1;
        if line_height < MIN_LINE_HEIGHT {
            continue;
        }
        let bbox_area = u64::from(max_x - min_x + 1) * u64::from(line_height);
        let fill_ratio = mask_pixels as f64 / bbox_area as f64;
        if !(MIN_FILL_RATIO..=MAX_FILL_RATIO).contains(&fill_ratio) {
            continue;
        }
        return true;
    }
    false
}

fn flood_fill(
    mask: &[bool],
    component_id: &mut [u32],
    processed: &mut [bool],
    width: usize,
    height: usize,
    start: usize,
    id: u32,
) -> Component {
    let mut stack = vec![start];
    component_id[start] = id;
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut area = 0usize;
    while let Some(index) = stack.pop() {
        if processed[index] {
            continue;
        }
        processed[index] = true;
        let x = index % width;
        let y = index / width;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        area += 1;
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = x as i64 + dx;
                let ny = y as i64 + dy;
                if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                    continue;
                }
                let neighbour = ny as usize * width + nx as usize;
                if !mask[neighbour] {
                    continue;
                }
                if component_id[neighbour] != u32::MAX {
                    continue;
                }
                component_id[neighbour] = id;
                stack.push(neighbour);
            }
        }
    }
    Component {
        min_x: min_x as u32,
        min_y: min_y as u32,
        max_x: max_x as u32,
        max_y: max_y as u32,
        area,
    }
}

fn group_components(components: &[Component], kept: &[usize]) -> Vec<Vec<usize>> {
    let count = kept.len();
    let horizontal: Vec<u32> = kept
        .iter()
        .map(|&index| {
            let height = components[index].height();
            ((HORIZONTAL_EXPAND_FRACTION * f64::from(height)).round() as u32)
                .max(HORIZONTAL_EXPAND_MIN)
        })
        .collect();
    let vertical: Vec<u32> = kept
        .iter()
        .map(|&index| {
            (VERTICAL_EXPAND_FRACTION * f64::from(components[index].height())).round() as u32
        })
        .collect();
    let max_horizontal = horizontal.iter().copied().max().unwrap_or(0);

    let mut union_find = UnionFind::new(count);
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&index| components[kept[index]].min_x);
    let mut active: Vec<usize> = Vec::new();
    for &index in &order {
        let current = components[kept[index]];
        active.retain(|&other| {
            let other_box = components[kept[other]];
            u64::from(other_box.max_x) + u64::from(horizontal[other]) + u64::from(max_horizontal)
                >= u64::from(current.min_x)
        });
        for &other in &active {
            let other_box = components[kept[other]];
            if touch(
                current,
                horizontal[index],
                vertical[index],
                other_box,
                horizontal[other],
                vertical[other],
            ) {
                union_find.union(index, other);
            }
        }
        active.push(index);
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..count {
        groups
            .entry(union_find.find(index))
            .or_default()
            .push(index);
    }
    groups.into_values().collect()
}

fn touch(
    a: Component,
    a_horizontal: u32,
    a_vertical: u32,
    b: Component,
    b_horizontal: u32,
    b_vertical: u32,
) -> bool {
    let a_horizontal = i64::from(a_horizontal);
    let a_vertical = i64::from(a_vertical);
    let b_horizontal = i64::from(b_horizontal);
    let b_vertical = i64::from(b_vertical);
    let a_min_x = i64::from(a.min_x) - a_horizontal;
    let a_max_x = i64::from(a.max_x) + a_horizontal;
    let b_min_x = i64::from(b.min_x) - b_horizontal;
    let b_max_x = i64::from(b.max_x) + b_horizontal;
    let a_min_y = i64::from(a.min_y) - a_vertical;
    let a_max_y = i64::from(a.max_y) + a_vertical;
    let b_min_y = i64::from(b.min_y) - b_vertical;
    let b_max_y = i64::from(b.max_y) + b_vertical;
    a_min_x <= b_max_x && b_min_x <= a_max_x && a_min_y <= b_max_y && b_min_y <= a_max_y
}

struct UnionFind {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
            rank: vec![0; len],
        }
    }

    fn find(&mut self, mut index: usize) -> usize {
        while self.parent[index] != index {
            let grandparent = self.parent[self.parent[index]];
            self.parent[index] = grandparent;
            index = grandparent;
        }
        index
    }

    fn union(&mut self, a: usize, b: usize) {
        let root_a = self.find(a);
        let root_b = self.find(b);
        if root_a == root_b {
            return;
        }
        match self.rank[root_a].cmp(&self.rank[root_b]) {
            Ordering::Less => self.parent[root_a] = root_b,
            Ordering::Greater => self.parent[root_b] = root_a,
            Ordering::Equal => {
                self.parent[root_b] = root_a;
                self.rank[root_a] += 1;
            }
        }
    }
}
