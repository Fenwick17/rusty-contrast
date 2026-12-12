//! Find the pixels of some text, including text whose colour changes.
//!
//! Matching one colour works for solid text. In gradient text, or text that
//! fades, most letters are some other colour, and counting those as background
//! compares the text with itself. This module follows the colour along the
//! letters instead, and reads the text colour again next to every measured
//! pixel.
//!
//! The method is "Gradient text from the image alone" in
//! `docs/DETECTOR-EVAL.md`, which also records how it was tested:
//!
//! 1. **What stands out.** Every pixel is compared with the median colour of
//!    its surroundings.
//! 2. **Follow the colour.** From a starting colour, similar neighbouring
//!    groups join when they continue it, across gaps between letters too.
//!    Without a known colour, the start is the commonest colour that stands
//!    out, and further colours are picked up until nearly everything that
//!    stands out is accounted for.
//! 3. **Check the letters.** A shape with soft edges, very thick strokes, long
//!    straight runs or a colour edge inside it is not trusted as a letter.
//!
//! When these steps do not give a clear answer the finder says so. It never
//! guesses.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::color::Rgb8;
use crate::flat::DEFAULT_TEXT_TOLERANCE;
use crate::frame::Frame;
use crate::memory::{AreaMemory, StandingOut};
use crate::pixel_grid::{Bounds, Counts, Grid, MIN_SHAPE_PIXELS, distance, upper_middle};
use crate::report::AreaBox;
use crate::text_colour::{
    TextColourConfidence, TextColourError, TextColourEstimate, estimate_text_colour,
};

/// Neighbouring pixels this similar belong to one group.
const STEP: u8 = 8;
/// Two parts of the text may differ by this much and still be one gradual
/// change. Background differs from its surroundings by no more than this.
const JUMP: u8 = 24;
/// A pixel this far from its surroundings is a strong sign of text.
const STANDS_OUT: u8 = 48;
/// How many pixels away a blurred letter edge can reach.
const NEAR: usize = 3;
/// What stands out this close to the text is its blurred edge.
const EDGE: usize = 2;

/// How many colours may be picked up.
const MAX_STARTS: usize = 6;
/// Less than this share of what stands out is not worth another colour.
const LEFT_OVER_PART: f64 = 0.03;
/// The text found must account for this share of what stands out, and must
/// itself differ from its surroundings in this share of its pixels.
const EXPLAINED_SHARE: f64 = 0.80;

/// The share of a letter's outline that must be a sharp change of colour.
const MIN_SHARP_SHARE: f64 = 0.80;
/// Stroke depth against the tallest shape. No letter is thicker.
const MAX_DEPTH_HEIGHTS: f64 = 0.22;
/// Stroke depth against the other shapes, when there are enough to compare.
const MAX_DEPTH_RATIO: f64 = 1.75;
const MAX_EXTRA_DEPTH: f64 = 2.0;
const ENOUGH_SHAPES: usize = 3;
/// A straight run longer than this many shape heights is not part of a letter.
const MAX_RUN_HEIGHTS: f64 = 1.2;
/// A shape this tall, against the tallest, is used to learn the stroke depth.
const TALL_SHARE: f64 = 0.40;
/// A colour edge inside a stroke: this much change over this many pixels, all
/// of them at least this deep.
const INNER_CHANGE: u8 = 12;
const INNER_SPAN: usize = 4;
const SUDDEN_SHARE: f64 = 0.60;
const INNER_DEPTH: usize = 3;

/// Blurred edges lie between the text and its background in brightness. A pixel
/// this far outside that is something else, and enough of them, against the
/// text, suggest an outline. JPEG smears colour, so colour is not used.
const OWN_BRIGHTNESS: f64 = 40.0;
const OUTLINE_SHARE: f64 = 0.20;

/// Strokes this shallow are so thin that blur alone changes their measurement.
const THIN_DEPTH: f64 = 2.0;

/// How many parts the text is split into to describe its colours.
const PARTS: usize = 8;

/// Where the text colour changes, for text that is not one colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ColourChange {
    /// `from` is at the top and `to` at the bottom.
    TopToBottom,
    /// `from` is at the left and `to` at the right.
    LeftToRight,
    /// Both colours are used, but not as one change from end to end.
    Mixed,
}

/// Two colours that describe text that is not one colour. They are read from
/// blurred pixels, so they are close to the real colours but not exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextColours {
    pub from: Rgb8,
    pub to: Rgb8,
    pub change: ColourChange,
}

/// Estimate the text colour of an area, including text that changes colour.
///
/// The text is first read from what stands out in the area. When that is clear,
/// its commonest colour is a [`TextColourConfidence::High`] answer. When it is
/// not, the answer is that of [`estimate_text_colour`], which looks for one
/// solid colour.
///
/// # Errors
///
/// Returns [`TextColourError`] when the area is empty or not fully inside the
/// frame.
pub fn estimate_area_colour(
    frame: &Frame,
    area: AreaBox,
    memory: &mut AreaMemory,
) -> Result<TextColourEstimate, TextColourError> {
    let mut estimate = estimate_text_colour(frame, area)?;
    let config = FinderConfig {
        tolerance: DEFAULT_TEXT_TOLERANCE,
        edge_radius: EDGE,
    };
    if let Ok(found) = TextFinder::new(frame, area, config).in_image(None, memory) {
        estimate.colour = Some(found.colour);
        estimate.confidence = TextColourConfidence::High;
    }
    Ok(estimate)
}

/// Why the finder has no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotFound {
    /// Another strong colour hugs the text.
    LooksOutlined,
    /// The text and the picture behind it cannot be told apart.
    NotSeparated,
}

/// The text found in an area.
#[derive(Debug)]
pub(crate) struct FoundText {
    /// The text pixels, area-local and row by row.
    pub(crate) text: Vec<bool>,
    /// For each area pixel, the text colour to compare it with. `None` for text
    /// and for the blurred edges next to it.
    pub(crate) compare_with: Vec<Option<Rgb8>>,
    /// The commonest text colour.
    pub(crate) colour: Rgb8,
    /// The colours of text that is not one colour.
    pub(crate) colours: Option<TextColours>,
    /// The strokes are very thin, so blur affects the measurement.
    pub(crate) thin: bool,
    /// Part of what was followed does not look like letters and was dropped.
    pub(crate) rejected: bool,
    /// The colour changes so quickly along the letters that something behind
    /// them could be missed.
    pub(crate) steep: bool,
}

/// How pixels near the text are treated. Both are settings of the check.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FinderConfig {
    /// Largest per-channel difference for a pixel to match the starting colour.
    pub(crate) tolerance: u8,
    /// How far blurred edges reach; they are not measured.
    pub(crate) edge_radius: usize,
}

/// The letters found, before anything is measured.
struct Letters {
    text: Vec<bool>,
    typical_depth: f64,
    rejected: bool,
    steep: bool,
}

/// One area of a frame and everything known about its surroundings.
pub(crate) struct TextFinder {
    /// The area in the frame.
    asked: AreaBox,
    grid: Grid,
    /// The area inside the grid. The rest is a margin round it.
    area: Bounds,
    config: FinderConfig,
    /// The shorter side of the area: how far the surroundings reach.
    reach: usize,
    /// The median colour around each pixel, and how far the pixel is from it.
    local: Vec<[u8; 3]>,
    contrast: Vec<u8>,
    /// Pixels of the area that clearly differ from their surroundings.
    standing_out: Vec<usize>,
}

impl TextFinder {
    /// Look at an area that lies inside the frame.
    pub(crate) fn new(frame: &Frame, area: AreaBox, config: FinderConfig) -> Self {
        let reach = area.width.min(area.height);
        let margin = (reach / 4).max(8);
        let x = area.x.saturating_sub(margin);
        let y = area.y.saturating_sub(margin);
        let window = AreaBox {
            x,
            y,
            width: (area.x + area.width + margin).min(frame.width()) - x,
            height: (area.y + area.height + margin).min(frame.height()) - y,
        };
        let grid = Grid::new(frame, window);
        let left = (area.x - x) as usize;
        let top = (area.y - y) as usize;
        let asked = area;
        let area = Bounds {
            left,
            right: left + area.width as usize - 1,
            top,
            bottom: top + area.height as usize - 1,
        };
        let local = surroundings(frame, window, reach);
        let contrast: Vec<u8> = (local.iter().zip(&grid.pixels))
            .map(|(&local, &pixel)| distance(pixel, local))
            .collect();
        let standing_out = (grid.within(area))
            .filter(|&index| contrast[index] > STANDS_OUT)
            .collect();
        Self {
            asked,
            grid,
            area,
            config,
            reach: reach as usize,
            local,
            contrast,
            standing_out,
        }
    }

    /// Find the text from its known colour. Only that colour and its gradual
    /// changes count as text.
    pub(crate) fn starting_from(&self, colour: Rgb8) -> Result<FoundText, NotFound> {
        let letters = self.letters(self.continue_from(bytes(colour)))?;
        Ok(self.describe(letters, colour))
    }

    /// Find the text from the image alone.
    ///
    /// What stands out is tried first, because it must account for nearly all
    /// of itself. `estimate` is the fallback, and only when it stands out.
    pub(crate) fn in_image(
        &self,
        estimate: Option<Rgb8>,
        memory: &mut AreaMemory,
    ) -> Result<FoundText, NotFound> {
        let mut rejected = false;
        let question = (self.asked, self.config.tolerance);
        let standing_out = memory.standing_out.get(&question).unwrap_or_else(|| {
            let answer = self.everything_standing_out();
            memory.standing_out.keep(question, answer.clone());
            answer
        });
        if let Some((text, colour)) = standing_out {
            self.check_outline(&text)?;
            let letters = self.letters(text)?;
            if !letters.rejected {
                return Ok(self.describe(letters, rgb(colour)));
            }
            rejected = true;
        }
        let colour = (estimate.filter(|&colour| self.colour_stands_out(bytes(colour))))
            .ok_or(NotFound::NotSeparated)?;
        let text = self.continue_from(bytes(colour));
        self.check_outline(&text)?;
        let mut letters = self.letters(text)?;
        letters.rejected |= rejected;
        Ok(self.describe(letters, colour))
    }

    /// Whether the pixels of this colour in the area are mostly not background.
    fn colour_stands_out(&self, colour: [u8; 3]) -> bool {
        let mut differs: Vec<u8> = (self.grid.within(self.area))
            .filter(|&index| self.matches(index, colour))
            .map(|index| self.contrast[index])
            .collect();
        !differs.is_empty() && upper_middle(&mut differs) > STANDS_OUT
    }

    fn matches(&self, index: usize, colour: [u8; 3]) -> bool {
        distance(self.grid.pixels[index], colour) <= self.config.tolerance
    }

    /// Every pixel of one colour, and everything that gradually continues it.
    fn continue_from(&self, colour: [u8; 3]) -> Vec<bool> {
        let seed = (0..self.grid.pixels.len())
            .map(|index| self.matches(index, colour))
            .collect();
        self.follow(seed)
    }

    /// Follow the text colour from group to group.
    fn follow(&self, seed: Vec<bool>) -> Vec<bool> {
        let mut waiting: Vec<Group> = (self.grid.similar_groups(&seed, STEP).into_iter())
            .filter_map(|pixels| self.group(pixels))
            .collect();
        let mut owner = vec![usize::MAX; self.grid.pixels.len()];
        for group in &waiting {
            for &index in &group.pixels {
                owner[index] = group.id();
            }
        }
        // Tiny groups are mostly blurred edges: they join, but nothing joins to
        // them unless they stand out a lot, as a row of a steep gradient does.
        let mut helpers = seed.clone();
        let mut text = seed;
        // Looking at a group again can only change the answer when text was found
        // in the part of the picture that answer came from.
        let mut new_text = vec![self.grid.bounds_of_all()];
        loop {
            let so_far = SoFar {
                counts: self.grid.counts(&helpers),
                text: &helpers,
                owner: &owner,
            };
            let mut joined = Vec::new();
            let mut rest = Vec::new();
            for mut group in waiting {
                if (new_text.iter()).any(|new| new.overlaps(group.looked_at)) {
                    match self.joins(&group, &so_far) {
                        Ok(()) => {
                            joined.push(group);
                            continue;
                        }
                        Err(looked_at) => group.looked_at = looked_at,
                    }
                }
                rest.push(group);
            }
            if joined.is_empty() {
                return text;
            }
            for group in &joined {
                for &index in &group.pixels {
                    text[index] = true;
                    helpers[index] |= group.is_large() || self.contrast[index] > 2 * STANDS_OUT;
                }
            }
            new_text = joined.iter().map(|group| group.bounds).collect();
            waiting = rest;
        }
    }

    /// Text differs from its own surroundings. A patch of background does not,
    /// so it is never a group that can join.
    fn group(&self, pixels: Vec<usize>) -> Option<Group> {
        let mut differs: Vec<u8> = pixels.iter().map(|&index| self.contrast[index]).collect();
        if upper_middle(&mut differs) <= JUMP {
            return None;
        }
        Some(Group {
            colour: self.grid.median(pixels.iter().copied())?,
            bounds: self.grid.bounds(&pixels)?,
            looked_at: self.grid.bounds_of_all(),
            pixels,
        })
    }

    /// Whether a group continues the text: it touches it with almost no change
    /// of colour, or its colour is close to that of the nearest text. If not,
    /// the error is the part of the picture that was looked at.
    fn joins(&self, group: &Group, so_far: &SoFar) -> Result<(), Bounds> {
        let grid = &self.grid;
        let close_by = group.bounds.grown(NEAR, grid);
        if so_far.counts.within(close_by) > 0 && self.continues_next_to(group, so_far) {
            return Ok(());
        }
        if !group.is_large() {
            return Err(close_by);
        }
        let (difference, looked_at) = self.facing_difference(group, so_far);
        if difference.is_some_and(|difference| difference <= JUMP) {
            Ok(())
        } else {
            Err(looked_at)
        }
    }

    /// Whether a group continues text that it touches or nearly touches.
    fn continues_next_to(&self, group: &Group, so_far: &SoFar) -> bool {
        let grid = &self.grid;
        let text = so_far.text;
        let touches = group.pixels.iter().any(|&index| {
            (grid.neighbours(index))
                .any(|next| text[next] && distance(grid.pixels[index], grid.pixels[next]) <= STEP)
        });
        if touches {
            return true;
        }
        let near = (grid.within(group.bounds.grown(NEAR, grid))).filter(|&index| {
            text[index] && (grid.square(index, NEAR)).any(|near| so_far.owner[near] == group.id())
        });
        (grid.median(near)).is_some_and(|near| distance(group.colour, near) <= JUMP)
    }

    /// How far a group's colour is from the closest text, comparing the two
    /// sides that face each other, and the part of the picture looked at. Text
    /// further away than the height of the area is not looked for.
    fn facing_difference(&self, group: &Group, so_far: &SoFar) -> (Option<u8>, Bounds) {
        let grid = &self.grid;
        let mut look = 4;
        loop {
            let look_now = look.min(self.reach);
            let looked_at = group.bounds.grown(look_now, grid);
            if so_far.counts.within(looked_at) >= MIN_SHAPE_PIXELS {
                let found: Vec<usize> = (grid.within(looked_at))
                    .filter(|&index| so_far.text[index])
                    .collect();
                return (self.difference(group, &found, look_now), looked_at);
            }
            if look >= self.reach {
                return (None, looked_at);
            }
            look += look / 2;
        }
    }

    /// Compare the side of a group that faces some text with that text.
    fn difference(&self, group: &Group, found: &[usize], look: usize) -> Option<u8> {
        let grid = &self.grid;
        let facing = grid.bounds(found)?.grown(look + 4, grid);
        let side: Vec<usize> = (group.pixels.iter().copied())
            .filter(|&index| facing.contains(grid.position(index)))
            .collect();
        let side = if side.len() >= MIN_SHAPE_PIXELS {
            grid.median(side.into_iter())?
        } else {
            group.colour
        };
        Some(distance(side, grid.median(found.iter().copied())?))
    }

    /// Find the text from the commonest colour that stands out, then pick up
    /// further colours while something that stands out is left over. Returns
    /// the text and its commonest colour, or `None` when too much stays left
    /// over or what was found is mostly background.
    fn everything_standing_out(&self) -> StandingOut {
        let total = self.standing_out.len() as f64;
        let mut text = vec![false; self.grid.pixels.len()];
        let mut first = None;
        for _ in 0..MAX_STARTS {
            let left = self.left_over(&text);
            if (left.len() as f64) < LEFT_OVER_PART * total {
                break;
            }
            let colour = self.commonest(&left)?;
            first.get_or_insert(colour);
            for (text, more) in text.iter_mut().zip(self.continue_from(colour)) {
                *text |= more;
            }
        }
        let left = self.left_over(&text).len() as f64;
        let found = text.iter().filter(|&&is_text| is_text).count() as f64;
        let distinct = (text.iter().zip(&self.contrast))
            .filter(|&(&is_text, &contrast)| is_text && contrast > JUMP)
            .count() as f64;
        let explained =
            left <= (1.0 - EXPLAINED_SHARE) * total && distinct >= EXPLAINED_SHARE * found;
        if explained {
            Some((text, first?))
        } else {
            None
        }
    }

    /// What stands out and is neither text nor a blurred edge of it.
    fn left_over(&self, text: &[bool]) -> Vec<usize> {
        let nearest = self.grid.nearest(text);
        (self.standing_out.iter().copied())
            .filter(|&index| nearest[index].is_none_or(|(_, far)| far > EDGE))
            .collect()
    }

    /// The commonest colour of some pixels, read from the middle of strokes,
    /// which stand out more than their blurred edges.
    fn commonest(&self, pixels: &[usize]) -> Option<[u8; 3]> {
        let centres: Vec<usize> = (pixels.iter().copied())
            .filter(|&index| {
                (self.grid.square(index, 1)).all(|near| self.contrast[near] <= self.contrast[index])
            })
            .collect();
        let from = if centres.is_empty() { pixels } else { &centres };
        let mut buckets: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
        for &index in from {
            let bucket = self.grid.pixels[index].map(|channel| channel >> 4);
            buckets.entry(bucket).or_default().push(index);
        }
        let commonest = buckets.into_values().max_by_key(Vec::len)?;
        self.grid.median(commonest.into_iter())
    }

    /// Stop when another strong colour hugs the text, as an outline does.
    fn check_outline(&self, text: &[bool]) -> Result<(), NotFound> {
        let grid = &self.grid;
        let nearest = grid.nearest(text);
        let own = (self.standing_out.iter())
            .filter(|&&index| {
                nearest[index].is_some_and(|(source, far)| {
                    (1..=NEAR).contains(&far)
                        && outside_range(
                            brightness(grid.pixels[index]),
                            brightness(grid.pixels[source]),
                            brightness(self.local[index]),
                        )
                })
            })
            .count();
        let size = grid.within(self.area).filter(|&index| text[index]).count();
        if own as f64 > OUTLINE_SHARE * size as f64 {
            return Err(NotFound::LooksOutlined);
        }
        Ok(())
    }

    /// Keep the shapes that look like letters. A dropped shape is background.
    fn letters(&self, mut text: Vec<bool>) -> Result<Letters, NotFound> {
        let grid = &self.grid;
        let depth = grid.depth(&text);
        let shapes: Vec<Shape> = (grid.shapes(&text).into_iter())
            .filter_map(|pixels| {
                Some(Shape {
                    deepest: pixels.iter().map(|&index| depth[index]).max()?,
                    bounds: grid.bounds(&pixels)?,
                    pixels,
                })
            })
            .collect();
        let tallest = (shapes.iter().map(|shape| shape.bounds.height()))
            .max()
            .unwrap_or(0);
        // Specks and dots say nothing about the stroke, so only tall shapes count.
        let typical_depth = middle(
            (shapes.iter())
                .filter(|shape| shape.bounds.height() as f64 >= TALL_SHARE * tallest as f64)
                .map(|shape| shape.deepest)
                .collect(),
        );
        let usual = Usual {
            depth: typical_depth,
            shapes: shapes.len(),
            tallest,
        };
        let mut rejected = false;
        let mut steep = false;
        for shape in &shapes {
            match self.look_at(shape, &depth, &usual) {
                Look::Letter => {}
                Look::SteepLetter => steep = true,
                Look::Other => {
                    rejected = true;
                    for &index in &shape.pixels {
                        text[index] = false;
                    }
                }
            }
        }
        if !text.contains(&true) {
            return Err(NotFound::NotSeparated);
        }
        Ok(Letters {
            text,
            typical_depth,
            rejected,
            steep,
        })
    }

    fn look_at(&self, shape: &Shape, depth: &[usize], usual: &Usual) -> Look {
        let mut inside = vec![false; depth.len()];
        for &index in &shape.pixels {
            inside[index] = true;
        }
        let looks_like_letter = self.has_sharp_edges(shape, &inside)
            && !usual.is_too_thick(shape.deepest)
            && self.longest_run(shape, &inside) as f64 <= MAX_RUN_HEIGHTS * usual.tallest as f64;
        if !looks_like_letter {
            return Look::Other;
        }
        let allowed = usual.depth * usual.depth;
        let changes = self.inner_changes(shape, &inside, depth);
        if changes.len() as f64 <= allowed {
            return Look::Letter;
        }
        let sudden = changes.iter().filter(|colours| is_sudden(colours)).count();
        if sudden as f64 <= allowed {
            Look::SteepLetter
        } else {
            Look::Other
        }
    }

    /// Whether nearly all of the outline is a clear change of colour.
    fn has_sharp_edges(&self, shape: &Shape, inside: &[bool]) -> bool {
        let grid = &self.grid;
        let edge: Vec<usize> = (shape.pixels.iter().copied())
            .filter(|&index| grid.neighbours(index).any(|next| !inside[next]))
            .collect();
        let sharp = (edge.iter())
            .filter(|&&index| {
                (grid.square(index, NEAR)).any(|near| {
                    !inside[near] && distance(grid.pixels[index], grid.pixels[near]) > JUMP
                })
            })
            .count();
        sharp as f64 >= MIN_SHARP_SHARE * edge.len() as f64
    }

    /// The longest unbroken row of the shape's pixels.
    fn longest_run(&self, shape: &Shape, inside: &[bool]) -> usize {
        let mut longest = 0;
        let mut run = 0;
        // Boxes are walked row by row, so a run ends at the left edge too.
        for index in self.grid.within(shape.bounds) {
            if !inside[index] || self.grid.position(index).0 == shape.bounds.left {
                run = 0;
            }
            run += usize::from(inside[index]);
            longest = longest.max(run);
        }
        longest
    }

    /// The short rows and columns deep inside a shape whose colour changes
    /// clearly. Two things of different colour that touch, such as a letter and
    /// a lamp behind it, have them where they meet. So does a steep gradient,
    /// nearly everywhere.
    fn inner_changes(&self, shape: &Shape, inside: &[bool], depth: &[usize]) -> Vec<Vec<[u8; 3]>> {
        let grid = &self.grid;
        let deep = |index: usize| inside[index] && depth[index] >= INNER_DEPTH;
        let mut smooth: Vec<Option<[u8; 3]>> = vec![None; grid.pixels.len()];
        for &index in shape.pixels.iter().filter(|&&index| deep(index)) {
            smooth[index] = grid.median(grid.square(index, 2).filter(|&near| inside[near]));
        }
        // Pixels this deep never reach the side of the grid, so stepping past
        // the end of a row always meets one that is not deep.
        let change = |index: usize, stride: usize| -> Option<Vec<[u8; 3]>> {
            let colours: Vec<[u8; 3]> = (0..=INNER_SPAN)
                .map(|step| smooth.get(index + step * stride).copied().flatten())
                .collect::<Option<_>>()?;
            (distance(colours[0], colours[INNER_SPAN]) > INNER_CHANGE).then_some(colours)
        };
        // One pixel counts once: the more sudden of its row and its column.
        (shape.pixels.iter())
            .filter_map(|&index| {
                let across = change(index, 1);
                let down = change(index, grid.width);
                match (across, down) {
                    (Some(across), Some(down)) if is_sudden(&down) => Some(down).or(Some(across)),
                    (across, down) => across.or(down),
                }
            })
            .collect()
    }

    /// Read the text colour next to every pixel that will be measured.
    fn describe(&self, letters: Letters, colour: Rgb8) -> FoundText {
        let grid = &self.grid;
        let Letters {
            text,
            typical_depth,
            rejected,
            steep,
        } = letters;
        let colours = self.text_colours(&text);
        let half_side = patch(typical_depth, colours.is_some());
        let nearest = grid.nearest(&text);
        let mut nearby: BTreeMap<usize, Option<Rgb8>> = BTreeMap::new();
        let compare_with = (grid.within(self.area))
            .map(|index| {
                let (source, _) =
                    nearest[index].filter(|&(_, far)| far > self.config.edge_radius)?;
                *nearby.entry(source).or_insert_with(|| {
                    let near = grid.square(source, half_side).filter(|&near| text[near]);
                    self.unblurred(near).map(rgb)
                })
            })
            .collect();
        FoundText {
            compare_with,
            colour,
            colours,
            thin: typical_depth <= THIN_DEPTH,
            // In text of one colour, a change inside a letter is not a gradient.
            rejected: rejected || (steep && colours.is_none()),
            steep,
            text: grid.within(self.area).map(|index| text[index]).collect(),
        }
    }

    /// The colour of some text. Blurred edges are dimmer than the real colour,
    /// so it is read from the quarter of the pixels that stand out most.
    fn unblurred(&self, pixels: impl Iterator<Item = usize>) -> Option<[u8; 3]> {
        // The most contrast first, then the order in the grid.
        let mut ranked: Vec<(u8, u32)> = pixels
            .map(|index| (u8::MAX - self.contrast[index], index as u32))
            .collect();
        let quarter = ranked.len().div_ceil(4);
        if quarter < ranked.len() {
            ranked.select_nth_unstable(quarter);
            ranked.truncate(quarter);
        }
        (self.grid).median(ranked.into_iter().map(|(_, index)| index as usize))
    }

    /// Two colours that describe the text in the area, unless it is one colour.
    fn text_colours(&self, text: &[bool]) -> Option<TextColours> {
        let pixels: Vec<usize> = (self.grid.within(self.area))
            .filter(|&index| text[index])
            .collect();
        let b = self.grid.bounds(&pixels)?;
        let mut down = vec![Vec::new(); PARTS];
        let mut across = vec![Vec::new(); PARTS];
        for index in pixels {
            let (x, y) = self.grid.position(index);
            down[(y - b.top) * PARTS / b.height()].push(index);
            across[(x - b.left) * PARTS / b.width()].push(index);
        }
        let (down, down_by) = self.change_along(down, ColourChange::TopToBottom)?;
        let (across, across_by) = self.change_along(across, ColourChange::LeftToRight)?;
        let (colours, by) = if across_by > down_by {
            (across, across_by)
        } else {
            (down, down_by)
        };
        (by > JUMP).then_some(colours)
    }

    /// The largest change of colour along the parts of the text, in order.
    fn change_along(
        &self,
        mut parts: Vec<Vec<usize>>,
        change: ColourChange,
    ) -> Option<(TextColours, u8)> {
        parts.retain(|part| part.len() >= MIN_SHAPE_PIXELS);
        let parts: Vec<[u8; 3]> = (parts.into_iter())
            .filter_map(|part| self.unblurred(part.into_iter()))
            .collect();
        let (&from, &last) = (parts.first()?, parts.last()?);
        let farthest = *parts.iter().max_by_key(|&&part| distance(from, part))?;
        let by = distance(from, farthest);
        let (to, change) = if distance(from, last) + STEP >= by {
            (last, change)
        } else {
            (farthest, ColourChange::Mixed)
        };
        let colours = TextColours {
            from: rgb(from),
            to: rgb(to),
            change,
        };
        Some((colours, by))
    }
}

/// A connected group of similar pixels that may be part of the text.
struct Group {
    pixels: Vec<usize>,
    colour: [u8; 3],
    bounds: Bounds,
    /// What decided that this group does not join the text found so far.
    looked_at: Bounds,
}

/// The text found so far, while following a colour.
struct SoFar<'a> {
    text: &'a [bool],
    counts: Counts,
    /// The group each pixel belongs to.
    owner: &'a [usize],
}

impl Group {
    /// Pixels belong to one group at most, so the first one names it.
    fn id(&self) -> usize {
        self.pixels[0]
    }

    fn is_large(&self) -> bool {
        self.pixels.len() >= MIN_SHAPE_PIXELS
    }
}

/// One connected shape of the text, usually a letter.
struct Shape {
    pixels: Vec<usize>,
    deepest: usize,
    bounds: Bounds,
}

/// What a shape looks like.
enum Look {
    Letter,
    /// A letter, but its colour changes quickly.
    SteepLetter,
    Other,
}

/// What the shapes of one text have in common.
struct Usual {
    depth: f64,
    shapes: usize,
    tallest: usize,
}

impl Usual {
    fn is_too_thick(&self, deepest: usize) -> bool {
        let deepest = deepest as f64;
        let than_others = (MAX_DEPTH_RATIO * self.depth).max(self.depth + MAX_EXTRA_DEPTH);
        deepest > MAX_DEPTH_HEIGHTS * self.tallest as f64
            || (self.shapes >= ENOUGH_SHAPES && deepest > than_others)
    }
}

/// The median colour within `reach` of every pixel of a window. Points on a
/// coarse grid are worked out, and each pixel takes the nearest one.
fn surroundings(frame: &Frame, window: AreaBox, reach: u32) -> Vec<[u8; 3]> {
    let spacing = (reach / 12).max(1);
    let columns = window.width.div_ceil(spacing);
    let rows = window.height.div_ceil(spacing);
    let sampled = |at: u32, size: u32| -> Vec<u32> {
        (at.saturating_sub(reach)..=(at + reach).min(size - 1))
            .step_by(spacing as usize)
            .collect()
    };
    let mut points: Vec<[u8; 3]> = Vec::with_capacity((columns * rows) as usize);
    for row in 0..rows {
        let down = sampled(window.y + row * spacing, frame.height());
        // Neighbouring points share most of their columns, so only the columns
        // that change are counted again.
        let mut across: Vec<u32> = Vec::new();
        let mut counts = ColourCounts::new();
        for column in 0..columns {
            let next = sampled(window.x + column * spacing, frame.width());
            for &x in across.iter().filter(|x| next.binary_search(x).is_err()) {
                for &y in &down {
                    counts.remove(opaque(frame, x, y));
                }
            }
            for &x in next.iter().filter(|x| across.binary_search(x).is_err()) {
                for &y in &down {
                    counts.add(opaque(frame, x, y));
                }
            }
            across = next;
            points.push(counts.median());
        }
    }
    let nearest = |at: u32, count: u32| ((at + spacing / 2) / spacing).min(count - 1);
    (0..window.height)
        .flat_map(|y| (0..window.width).map(move |x| (x, y)))
        .map(|(x, y)| points[(nearest(y, rows) * columns + nearest(x, columns)) as usize])
        .collect()
}

/// How often each value of each channel occurs, to find a moving median.
struct ColourCounts {
    channels: [[u32; 256]; 3],
    total: u32,
}

impl ColourCounts {
    fn new() -> Self {
        Self {
            channels: [[0; 256]; 3],
            total: 0,
        }
    }

    fn add(&mut self, colour: [u8; 3]) {
        for (counts, value) in self.channels.iter_mut().zip(colour) {
            counts[usize::from(value)] += 1;
        }
        self.total += 1;
    }

    fn remove(&mut self, colour: [u8; 3]) {
        for (counts, value) in self.channels.iter_mut().zip(colour) {
            counts[usize::from(value)] -= 1;
        }
        self.total -= 1;
    }

    /// The middle value of each channel (the upper one of an even count).
    fn median(&self) -> [u8; 3] {
        self.channels.map(|counts| {
            let mut up_to = 0;
            (0..=u8::MAX)
                .find(|&value| {
                    up_to += counts[usize::from(value)];
                    up_to > self.total / 2
                })
                .unwrap_or(0)
        })
    }
}

fn opaque(frame: &Frame, x: u32, y: u32) -> [u8; 3] {
    let pixel = (frame.pixel(x, y)).expect("samples are kept inside the frame");
    [pixel.r, pixel.g, pixel.b]
}

fn bytes(colour: Rgb8) -> [u8; 3] {
    [colour.r, colour.g, colour.b]
}

fn rgb([r, g, b]: [u8; 3]) -> Rgb8 {
    Rgb8::new(r, g, b)
}

/// Perceived brightness, 0 to 255 (Rec. 601 weights, as JPEG stores it).
fn brightness([r, g, b]: [u8; 3]) -> f64 {
    0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)
}

/// How far from a point its text colour is read, in pixels either way. This is
/// about one stroke, because a wider patch makes the dark end of a steep
/// gradient look lighter than it is. Hairlines need more pixels, as nearly all
/// of them are blurred.
fn patch(typical_depth: f64, changes_colour: bool) -> usize {
    if typical_depth <= 1.0 {
        return if changes_colour { 4 } else { 5 };
    }
    (typical_depth as usize + 1).max(if changes_colour { 3 } else { 4 })
}

/// Whether colours in a row change mostly in one step. A gradient changes by
/// about the same in every step.
fn is_sudden(colours: &[[u8; 3]]) -> bool {
    let change = distance(colours[0], colours[INNER_SPAN]);
    let largest_step = (colours.windows(2))
        .map(|pair| distance(pair[0], pair[1]))
        .max()
        .unwrap_or(0);
    f64::from(largest_step) >= SUDDEN_SHARE * f64::from(change)
}

/// Whether a brightness is clearly outside the range between two others.
fn outside_range(value: f64, a: f64, b: f64) -> bool {
    value < a.min(b) - OWN_BRIGHTNESS || value > a.max(b) + OWN_BRIGHTNESS
}

/// The median of some depths, halfway between the middle two of an even count.
fn middle(mut depths: Vec<usize>) -> f64 {
    depths.sort_unstable();
    let count = depths.len();
    if count == 0 {
        return 0.0;
    }
    (depths[(count - 1) / 2] + depths[count / 2]) as f64 / 2.0
}
