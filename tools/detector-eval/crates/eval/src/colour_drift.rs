//! Dev-only experiment: text whose colour varies.
//!
//! Evaluation-only. The method, cases and success rule are written down in
//! `docs/DETECTOR-EVAL.md` ("Text whose colour varies") and were fixed before
//! the first run. The step numbers in the comments are the ones used there.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use anyhow::{Context, Result, bail};
use detector_eval_corpus::decode_rgb;
use framecheck_core::report::AreaBox;
use framecheck_core::{
    CLASS_TEXT, FlatArea, FlatConfig, Frame, Rgb8, Status, analyse_flat, contrast_ratio,
    reliability, text_share,
};
use serde::{Deserialize, Serialize};

use crate::colour_box_robustness::{Perturbation, cached_model_output, perturb};
use crate::colour_eval;

/// Every registered method, in order.
pub const METHODS: [Method; 3] = [Method::Round1(4), Method::Round1(8), Method::Round2];
const MIN_PIECE_PIXELS: usize = 8;
const COLOUR_JUMP: u8 = 24;
const VERTICAL_SLACK: f64 = 0.25;
const MAX_WIDTH_HEIGHTS: f64 = 2.0;
const MIN_SHARP_SHARE: f64 = 0.80;
const SHARP_REACH: usize = 3;
const MAX_DEPTH_RATIO: f64 = 1.75;
const CLEAR_DEPTH_RATIO: f64 = 1.25;

const ROUND_2_STEP: u8 = 8;
const INNER_DEPTH: u32 = 3;
const INNER_SPAN: usize = 4;
const INNER_CHANGE: u8 = 12;
const MIN_TYPICAL_DEPTH: f64 = 5.0;
const MIN_SHAPES: usize = 3;
const HEAVY_TEXT_SHARE: f64 = 0.60;

/// The methods that can be run: round 1 at each step, then round 2.
#[derive(Debug, Clone, Copy)]
pub enum Method {
    Round1(u8),
    Round2,
}

impl Method {
    fn label(self) -> String {
        match self {
            Self::Round1(step) => format!("round 1, step {step}"),
            Self::Round2 => "round 2".to_string(),
        }
    }

    fn measure(self, frame: &Frame, area: AreaBox, colour: Rgb8) -> Result<(Measured, Measured)> {
        match self {
            Self::Round1(step) => measure(frame, area, colour, step),
            Self::Round2 => measure_round_2(frame, area, colour),
        }
    }
}

/// The method's answer for one area.
#[derive(Debug, Clone, Serialize)]
pub struct Measured {
    pub status: &'static str,
    pub worst_ratio: f64,
    pub median_ratio: f64,
    pub failing_pct: f64,
    pub clear_pieces: usize,
    pub unclear_pieces: usize,
    /// Reachable pieces that failed the letter check, by first reason.
    pub rejected: BTreeMap<&'static str, usize>,
}

/// One generated case from `cases.json`.
#[derive(Debug, Deserialize)]
struct Case {
    file: String,
    required: String,
    colour: String,
    area: [u32; 4],
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub image: String,
    pub detail: String,
    pub method_name: String,
    pub today: Measured,
    pub method: Measured,
}

pub(crate) struct Grid {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<[u8; 3]>,
}

impl Grid {
    pub(crate) fn new(frame: &Frame, area: AreaBox) -> Result<Self> {
        let mut pixels = Vec::with_capacity(area.width as usize * area.height as usize);
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                let p = frame.pixel(x, y).context("area is inside the frame")?;
                pixels.push([p.r, p.g, p.b]);
            }
        }
        Ok(Self {
            width: area.width as usize,
            height: area.height as usize,
            pixels,
        })
    }

    /// The pixels within `radius` (Chebyshev) of `index`, including itself.
    pub(crate) fn square(
        &self,
        index: usize,
        radius: usize,
    ) -> impl Iterator<Item = usize> + use<> {
        let (x, y, width) = (index % self.width, index / self.width, self.width);
        let columns = x.saturating_sub(radius)..=(x + radius).min(self.width - 1);
        (y.saturating_sub(radius)..=(y + radius).min(self.height - 1))
            .flat_map(move |row| columns.clone().map(move |column| row * width + column))
    }

    /// The up, down, left and right neighbours inside the area.
    pub(crate) fn neighbours(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, y) = (index % self.width, index / self.width);
        [
            (y > 0).then(|| index - self.width),
            (y + 1 < self.height).then(|| index + self.width),
            (x > 0).then(|| index - 1),
            (x + 1 < self.width).then(|| index + 1),
        ]
        .into_iter()
        .flatten()
    }

    pub(crate) fn median(&self, indices: impl Iterator<Item = usize>) -> Option<[u8; 3]> {
        let mut channels: [Vec<u8>; 3] = Default::default();
        for index in indices {
            for (channel, value) in channels.iter_mut().zip(self.pixels[index]) {
                channel.push(value);
            }
        }
        if channels[0].is_empty() {
            return None;
        }
        Some(channels.map(|mut channel| {
            channel.sort_unstable();
            channel[channel.len() / 2]
        }))
    }

    /// Chebyshev distance to the nearest non-text pixel. Outside is non-text.
    pub(crate) fn depth(&self, text: &[bool]) -> Vec<u32> {
        let (w, h) = (self.width, self.height);
        let mut depth = vec![0u32; w * h];
        let at = |depth: &[u32], x: isize, y: isize| {
            if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                0
            } else {
                depth[y as usize * w + x as usize]
            }
        };
        for index in 0..w * h {
            if text[index] {
                let (x, y) = ((index % w) as isize, (index / w) as isize);
                depth[index] = 1 + at(&depth, x - 1, y)
                    .min(at(&depth, x - 1, y - 1))
                    .min(at(&depth, x, y - 1))
                    .min(at(&depth, x + 1, y - 1));
            }
        }
        for index in (0..w * h).rev() {
            if text[index] {
                let (x, y) = ((index % w) as isize, (index / w) as isize);
                let back = 1 + at(&depth, x + 1, y)
                    .min(at(&depth, x + 1, y + 1))
                    .min(at(&depth, x, y + 1))
                    .min(at(&depth, x - 1, y + 1));
                depth[index] = depth[index].min(back);
            }
        }
        depth
    }
}

pub(crate) fn distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(a, b)| a.abs_diff(b))
        .max()
        .unwrap_or(0)
}

pub(crate) struct Bounds {
    pub(crate) left: usize,
    pub(crate) right: usize,
    pub(crate) top: usize,
    pub(crate) bottom: usize,
}

pub(crate) fn bounds(width: usize, indices: impl Iterator<Item = usize>) -> Option<Bounds> {
    indices.fold(None, |found, index| {
        let (x, y) = (index % width, index / width);
        let b = found.unwrap_or(Bounds {
            left: x,
            right: x,
            top: y,
            bottom: y,
        });
        Some(Bounds {
            left: b.left.min(x),
            right: b.right.max(x),
            top: b.top.min(y),
            bottom: b.bottom.max(y),
        })
    })
}

/// Step 1: groups of similar neighbouring pixels outside the seed text.
fn pieces(grid: &Grid, seed: &[bool], step: u8) -> Vec<Vec<usize>> {
    let mut pieces = similar_groups(grid, seed, step);
    pieces.retain(|piece| piece.len() >= MIN_PIECE_PIXELS);
    pieces
}

pub(crate) fn similar_groups(grid: &Grid, seed: &[bool], step: u8) -> Vec<Vec<usize>> {
    let mut seen = seed.to_vec();
    let mut pieces = Vec::new();
    for start in 0..seen.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut piece = Vec::new();
        let mut queue = VecDeque::from([start]);
        while let Some(index) = queue.pop_front() {
            piece.push(index);
            for next in grid.neighbours(index) {
                if !seen[next] && distance(grid.pixels[index], grid.pixels[next]) <= step {
                    seen[next] = true;
                    queue.push_back(next);
                }
            }
        }
        pieces.push(piece);
    }
    pieces
}

/// The seed text's bounding box and typical stroke depth `D`.
struct Seed {
    bounds: Bounds,
    height: f64,
    depth: f64,
}

fn describe_seed(grid: &Grid, seed: &[bool]) -> Option<Seed> {
    let found = bounds(grid.width, (0..seed.len()).filter(|&i| seed[i]))?;
    let depth = grid.depth(seed);
    let mut columns: Vec<u32> = (0..grid.width)
        .map(|x| (0..grid.height).map(|y| depth[y * grid.width + x]).max())
        .map(Option::unwrap_or_default)
        .filter(|&depth| depth > 0)
        .collect();
    columns.sort_unstable();
    let rank = (0.95 * columns.len() as f64).ceil() as usize;
    Some(Seed {
        height: (found.bottom - found.top + 1) as f64,
        bounds: found,
        depth: f64::from(columns[rank.saturating_sub(1)]),
    })
}

/// Step 2: whether a piece continues the accepted text.
fn reachable(grid: &Grid, accepted: &[bool], piece: &[usize], seed: &Seed, step: u8) -> bool {
    let touches = piece.iter().any(|&index| {
        grid.neighbours(index)
            .any(|next| accepted[next] && distance(grid.pixels[index], grid.pixels[next]) <= step)
    });
    if touches {
        return true;
    }
    let Some(extent) = bounds(grid.width, piece.iter().copied()) else {
        return false;
    };
    let reach = seed.height as usize;
    let columns = extent.left.saturating_sub(reach)..=extent.right + reach;
    let nearby =
        (0..accepted.len()).filter(|&i| accepted[i] && columns.contains(&(i % grid.width)));
    match (grid.median(piece.iter().copied()), grid.median(nearby)) {
        (Some(piece), Some(text)) => distance(piece, text) <= COLOUR_JUMP,
        _ => false,
    }
}

/// Steps 3 and 4: `Ok(clear)` when the piece looks like lettering.
fn letter_check(
    grid: &Grid,
    accepted: &[bool],
    piece: &[usize],
    seed: &Seed,
) -> Result<bool, &'static str> {
    let Some(extent) = bounds(grid.width, piece.iter().copied()) else {
        return Err("empty");
    };
    if extent.left == 0
        || extent.top == 0
        || extent.right + 1 == grid.width
        || extent.bottom + 1 == grid.height
    {
        return Err("border");
    }
    let slack = VERTICAL_SLACK * seed.height;
    if (extent.top as f64) < seed.bounds.top as f64 - slack
        || extent.bottom as f64 > seed.bounds.bottom as f64 + slack
    {
        return Err("off the line");
    }
    if (extent.right - extent.left + 1) as f64 > MAX_WIDTH_HEIGHTS * seed.height {
        return Err("wide");
    }

    let mut inside = vec![false; accepted.len()];
    for &index in piece {
        inside[index] = true;
    }
    let (mut edges, mut sharp) = (0usize, 0usize);
    for &index in piece {
        if grid.neighbours(index).all(|next| inside[next])
            || grid.neighbours(index).any(|next| accepted[next])
        {
            continue;
        }
        edges += 1;
        sharp += usize::from(grid.square(index, SHARP_REACH).any(|near| {
            !inside[near] && distance(grid.pixels[index], grid.pixels[near]) > COLOUR_JUMP
        }));
    }
    if (sharp as f64) < MIN_SHARP_SHARE * edges as f64 {
        return Err("soft edge");
    }

    for (inside, &accepted) in inside.iter_mut().zip(accepted) {
        *inside |= accepted;
    }
    let depth = grid.depth(&inside);
    let deepest = piece.iter().map(|&index| depth[index]).max().unwrap_or(0);
    if f64::from(deepest) > MAX_DEPTH_RATIO * seed.depth {
        return Err("thick");
    }
    Ok(f64::from(deepest) <= CLEAR_DEPTH_RATIO * seed.depth)
}

/// Round 2 step 1: groups of similar neighbours that could be text.
fn groups(grid: &Grid, seed: &[bool]) -> Vec<Vec<usize>> {
    similar_groups(grid, seed, ROUND_2_STEP)
        .into_iter()
        .filter(|group| {
            bounds(grid.width, group.iter().copied()).is_some_and(|b| {
                b.left > 0
                    && b.top > 0
                    && b.right + 1 < grid.width
                    && b.bottom + 1 < grid.height
                    && b.right - b.left < 2 * grid.height
            })
        })
        .collect()
}

/// Round 2 step 2: the seed text plus every group that continues it.
fn candidate_text(grid: &Grid, seed: &[bool]) -> Vec<bool> {
    let mut text = seed.to_vec();
    // Small groups join the text but do not help other groups to join.
    let mut helpers = seed.to_vec();
    let mut waiting: Vec<(Vec<usize>, [u8; 3], Bounds)> = groups(grid, seed)
        .into_iter()
        .filter_map(|group| {
            let median = grid.median(group.iter().copied())?;
            let extent = bounds(grid.width, group.iter().copied())?;
            Some((group, median, extent))
        })
        .collect();
    loop {
        let mut joined = Vec::new();
        waiting.retain(|(group, median, extent)| {
            let continues = |text: Option<[u8; 3]>| {
                text.is_some_and(|text| distance(*median, text) <= COLOUR_JUMP)
            };
            let near: BTreeSet<usize> = group
                .iter()
                .flat_map(|&index| grid.square(index, SHARP_REACH))
                .filter(|&index| helpers[index])
                .collect();
            let joins = continues(grid.median(near.into_iter()))
                || (group.len() >= MIN_PIECE_PIXELS && {
                    let left = extent.left.saturating_sub(grid.height);
                    let right = (extent.right + grid.height).min(grid.width - 1);
                    let columns = (0..grid.height)
                        .flat_map(|y| (left..=right).map(move |x| y * grid.width + x))
                        .filter(|&index| helpers[index]);
                    continues(grid.median(columns))
                });
            if joins {
                joined.push(group.clone());
            }
            !joins
        });
        if joined.is_empty() {
            return text;
        }
        for group in joined {
            for &index in &group {
                text[index] = true;
                helpers[index] |= group.len() >= MIN_PIECE_PIXELS;
            }
        }
    }
}

/// Round 2 step 3: the 8-connected parts of the text, ignoring specks.
pub(crate) fn shapes(grid: &Grid, text: &[bool]) -> Vec<Vec<usize>> {
    let mut waiting = text.to_vec();
    let mut shapes = Vec::new();
    for start in 0..waiting.len() {
        if !waiting[start] {
            continue;
        }
        waiting[start] = false;
        let mut shape = vec![start];
        let mut next = 0;
        while next < shape.len() {
            for index in grid.square(shape[next], 1) {
                if waiting[index] {
                    waiting[index] = false;
                    shape.push(index);
                }
            }
            next += 1;
        }
        if shape.len() >= MIN_PIECE_PIXELS {
            shapes.push(shape);
        }
    }
    shapes
}

/// How many pixels of a shape sit on a colour edge inside it.
pub(crate) fn inner_edge_pixels(
    grid: &Grid,
    inside: &[bool],
    shape: &[usize],
    depth: &[u32],
) -> usize {
    let deep = |index: usize| inside[index] && depth[index] >= INNER_DEPTH;
    let smooth: BTreeMap<usize, [u8; 3]> = shape
        .iter()
        .filter(|&&index| deep(index))
        .filter_map(|&index| {
            let own = grid.square(index, 2).filter(|&near| inside[near]);
            Some((index, grid.median(own)?))
        })
        .collect();
    smooth
        .iter()
        .filter(|&(&index, &colour)| {
            let (x, y) = (index % grid.width, index / grid.width);
            [
                (x + INNER_SPAN < grid.width, 1),
                (y + INNER_SPAN < grid.height, grid.width),
            ]
            .into_iter()
            .any(|(fits, stride)| {
                fits && (1..=INNER_SPAN).all(|step| deep(index + step * stride))
                    && distance(colour, smooth[&(index + INNER_SPAN * stride)]) > INNER_CHANGE
            })
        })
        .count()
}

/// Round 2 steps 4 and 5: `Ok(clear)` when the whole shape looks like a letter.
fn shape_check(
    grid: &Grid,
    shape: &[usize],
    depth: &[u32],
    typical_depth: f64,
    shape_count: usize,
) -> Result<bool, &'static str> {
    let extent = bounds(grid.width, shape.iter().copied()).ok_or("empty")?;
    if extent.left == 0
        || extent.top == 0
        || extent.right + 1 == grid.width
        || extent.bottom + 1 == grid.height
    {
        return Err("border");
    }
    let mut inside = vec![false; depth.len()];
    for &index in shape {
        inside[index] = true;
    }
    let (mut edges, mut sharp) = (0usize, 0usize);
    for &index in shape {
        if grid.neighbours(index).all(|next| inside[next]) {
            continue;
        }
        edges += 1;
        sharp += usize::from(grid.square(index, SHARP_REACH).any(|near| {
            !inside[near] && distance(grid.pixels[index], grid.pixels[near]) > COLOUR_JUMP
        }));
    }
    if (sharp as f64) < MIN_SHARP_SHARE * edges as f64 {
        return Err("soft edge");
    }
    let deepest = f64::from(shape.iter().map(|&i| depth[i]).max().unwrap_or(0));
    if deepest > MAX_DEPTH_RATIO * typical_depth {
        return Err("thick");
    }
    if inner_edge_pixels(grid, &inside, shape, depth) as f64 > typical_depth * typical_depth {
        return Err("inner edge");
    }
    Ok(deepest <= CLEAR_DEPTH_RATIO * typical_depth
        && typical_depth >= MIN_TYPICAL_DEPTH
        && shape_count >= MIN_SHAPES)
}

/// Today's result, and the round 2 method's result.
///
/// # Errors
///
/// Returns an error if the area is outside the frame or has no background.
pub fn measure_round_2(frame: &Frame, area: AreaBox, colour: Rgb8) -> Result<(Measured, Measured)> {
    let config = FlatConfig::default();
    let (today, grid, seed) = measure_today(frame, area, colour, &config)?;
    let mut accepted = candidate_text(&grid, &seed);
    let depth = grid.depth(&accepted);
    let shapes = shapes(&grid, &accepted);
    let mut depths: Vec<u32> = shapes
        .iter()
        .map(|shape| shape.iter().map(|&i| depth[i]).max().unwrap_or(0))
        .collect();
    depths.sort_unstable();
    let typical_depth = match depths.len() {
        0 => return Ok((today.clone(), today)),
        n if n % 2 == 1 => f64::from(depths[n / 2]),
        n => f64::from(depths[n / 2 - 1] + depths[n / 2]) / 2.0,
    };

    let (mut clear, mut unclear) = (0usize, 0usize);
    let mut rejected = BTreeMap::new();
    for shape in &shapes {
        if shape.iter().all(|&index| seed[index]) {
            continue;
        }
        match shape_check(&grid, shape, &depth, typical_depth, shapes.len()) {
            Ok(true) => clear += 1,
            Ok(false) => unclear += 1,
            Err(reason) => {
                *rejected.entry(reason).or_insert(0) += 1;
                for &index in shape {
                    accepted[index] = seed[index];
                }
            }
        }
    }
    if clear + unclear == 0 {
        let method = Measured {
            rejected,
            ..today.clone()
        };
        return Ok((today, method));
    }
    let mut method = score(&grid, &accepted, grid.height as f64, colour, &config)?;
    if method.status == Status::Pass.label() && unclear > 0 && today.status != Status::Pass.label()
    {
        method.status = Status::Unverified.label();
    }
    method.clear_pieces = clear;
    method.unclear_pieces = unclear;
    method.rejected = rejected;
    Ok((today, method))
}

/// Today's result, the area's pixels and today's text mask.
fn measure_today(
    frame: &Frame,
    area: AreaBox,
    colour: Rgb8,
    config: &FlatConfig,
) -> Result<(Measured, Grid, Vec<bool>)> {
    let flat = analyse_flat(
        frame,
        &[FlatArea::new(
            area.x,
            area.y,
            area.width,
            area.height,
            colour,
        )],
        config,
    )?;
    let finding = flat.areas[0].finding;
    let today = Measured {
        status: finding.status.label(),
        worst_ratio: finding.worst_ratio,
        median_ratio: finding.median_ratio,
        failing_pct: finding.failing_pct,
        clear_pieces: 0,
        unclear_pieces: 0,
        rejected: BTreeMap::new(),
    };
    let grid = Grid::new(frame, area)?;
    let mut seed = Vec::with_capacity(grid.pixels.len());
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let index = y as usize * frame.width() as usize + x as usize;
            seed.push(flat.classification_map[index] == CLASS_TEXT);
        }
    }
    Ok((today, grid, seed))
}

/// Today's result, and the round 1 method's result for step `s`.
pub fn measure(
    frame: &Frame,
    area: AreaBox,
    colour: Rgb8,
    step: u8,
) -> Result<(Measured, Measured)> {
    let config = FlatConfig::default();
    let (today, grid, mut accepted) = measure_today(frame, area, colour, &config)?;
    let Some(seed) = describe_seed(&grid, &accepted) else {
        return Ok((today.clone(), today));
    };

    let mut waiting = pieces(&grid, &accepted, step);
    let (mut clear, mut unclear) = (0usize, 0usize);
    let mut rejected;
    loop {
        rejected = BTreeMap::new();
        let mut joined = Vec::new();
        waiting.retain(|piece| {
            if !reachable(&grid, &accepted, piece, &seed, step) {
                return true;
            }
            match letter_check(&grid, &accepted, piece, &seed) {
                Ok(is_clear) => {
                    clear += usize::from(is_clear);
                    unclear += usize::from(!is_clear);
                    joined.extend_from_slice(piece);
                    false
                }
                Err(reason) => {
                    *rejected.entry(reason).or_insert(0) += 1;
                    true
                }
            }
        });
        if joined.is_empty() {
            break;
        }
        for index in joined {
            accepted[index] = true;
        }
    }
    if clear + unclear == 0 {
        let method = Measured {
            rejected,
            ..today.clone()
        };
        return Ok((today, method));
    }

    let mut method = score(&grid, &accepted, seed.height, colour, &config)?;
    if method.status == Status::Pass.label() && unclear > 0 {
        method.status = Status::Unverified.label();
    }
    method.clear_pieces = clear;
    method.unclear_pieces = unclear;
    method.rejected = rejected;
    Ok((today, method))
}

/// Steps 5 and 6, apart from the unclear-piece rule.
fn score(
    grid: &Grid,
    accepted: &[bool],
    height: f64,
    colour: Rgb8,
    config: &FlatConfig,
) -> Result<Measured> {
    // Only outline pixels can be the nearest text pixel to a background pixel.
    let outline: Vec<usize> = (0..accepted.len())
        .filter(|&i| accepted[i] && grid.neighbours(i).any(|next| !accepted[next]))
        .collect();
    let half_side = ((height / 4.0).round() as usize).max(2);
    let mut local_colours: BTreeMap<usize, Rgb8> = BTreeMap::new();
    let mut background: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    let mut ratios = Vec::new();
    for index in 0..accepted.len() {
        let near_text = grid
            .square(index, config.edge_radius as usize)
            .any(|near| accepted[near]);
        if near_text {
            continue;
        }
        let (x, y) = (index % grid.width, index / grid.width);
        let nearest = outline
            .iter()
            .copied()
            .min_by_key(|&text| {
                let dx = (text % grid.width).abs_diff(x);
                let dy = (text / grid.width).abs_diff(y);
                (dx * dx + dy * dy, text)
            })
            .context("accepted text has an outline")?;
        let text = *local_colours.entry(nearest).or_insert_with(|| {
            let local = grid.square(nearest, half_side).filter(|&i| accepted[i]);
            let [r, g, b] = grid.median(local).expect("the nearest pixel is text");
            Rgb8::new(r, g, b)
        });
        let pixel = grid.pixels[index];
        *background.entry(pixel).or_insert(0) += 1;
        ratios.push(contrast_ratio(
            text,
            Rgb8::new(pixel[0], pixel[1], pixel[2]),
        ));
    }
    if ratios.is_empty() {
        bail!("no background pixels remain");
    }
    ratios.sort_unstable_by(f64::total_cmp);
    let failing = ratios.iter().filter(|&&r| r < config.threshold).count();
    let failing_pct = 100.0 * failing as f64 / ratios.len() as f64;
    let dominant = background
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(c, _)| Rgb8::new(c[0], c[1], c[2]))
        .context("background pixels are non-empty")?;
    let share = text_share(
        accepted.iter().filter(|&&text| text).count(),
        accepted.len() as u64,
    );
    let status = framecheck_core::area_status(
        failing_pct > config.max_failing_pct,
        reliability(share, dominant, colour, config.max_text_share),
    );
    Ok(Measured {
        status: status.label(),
        worst_ratio: ratios[0],
        median_ratio: ratios[ratios.len() / 2],
        failing_pct,
        clear_pieces: 0,
        unclear_pieces: 0,
        rejected: BTreeMap::new(),
    })
}

/// The three methods of "Finding the text pixels" in `docs/DETECTOR-EVAL.md`.
#[derive(Debug, Clone, Serialize)]
pub struct Compared {
    pub today: Measured,
    pub p: Measured,
    pub q: Measured,
    pub c: &'static str,
}

/// Measure one area with Methods P, Q and C.
///
/// # Errors
///
/// Returns an error if the area is outside the frame or has no background.
pub fn compare(frame: &Frame, area: AreaBox, colour: Rgb8) -> Result<Compared> {
    let config = FlatConfig::default();
    let (today, grid, seed) = measure_today(frame, area, colour, &config)?;
    if !seed.contains(&true) {
        return Ok(Compared {
            c: today.status,
            p: today.clone(),
            q: today.clone(),
            today,
        });
    }
    let follow = follow_colour(&grid, &seed);
    let stand_out = stands_out(frame, area, &grid, &seed)?;
    let (p, p_raw) = check_and_score(&grid, &seed, follow, &today, colour, &config)?;
    let (q, q_raw) = check_and_score(&grid, &seed, stand_out, &today, colour, &config)?;
    Ok(Compared {
        c: if p_raw == q_raw {
            p_raw
        } else {
            Status::Unverified.label()
        },
        today,
        p,
        q,
    })
}

/// Candidate text pixels within `reach` of some bounds, in both directions.
fn median_near(grid: &Grid, text: &[bool], extent: &Bounds, reach: usize) -> Option<[u8; 3]> {
    let columns = extent.left.saturating_sub(reach)..=(extent.right + reach).min(grid.width - 1);
    let rows = extent.top.saturating_sub(reach)..=(extent.bottom + reach).min(grid.height - 1);
    grid.median(
        rows.flat_map(|y| columns.clone().map(move |x| y * grid.width + x))
            .filter(|&index| text[index]),
    )
}

/// Method P: the seed plus every group that continues its colour.
fn follow_colour(grid: &Grid, seed: &[bool]) -> Vec<bool> {
    let reach = grid.width.min(grid.height);
    let mut text = seed.to_vec();
    let mut helpers = seed.to_vec();
    let mut waiting: Vec<(Vec<usize>, [u8; 3], Bounds)> = similar_groups(grid, seed, ROUND_2_STEP)
        .into_iter()
        .filter_map(|group| {
            let extent = bounds(grid.width, group.iter().copied())?;
            let median = grid.median(group.iter().copied())?;
            (!at_border(grid, &extent)).then_some((group, median, extent))
        })
        .collect();
    loop {
        let mut joined = Vec::new();
        waiting.retain(|(group, median, extent)| {
            let continues = |text: Option<[u8; 3]>| {
                text.is_some_and(|text| distance(*median, text) <= COLOUR_JUMP)
            };
            let touches = group.iter().any(|&index| {
                grid.neighbours(index).any(|next| {
                    helpers[next] && distance(grid.pixels[index], grid.pixels[next]) <= ROUND_2_STEP
                })
            });
            let joins = touches
                || {
                    let near: BTreeSet<usize> = group
                        .iter()
                        .flat_map(|&index| grid.square(index, SHARP_REACH))
                        .filter(|&index| helpers[index])
                        .collect();
                    continues(grid.median(near.into_iter()))
                }
                || (group.len() >= MIN_PIECE_PIXELS
                    && continues(median_near(grid, &helpers, extent, reach)));
            if joins {
                joined.push(group.clone());
            }
            !joins
        });
        if joined.is_empty() {
            return text;
        }
        for group in joined {
            for &index in &group {
                text[index] = true;
                helpers[index] |= group.len() >= MIN_PIECE_PIXELS;
            }
        }
    }
}

/// Method Q: the seed plus every part that differs from its surroundings and
/// either holds seed text or has the colour of nearby text.
fn stands_out(frame: &Frame, area: AreaBox, grid: &Grid, seed: &[bool]) -> Result<Vec<bool>> {
    let reach = grid.width.min(grid.height);
    let spacing = (reach / 12).max(1);
    let background = LocalBackground::new(frame, area, reach as u32, spacing)?;
    let different: Vec<bool> = (0..seed.len())
        .map(|index| {
            let local = background.at(index % grid.width, index / grid.width);
            distance(grid.pixels[index], local) > COLOUR_JUMP
        })
        .collect();
    let mut text = seed.to_vec();
    let mut waiting = Vec::new();
    for part in shapes(grid, &different) {
        if part.iter().filter(|&&index| seed[index]).count() >= MIN_PIECE_PIXELS {
            for index in part {
                text[index] = true;
            }
        } else if let (Some(median), Some(extent)) = (
            grid.median(part.iter().copied()),
            bounds(grid.width, part.iter().copied()),
        ) {
            waiting.push((part, median, extent));
        }
    }
    loop {
        let mut joined = Vec::new();
        waiting.retain(|(part, median, extent)| {
            let joins = median_near(grid, &text, extent, reach)
                .is_some_and(|near| distance(*median, near) <= COLOUR_JUMP);
            if joins {
                joined.extend_from_slice(part);
            }
            !joins
        });
        if joined.is_empty() {
            return Ok(text);
        }
        for index in joined {
            text[index] = true;
        }
    }
}

/// The median colour around each point of a coarse grid over an area.
pub(crate) struct LocalBackground {
    spacing: usize,
    columns: usize,
    rows: usize,
    colours: Vec<[u8; 3]>,
}

impl LocalBackground {
    pub(crate) fn new(frame: &Frame, area: AreaBox, reach: u32, spacing: usize) -> Result<Self> {
        let columns = (area.width as usize).div_ceil(spacing);
        let rows = (area.height as usize).div_ceil(spacing);
        let mut colours = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            for column in 0..columns {
                let x = area.x + (column * spacing) as u32;
                let y = area.y + (row * spacing) as u32;
                let mut channels: [Vec<u8>; 3] = Default::default();
                let down = y.saturating_sub(reach)..=(y + reach).min(frame.height() - 1);
                for near_y in down.step_by(spacing) {
                    let across = x.saturating_sub(reach)..=(x + reach).min(frame.width() - 1);
                    for near_x in across.step_by(spacing) {
                        let p = frame.pixel(near_x, near_y).context("inside the frame")?;
                        channels[0].push(p.r);
                        channels[1].push(p.g);
                        channels[2].push(p.b);
                    }
                }
                colours.push(channels.map(|mut channel| {
                    channel.sort_unstable();
                    channel[channel.len() / 2]
                }));
            }
        }
        Ok(Self {
            spacing,
            columns,
            rows,
            colours,
        })
    }

    pub(crate) fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let nearest =
            |value: usize, count: usize| ((value + self.spacing / 2) / self.spacing).min(count - 1);
        self.colours[nearest(y, self.rows) * self.columns + nearest(x, self.columns)]
    }
}

fn at_border(grid: &Grid, extent: &Bounds) -> bool {
    extent.left == 0
        || extent.top == 0
        || extent.right + 1 == grid.width
        || extent.bottom + 1 == grid.height
}

/// Check every shape with added pixels, then score. Returns the result and its
/// status before the unclear-shape rule.
fn check_and_score(
    grid: &Grid,
    seed: &[bool],
    mut text: Vec<bool>,
    today: &Measured,
    colour: Rgb8,
    config: &FlatConfig,
) -> Result<(Measured, &'static str)> {
    let depth = grid.depth(&text);
    let shapes = shapes(grid, &text);
    let mut depths: Vec<u32> = shapes
        .iter()
        .map(|shape| shape.iter().map(|&i| depth[i]).max().unwrap_or(0))
        .collect();
    depths.sort_unstable();
    let typical_depth = match depths.len() {
        0 => return Ok((today.clone(), today.status)),
        n if n % 2 == 1 => f64::from(depths[n / 2]),
        n => f64::from(depths[n / 2 - 1] + depths[n / 2]) / 2.0,
    };
    let (mut clear, mut unclear) = (0usize, 0usize);
    let mut rejected = BTreeMap::new();
    let mut touches_border = false;
    for shape in &shapes {
        touches_border |=
            bounds(grid.width, shape.iter().copied()).is_some_and(|b| at_border(grid, &b));
        if shape.iter().all(|&index| seed[index]) {
            continue;
        }
        match shape_check(grid, shape, &depth, typical_depth, shapes.len()) {
            Ok(true) => clear += 1,
            Ok(false) => unclear += 1,
            Err(reason) => {
                *rejected.entry(reason).or_insert(0) += 1;
                for &index in shape {
                    text[index] = seed[index];
                }
            }
        }
    }
    let mut config = *config;
    if !touches_border && rejected.is_empty() {
        config.max_text_share = HEAVY_TEXT_SHARE;
    }
    let reach = grid.width.min(grid.height) as f64;
    let mut measured = score(grid, &text, reach, colour, &config)?;
    let raw = measured.status;
    if raw == Status::Pass.label() && unclear > 0 && today.status != Status::Pass.label() {
        measured.status = Status::Unverified.label();
    }
    measured.clear_pieces = clear;
    measured.unclear_pieces = unclear;
    measured.rejected = rejected;
    Ok((measured, raw))
}

pub(crate) fn parse_colour(hex: &str) -> Result<Rgb8> {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).context("colour hex")?;
    let [_, r, g, b] = value.to_be_bytes();
    Ok(Rgb8::new(r, g, b))
}

pub(crate) fn load(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let rgb = decode_rgb(path).with_context(|| format!("decoding {}", path.display()))?;
    let rgba = rgb.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    Ok((rgb.width(), rgb.height(), rgba))
}

/// Run the generated cases, then the 360 corpus boxes. Prints as it goes.
///
/// # Errors
///
/// Returns an error if the cases were not drawn, the corpus cannot be read or a
/// cached probability map is missing.
pub fn run(repo_root: &Path, folder: &Path, methods: &[Method]) -> Result<Vec<Row>> {
    let cases: Vec<Case> = serde_json::from_str(
        &std::fs::read_to_string(folder.join("cases.json"))
            .context("reading cases.json; run colour-drift-cases.py first")?,
    )?;
    let mut rows = Vec::new();
    for &method_kind in methods {
        println!("\n{}: generated cases", method_kind.label());
        let mut met = 0usize;
        for case in &cases {
            let (width, height, rgba) = load(&folder.join(&case.file))?;
            let frame = Frame::new(width, height, &rgba, 0.0)?;
            let [x, y, width, height] = case.area;
            let area = AreaBox {
                x,
                y,
                width,
                height,
            };
            let (today, method) = method_kind.measure(&frame, area, parse_colour(&case.colour)?)?;
            let ok = if case.required == "not-pass" {
                method.status != "pass"
            } else {
                method.status == case.required
            };
            met += usize::from(ok);
            println!(
                "  {} {:8} needs {:8} today {:10} method {:10} worst {:5.2} median {:5.2} failing {:5.2}% clear {} unclear {} rejected {:?}",
                if ok { "ok " } else { "BAD" },
                case.file,
                case.required,
                today.status,
                method.status,
                method.worst_ratio,
                method.median_ratio,
                method.failing_pct,
                method.clear_pieces,
                method.unclear_pieces,
                method.rejected,
            );
            rows.push(Row {
                image: case.file.clone(),
                detail: case.required.clone(),
                method_name: method_kind.label(),
                today,
                method,
            });
        }
        println!("  {met} of {} cases met", cases.len());
    }

    let images = colour_eval::load_images(repo_root)?;
    let output = cached_model_output(repo_root, &images)?;
    for &method_kind in methods {
        println!(
            "\n{}: corpus boxes whose status changes",
            method_kind.label()
        );
        let mut changes: BTreeMap<String, usize> = BTreeMap::new();
        let (mut boxes, mut used) = (0usize, 0usize);
        for image in &images {
            let (width, height, rgba) = load(&image.path)?;
            let frame = Frame::new(width, height, &rgba, 0.0)?;
            let model_boxes = colour_eval::model_boxes(image, &output)?
                .with_context(|| format!("{}: no cached model boxes", image.name))?;
            for (index, label) in image.labels.iter().enumerate() {
                let (_, _, area) =
                    colour_eval::best_model_match(&model_boxes, label.area, width, height);
                let area = area.context("labelled line has no model box")?;
                for kind in Perturbation::ALL {
                    let stress = perturb(area, kind, width, height);
                    let (today, method) = method_kind.measure(&frame, stress, label.colour)?;
                    boxes += 1;
                    used += usize::from(method.clear_pieces + method.unclear_pieces > 0);
                    *changes
                        .entry(format!("{} to {}", today.status, method.status))
                        .or_insert(0) += 1;
                    if today.status != method.status {
                        println!(
                            "  {} line {} {}: {} to {}, failing {:.2}% to {:.2}%, clear {} unclear {}",
                            image.name,
                            index + 1,
                            kind.label(),
                            today.status,
                            method.status,
                            today.failing_pct,
                            method.failing_pct,
                            method.clear_pieces,
                            method.unclear_pieces,
                        );
                    }
                    rows.push(Row {
                        image: image.name.clone(),
                        detail: format!("line {} {}", index + 1, kind.label()),
                        method_name: method_kind.label(),
                        today,
                        method,
                    });
                }
            }
        }
        println!("  {boxes} boxes, {used} used extra pieces: {changes:?}");
    }
    Ok(rows)
}

/// Compare the three methods on the drift cases and the 360 corpus boxes.
///
/// # Errors
///
/// Returns an error if the cases or the cached probability maps are missing.
pub fn compare_other_sets(repo_root: &Path, drift: &Path) -> Result<()> {
    let cases: Vec<Case> =
        serde_json::from_str(&std::fs::read_to_string(drift.join("cases.json"))?)?;
    println!("\ndrift cases: file, required, today, P, Q, C");
    for case in &cases {
        let (width, height, rgba) = load(&drift.join(&case.file))?;
        let frame = Frame::new(width, height, &rgba, 0.0)?;
        let [x, y, width, height] = case.area;
        let area = AreaBox {
            x,
            y,
            width,
            height,
        };
        let result = compare(&frame, area, parse_colour(&case.colour)?)?;
        println!(
            "  {:8} {:9} {:10} {:10} {:10} {:10}",
            case.file,
            case.required,
            result.today.status,
            result.p.status,
            result.q.status,
            result.c
        );
    }

    let images = colour_eval::load_images(repo_root)?;
    let output = cached_model_output(repo_root, &images)?;
    let mut changes: BTreeMap<String, usize> = BTreeMap::new();
    println!("\ncorpus boxes that change from fail to pass");
    for image in &images {
        let (width, height, rgba) = load(&image.path)?;
        let frame = Frame::new(width, height, &rgba, 0.0)?;
        let boxes = colour_eval::model_boxes(image, &output)?.context("no cached boxes")?;
        for (index, label) in image.labels.iter().enumerate() {
            let (_, _, area) = colour_eval::best_model_match(&boxes, label.area, width, height);
            let area = area.context("labelled line has no model box")?;
            for kind in Perturbation::ALL {
                let result = compare(&frame, perturb(area, kind, width, height), label.colour)?;
                for (name, status) in [
                    ("P", result.p.status),
                    ("Q", result.q.status),
                    ("C", result.c),
                ] {
                    let before = result.today.status;
                    *changes
                        .entry(format!("{name}: {before} to {status}"))
                        .or_insert(0) += 1;
                    if before == "fail" && status == "pass" {
                        println!(
                            "  {name} {} line {} {}",
                            image.name,
                            index + 1,
                            kind.label()
                        );
                    }
                }
            }
        }
    }
    println!("corpus totals {changes:#?}");
    Ok(())
}

/// Print both steps for one box on an image that is not in the corpus.
///
/// # Errors
///
/// Returns an error if the image cannot be read or the box is outside it.
pub fn print_local(path: &Path, area: AreaBox, colour: Rgb8) -> Result<()> {
    let (width, height, rgba) = load(path)?;
    let frame = Frame::new(width, height, &rgba, 0.0)?;
    let result = compare(&frame, area, colour)?;
    println!("P {:?}\nQ {:?}\nC {}", result.p, result.q, result.c);
    for method_kind in METHODS {
        let (today, method) = method_kind.measure(&frame, area, colour)?;
        println!(
            "{}\n  today  {today:?}\n  method {method:?}",
            method_kind.label()
        );
    }
    Ok(())
}
