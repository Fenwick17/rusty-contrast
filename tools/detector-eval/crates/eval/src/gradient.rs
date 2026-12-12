//! Dev-only: gradient text measured from the image alone.
//!
//! See "Gradient text from the image alone" in `docs/DETECTOR-EVAL.md`. The sets
//! are drawn by `tools/detector-eval/gradient-cases.py`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use framecheck_core::report::AreaBox;
use framecheck_core::{
    FlatArea, FlatConfig, Frame, Rgb8, TextColourConfidence, analyse_flat, contrast_ratio,
    estimate_text_colour,
};
use serde::{Deserialize, Serialize};

use crate::candidates::EvalPaths;
use crate::colour_box_robustness::{Perturbation, cached_model_output, perturb};
use crate::colour_drift::{
    Bounds, Grid, LocalBackground, bounds, distance, inner_edge_pixels, load, parse_colour, shapes,
    similar_groups,
};
use crate::colour_eval;

const TOLERANCE: u8 = 12;
const STEP: u8 = 8;
const JUMP: u8 = 24;
const MIN_GROUP: usize = 8;
const NEAR: usize = 3;
const MIN_SHARP_SHARE: f64 = 0.80;
const MAX_DEPTH_RATIO: f64 = 1.75;
/// A pixel this far from its surroundings is a strong sign of text.
const STANDS_OUT: u8 = 48;
/// The text found must account for this share of what stands out.
const EXPLAINED_SHARE: f64 = 0.80;
/// A straight run longer than this many shape heights is not part of a letter.
const MAX_RUN_HEIGHTS: f64 = 1.2;

/// No stroke is thicker than this, as depth against the tallest shape.
const MAX_DEPTH_HEIGHTS: f64 = 0.22;
/// A pass needs to hold with a little more contrast than the limit, otherwise it is too close to call.
const CLOSE_RATIO: f64 = 4.95;
/// Blur alone can push pixels of thin text under the limit, so thin text (by
/// depth) needs a larger share to be a clear Fail. Thick text measures cleanly,
/// so it needs a smaller share to be a clear Pass.
const THIN_DEPTH: f64 = 2.0;
const THIN_FAIL_PCT: f64 = 15.0;
const THICK_PASS_PCT: f64 = 3.0;

/// A shape this tall, against the tallest, is used to learn the stroke depth.
const TALL_SHARE: f64 = 0.40;

/// How many further colours may be picked up, and how much must be left over to
/// look for another.
const MAX_COLOURS: usize = 5;
const LEFT_OVER_SHARE: f64 = 0.03;

/// Blurred edges lie between the text and its background in brightness. A pixel
/// this far outside that is something else, and enough of them, against the text,
/// suggest an outline. JPEG smears colour, so colour is not used.
const OWN_BRIGHTNESS: f64 = 40.0;
const OUTLINE_SHARE: f64 = 0.20;

/// One decoded image: width, height and RGBA bytes.
type Decoded = (u32, u32, Vec<u8>);

/// Why a result is what it is.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    pub status: &'static str,
    pub reason: String,
    pub failing_pct: f64,
    pub near_failing_pct: f64,
    pub worst: f64,
    pub typical_depth: f64,
    pub rejected: BTreeMap<&'static str, usize>,
}

impl Answer {
    fn with_status(status: &'static str) -> Self {
        Self {
            status,
            ..Self::unverified("")
        }
    }

    fn unverified(reason: &str) -> Self {
        Self {
            status: "unverified",
            reason: reason.to_string(),
            failing_pct: 0.0,
            near_failing_pct: 0.0,
            worst: 0.0,
            typical_depth: 0.0,
            rejected: BTreeMap::new(),
        }
    }
}

/// The part of the picture the method looks at: the area and a margin.
struct Window {
    grid: Grid,
    /// The area inside the window.
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl Window {
    fn new(frame: &Frame, area: AreaBox) -> Result<Self> {
        let margin = (area.width.min(area.height) / 4).max(8);
        let x = area.x.saturating_sub(margin);
        let y = area.y.saturating_sub(margin);
        let right = (area.x + area.width + margin).min(frame.width());
        let bottom = (area.y + area.height + margin).min(frame.height());
        Ok(Self {
            grid: Grid::new(
                frame,
                AreaBox {
                    x,
                    y,
                    width: right - x,
                    height: bottom - y,
                },
            )?,
            left: (area.x - x) as usize,
            top: (area.y - y) as usize,
            width: area.width as usize,
            height: area.height as usize,
        })
    }

    fn in_area(&self, index: usize) -> bool {
        let (x, y) = (index % self.grid.width, index / self.grid.width);
        (self.left..self.left + self.width).contains(&x)
            && (self.top..self.top + self.height).contains(&y)
    }
}

/// Text found from one starting colour.
struct Found {
    text: Vec<bool>,
    typical_depth: f64,
    tallest: usize,
    rejected: BTreeMap<&'static str, usize>,
}

/// How far a group's colour is from the closest text, comparing the two sides
/// that face each other, looking out to `reach`.
fn facing_difference(
    grid: &Grid,
    text: &[bool],
    group: &[usize],
    extent: &Bounds,
    reach: usize,
) -> Option<u8> {
    let around = |b: &Bounds, look: usize| Bounds {
        left: b.left.saturating_sub(look),
        right: (b.right + look).min(grid.width - 1),
        top: b.top.saturating_sub(look),
        bottom: (b.bottom + look).min(grid.height - 1),
    };
    let mut look = 4;
    loop {
        let wide = around(extent, look.min(reach));
        let found: Vec<usize> = (wide.top..=wide.bottom)
            .flat_map(|y| (wide.left..=wide.right).map(move |x| y * grid.width + x))
            .filter(|&index| text[index])
            .collect();
        if found.len() >= MIN_GROUP {
            let facing = around(
                &bounds(grid.width, found.iter().copied())?,
                look.min(reach) + 4,
            );
            let side: Vec<usize> = group
                .iter()
                .copied()
                .filter(|&index| {
                    (facing.left..=facing.right).contains(&(index % grid.width))
                        && (facing.top..=facing.bottom).contains(&(index / grid.width))
                })
                .collect();
            let side = if side.len() >= MIN_GROUP {
                &side
            } else {
                group
            };
            return Some(distance(
                grid.median(side.iter().copied())?,
                grid.median(found.into_iter())?,
            ));
        }
        if look >= reach {
            return None;
        }
        look += look / 2;
    }
}

/// Follow the text colour from group to group.
fn follow(grid: &Grid, seed: &[bool], contrast: &[u8], reach: usize) -> Vec<bool> {
    let mut text = seed.to_vec();
    let mut helpers = seed.to_vec();
    let mut waiting: Vec<(Vec<usize>, [u8; 3], Bounds)> = similar_groups(grid, seed, STEP)
        .into_iter()
        .filter_map(|group| {
            let extent = bounds(grid.width, group.iter().copied())?;
            let median = grid.median(group.iter().copied())?;
            // Text differs from its own surroundings; a patch of background does not.
            let mut differs: Vec<u8> = group.iter().map(|&i| contrast[i]).collect();
            differs.sort_unstable();
            (differs[differs.len() / 2] > JUMP).then_some((group, median, extent))
        })
        .collect();
    loop {
        let mut joined = Vec::new();
        waiting.retain(|(group, median, extent)| {
            let continues =
                |text: Option<[u8; 3]>| text.is_some_and(|text| distance(*median, text) <= JUMP);
            let touches = group.iter().any(|&index| {
                grid.neighbours(index).any(|next| {
                    helpers[next] && distance(grid.pixels[index], grid.pixels[next]) <= STEP
                })
            });
            let joins = touches
                || {
                    let near: BTreeSet<usize> = group
                        .iter()
                        .flat_map(|&index| grid.square(index, NEAR))
                        .filter(|&index| helpers[index])
                        .collect();
                    continues(grid.median(near.into_iter()))
                }
                || (group.len() >= MIN_GROUP
                    && facing_difference(grid, &helpers, group, extent, reach)
                        .is_some_and(|difference| difference <= JUMP));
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
                helpers[index] |= group.len() >= MIN_GROUP;
            }
        }
    }
}

fn median_depth(mut depths: Vec<u32>) -> f64 {
    depths.sort_unstable();
    match depths.len() {
        0 => 0.0,
        n if n % 2 == 1 => f64::from(depths[n / 2]),
        n => f64::from(depths[n / 2 - 1] + depths[n / 2]) / 2.0,
    }
}

fn letter_problem(
    grid: &Grid,
    shape: &[usize],
    depth: &[u32],
    typical: f64,
    count: usize,
    tallest: usize,
) -> Option<&'static str> {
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
        sharp +=
            usize::from(grid.square(index, NEAR).any(|near| {
                !inside[near] && distance(grid.pixels[index], grid.pixels[near]) > JUMP
            }));
    }
    if (sharp as f64) < MIN_SHARP_SHARE * edges as f64 {
        return Some("soft edge");
    }
    let deepest = f64::from(shape.iter().map(|&i| depth[i]).max().unwrap_or(0));
    if deepest > MAX_DEPTH_HEIGHTS * tallest as f64 {
        return Some("thick");
    }
    if count >= 3 && deepest > (MAX_DEPTH_RATIO * typical).max(typical + 2.0) {
        return Some("thick");
    }
    if let Some(b) = bounds(grid.width, shape.iter().copied()) {
        let limit = MAX_RUN_HEIGHTS * tallest as f64;
        let longest = (b.top..=b.bottom)
            .map(|y| {
                let mut run = 0usize;
                (b.left..=b.right)
                    .map(|x| {
                        run = if inside[y * grid.width + x] {
                            run + 1
                        } else {
                            0
                        };
                        run
                    })
                    .max()
                    .unwrap_or(0)
            })
            .max()
            .unwrap_or(0);
        if longest as f64 > limit {
            return Some("long run");
        }
    }
    (inner_edge_pixels(grid, &inside, shape, depth) as f64 > typical * typical)
        .then_some("inner edge")
}

/// Everything that continues one colour, before any letter check.
fn continue_from(window: &Window, around: &Surroundings, colour: [u8; 3]) -> Vec<bool> {
    let seed: Vec<bool> = window
        .grid
        .pixels
        .iter()
        .map(|&pixel| distance(pixel, colour) <= TOLERANCE)
        .collect();
    follow(
        &window.grid,
        &seed,
        &around.contrast,
        window.width.min(window.height),
    )
}

/// Keep the shapes that look like letters. A rejected shape is background.
fn check_letters(window: &Window, mut text: Vec<bool>) -> Found {
    let grid = &window.grid;
    let depth = grid.depth(&text);
    let shapes = shapes(grid, &text);
    let heights: Vec<usize> = shapes
        .iter()
        .filter_map(|shape| bounds(grid.width, shape.iter().copied()))
        .map(|b| b.bottom - b.top + 1)
        .collect();
    let tallest = heights.iter().copied().max().unwrap_or(0);
    // Specks and dots say nothing about the stroke, so only tall shapes count.
    let typical_depth = median_depth(
        shapes
            .iter()
            .zip(&heights)
            .filter(|&(_, &height)| height as f64 >= TALL_SHARE * tallest as f64)
            .map(|(shape, _)| shape.iter().map(|&i| depth[i]).max().unwrap_or(0))
            .collect(),
    );
    let mut rejected = BTreeMap::new();
    for shape in &shapes {
        if let Some(problem) =
            letter_problem(grid, shape, &depth, typical_depth, shapes.len(), tallest)
        {
            *rejected.entry(problem).or_insert(0) += 1;
            for &index in shape {
                text[index] = false;
            }
        }
    }
    Found {
        text,
        typical_depth,
        tallest,
        rejected,
    }
}

/// For every pixel, the nearest text pixel and how far away it is.
fn nearest_text(grid: &Grid, text: &[bool]) -> (Vec<usize>, Vec<u32>) {
    let mut nearest: Vec<usize> = vec![usize::MAX; text.len()];
    let mut far = vec![0u32; text.len()];
    let mut front: Vec<usize> = (0..text.len()).filter(|&i| text[i]).collect();
    for &index in &front {
        nearest[index] = index;
    }
    let mut step = 0;
    while !front.is_empty() {
        step += 1;
        let mut reached = Vec::new();
        for &index in &front {
            for next in grid.square(index, 1) {
                if nearest[next] == usize::MAX {
                    nearest[next] = nearest[index];
                    far[next] = step;
                    reached.push(next);
                }
            }
        }
        front = reached;
    }
    (nearest, far)
}

fn score(window: &Window, around: &Surroundings, found: &Found) -> Answer {
    let grid = &window.grid;
    let (nearest, far) = nearest_text(grid, &found.text);
    let reach = window.width.min(window.height);
    let near_band = (reach / 4).max(4) as u32;
    let half_side = (found.typical_depth as usize * 2)
        .max(found.tallest / 4)
        .max(2);
    let mut colours: BTreeMap<usize, Rgb8> = BTreeMap::new();
    let (mut all, mut failing, mut near, mut near_failing) = (0usize, 0usize, 0usize, 0usize);
    let mut close = 0usize;
    let mut worst = f64::INFINITY;
    for index in 0..grid.pixels.len() {
        if !window.in_area(index) || far[index] <= edge_radius(found.typical_depth) {
            continue;
        }
        let text = *colours.entry(nearest[index]).or_insert_with(|| {
            // Blurred edges are dimmer than the real colour, so read it from the
            // quarter of the nearby text that stands out most.
            let mut local: Vec<usize> = grid
                .square(nearest[index], half_side)
                .filter(|&i| found.text[i])
                .collect();
            local.sort_by_key(|&i| std::cmp::Reverse(around.contrast[i]));
            local.truncate(local.len().div_ceil(4));
            let [r, g, b] = grid
                .median(local.into_iter())
                .expect("the nearest pixel is text");
            Rgb8::new(r, g, b)
        });
        let [r, g, b] = grid.pixels[index];
        let ratio = contrast_ratio(text, Rgb8::new(r, g, b));
        worst = worst.min(ratio);
        let fails = usize::from(ratio < 4.5);
        close += usize::from(ratio < CLOSE_RATIO);
        all += 1;
        failing += fails;
        if far[index] <= near_band {
            near += 1;
            near_failing += fails;
        }
    }
    let share = |part: usize, whole: usize| 100.0 * part as f64 / whole.max(1) as f64;
    let failing_pct = share(failing, all);
    let thin = found.typical_depth <= THIN_DEPTH;
    let (status, reason) = if thin && failing_pct > 5.0 && failing_pct <= THIN_FAIL_PCT {
        ("unverified", "too close to call")
    } else if failing_pct > 5.0 {
        ("fail", "")
    } else if !found.rejected.is_empty() {
        ("unverified", "a shape was rejected")
    } else if share(close, all) > 5.0 || (!thin && failing_pct > THICK_PASS_PCT) {
        ("unverified", "too close to call")
    } else {
        ("pass", "")
    };
    Answer {
        status,
        reason: reason.to_string(),
        failing_pct,
        near_failing_pct: share(near_failing, near),
        worst,
        typical_depth: found.typical_depth,
        rejected: found.rejected.clone(),
    }
}

fn edge_radius(_typical_depth: f64) -> u32 {
    2
}

/// What differs from its surroundings inside the area.
struct Surroundings {
    local: Vec<[u8; 3]>,
    contrast: Vec<u8>,
    standing_out: Vec<usize>,
}

impl Surroundings {
    fn new(frame: &Frame, area: AreaBox, window: &Window) -> Result<Self> {
        let grid = &window.grid;
        let reach = window.width.min(window.height);
        let whole = AreaBox {
            x: area.x - window.left as u32,
            y: area.y - window.top as u32,
            width: grid.width as u32,
            height: grid.height as u32,
        };
        let background = LocalBackground::new(frame, whole, reach as u32, (reach / 12).max(1))?;
        let local: Vec<[u8; 3]> = (0..grid.pixels.len())
            .map(|index| background.at(index % grid.width, index / grid.width))
            .collect();
        let contrast: Vec<u8> = (local.iter().zip(&grid.pixels))
            .map(|(&local, &pixel)| distance(pixel, local))
            .collect();
        let standing_out = (0..contrast.len())
            .filter(|&index| window.in_area(index) && contrast[index] > STANDS_OUT)
            .collect();
        Ok(Self {
            local,
            contrast,
            standing_out,
        })
    }

    /// What stands out and is not within 2 px of the text.
    fn unexplained(&self, grid: &Grid, text: &[bool]) -> Vec<usize> {
        if !text.contains(&true) {
            return self.standing_out.clone();
        }
        let (_, far) = nearest_text(grid, text);
        let mut left = self.standing_out.clone();
        left.retain(|&index| far[index] > 2);
        left
    }
}

/// Find the text from the commonest colour that stands out, then pick up further
/// colours while something that stands out is left over. `None` when too much stays left over.
fn find_all(window: &Window, around: &Surroundings) -> Option<Vec<bool>> {
    let grid = &window.grid;
    let total = around.standing_out.len() as f64;
    let mut text = vec![false; grid.pixels.len()];
    for _ in 0..=MAX_COLOURS {
        let left = around.unexplained(grid, &text);
        if (left.len() as f64) < LEFT_OVER_SHARE * total {
            break;
        }
        // The middle of a stroke stands out more than its blurred edges.
        let centres: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&index| {
                grid.square(index, 1)
                    .all(|near| around.contrast[near] <= around.contrast[index])
            })
            .collect();
        let mut buckets: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
        for &index in if centres.is_empty() { &left } else { &centres } {
            buckets
                .entry(grid.pixels[index].map(|channel| channel >> 4))
                .or_default()
                .push(index);
        }
        let common = buckets.values().max_by_key(|pixels| pixels.len())?;
        let more = continue_from(window, around, grid.median(common.iter().copied())?);
        for (text, more) in text.iter_mut().zip(more) {
            *text |= more;
        }
    }
    let left = around.unexplained(grid, &text).len() as f64;
    let pixels: Vec<usize> = (0..text.len()).filter(|&i| text[i]).collect();
    let distinct = pixels
        .iter()
        .filter(|&&i| around.contrast[i] > JUMP)
        .count() as f64;
    (left <= (1.0 - EXPLAINED_SHARE) * total && distinct >= EXPLAINED_SHARE * pixels.len() as f64)
        .then_some(text)
}

/// Perceived brightness, 0 to 255 (Rec. 601 weights, as JPEG stores it).
fn brightness([r, g, b]: [u8; 3]) -> f64 {
    0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)
}

/// Whether another strong colour hugs the text, as an outline does.
fn looks_outlined(window: &Window, around: &Surroundings, text: &[bool]) -> bool {
    let grid = &window.grid;
    let (nearest, far) = nearest_text(grid, text);
    let own = around
        .standing_out
        .iter()
        .filter(|&&i| (1..=NEAR as u32).contains(&far[i]))
        .filter(|&&i| {
            let text = brightness(grid.pixels[nearest[i]]);
            let local = brightness(around.local[i]);
            let own = brightness(grid.pixels[i]);
            own < text.min(local) - OWN_BRIGHTNESS || own > text.max(local) + OWN_BRIGHTNESS
        })
        .count();
    let size = (0..text.len())
        .filter(|&i| text[i] && window.in_area(i))
        .count();
    own as f64 > OUTLINE_SHARE * size as f64
}

/// Check the letters, then score.
fn measure(window: &Window, around: &Surroundings, text: Vec<bool>) -> Answer {
    let found = check_letters(window, text);
    if found.text.contains(&true) {
        score(window, around, &found)
    } else {
        Answer::unverified("no letters found")
    }
}

/// Measure an area whose text colour is known.
///
/// Only that colour and its gradual changes count as text. When a shape does not
/// look like lettering the answer is today's: pixels close to the colour are text.
pub fn with_colour(frame: &Frame, area: AreaBox, colour: Rgb8) -> Result<Answer> {
    let window = Window::new(frame, area)?;
    let around = Surroundings::new(frame, area, &window)?;
    let text = continue_from(&window, &around, [colour.r, colour.g, colour.b]);
    let answer = measure(&window, &around, text);
    if answer.rejected.is_empty() && answer.status != "unverified" {
        return Ok(answer);
    }
    let flat = analyse_flat(
        frame,
        &[FlatArea::new(
            area.x,
            area.y,
            area.width,
            area.height,
            colour,
        )],
        &FlatConfig::default(),
    )?;
    let finding = flat.areas[0].finding;
    Ok(Answer {
        status: finding.status.label(),
        reason: "as today".to_string(),
        failing_pct: finding.failing_pct,
        near_failing_pct: finding.failing_pct,
        worst: finding.worst_ratio,
        ..answer
    })
}

/// Measure an area from the image alone.
///
/// What stands out is tried first, because it must account for nearly all of
/// itself. A High estimate is the fallback, and only when that colour stands out.
pub fn from_image(frame: &Frame, area: AreaBox) -> Result<Answer> {
    let window = Window::new(frame, area)?;
    let around = Surroundings::new(frame, area, &window)?;
    let mut rejected = false;
    if let Some(text) = find_all(&window, &around) {
        if looks_outlined(&window, &around, &text) {
            return Ok(Answer::unverified("looks outlined"));
        }
        let answer = measure(&window, &around, text);
        if answer.rejected.is_empty() {
            return Ok(answer);
        }
        rejected = true;
    }
    let estimate = estimate_text_colour(frame, area)?;
    if let (TextColourConfidence::High, Some(colour)) = (estimate.confidence, estimate.colour) {
        let wanted = [colour.r, colour.g, colour.b];
        let mut differs: Vec<u8> = (0..window.grid.pixels.len())
            .filter(|&i| window.in_area(i) && distance(window.grid.pixels[i], wanted) <= TOLERANCE)
            .map(|i| around.contrast[i])
            .collect();
        differs.sort_unstable();
        if differs
            .get(differs.len() / 2)
            .is_some_and(|&d| d > STANDS_OUT)
        {
            let text = continue_from(&window, &around, wanted);
            if looks_outlined(&window, &around, &text) {
                return Ok(Answer::unverified("looks outlined"));
            }
            let mut answer = measure(&window, &around, text);
            if rejected && answer.status == "pass" {
                answer.status = "unverified";
                answer.reason = "a shape was rejected".to_string();
            }
            return Ok(answer);
        }
    }
    Ok(Answer::unverified("cannot tell the text from the picture"))
}

/// What the page does today: measure with a High estimate, otherwise ask.
fn page_today(frame: &Frame, area: AreaBox) -> Result<&'static str> {
    let estimate = estimate_text_colour(frame, area)?;
    let (TextColourConfidence::High, Some(colour)) = (estimate.confidence, estimate.colour) else {
        return Ok("unverified");
    };
    let flat = analyse_flat(
        frame,
        &[FlatArea::new(
            area.x,
            area.y,
            area.width,
            area.height,
            colour,
        )],
        &FlatConfig::default(),
    )?;
    Ok(flat.areas[0].finding.status.label())
}

#[derive(Debug, Deserialize)]
struct Measurement {
    status: String,
    failing_pct: f64,
}

#[derive(Debug, Deserialize)]
struct Truth {
    #[serde(rename = "box")]
    whole_box: Measurement,
}

#[derive(Debug, Deserialize)]
struct Case {
    name: String,
    group: String,
    font: String,
    size: String,
    fill: String,
    trap: Option<String>,
    #[serde(rename = "box")]
    box_kind: String,
    area: [u32; 4],
    truth: Truth,
}

#[derive(Debug, Serialize)]
struct Row {
    file: String,
    box_kind: String,
    group: String,
    expected: String,
    expected_failing_pct: f64,
    answer: Answer,
    page_today: &'static str,
}

/// Run one set, and on the development set also the real-image checks.
///
/// # Errors
///
/// Returns an error if the set was not drawn or an image cannot be read.
pub fn run(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let held_out = std::env::args().any(|arg| arg == "--held-out");
    let name = if held_out {
        "gradient-held-out"
    } else {
        "gradient-dev"
    };
    let folder = paths.output_dir.join(name);
    let cases: Vec<Case> = serde_json::from_str(
        &std::fs::read_to_string(folder.join("cases.json"))
            .context("reading cases.json; run gradient-cases.py first")?,
    )?;
    if std::env::args().any(|arg| arg == "--real") {
        return real_images(repo_root);
    }
    let mut rows = Vec::new();
    // Per key: files, pass, fail, unverified.
    let mut readable: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let mut unreadable: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    for extension in ["png", "jpg"] {
        let mut loaded: Option<(String, Decoded)> = None;
        for case in &cases {
            let file = format!("{}.{extension}", case.name);
            if loaded.as_ref().is_none_or(|(name, _)| *name != file) {
                loaded = Some((file.clone(), load(&folder.join(&file))?));
            }
            let (_, (width, height, rgba)) = loaded.as_ref().context("just loaded")?;
            let frame = Frame::new(*width, *height, rgba, 0.0)?;
            let [x, y, width, height] = case.area;
            let area = AreaBox {
                x,
                y,
                width,
                height,
            };
            let answer = from_image(&frame, area)?;
            let passes = case.truth.whole_box.status == "pass";
            let mut keys = vec![format!("box {}", case.box_kind), format!("all {extension}")];
            let table = if passes && case.group == "readable" {
                if case.box_kind == "neat" {
                    keys.push(format!("neat font {}", case.font));
                    keys.push(format!("neat size {}", case.size));
                    keys.push(format!("neat fill {}", case.fill));
                }
                Some(&mut readable)
            } else if passes {
                None
            } else {
                keys.push(format!(
                    "{} {}",
                    case.group,
                    case.trap.as_ref().unwrap_or(&case.fill)
                ));
                Some(&mut unreadable)
            };
            if let Some(table) = table {
                for key in keys {
                    let tally = table.entry(key).or_default();
                    tally[0] += 1;
                    tally[match answer.status {
                        "pass" => 1,
                        "fail" => 2,
                        _ => 3,
                    }] += 1;
                }
            }
            rows.push(Row {
                file,
                box_kind: case.box_kind.clone(),
                group: case.group.clone(),
                expected: case.truth.whole_box.status.clone(),
                expected_failing_pct: case.truth.whole_box.failing_pct,
                page_today: page_today(&frame, area)?,
                answer,
            });
        }
    }
    for (title, table) in [("readable", &readable), ("must not pass", &unreadable)] {
        println!("\n{title:28} files  pass  fail unver  pass%");
        for (key, t) in table {
            println!(
                "{key:28} {:5} {:5} {:5} {:5} {:5.1}%",
                t[0],
                t[1],
                t[2],
                t[3],
                100.0 * t[1] as f64 / t[0] as f64
            );
        }
    }
    let path = paths.output_dir.join(format!("{name}.json"));
    std::fs::write(&path, serde_json::to_string_pretty(&rows)?)?;
    println!("wrote {}", path.display());
    if held_out || std::env::args().any(|arg| arg == "--quick") {
        return Ok(());
    }
    real_images(repo_root)
}

/// The corpus check: today's result against the method, with the true colour.
fn real_images(repo_root: &Path) -> Result<()> {
    let images = colour_eval::load_images(repo_root)?;
    let output = cached_model_output(repo_root, &images)?;
    let mut changes: BTreeMap<String, usize> = BTreeMap::new();
    println!("\ncorpus boxes with the opposite answer to the true fill today");
    for image in &images {
        let (width, height, rgba) = load(&image.path)?;
        let frame = Frame::new(width, height, &rgba, 0.0)?;
        let boxes = colour_eval::model_boxes(image, &output)?.context("no cached boxes")?;
        for (index, label) in image.labels.iter().enumerate() {
            let (_, _, area) = colour_eval::best_model_match(&boxes, label.area, width, height);
            let area = area.context("labelled line has no model box")?;
            for kind in Perturbation::ALL {
                let area = perturb(area, kind, width, height);
                let flat = analyse_flat(
                    &frame,
                    &[FlatArea::new(
                        area.x,
                        area.y,
                        area.width,
                        area.height,
                        label.colour,
                    )],
                    &FlatConfig::default(),
                )?;
                let before = flat.areas[0].finding;
                let alone = from_image(&frame, area)?;
                let page = page_today(&frame, area)?;
                if alone.status == "unverified" && page == "pass" {
                    println!(
                        "  undecided where the page passes today: {} line {} {}: {} {:?}",
                        image.name,
                        index + 1,
                        kind.label(),
                        alone.reason,
                        alone.rejected
                    );
                }
                for (route, after) in [
                    ("colour", with_colour(&frame, area, label.colour)?),
                    ("image", alone),
                    ("page today", Answer::with_status(page)),
                ] {
                    *changes
                        .entry(format!(
                            "{route}: {} to {}",
                            before.status.label(),
                            after.status
                        ))
                        .or_insert(0) += 1;
                    let wrong = match after.status {
                        "pass" => before.status.label() == "fail",
                        "fail" => before.status.label() == "pass",
                        _ => false,
                    };
                    if wrong {
                        println!(
                            "  {route} {} line {} {}: {} {:.1}% to {} {:.1}% {:?}",
                            image.name,
                            index + 1,
                            kind.label(),
                            before.status.label(),
                            before.failing_pct,
                            after.status,
                            after.failing_pct,
                            after.rejected
                        );
                    }
                }
            }
        }
    }
    println!("{changes:#?}");
    Ok(())
}

/// Print the answer for one box on a local image: from the image, and with a colour.
pub fn print_local(path: &Path, area: AreaBox, colour: &str) -> Result<()> {
    let (width, height, rgba) = load(path)?;
    let frame = Frame::new(width, height, &rgba, 0.0)?;
    println!("gradient, from the image: {:?}", from_image(&frame, area)?);
    println!(
        "gradient, with the colour: {:?}",
        with_colour(&frame, area, parse_colour(colour)?)?
    );
    Ok(())
}
