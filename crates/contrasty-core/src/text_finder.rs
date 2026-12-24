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
//! When something that is not a letter stands out too, such as a cloud, one
//! colour that looks like a line of letters on its own is the text, and the
//! rest is background ("Sky read as text" in the same document).
//!
//! When these steps do not give a clear answer the finder says so. It never
//! guesses.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::Serialize;

use crate::color::Rgb8;
use crate::flat::DEFAULT_TEXT_TOLERANCE;
use crate::frame::Frame;
use crate::memory::{AreaMemory, Followed, StandingOut};
use crate::pixel_grid::{Bounds, Counts, Grid, MIN_SHAPE_PIXELS, distance, median, upper_middle};
use crate::report::AreaBox;
use crate::rotated::{Picture, Upright};
use crate::text_colour::{
    EstimateReason, TextColourCandidate, TextColourConfidence, TextColourError, TextColourEstimate,
    estimate_text_colour,
};

/// Neighbouring pixels this similar belong to one group.
const STEP: u8 = 8;
/// Two parts of the text may differ by this much and still be one gradual
/// change. Background differs from its surroundings by no more than this.
const JUMP: u8 = 24;
/// A pixel this far from its surroundings is a strong sign of text.
const STANDS_OUT: u8 = 48;
/// How many pixels away a blurred letter edge can reach.
pub(crate) const NEAR: usize = 3;
/// What stands out this close to the text is its blurred edge.
const EDGE: usize = 2;

/// How many colours may be picked up.
const MAX_STARTS: usize = 6;
/// Less than this share of what stands out is not worth another colour.
const LEFT_OVER_PART: f64 = 0.03;
/// The text found must account for this share of what stands out, and must
/// itself differ from its surroundings in this share of its pixels.
const EXPLAINED_SHARE: f64 = 0.80;

/// A line of letters has at least this many shapes over this share of the
/// area's width.
const LINE_SHAPES: usize = 3;
const LINE_WIDTH: f64 = 0.50;
/// The middle half of a line's pixels, in percent. The rows of two lines do not
/// share it, however far their tails reach.
const MIDDLE_HALF: (usize, usize) = (25, 75);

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

/// An outline goes all round a letter and a drop shadow falls to one side. With
/// an arrow of length 1 from the text to each of those pixels, this is how long
/// the average arrow must be for a shadow.
const SHADOW_SIDE: f64 = 0.70;

/// Strokes this shallow are so thin that blur alone changes their measurement.
const THIN_DEPTH: f64 = 2.0;

/// Strokes this shallow are hairlines: nearly all of their pixels are blurred.
const HAIRLINE_DEPTH: f64 = 1.0;
/// The colour of a hairline is clear only when at least this share of its pixels
/// has the strongest colour.
const MIN_STRONGEST_SHARE: f64 = 0.20;

/// The usual stroke is this deep: the depth at this percentage of the middle
/// lines, high enough to be a thick stroke in a font that has thin ones too.
const USUAL_STROKE_PERCENT: usize = 75;
/// Something this many times deeper than the usual stroke is not a stroke.
const PATCH_DEPTHS: f64 = 2.25;
/// A shape no wider and no higher than this, against the tallest, is the size of
/// a dot. A dot is much thicker than thin strokes but hides no letters.
const SMALL_SHAPE: f64 = 0.10;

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

/// One third of the text, along a change of colour from end to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum GradientPlace {
    /// The top or the left.
    Start,
    Middle,
    /// The bottom or the right.
    End,
}

impl GradientPlace {
    pub(crate) const ALL: [Self; 3] = [Self::Start, Self::Middle, Self::End];

    /// The third that a row or column of the text is in, for text from `first`
    /// that is `length` long. Text just outside counts with the nearest third.
    pub(crate) fn of(at: usize, first: usize, length: usize) -> Self {
        Self::ALL[(at.saturating_sub(first) * 3 / length).min(2)]
    }
}

/// Estimate the text colour of an area, including text that changes colour.
///
/// The text is first read from what stands out in the area. When that is clear,
/// its commonest colour is a [`TextColourConfidence::High`] answer. When it is
/// not, the answer is that of [`estimate_text_colour`], which looks for one
/// solid colour.
///
/// For text that is found and is not one colour, `text_colours` has two colours
/// that describe it.
///
/// The colour of a hairline that hardly reaches its strongest colour is only
/// [`TextColourConfidence::Low`], with [`EstimateReason::VeryThinText`]: blur has
/// mixed it with the background. The candidates are then the strongest colour
/// and the commonest one, or the strongest alone when they are nearly the same.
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
    let finder = TextFinder::new(frame, area, config);
    let colour = match finder.in_image(None, memory) {
        Ok(found) => {
            if let Some(strongest) = found.faint {
                return Ok(very_thin_text(strongest, found.colour));
            }
            estimate.text_colours = found.colours;
            Some(found.colour)
        }
        Err(_) => finder.what_stands_out(memory).shadowed.map(rgb),
    };
    if colour.is_some() {
        estimate.colour = colour;
        estimate.confidence = TextColourConfidence::High;
    }
    Ok(estimate)
}

/// The answer for a hairline that hardly reaches its strongest colour.
fn very_thin_text(strongest: Rgb8, commonest: Rgb8) -> TextColourEstimate {
    let mut colours = vec![strongest];
    if !is_same(bytes(strongest), bytes(commonest)) {
        colours.push(commonest);
    }
    TextColourEstimate {
        colour: Some(strongest),
        confidence: TextColourConfidence::Low,
        score: 0.0,
        runner_up: 0.0,
        candidates: (colours.into_iter())
            .map(|colour| TextColourCandidate { colour, score: 0.0 })
            .collect(),
        reason: Some(EstimateReason::VeryThinText),
        text_colours: None,
    }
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
    /// For each area pixel, the third of the text that its nearest text pixel is
    /// in. `None` unless the text changes colour from end to end.
    pub(crate) thirds: Option<Vec<GradientPlace>>,
    /// The strokes are very thin, so blur affects the measurement.
    pub(crate) thin: bool,
    /// Part of what was followed does not look like letters and was dropped.
    pub(crate) rejected: bool,
    /// The colour changes so quickly along the letters that something behind
    /// them could be missed.
    pub(crate) steep: bool,
    /// The strongest text colour, when the text is a hairline that hardly
    /// reaches it. Blur has then changed `colour` too.
    pub(crate) faint: Option<Rgb8>,
    /// The text was found in the image alone and seems to be two lines, each of
    /// its own colour.
    pub(crate) two_lines: bool,
    /// Something with the text's colours is far thicker than the strokes.
    pub(crate) has_patch: bool,
}

/// How pixels near the text are treated. Both are settings of the check.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FinderConfig {
    /// Largest per-channel difference for a pixel to match the starting colour.
    pub(crate) tolerance: u8,
    /// How far blurred edges reach; they are not measured.
    pub(crate) edge_radius: usize,
}

/// Where a strong colour that is not a blurred edge lies next to some text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hugged {
    /// Hardly anywhere.
    No,
    /// Mostly on one side, as a drop shadow does.
    OneSide,
    /// On all sides, as an outline does.
    AllRound,
}

/// The letters found, before anything is measured.
pub(crate) struct Letters {
    pub(crate) text: Vec<bool>,
    typical_depth: f64,
    rejected: bool,
    steep: bool,
}

impl Letters {
    /// Whether the strokes are so thin that blur affects the measurement.
    pub(crate) fn is_thin(&self) -> bool {
        self.typical_depth <= THIN_DEPTH
    }
}

/// The letters of one colour that the finder has no doubts about.
pub(crate) struct ClearLetters {
    /// The letter pixels, area-local and row by row. Specks are not letters.
    pub(crate) text: Vec<bool>,
    /// The most rows of the area that one letter covers.
    pub(crate) tallest_px: u32,
}

/// The letters of one colour, whatever doubts the finder has about them.
pub(crate) struct AcceptedLetters {
    /// The letter pixels of the grid. Specks are not letters.
    pub(crate) text: Vec<bool>,
    /// The pixels of each letter and how many rows it is high.
    pub(crate) shapes: Vec<(Vec<usize>, u32)>,
    /// The finder has no doubts: nothing was dropped, the text is one colour and
    /// nothing may hide letters.
    pub(crate) is_clear: bool,
}

impl AcceptedLetters {
    /// The height of the tallest letter, in pixels.
    pub(crate) fn tallest_px(&self) -> u32 {
        (self.shapes.iter().map(|&(_, height)| height))
            .max()
            .unwrap_or(0)
    }
}

/// One area of a frame and everything known about its surroundings.
pub(crate) struct TextFinder {
    /// The area in the frame.
    asked: AreaBox,
    pub(crate) grid: Grid,
    /// The area inside the grid. The rest is a margin round it.
    pub(crate) area: Bounds,
    pub(crate) config: FinderConfig,
    /// The shorter side of the area: how far the surroundings reach.
    reach: usize,
    /// The median colour around each pixel, and how far the pixel is from it.
    pub(crate) local: Vec<[u8; 3]>,
    contrast: Vec<u8>,
    /// Pixels of the area that clearly differ from their surroundings.
    standing_out: Vec<usize>,
}

impl TextFinder {
    /// Look at an area that lies inside the frame before it is turned.
    ///
    /// A turned area is looked at in its upright copy, so the text and the
    /// colours to compare with are given for the pixels of the copy's box.
    pub(crate) fn new(frame: &Frame, area: AreaBox, config: FinderConfig) -> Self {
        if area.angle == 0.0 {
            return Self::look(frame, area, area, config);
        }
        let upright = Upright::new(frame, area);
        Self::look(&upright, upright.area, area, config)
    }

    /// Look at the upright `area` of `picture`. `asked` is the area as it was
    /// asked about, which is what is remembered.
    fn look(picture: &impl Picture, area: AreaBox, asked: AreaBox, config: FinderConfig) -> Self {
        let reach = area.width.min(area.height);
        let margin = (reach / 4).max(8);
        let x = area.x.saturating_sub(margin);
        let y = area.y.saturating_sub(margin);
        let window = AreaBox {
            x,
            y,
            width: (area.x + area.width + margin).min(picture.width()) - x,
            height: (area.y + area.height + margin).min(picture.height()) - y,
            angle: 0.0,
        };
        let grid = Grid::new(picture, window);
        let left = (area.x - x) as usize;
        let top = (area.y - y) as usize;
        let area = Bounds {
            left,
            right: left + area.width as usize - 1,
            top,
            bottom: top + area.height as usize - 1,
        };
        let local = surroundings(picture, window, reach);
        // A pixel from outside the image never stands out.
        let contrast: Vec<u8> = (local.iter().zip(&grid.pixels).zip(&grid.outside))
            .map(|((&local, &pixel), &outside)| if outside { 0 } else { distance(pixel, local) })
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

    /// The letters of text in one known colour. `None` when some of it does not
    /// look like letters, changes colour or may hide letters.
    pub(crate) fn clear_letters(&self, colour: Rgb8) -> Option<ClearLetters> {
        let letters = self.accepted_letters(colour).filter(|it| it.is_clear)?;
        Some(ClearLetters {
            tallest_px: (letters.shapes.iter())
                .map(|(letter, _)| self.rows_covered(letter))
                .max()
                .unwrap_or(0),
            text: (self.grid.within(self.area))
                .map(|index| letters.text[index])
                .collect(),
        })
    }

    /// The letters of text in one known colour, also where they reach out of the
    /// area. `None` when there are none.
    pub(crate) fn accepted_letters(&self, colour: Rgb8) -> Option<AcceptedLetters> {
        let letters = self.letters(self.continue_from(bytes(colour))).ok()?;
        let text = &letters.text;
        let mut whole = vec![false; text.len()];
        let mut shapes = Vec::new();
        for shape in self.grid.shapes(text) {
            for &index in &shape {
                whole[index] = true;
            }
            let height = self.grid.bounds(&shape)?.height() as u32;
            shapes.push((shape, height));
        }
        Some(AcceptedLetters {
            is_clear: !letters.rejected
                && !letters.steep
                && self.text_colours(text).is_none()
                && !self.has_patch_in(text),
            text: whole,
            shapes,
        })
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
        let standing_out = self.what_stands_out(memory);
        if let Some((text, colour)) = standing_out.everything {
            self.check_outline(&text)?;
            let letters = self.letters(text)?;
            if !letters.rejected {
                return Ok(self.describe_all(letters, rgb(colour)));
            }
            if let Some((text, colour)) = standing_out.letters_only {
                return Ok(self.describe_all(self.letters(text)?, rgb(colour)));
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

    /// What stands out, from memory when this area was looked at before.
    fn what_stands_out(&self, memory: &mut AreaMemory) -> StandingOut {
        let question = (self.asked, self.config.tolerance);
        memory.standing_out.get(&question).unwrap_or_else(|| {
            let answer = self.standing_out();
            memory.standing_out.keep(question, answer.clone());
            answer
        })
    }

    /// Whether the pixels of this colour in the area are mostly not background.
    fn colour_stands_out(&self, colour: [u8; 3]) -> bool {
        let mut differs: Vec<u8> = (self.grid.within(self.area))
            .filter(|&index| self.matches(index, colour))
            .map(|index| self.contrast[index])
            .collect();
        !differs.is_empty() && upper_middle(&mut differs) > STANDS_OUT
    }

    /// Whether something of this colour in the area is far thicker than the
    /// strokes of the text. Letters in front of it cannot be seen.
    ///
    /// Only the strokes of the same text are used as a measure, so the size of
    /// the image and the weight of the font do not matter. One solid shape with
    /// no strokes to compare it with is not a patch, and neither is something the
    /// size of a dot.
    pub(crate) fn has_solid_patch(&self, colour: Rgb8) -> bool {
        let same: Vec<bool> = (0..self.grid.pixels.len())
            .map(|index| self.matches(index, bytes(colour)))
            .collect();
        self.has_patch_in(&same)
    }

    /// The same for something with the text's colours, however it was matched or
    /// followed.
    pub(crate) fn has_patch_in(&self, same: &[bool]) -> bool {
        let grid = &self.grid;
        let depth = grid.depth(same);
        let usual = usual_stroke_depth(grid, &depth);
        // Depths are whole pixels, so one more can be rounding.
        let limit = PATCH_DEPTHS * usual as f64 + 1.0;
        let shapes: Vec<(Bounds, Vec<usize>)> = (grid.shapes(same).into_iter())
            .filter_map(|shape| Some((grid.bounds(&shape)?, shape)))
            .collect();
        let tallest = (shapes.iter().map(|(bounds, _)| bounds.height()))
            .max()
            .unwrap_or(0);
        (shapes.iter())
            .filter(|&&(bounds, _)| !self.is_small(bounds, tallest))
            .flat_map(|(_, shape)| shape)
            .any(|&index| depth[index] as f64 > limit && self.area.contains(grid.position(index)))
    }

    /// Whether a shape is at most the size of a dot. The tallest shape counts as
    /// no taller than the area, so that a long thin thing in the picture does not
    /// make everything else small.
    fn is_small(&self, shape: Bounds, tallest: usize) -> bool {
        let tallest = tallest.min(self.area.height());
        shape.width().max(shape.height()) as f64 <= SMALL_SHAPE * tallest as f64
    }

    pub(crate) fn matches(&self, index: usize, colour: [u8; 3]) -> bool {
        !self.grid.outside[index]
            && distance(self.grid.pixels[index], colour) <= self.config.tolerance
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
        if so_far.counts.within(close_by) != 0 && self.continues_next_to(group, so_far) {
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

    /// Find what stands out. When some of it does not look like letters, also
    /// look for one colour that does. When the text seems to be outlined, look
    /// for one line with a drop shadow.
    fn standing_out(&self) -> StandingOut {
        let followed = self.follow_what_stands_out();
        let everything = self.everything(&followed);
        let all_letters = (everything.iter())
            .all(|(text, _)| (self.letters(text.clone())).is_ok_and(|found| !found.rejected));
        // Looking for lines takes long, so only when one could be used.
        let has_shadow = |(text, _): &(Vec<bool>, _)| self.hugged(text) == Hugged::OneSide;
        let lines = if all_letters && !followed.iter().any(has_shadow) {
            Vec::new()
        } else {
            self.lines_of_letters(&followed)
        };
        let clean: Vec<usize> = (lines.iter())
            .filter(|&&(_, hugged)| hugged == Hugged::No)
            .map(|&(this, _)| this)
            .collect();
        let letters_only = match clean[..] {
            [this] => Some(followed[this].clone()),
            _ => None,
        };
        let shadowed = match lines[..] {
            [(this, Hugged::OneSide)] if self.colour_stands_out(followed[this].1) => {
                Some(followed[this].1)
            }
            _ => None,
        };
        StandingOut {
            everything,
            letters_only,
            shadowed,
        }
    }

    /// Follow the commonest colour that stands out, then further colours while
    /// something that stands out is left over. Each has its own text.
    fn follow_what_stands_out(&self) -> Vec<(Vec<bool>, [u8; 3])> {
        let total = self.standing_out.len() as f64;
        let mut text = vec![false; self.grid.pixels.len()];
        let mut followed = Vec::new();
        for _ in 0..MAX_STARTS {
            let left = self.left_over(&text);
            if (left.len() as f64) < LEFT_OVER_PART * total {
                break;
            }
            let Some(colour) = self.commonest(&left) else {
                break;
            };
            let more = self.continue_from(colour);
            add(&mut text, &more);
            followed.push((more, colour));
        }
        followed
    }

    /// All the text together and its commonest colour, or `None` when too much
    /// stays left over or what was found is mostly background.
    fn everything(&self, followed: &[(Vec<bool>, [u8; 3])]) -> Followed {
        let total = self.standing_out.len() as f64;
        let &(_, first) = followed.first()?;
        let mut text = vec![false; self.grid.pixels.len()];
        for (more, _) in followed {
            add(&mut text, more);
        }
        let left = self.left_over(&text).len() as f64;
        let found = count(&text) as f64;
        let distinct = (text.iter().zip(&self.contrast))
            .filter(|&(&is_text, &contrast)| is_text && contrast > JUMP)
            .count() as f64;
        let explained =
            left <= (1.0 - EXPLAINED_SHARE) * total && distinct >= EXPLAINED_SHARE * found;
        explained.then_some((text, first))
    }

    /// The colours that look like a line of letters on their own, when the rest
    /// is nothing or holds something else, such as clouds behind the text.
    fn lines_of_letters(&self, followed: &[(Vec<bool>, [u8; 3])]) -> Vec<(usize, Hugged)> {
        let is_line = |this: usize| {
            let (text, _) = &followed[this];
            let mut rest = vec![false; text.len()];
            for (other, _) in followed {
                add(&mut rest, other);
            }
            for (rest, &is_text) in rest.iter_mut().zip(text) {
                *rest &= !is_text;
            }
            self.is_a_line_of_letters(text)
                && (!rest.contains(&true) || self.has_more_than_letters(rest))
        };
        (0..followed.len())
            .filter(|&this| is_line(this))
            .map(|this| (this, self.hugged(&followed[this].0)))
            .collect()
    }

    /// Whether a colour is a line of letters across the area. It may have a drop
    /// shadow, but not an outline.
    fn is_a_line_of_letters(&self, text: &[bool]) -> bool {
        let grid = &self.grid;
        let Ok(found) = self.letters(text.to_vec()) else {
            return false;
        };
        if found.rejected || found.steep || self.hugged(text) == Hugged::AllRound {
            return false;
        }
        let shapes = (grid.shapes(text).iter())
            .filter(|shape| (shape.iter()).any(|&index| self.area.contains(grid.position(index))))
            .count();
        let inside: Vec<usize> = (grid.within(self.area))
            .filter(|&index| text[index])
            .collect();
        shapes >= LINE_SHAPES
            && (grid.bounds(&inside)).is_some_and(|bounds| {
                bounds.width() as f64 >= LINE_WIDTH * self.area.width() as f64
            })
    }

    /// Whether some of what else was found does not look like letters.
    fn has_more_than_letters(&self, rest: Vec<bool>) -> bool {
        let size = count(&rest);
        (self.letters(rest)).map_or(0, |found| count(&found.text)) < size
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
        match self.hugged(text) {
            Hugged::No => Ok(()),
            Hugged::OneSide | Hugged::AllRound => Err(NotFound::LooksOutlined),
        }
    }

    /// Whether another strong colour hugs the text, and on which sides.
    fn hugged(&self, text: &[bool]) -> Hugged {
        let grid = &self.grid;
        let nearest = grid.nearest(text);
        // For every pixel that is not a blurred edge, the way to it from the text.
        let arrows: Vec<(f64, f64)> = (self.standing_out.iter())
            .filter_map(|&index| {
                let (source, far) = nearest[index]?;
                let is_own = (1..=NEAR).contains(&far)
                    && outside_range(
                        brightness(grid.pixels[index]),
                        brightness(grid.pixels[source]),
                        brightness(self.local[index]),
                    );
                let (x, y) = grid.position(index);
                let (from_x, from_y) = grid.position(source);
                let across = x as f64 - from_x as f64;
                let along = y as f64 - from_y as f64;
                let length = across.hypot(along);
                is_own.then_some((across / length, along / length))
            })
            .collect();
        let own = arrows.len() as f64;
        let right: f64 = arrows.iter().map(|arrow| arrow.0).sum();
        let down: f64 = arrows.iter().map(|arrow| arrow.1).sum();
        let size = grid.within(self.area).filter(|&index| text[index]).count();
        if own <= OUTLINE_SHARE * size as f64 {
            Hugged::No
        } else if right.hypot(down) >= SHADOW_SIDE * own {
            Hugged::OneSide
        } else {
            Hugged::AllRound
        }
    }

    /// Keep the shapes that look like letters. A dropped shape is background.
    fn letters(&self, text: Vec<bool>) -> Result<Letters, NotFound> {
        self.letters_in(text, &self.grid.pixels)
    }

    /// [`Self::letters`], with colour edges inside a letter looked for in
    /// `shades`, which has a colour for every pixel of the grid.
    pub(crate) fn letters_in(
        &self,
        mut text: Vec<bool>,
        shades: &[[u8; 3]],
    ) -> Result<Letters, NotFound> {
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
            match self.look_at(shape, &depth, &usual, shades) {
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

    fn look_at(&self, shape: &Shape, depth: &[usize], usual: &Usual, shades: &[[u8; 3]]) -> Look {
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
        let changes = self.inner_changes(shape, &inside, depth, shades);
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
    fn inner_changes(
        &self,
        shape: &Shape,
        inside: &[bool],
        depth: &[usize],
        shades: &[[u8; 3]],
    ) -> Vec<Vec<[u8; 3]>> {
        let grid = &self.grid;
        let deep = |index: usize| inside[index] && depth[index] >= INNER_DEPTH;
        let mut smooth: Vec<Option<[u8; 3]>> = vec![None; grid.pixels.len()];
        for &index in shape.pixels.iter().filter(|&&index| deep(index)) {
            let near = grid.square(index, 2).filter(|&near| inside[near]);
            smooth[index] = median(near.map(|near| shades[near]));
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
        let thin = letters.is_thin();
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
            thirds: colours.and_then(|colours| self.thirds(&text, &nearest, colours.change)),
            thin,
            // In text of one colour, a change inside a letter is not a gradient.
            rejected: rejected || (steep && colours.is_none()),
            steep,
            faint: (typical_depth <= HAIRLINE_DEPTH)
                .then(|| self.unreached(&text, colour))
                .flatten(),
            two_lines: false,
            has_patch: self.has_patch_in(&text),
            text: grid.within(self.area).map(|index| text[index]).collect(),
        }
    }

    /// [`Self::describe`] for text found in the image alone, where a second line
    /// can have come along.
    fn describe_all(&self, letters: Letters, colour: Rgb8) -> FoundText {
        let two_lines = self.two_lines(&letters.text).is_some();
        FoundText {
            two_lines,
            ..self.describe(letters, colour)
        }
    }

    /// The middle rows of two lines of text, the larger one first, when the text
    /// in the area is two lines that each have their own colour.
    ///
    /// Lines close together have no empty row between them, because the tails of
    /// one reach into the other. So each colour must be flat, reach across the
    /// text and keep its middle rows to itself ("Two lines in one box, round 2"
    /// in `docs/DETECTOR-EVAL.md`).
    fn two_lines(&self, text: &[bool]) -> Option<[RangeInclusive<usize>; 2]> {
        let grid = &self.grid;
        let inside: Vec<usize> = (grid.within(self.area))
            .filter(|&index| text[index])
            .collect();
        let mut other = vec![true; text.len()];
        for &index in &inside {
            other[index] = false;
        }
        let mut parts = grid.similar_groups(&other, JUMP);
        parts.retain(|part| part.len() >= MIN_SHAPE_PIXELS);
        let mut lines = self.of_similar_colour(self.without_edges(parts));
        lines.sort_by_key(|parts| Reverse(parts.iter().map(Vec::len).sum::<usize>()));
        let [first, second, ..] = &lines[..] else {
            return None;
        };
        let colour = |parts: &[Vec<usize>]| grid.median(parts.iter().flatten().copied());
        if distance(colour(first)?, colour(second)?) <= STANDS_OUT {
            return None;
        }
        let least_width = LINE_WIDTH * grid.bounds(&inside)?.width() as f64;
        let first = self.middle_rows(first, least_width)?;
        let second = self.middle_rows(second, least_width)?;
        (first.end() < second.start() || second.end() < first.start()).then_some([first, second])
    }

    /// Leave out every part that lies wholly within a blurred edge of one part
    /// that stands out more. Blur gives thin strokes a colour of their own.
    fn without_edges(&self, parts: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let grid = &self.grid;
        let mut part_at: Vec<Option<usize>> = vec![None; grid.pixels.len()];
        for (number, part) in parts.iter().enumerate() {
            for &index in part {
                part_at[index] = Some(number);
            }
        }
        let strength: Vec<u8> = (parts.iter())
            .map(|part| {
                let mut contrast: Vec<u8> = part.iter().map(|&at| self.contrast[at]).collect();
                upper_middle(&mut contrast)
            })
            .collect();
        let is_near = |index: usize, other: usize| {
            (grid.square(index, EDGE)).any(|near| part_at[near] == Some(other))
        };
        let is_edge = |number: usize, part: &[usize]| {
            // A part that is near every pixel is near the first one.
            (grid.square(part[0], EDGE))
                .filter_map(|near| part_at[near])
                .filter(|&other| strength[other] > strength[number])
                .any(|other| part.iter().all(|&index| is_near(index, other)))
        };
        (parts.iter().enumerate())
            .filter(|&(number, part)| !is_edge(number, part))
            .map(|(_, part)| part.clone())
            .collect()
    }

    /// Put parts of the text together whose colours are close, directly or
    /// through other parts.
    fn of_similar_colour(&self, parts: Vec<Vec<usize>>) -> Vec<Vec<Vec<usize>>> {
        let mut waiting: Vec<([u8; 3], Vec<usize>)> = (parts.into_iter())
            .filter_map(|part| Some((self.grid.median(part.iter().copied())?, part)))
            .collect();
        let mut groups = Vec::new();
        while !waiting.is_empty() {
            let mut group = vec![waiting.remove(0)];
            let mut looked_from = 0;
            while let Some(&(colour, _)) = group.get(looked_from) {
                let near = |other: &mut ([u8; 3], _)| distance(colour, other.0) <= JUMP;
                group.extend(waiting.extract_if(.., near));
                looked_from += 1;
            }
            groups.push(group.into_iter().map(|(_, part)| part).collect());
        }
        groups
    }

    /// The rows that hold the middle half of the pixels of some parts, when the
    /// parts are of one flat colour and at least this wide together.
    fn middle_rows(&self, parts: &[Vec<usize>], least_width: f64) -> Option<RangeInclusive<usize>> {
        let grid = &self.grid;
        let mut upper = Vec::new();
        let mut lower = Vec::new();
        for part in parts {
            let bounds = grid.bounds(part)?;
            for &index in part {
                if 2 * (grid.position(index).1 - bounds.top) < bounds.height() {
                    upper.push(index);
                } else {
                    lower.push(index);
                }
            }
        }
        // Parts of one row have no lower half.
        let is_flat = (grid.median(upper.iter().copied()))
            .zip(grid.median(lower.iter().copied()))
            .is_none_or(|(upper, lower)| distance(upper, lower) <= JUMP);
        let mut all = [upper, lower].concat();
        if !is_flat || (grid.bounds(&all)?.width() as f64) < least_width {
            return None;
        }
        // Pixels are numbered row by row.
        all.sort_unstable();
        let row = |percent: usize| grid.position(all[all.len() * percent / 100]).1;
        Some(row(MIDDLE_HALF.0)..=row(MIDDLE_HALF.1))
    }

    /// The third of the text in the area that each pixel of the area is nearest
    /// to, along the change of colour.
    fn thirds(
        &self,
        text: &[bool],
        nearest: &[Option<(usize, usize)>],
        change: ColourChange,
    ) -> Option<Vec<GradientPlace>> {
        let pixels: Vec<usize> = (self.grid.within(self.area))
            .filter(|&index| text[index])
            .collect();
        let b = self.grid.bounds(&pixels)?;
        let place = |index: usize| {
            let (x, y) = self.grid.position(index);
            match change {
                ColourChange::TopToBottom => Some(GradientPlace::of(y, b.top, b.height())),
                ColourChange::LeftToRight => Some(GradientPlace::of(x, b.left, b.width())),
                ColourChange::Mixed => None,
            }
        };
        (self.grid.within(self.area))
            .map(|index| nearest[index].and_then(|(source, _)| place(source)))
            .collect()
    }

    /// The strongest colour of the text in the area, when `colour` is another one
    /// or when few of the pixels have the strongest.
    fn unreached(&self, text: &[bool], colour: Rgb8) -> Option<Rgb8> {
        let pixels: Vec<usize> = (self.grid.within(self.area))
            .filter(|&index| text[index])
            .collect();
        let strongest = self.unblurred(pixels.iter().copied())?;
        let reached = (pixels.iter())
            .filter(|&&index| is_same(self.grid.pixels[index], strongest))
            .count() as f64;
        let is_clear = is_same(bytes(colour), strongest)
            && reached >= MIN_STRONGEST_SHARE * pixels.len() as f64;
        (!is_clear).then_some(rgb(strongest))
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
        let (to, change) = if by - distance(from, last) <= STEP {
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

/// Add more text to some text.
/// How deep the strokes are in the middle.
///
/// Pixels as deep as all their neighbours are the middle lines of strokes. Those
/// of letters are long and that of a solid patch is short, so a patch hardly
/// changes the answer.
fn usual_stroke_depth(grid: &Grid, depth: &[usize]) -> usize {
    let mut middles: Vec<usize> = (depth.iter().enumerate())
        .filter(|&(index, &own)| own > 0 && grid.square(index, 1).all(|near| depth[near] <= own))
        .map(|(_, &own)| own)
        .collect();
    middles.sort_unstable();
    let at = middles.len() * USUAL_STROKE_PERCENT / 100;
    middles.get(at).copied().unwrap_or(0)
}

fn add(text: &mut [bool], more: &[bool]) {
    for (text, &more) in text.iter_mut().zip(more) {
        *text |= more;
    }
}

fn count(text: &[bool]) -> usize {
    text.iter().filter(|&&is_text| is_text).count()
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
/// coarse grid are worked out, and each pixel takes the nearest one. Pixels
/// from outside the image are left out.
fn surroundings(picture: &impl Picture, window: AreaBox, reach: u32) -> Vec<[u8; 3]> {
    let spacing = (reach / 12).max(1);
    let columns = window.width.div_ceil(spacing);
    let rows = window.height.div_ceil(spacing);
    let sampled = |at: u32| -> Vec<u32> {
        (at.saturating_sub(reach)..=at + reach)
            .step_by(spacing as usize)
            .collect()
    };
    let mut points: Vec<[u8; 3]> = Vec::with_capacity((columns * rows) as usize);
    for row in 0..rows {
        let down = sampled(window.y + row * spacing);
        // Neighbouring points share most of their columns, so only the columns
        // that change are counted again.
        let mut across: Vec<u32> = Vec::new();
        let mut counts = ColourCounts::new();
        for column in 0..columns {
            let next = sampled(window.x + column * spacing);
            for &x in across.iter().filter(|x| next.binary_search(x).is_err()) {
                for &y in &down {
                    if let Some(colour) = picture.at(x, y) {
                        counts.remove(colour);
                    }
                }
            }
            for &x in next.iter().filter(|x| across.binary_search(x).is_err()) {
                for &y in &down {
                    if let Some(colour) = picture.at(x, y) {
                        counts.add(colour);
                    }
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

/// Whether two colours are close enough to count as the same.
fn is_same(a: [u8; 3], b: [u8; 3]) -> bool {
    distance(a, b) <= DEFAULT_TEXT_TOLERANCE
}

pub(crate) fn bytes(colour: Rgb8) -> [u8; 3] {
    [colour.r, colour.g, colour.b]
}

pub(crate) fn rgb([r, g, b]: [u8; 3]) -> Rgb8 {
    Rgb8::new(r, g, b)
}

/// Perceived brightness, 0 to 255 (Rec. 601 weights, as JPEG stores it).
pub(crate) fn brightness([r, g, b]: [u8; 3]) -> f64 {
    0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)
}

/// How far from a point its text colour is read, in pixels either way. This is
/// about one stroke, because a wider patch makes the dark end of a steep
/// gradient look lighter than it is. Hairlines need more pixels, as nearly all
/// of them are blurred.
fn patch(typical_depth: f64, changes_colour: bool) -> usize {
    if typical_depth <= HAIRLINE_DEPTH {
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
pub(crate) fn outside_range(value: f64, a: f64, b: f64) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_letters::lift;

    fn grey(v: u8) -> [u8; 3] {
        [v, v, v]
    }

    fn frame_bytes(width: u32, height: u32, colour: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        (0..height as usize)
            .flat_map(|y| (0..width as usize).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let [r, g, b] = colour(x, y);
                [r, g, b, 255]
            })
            .collect()
    }

    /// A finder over a picture whose surroundings are one known colour, so a
    /// test can work out every contrast by hand. The area is the whole picture.
    fn finder(
        (width, height): (usize, usize),
        local: [u8; 3],
        colour: impl Fn(usize, usize) -> [u8; 3],
    ) -> TextFinder {
        let bytes = frame_bytes(width as u32, height as u32, colour);
        let frame = Frame::new(width as u32, height as u32, &bytes).expect("frame");
        let asked = AreaBox {
            x: 0,
            y: 0,
            width: width as u32,
            height: height as u32,
            angle: 0.0,
        };
        let grid = Grid::new(&frame, asked);
        let contrast: Vec<u8> = (grid.pixels.iter())
            .map(|&pixel| distance(pixel, local))
            .collect();
        TextFinder {
            asked,
            area: grid.bounds_of_all(),
            config: FinderConfig {
                tolerance: 0,
                edge_radius: EDGE,
            },
            reach: width.min(height),
            local: vec![local; contrast.len()],
            standing_out: (0..contrast.len())
                .filter(|&index| contrast[index] > STANDS_OUT)
                .collect(),
            contrast,
            grid,
        }
    }

    const CONFIG: FinderConfig = FinderConfig {
        tolerance: DEFAULT_TEXT_TOLERANCE,
        edge_radius: EDGE,
    };

    #[test]
    fn pixels_from_outside_the_image_never_match_or_stand_out() {
        // A white image with a turned box in its corner: much of the upright
        // copy round the box is outside the image, and outside pixels are
        // black. Black would match black and stand out from white.
        let bytes = frame_bytes(30, 30, |_, _| grey(255));
        let frame = Frame::new(30, 30, &bytes).expect("frame");
        let area = AreaBox {
            x: 0,
            y: 0,
            width: 20,
            height: 10,
            angle: 45.0,
        };
        let finder = TextFinder::new(&frame, area, CONFIG);
        let outside: Vec<usize> = (0..finder.grid.pixels.len())
            .filter(|&index| finder.grid.outside[index])
            .collect();
        assert!(!outside.is_empty());
        for index in outside {
            assert!(!finder.matches(index, grey(0)), "{index}");
            assert_eq!(finder.contrast[index], 0, "{index}");
        }
        // The surroundings are read from the image alone, so they are white
        // for every pixel of the image, also next to the black outside ones.
        for index in (0..finder.grid.pixels.len()).filter(|&index| !finder.grid.outside[index]) {
            assert_eq!(finder.local[index], grey(255), "{index}");
        }
        assert!(finder.standing_out.is_empty());
        assert!(!finder.has_solid_patch(Rgb8::BLACK));
    }

    #[test]
    fn a_turned_area_is_read_from_its_upright_copy() {
        // The picture of `a_turned_box_limits_letter_height_by_the_image_not_the_copy`
        // in `text_colour.rs`: in the upright copy of the box x=10 y=40 w=30
        // h=20 turned 90 degrees, two black bars on white are two glyphs 4
        // wide and 20 high, in columns 2 to 5 and 14 to 17. They are the text:
        // 160 pixels, and the colour is black. Upright, the same box holds one
        // bar lying down, 20 long and 4 high, which is no letter.
        let bytes = frame_bytes(60, 100, |x, y| {
            let bar = (15..=34).contains(&x) && ((37..=40).contains(&y) || (49..=52).contains(&y));
            grey(if bar { 0 } else { 255 })
        });
        let frame = Frame::new(60, 100, &bytes).expect("frame");
        let area = AreaBox {
            x: 10,
            y: 40,
            width: 30,
            height: 20,
            angle: 90.0,
        };
        let found = (TextFinder::new(&frame, area, CONFIG))
            .in_image(None, &mut AreaMemory::default())
            .expect("text");
        assert_eq!(found.colour, Rgb8::BLACK);
        let glyph = |x: usize| (2..=5).contains(&x) || (14..=17).contains(&x);
        let expected: Vec<bool> = (0..600).map(|index| glyph(index % 30)).collect();
        assert_eq!(found.text, expected);
    }

    /// Four upright strokes, 8 wide and 60 high, and a block `side` wide and high.
    fn strokes_and_block(side: usize) -> TextFinder {
        finder((160, 80), grey(0), move |x, y| {
            let stroke = x < 80 && x % 20 < 8 && (10..70).contains(&y);
            let block = (90..90 + side).contains(&x) && (10..10 + side).contains(&y);
            grey(if stroke || block { 200 } else { 0 })
        })
    }

    #[test]
    fn a_solid_patch_is_far_deeper_than_the_strokes() {
        // The strokes are 4 deep, so the limit is 2.25 * 4 + 1 = 10. A block is
        // half as deep as it is wide, rounded up.
        for (side, is_patch) in [(8, false), (20, false), (21, true), (40, true)] {
            let finder = strokes_and_block(side);
            assert_eq!(finder.has_solid_patch(rgb(grey(200))), is_patch, "{side}");
            // Nothing has this colour.
            assert!(!finder.has_solid_patch(rgb(grey(100))));
        }
    }

    #[test]
    fn a_solid_patch_outside_the_area_hides_no_letters() {
        let mut finder = strokes_and_block(40);
        finder.area.right = 80;
        assert!(!finder.has_solid_patch(rgb(grey(200))));
    }

    #[test]
    fn one_solid_shape_is_not_a_patch() {
        // There are no strokes to compare it with.
        let finder = finder((60, 60), grey(0), |x, y| {
            let inside = (10..50).contains(&x) && (10..50).contains(&y);
            grey(if inside { 200 } else { 0 })
        });
        assert!(!finder.has_solid_patch(rgb(grey(200))));
    }

    #[test]
    fn the_usual_stroke_is_a_thick_one() {
        // Upright strokes 1 and 3 wide, which are 1 and 2 deep in the middle.
        let depths = |greys: &[u8]| {
            let grid = stripes(40, greys).grid;
            let inside: Vec<bool> = grid.pixels.iter().map(|&pixel| pixel != grey(0)).collect();
            usual_stroke_depth(&grid, &grid.depth(&inside))
        };
        // 40 + 40 + 38 middles, 1, 1 and 2 deep: number 88 of 118 is in the last.
        assert_eq!(depths(&[0, 1, 0, 1, 0, 1, 1, 1, 0]), 2);
        // With one more thin stroke it is number 118 of 158, the last of the thin.
        assert_eq!(depths(&[0, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0]), 1);
        assert_eq!(depths(&[0, 0, 0]), 0);
    }

    /// The columns of a mask that hold any of it.
    fn columns(finder: &TextFinder, mask: &[bool]) -> Vec<usize> {
        (0..finder.grid.width)
            .filter(|&x| (0..finder.grid.height).any(|y| mask[y * finder.grid.width + x]))
            .collect()
    }

    /// A picture of columns, each one grey, on a surrounding of 0.
    fn stripes(height: usize, greys: &[u8]) -> TextFinder {
        finder((greys.len(), height), grey(0), |x, _| grey(greys[x]))
    }

    fn followed(height: usize, greys: &[u8], from: u8) -> Vec<usize> {
        let finder = stripes(height, greys);
        columns(&finder, &finder.continue_from(grey(from)))
    }

    // Single steps of arithmetic.

    #[test]
    fn brightness_weighs_the_channels() {
        let is = |colour, expected: f64| assert!((brightness(colour) - expected).abs() < 1e-9);
        is([100, 0, 0], 29.9);
        is([0, 100, 0], 58.7);
        is([0, 0, 100], 11.4);
        is([100, 100, 100], 100.0);
    }

    #[test]
    fn outside_range_needs_more_than_the_allowance() {
        for (a, b) in [(100.0, 150.0), (150.0, 100.0)] {
            assert!(!outside_range(60.0, a, b));
            assert!(outside_range(59.0, a, b));
            assert!(!outside_range(125.0, a, b));
            assert!(!outside_range(190.0, a, b));
            assert!(outside_range(191.0, a, b));
        }
    }

    #[test]
    fn middle_averages_the_two_middle_depths() {
        let is = |depths: &[usize], expected: f64| {
            assert!(
                (middle(depths.to_vec()) - expected).abs() < 1e-9,
                "{depths:?}"
            );
        };
        is(&[], 0.0);
        is(&[3], 3.0);
        is(&[2, 1], 1.5);
        is(&[5, 1, 3], 3.0);
        is(&[9, 1, 4, 2], 3.0);
    }

    #[test]
    fn patch_is_about_a_stroke_and_wider_for_hairlines() {
        assert_eq!(patch(1.0, false), 5);
        assert_eq!(patch(1.0, true), 4);
        assert_eq!(patch(1.5, false), 4);
        assert_eq!(patch(1.5, true), 3);
        assert_eq!(patch(4.0, false), 5);
        assert_eq!(patch(4.0, true), 5);
        assert_eq!(patch(6.5, true), 7);
    }

    #[test]
    fn a_change_is_sudden_when_one_step_is_most_of_it() {
        // 12 of 20 is the 60% limit; 11 of 20 is under it.
        assert!(is_sudden(&[0, 0, 12, 12, 20].map(grey)));
        assert!(!is_sudden(&[0, 0, 11, 11, 20].map(grey)));
        assert!(!is_sudden(&[0, 5, 10, 15, 20].map(grey)));
        assert!(is_sudden(&[20, 20, 20, 0, 0].map(grey)));
    }

    #[test]
    fn too_thick_compares_with_the_height_and_the_other_shapes() {
        let usual = |depth, shapes, tallest| Usual {
            depth,
            shapes,
            tallest,
        };
        // 1.75 x 4 = 7 is more than 4 + 2.
        assert!(!usual(4.0, 3, 100).is_too_thick(7));
        assert!(usual(4.0, 3, 100).is_too_thick(8));
        // 2 + 2 = 4 is more than 1.75 x 2.
        assert!(!usual(2.0, 3, 100).is_too_thick(4));
        assert!(usual(2.0, 3, 100).is_too_thick(5));
        // Two shapes are too few to compare; 0.22 x 100 = 22 still holds.
        assert!(!usual(4.0, 2, 100).is_too_thick(22));
        assert!(usual(4.0, 2, 100).is_too_thick(23));
    }

    #[test]
    fn colour_counts_give_the_median_of_what_is_left() {
        let mut counts = ColourCounts::new();
        for value in [10, 20, 30, 40] {
            counts.add([value, value * 2, 7]);
        }
        assert_eq!(counts.median(), [30, 60, 7]);
        counts.remove([40, 80, 7]);
        assert_eq!(counts.median(), [20, 40, 7]);
        counts.add([0, 0, 0]);
        counts.add([255, 255, 255]);
        assert_eq!(counts.median(), [20, 40, 7]);
    }

    // The surroundings.

    /// Red is x and green is y, so a median says where it was taken.
    fn position_frame() -> Vec<u8> {
        frame_bytes(100, 90, |x, y| [x as u8, y as u8, 0])
    }

    #[test]
    fn surroundings_are_the_median_within_reach() {
        let bytes = position_frame();
        let frame = Frame::new(100, 90, &bytes).expect("frame");
        let window = AreaBox {
            x: 41,
            y: 40,
            width: 7,
            height: 4,
            angle: 0.0,
        };
        // Reach 24 samples every second pixel. Points are at x 41, 43, 45, 47
        // and y 40, 42; the samples on both sides balance, so each point's
        // median is its own position. Pixels halfway take the later point.
        let local = surroundings(&frame, window, 24);
        assert_eq!(local.len(), 28);
        let reds: Vec<u8> = local[..7].iter().map(|c| c[0]).collect();
        assert_eq!(reds, [41, 43, 43, 45, 45, 47, 47]);
        let greens: Vec<u8> = (0..4).map(|row| local[row * 7][1]).collect();
        assert_eq!(greens, [40, 42, 42, 42]);
    }

    #[test]
    fn surroundings_stop_at_the_sides_of_the_frame() {
        let bytes = position_frame();
        let frame = Frame::new(100, 90, &bytes).expect("frame");
        let corner = |x, y| {
            let window = AreaBox {
                x,
                y,
                width: 1,
                height: 1,
                angle: 0.0,
            };
            surroundings(&frame, window, 24)[0]
        };
        // From (10, 4): x 0 to 34 in twos is 18 samples, the upper middle is
        // the tenth, 18. y 0 to 28 is 15 samples, the eighth is 14.
        assert_eq!(corner(10, 4), [18, 14, 0]);
        // From (90, 80): x 66 to 98 is 17 samples, the ninth is 82. y 56 to 88
        // is 17 samples, the ninth is 72.
        assert_eq!(corner(90, 80), [82, 72, 0]);
    }

    #[test]
    fn a_short_reach_still_looks_at_every_pixel() {
        let bytes = position_frame();
        let frame = Frame::new(100, 90, &bytes).expect("frame");
        let window = AreaBox {
            x: 50,
            y: 50,
            width: 3,
            height: 1,
            angle: 0.0,
        };
        let local = surroundings(&frame, window, 5);
        assert_eq!(local, [[50, 50, 0], [51, 50, 0], [52, 50, 0]]);
    }

    #[test]
    fn a_finder_sees_a_margin_round_the_area() {
        let bytes = position_frame();
        let frame = Frame::new(100, 90, &bytes).expect("frame");
        let config = FinderConfig {
            tolerance: 0,
            edge_radius: 2,
        };
        let at = |x, y, width, height| {
            let area = AreaBox {
                x,
                y,
                width,
                height,
                angle: 0.0,
            };
            let finder = TextFinder::new(&frame, area, config);
            let a = finder.area;
            (
                (finder.grid.width, finder.grid.height),
                (a.left, a.right, a.top, a.bottom),
                finder.grid.pixels[0],
                finder.reach,
            )
        };
        // The margin is a quarter of the shorter side, 40 / 4 = 10.
        assert_eq!(
            at(20, 30, 60, 40),
            ((80, 60), (10, 69, 10, 49), [10, 20, 0], 40)
        );
        // At least 8, and cut off at the sides of the frame.
        assert_eq!(at(2, 5, 20, 12), ((30, 25), (2, 21, 5, 16), [0, 0, 0], 12));
        assert_eq!(
            at(80, 70, 20, 20),
            ((28, 28), (8, 27, 8, 27), [72, 62, 0], 20)
        );
    }

    #[test]
    fn standing_out_is_more_than_48_from_the_surroundings() {
        // One pixel of 148 and one of 149 on 100, inside a 20x20 area.
        let bytes = frame_bytes(60, 60, |x, y| match (x, y) {
            (25, 30) => grey(148),
            (30, 30) => grey(149),
            (5, 30) => grey(255),  // Outside the area and its margin.
            (13, 30) => grey(255), // In the margin only.
            _ => grey(100),
        });
        let frame = Frame::new(60, 60, &bytes).expect("frame");
        let area = AreaBox {
            x: 20,
            y: 20,
            width: 20,
            height: 20,
            angle: 0.0,
        };
        let config = FinderConfig {
            tolerance: 0,
            edge_radius: 2,
        };
        let finder = TextFinder::new(&frame, area, config);
        let found: Vec<_> = (finder.standing_out.iter())
            .map(|&index| finder.grid.position(index))
            .collect();
        // The window starts at (12, 12).
        assert_eq!(found, [(18, 18)]);
        assert_eq!(finder.contrast[18 * finder.grid.width + 13], 48);
    }

    // Following a colour.

    #[test]
    fn text_is_followed_through_small_steps() {
        // Steps of 8 join although the far end is nothing like the start.
        let greys = [100, 100, 100, 108, 116, 124, 132, 140, 148, 156];
        assert_eq!(followed(4, &greys, 100), (0..10).collect::<Vec<_>>());
        // The same change after one step of 9 is another thing: its facing side,
        // within 8 pixels, has the median 133, and 133 - 100 = 33.
        let greys = [100, 100, 100, 109, 117, 125, 133, 141, 149, 157];
        assert_eq!(followed(4, &greys, 100), [0, 1, 2]);
    }

    #[test]
    fn a_touching_group_joins_up_to_24_away() {
        assert_eq!(followed(4, &[200, 200, 200, 224, 224], 200).len(), 5);
        assert_eq!(followed(4, &[200, 200, 200, 225, 225], 200).len(), 3);
    }

    #[test]
    fn a_small_group_joins_only_within_three_pixels() {
        // Three pixels high, so a one-column group is only three pixels.
        assert_eq!(
            followed(3, &[200, 200, 200, 0, 0, 200 + 8], 200),
            [0, 1, 2, 5]
        );
        assert_eq!(
            followed(3, &[200, 200, 200, 0, 0, 0, 200 + 8], 200),
            [0, 1, 2]
        );
    }

    #[test]
    fn a_large_group_joins_across_a_gap_up_to_the_height_of_the_area() {
        let gap = |empty: usize, grey: u8| {
            let mut greys = vec![200; 2];
            greys.extend(vec![0; empty]);
            greys.extend([grey; 2]);
            followed(10, &greys, 200).len()
        };
        // Reach is the shorter side, 10, so nine empty columns are crossed.
        assert_eq!(gap(8, 224), 4);
        assert_eq!(gap(9, 224), 3 + 1);
        assert_eq!(gap(10, 224), 2);
        assert_eq!(gap(8, 225), 2);
    }

    #[test]
    fn the_facing_sides_of_a_gap_are_compared() {
        // The far side of the second shape is 168 away from the first, but the
        // side that faces it continues it: 100 then 108 to 124 and so on.
        let mut greys = vec![100; 4];
        greys.extend([0; 5]);
        greys.extend((0..22).map(|step| 108 + step * 6));
        assert_eq!(followed(12, &greys, 100).len(), 26);
        // Turned round, the side that faces it is 234 and does not.
        let mut greys = vec![100; 4];
        greys.extend([0; 5]);
        greys.extend((0..22).rev().map(|step| 108 + step * 6));
        assert_eq!(followed(12, &greys, 100).len(), 4);
    }

    #[test]
    fn background_never_joins() {
        // 25 differs from the surroundings; 24 is background.
        assert_eq!(followed(4, &[33, 33, 25, 25], 33).len(), 4);
        assert_eq!(followed(4, &[32, 32, 24, 24], 32).len(), 2);
    }

    #[test]
    fn nothing_joins_to_a_blurred_edge_but_a_bright_row_carries_on() {
        // A chain of one-column groups three pixels high, each 9 apart. The
        // second is near the first; the third is only near the second.
        let chain = |a: u8| {
            let greys = [a, a, a, 0, 0, a + 9, 0, 0, a + 18];
            followed(3, &greys, a)
        };
        // 88 + 9 = 97 is more than twice 48; 87 + 9 = 96 is not.
        assert_eq!(chain(88), [0, 1, 2, 5, 8]);
        assert_eq!(chain(87), [0, 1, 2, 5]);
    }

    // What stands out.

    #[test]
    fn the_commonest_colour_is_read_from_the_middle_of_strokes() {
        // Blurred edges of 120 beat 200 in number, but not in contrast.
        let finder = stripes(
            3,
            &[0, 120, 200, 120, 0, 120, 210, 120, 0, 120, 200, 120, 0],
        );
        assert_eq!(finder.commonest(&finder.standing_out), Some(grey(200)));
        assert_eq!(finder.commonest(&[]), None);
        // With no middle in the list, the pixels themselves are used.
        assert_eq!(finder.commonest(&[1, 3]), Some(grey(120)));
    }

    #[test]
    fn left_over_is_more_than_two_pixels_from_the_text() {
        let finder = stripes(1, &[200, 100, 100, 100, 0, 100]);
        let text = [true, false, false, false, false, false];
        assert_eq!(finder.left_over(&text), [3, 5]);
        assert_eq!(finder.left_over(&[false; 6]), [0, 1, 2, 3, 5]);
    }

    #[test]
    fn separate_colours_are_all_found() {
        // Two words, 100 apart, with a gap between them.
        let finder = finder((60, 10), grey(0), |x, y| match x {
            5..25 if (3..7).contains(&y) => grey(220),
            35..50 if (3..7).contains(&y) => grey(120),
            _ => grey(0),
        });
        let (text, colour) = finder.standing_out().everything.expect("found");
        assert_eq!(colour, grey(220));
        assert_eq!(text.iter().filter(|&&is_text| is_text).count(), 35 * 4);
    }

    #[test]
    fn nothing_standing_out_is_no_answer() {
        assert!(stripes(4, &[10; 8]).standing_out().everything.is_none());
    }

    #[test]
    fn six_colours_are_picked_up_at_most() {
        // Eight words of the same size, each 25 or more from the rest. Six hold
        // 75% of what stands out, under the 80% that must be explained. Seven
        // words hold 6/7 = 86%.
        let words = |count: usize| {
            finder((count * 14, 8), grey(0), move |x, y| {
                let word = x / 14;
                if x % 14 < 8 && (2..6).contains(&y) {
                    grey(255 - 26 * word as u8)
                } else {
                    grey(0)
                }
            })
            .standing_out()
            .everything
        };
        assert!(words(7).is_some());
        assert!(words(8).is_none());
    }

    #[test]
    fn text_that_is_mostly_background_is_no_answer() {
        // The text colour also covers pixels whose surroundings are that colour.
        let on_background = |background: usize| {
            let mut finder = stripes(1, &[200; 100]);
            finder.contrast[..background].fill(JUMP);
            finder.standing_out = (background..100).collect();
            finder.standing_out().everything.is_some()
        };
        assert!(on_background(20));
        assert!(!on_background(21));
    }

    // One colour that looks like letters, with something else behind it.

    /// Upright strokes, 8 x 40 pixels each, that start at these columns.
    fn strokes(starts: &'static [usize]) -> impl Fn(usize, usize) -> bool {
        move |x, y| (10..50).contains(&y) && starts.iter().any(|&s| (s..s + 8).contains(&x))
    }

    /// A 40 x 40 block. It is 20 deep, far too thick for a letter 40 high.
    fn block(left: usize) -> impl Fn(usize, usize) -> bool {
        move |x, y| (10..50).contains(&y) && (left..left + 40).contains(&x)
    }

    fn mask(finder: &TextFinder, inside: impl Fn(usize, usize) -> bool) -> Vec<bool> {
        (0..finder.grid.pixels.len())
            .map(|index| {
                let (x, y) = finder.grid.position(index);
                inside(x, y)
            })
            .collect()
    }

    #[test]
    fn letters_are_kept_when_a_block_stands_out_too() {
        // The letters have 1,888 pixels. With a block of 1,600 they are the
        // commonest colour; with two blocks the block's colour is.
        for blocks in [&[145][..], &[145, 200]] {
            let is_block = |x: usize, y: usize| blocks.iter().any(|&left| block(left)(x, y));
            let finder = finder((240, 60), grey(0), |x, y| {
                match (lift(x, y), is_block(x, y)) {
                    (true, _) => grey(250),
                    (_, true) => grey(120),
                    _ => grey(0),
                }
            });
            let found = finder.standing_out();
            assert!(
                finder
                    .letters(found.everything.expect("all of it").0)
                    .expect("some")
                    .rejected
            );
            assert_eq!(found.letters_only, Some((mask(&finder, lift), grey(250))));

            let text = (finder.in_image(None, &mut AreaMemory::default())).expect("found");
            assert_eq!(text.colour, Rgb8::new(250, 250, 250));
            assert_eq!(text.text, mask(&finder, lift));
            assert!(!text.rejected);
            // The block is background, compared with the letters.
            assert_eq!(
                text.compare_with[30 * 240 + 160],
                Some(Rgb8::new(250, 250, 250))
            );
        }
    }

    #[test]
    fn two_colours_that_both_look_like_letters_are_not_chosen_between() {
        let first = strokes(&[10, 40, 70, 100, 130]);
        let second = strokes(&[25, 55, 85, 115, 145]);
        let third = block(155);
        let finder = finder((200, 60), grey(0), |x, y| {
            match (first(x, y), second(x, y), third(x, y)) {
                (true, _, _) => grey(250),
                (_, true, _) => grey(180),
                (_, _, true) => grey(110),
                _ => grey(0),
            }
        });
        let found = finder.standing_out();
        assert!(found.everything.is_some());
        assert_eq!(found.letters_only, None);
    }

    #[test]
    fn two_colours_of_letters_that_touch_are_not_chosen_between() {
        // Two strokes of the second colour touch strokes of the first, so
        // together they are 8 deep where the others are 4, too thick for
        // letters. On its own each colour is letters, so neither is background.
        let first = strokes(&[10, 40, 70, 100, 130]);
        let second = strokes(&[18, 48]);
        let finder = finder((150, 60), grey(0), |x, y| {
            match (first(x, y), second(x, y)) {
                (true, _) => grey(250),
                (_, true) => grey(120),
                _ => grey(0),
            }
        });
        let found = finder.standing_out();
        assert!(
            finder
                .letters(found.everything.expect("all of it").0)
                .expect("some")
                .rejected
        );
        assert!(finder.is_a_line_of_letters(&mask(&finder, first)));
        assert_eq!(found.letters_only, None);
    }

    #[test]
    fn letters_alone_need_no_choice() {
        let finder = finder((240, 60), grey(0), |x, y| {
            if lift(x, y) { grey(250) } else { grey(0) }
        });
        let found = finder.standing_out();
        assert!(found.everything.is_some());
        assert_eq!(found.letters_only, None);
    }

    #[test]
    fn a_line_has_three_shapes_over_half_of_the_area() {
        let is_line = |width: usize, starts: &'static [usize]| {
            let inside = strokes(starts);
            let finder = finder((width, 60), grey(0), |x, y| {
                if inside(x, y) { grey(250) } else { grey(0) }
            });
            finder.is_a_line_of_letters(&mask(&finder, inside))
        };
        // From 10 to 110 is 100 pixels.
        assert!(is_line(200, &[10, 50, 102]));
        assert!(!is_line(201, &[10, 50, 102]));
        assert!(!is_line(200, &[10, 102]));
    }

    #[test]
    fn only_shapes_that_reach_into_the_area_make_a_line() {
        let inside = strokes(&[10, 50, 90]);
        let mut finder = finder((110, 60), grey(0), |x, y| {
            if inside(x, y) { grey(250) } else { grey(0) }
        });
        let text = mask(&finder, inside);
        assert!(finder.is_a_line_of_letters(&text));
        // The first stroke is in columns 10 to 17.
        finder.area.left = 17;
        assert!(finder.is_a_line_of_letters(&text));
        finder.area.left = 18;
        assert!(!finder.is_a_line_of_letters(&text));
    }

    #[test]
    fn a_line_is_not_steep_rejected_or_outlined() {
        let line =
            |local: u8, ink: &dyn Fn(usize, usize) -> u8, text: &dyn Fn(usize, usize) -> bool| {
                let finder = finder((200, 60), grey(local), |x, y| grey(ink(x, y)));
                finder.is_a_line_of_letters(&mask(&finder, text))
            };
        assert!(line(0, &|x, y| if lift(x, y) { 250 } else { 0 }, &lift));
        // Four levels a row, 96 to 252.
        assert!(!line(
            0,
            &|x, y| if lift(x, y) {
                (96 + 4 * (y - 10)) as u8
            } else {
                0
            },
            &lift
        ));
        let with_block = |x: usize, y: usize| lift(x, y) || block(145)(x, y);
        assert!(!line(
            0,
            &|x, y| if with_block(x, y) { 250 } else { 0 },
            &with_block
        ));
        // A black line, 2 wide, round the letters on mid grey.
        let outlined = |x: usize, y: usize| {
            let near = (x.saturating_sub(2)..=x + 2)
                .any(|x| (y.saturating_sub(2)..=y + 2).any(|y| lift(x, y)));
            match (lift(x, y), near) {
                (true, _) => 250,
                (_, true) => 0,
                _ => 128,
            }
        };
        assert!(!line(128, &outlined, &lift));
    }

    #[test]
    fn the_rest_must_hold_something_that_is_not_a_letter() {
        let both = |x: usize, y: usize| lift(x, y) || block(145)(x, y);
        let finder = finder((200, 60), grey(0), |x, y| {
            if both(x, y) { grey(250) } else { grey(0) }
        });
        assert!(!finder.has_more_than_letters(mask(&finder, lift)));
        assert!(finder.has_more_than_letters(mask(&finder, both)));
        assert!(finder.has_more_than_letters(mask(&finder, block(145))));
    }

    #[test]
    fn an_estimate_must_stand_out() {
        let finder = stripes(2, &[49, 49, 48, 48, 0]);
        assert!(finder.colour_stands_out(grey(49)));
        assert!(!finder.colour_stands_out(grey(48)));
        assert!(!finder.colour_stands_out(grey(90)));
    }

    // Outlines.

    #[test]
    fn a_strong_colour_round_the_text_looks_like_an_outline() {
        // 100 pixels of white text on grey 128. An outline pixel is black, which
        // is 128 darker than anything between the text and its background.
        let outlined = |black: usize| {
            let finder = finder((110, 5), grey(128), move |x, y| match y {
                2 if (5..105).contains(&x) => grey(255),
                3 if (5..5 + black).contains(&x) => grey(0),
                _ => grey(128),
            });
            let text: Vec<bool> = finder.grid.pixels.iter().map(|&p| p == grey(255)).collect();
            finder.check_outline(&text)
        };
        assert_eq!(outlined(20), Ok(()));
        assert_eq!(outlined(21), Err(NotFound::LooksOutlined));
    }

    #[test]
    fn a_blurred_edge_is_not_an_outline() {
        // 190 is between 128 and 255, however much of it there is.
        let finder = finder((30, 5), grey(128), |_, y| match y {
            2 => grey(255),
            1 | 3 => grey(190),
            _ => grey(128),
        });
        let text: Vec<bool> = finder.grid.pixels.iter().map(|&p| p == grey(255)).collect();
        assert_eq!(finder.check_outline(&text), Ok(()));
    }

    #[test]
    fn only_colours_within_three_pixels_can_be_an_outline() {
        let at = |distance: usize| {
            let finder = finder((30, 12), grey(128), move |_, y| {
                if y == 2 {
                    grey(255)
                } else if y == 2 + distance {
                    grey(0)
                } else {
                    grey(128)
                }
            });
            let text: Vec<bool> = finder.grid.pixels.iter().map(|&p| p == grey(255)).collect();
            finder.check_outline(&text)
        };
        assert_eq!(at(3), Err(NotFound::LooksOutlined));
        assert_eq!(at(4), Ok(()));
    }

    /// Dots of white text ten pixels apart on grey 128, each with one black
    /// pixel at the offset for its number.
    fn dots(black: &[(isize, isize)]) -> Hugged {
        let is_dot = |x: usize, y: usize| y == 5 && x % 10 == 5;
        let finder = finder((10 * black.len(), 11), grey(128), |x, y| {
            let (dx, dy) = black[x / 10];
            let at = ((x / 10 * 10 + 5) as isize + dx, 5 + dy);
            if is_dot(x, y) {
                grey(255)
            } else if at == (x as isize, y as isize) {
                grey(0)
            } else {
                grey(128)
            }
        });
        finder.hugged(&mask(&finder, is_dot))
    }

    #[test]
    fn a_shadow_falls_on_one_side() {
        // Of 40 arrows, 34 one way and 6 the other leave 28, which is 70%.
        let split = |one: (isize, isize), many: usize, other: (isize, isize)| {
            let mut black = vec![one; many];
            black.resize(40, other);
            dots(&black)
        };
        for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let other = (-dx, -dy);
            assert_eq!(split((dx, dy), 40, other), Hugged::OneSide);
            assert_eq!(split((dx, dy), 34, other), Hugged::OneSide);
            assert_eq!(split((dx, dy), 33, other), Hugged::AllRound);
            // How far away the colour is makes no difference.
            assert_eq!(split((3 * dx, 3 * dy), 33, other), Hugged::AllRound);
        }
        // Half to the right and half down: the average arrow is 0.71 long.
        assert_eq!(split((1, 0), 20, (0, 1)), Hugged::OneSide);
        assert_eq!(split((2, 2), 35, (-1, -1)), Hugged::OneSide);
        assert_eq!(split((2, 2), 33, (-1, -1)), Hugged::AllRound);
    }

    #[test]
    fn a_shadow_still_stops_a_result() {
        let finder = finder((240, 60), grey(128), |x, y| grey(with_shadow(lift, x, y)));
        assert_eq!(
            finder.check_outline(&mask(&finder, lift)),
            Err(NotFound::LooksOutlined)
        );
    }

    /// Near white letters on grey 128 with a black shadow two pixels down and
    /// to the right.
    fn with_shadow(letters: impl Fn(usize, usize) -> bool, x: usize, y: usize) -> u8 {
        let behind = (1..=2).any(|by| x >= by && y >= by && letters(x - by, y - by));
        match (letters(x, y), behind) {
            (true, _) => 250,
            (_, true) => 0,
            _ => 128,
        }
    }

    #[test]
    fn the_colour_of_a_line_with_a_shadow_is_known() {
        // Alone, and beside a block that is not a letter.
        for is_block in [false, true] {
            let finder = finder((240, 60), grey(128), |x, y| {
                if is_block && block(145)(x, y) {
                    grey(200)
                } else {
                    grey(with_shadow(lift, x, y))
                }
            });
            let found = finder.standing_out();
            assert_eq!(found.shadowed, Some(grey(250)));
            assert_eq!(found.letters_only, None);
            assert!(
                (finder.in_image(None, &mut AreaMemory::default())).is_err(),
                "only the colour is known"
            );
        }
    }

    #[test]
    fn the_colour_of_a_line_with_an_outline_is_not_known() {
        let finder = finder((240, 60), grey(128), |x, y| {
            let near = (x.saturating_sub(2)..=x + 2)
                .any(|x| (y.saturating_sub(2)..=y + 2).any(|y| lift(x, y)));
            match (lift(x, y), near) {
                (true, _) => grey(250),
                (_, true) => grey(0),
                _ if block(145)(x, y) => grey(200),
                _ => grey(128),
            }
        });
        assert_eq!(finder.standing_out().shadowed, None);
    }

    #[test]
    fn a_line_with_a_shadow_is_only_used_when_it_is_the_only_line() {
        let first = strokes(&[10, 50, 90, 130]);
        let second = strokes(&[30, 70, 110, 150]);
        let found = |second_has_shadow: bool| {
            let finder = finder((240, 60), grey(128), |x, y| {
                if block(180)(x, y) {
                    grey(220)
                } else if second(x, y) {
                    grey(190)
                } else if second_has_shadow && with_shadow(&second, x, y) == 0 {
                    grey(0)
                } else {
                    grey(with_shadow(&first, x, y))
                }
            });
            let found = finder.standing_out();
            (found.letters_only.map(|(_, colour)| colour), found.shadowed)
        };
        // The line without a shadow is the text, as before.
        assert_eq!(found(false), (Some(grey(190)), None));
        assert_eq!(found(true), (None, None));
    }

    #[test]
    fn a_line_with_a_shadow_must_stand_out() {
        // Only the lowest 18 rows are 56 from the grey. The other 22 of each stroke
        // are most of it, so their difference decides: it must be more than 48.
        let letters = strokes(&[10, 50, 90]);
        let found = |difference: u8| {
            let mut finder = finder((140, 60), grey(128), |x, y| {
                match with_shadow(&letters, x, y) {
                    250 if y >= 32 => grey(184),
                    250 => grey(128 + difference),
                    other => grey(other),
                }
            });
            // As in the app, so both parts of a stroke are one colour.
            finder.config.tolerance = DEFAULT_TEXT_TOLERANCE;
            finder.standing_out().shadowed
        };
        assert_eq!(found(48), None);
        assert!(found(49).is_some());
    }

    #[test]
    fn an_estimate_reads_text_with_a_shadow() {
        let (width, height) = (200, 60);
        let bytes = frame_bytes(width, height, |x, y| {
            if block(145)(x, y) {
                grey(200)
            } else {
                grey(with_shadow(lift, x, y))
            }
        });
        let frame = Frame::new(width, height, &bytes).expect("frame");
        let area = AreaBox {
            x: 4,
            y: 4,
            width: 192,
            height: 52,
            angle: 0.0,
        };
        let estimate =
            estimate_area_colour(&frame, area, &mut AreaMemory::default()).expect("estimate");
        assert_eq!(estimate.colour, Some(Rgb8::new(250, 250, 250)));
        assert_eq!(estimate.confidence, TextColourConfidence::High);
    }

    #[test]
    fn an_estimate_has_the_colours_of_a_gradient() {
        let estimate = |ink: fn(usize) -> u8| {
            let bytes = frame_bytes(LIFT.0 as u32, LIFT.1 as u32, |x, y| {
                grey(if lift(x, y) { ink(y) } else { 0 })
            });
            let frame = Frame::new(LIFT.0 as u32, LIFT.1 as u32, &bytes).expect("frame");
            let area = AreaBox {
                x: 4,
                y: 4,
                width: 132,
                height: 52,
                angle: 0.0,
            };
            estimate_area_colour(&frame, area, &mut AreaMemory::default()).expect("estimate")
        };
        // From 255 at the top to 177 at the bottom. Each end is read from an eighth
        // of the 40 rows, so it is at most 8 levels off.
        let gradient = estimate(|y| (255 - 2 * (y - 10)) as u8);
        assert_eq!(gradient.confidence, TextColourConfidence::High);
        let colours = gradient.text_colours.expect("a gradient");
        assert_eq!(colours.change, ColourChange::TopToBottom);
        assert!(colours.from.r >= 247 && (177..=185).contains(&colours.to.r));
        assert_eq!(estimate(|_| 250).text_colours, None);
    }

    // The shapes of letters.

    const LIFT: (usize, usize) = (140, 60);

    fn lift_mask(finder: &TextFinder) -> Vec<bool> {
        (0..finder.grid.pixels.len())
            .map(|index| {
                let (x, y) = finder.grid.position(index);
                lift(x, y)
            })
            .collect()
    }

    fn lift_finder(
        extra: impl Fn(usize, usize) -> bool,
        ink: impl Fn(usize, usize) -> [u8; 3],
    ) -> (TextFinder, Vec<bool>) {
        let shown = |x: usize, y: usize| lift(x, y) || extra(x, y);
        let finder = finder(
            LIFT,
            grey(0),
            |x, y| {
                if shown(x, y) { ink(x, y) } else { grey(0) }
            },
        );
        let mask = (0..finder.grid.pixels.len())
            .map(|index| {
                let (x, y) = finder.grid.position(index);
                shown(x, y)
            })
            .collect();
        (finder, mask)
    }

    #[test]
    fn solid_letters_are_kept() {
        let (finder, mask) = lift_finder(|_, _| false, |_, _| grey(250));
        let letters = finder.letters(mask.clone()).expect("letters");
        assert_eq!(letters.text, mask);
        assert!(!letters.rejected && !letters.steep);
        // An 8 pixel stroke is 4 deep; where strokes meet it is deeper, so L, F
        // and T are at most 5.
        assert!((4.0..=5.0).contains(&letters.typical_depth));
    }

    #[test]
    fn a_long_line_is_dropped_and_the_letters_stay() {
        // 1.2 x 40 = 48 pixels is the longest run a letter may have.
        let with_line = |width: usize| {
            let (finder, mask) = lift_finder(
                move |x, y| (54..58).contains(&y) && (10..10 + width).contains(&x),
                |_, _| grey(250),
            );
            let letters = finder.letters(mask).expect("letters");
            (letters.rejected, letters.text[55 * LIFT.0 + 12])
        };
        assert_eq!(with_line(48), (false, true));
        assert_eq!(with_line(49), (true, false));
    }

    #[test]
    fn only_dropped_shapes_is_no_answer() {
        let finder = stripes(8, &[200; 60]);
        assert_eq!(
            finder.letters(vec![true; 480]).err(),
            Some(NotFound::NotSeparated)
        );
        assert_eq!(
            finder.letters(vec![false; 480]).err(),
            Some(NotFound::NotSeparated)
        );
    }

    #[test]
    fn a_shape_with_soft_edges_is_not_a_letter() {
        // A block 10 wide and 10 high has 36 edge pixels, 80% is 28.8.
        let sharp = |sides: &[usize]| {
            let sides = sides.to_vec();
            let finder = finder((20, 20), grey(0), move |x, y| {
                if (5..15).contains(&x) && (5..15).contains(&y) {
                    grey(100)
                } else if sides.contains(&0) && x < 5 {
                    grey(75)
                } else {
                    grey(76)
                }
            });
            let mask: Vec<bool> = finder.grid.pixels.iter().map(|&p| p == grey(100)).collect();
            let pixels: Vec<usize> = (0..400).filter(|&index| mask[index]).collect();
            let shape = Shape {
                bounds: finder.grid.bounds(&pixels).expect("bounds"),
                deepest: 5,
                pixels,
            };
            finder.has_sharp_edges(&shape, &mask)
        };
        // 24 away is soft, 25 is sharp, and one sharp side is not enough.
        assert!(!sharp(&[]));
        assert!(!sharp(&[0]));
        let crisp = finder(
            (20, 20),
            grey(0),
            |x, _| if x < 10 { grey(25) } else { grey(0) },
        );
        let mask: Vec<bool> = crisp.grid.pixels.iter().map(|&p| p == grey(25)).collect();
        let pixels: Vec<usize> = (0..400).filter(|&index| mask[index]).collect();
        let shape = Shape {
            bounds: crisp.grid.bounds(&pixels).expect("bounds"),
            deepest: 5,
            pixels,
        };
        assert!(crisp.has_sharp_edges(&shape, &mask));
    }

    #[test]
    fn a_gentle_gradient_is_a_letter_a_steep_one_is_steep() {
        // Four pixels of 3 levels are 12, the most that is not a clear change.
        let letters = |per_row: usize| {
            let (finder, mask) =
                lift_finder(|_, _| false, move |_, y| grey((50 + y * per_row) as u8));
            let letters = finder.letters(mask).expect("letters");
            (letters.rejected, letters.steep)
        };
        assert_eq!(letters(3), (false, false));
        assert_eq!(letters(4), (false, true));
    }

    #[test]
    fn a_steep_gradient_across_the_letters_is_steep_too() {
        let (finder, mask) = lift_finder(
            |_, _| false,
            |x, _| {
                let along = x % 50;
                grey((60 + 4 * along.min(50 - along)) as u8)
            },
        );
        let letters = finder.letters(mask).expect("letters");
        assert!(letters.steep && !letters.rejected);
    }

    #[test]
    fn a_colour_edge_inside_a_stroke_is_not_a_letter() {
        // The right half of the L's foot is another colour.
        let (finder, mask) = lift_finder(
            |_, _| false,
            |x, y| {
                if lift(x, y) && (46..54).contains(&x) && y >= 30 {
                    grey(200)
                } else {
                    grey(250)
                }
            },
        );
        let letters = finder.letters(mask);
        let letters = letters.expect("letters");
        // The I is 8 wide: 4 columns are 3 deep, and each has four places where
        // a row of five pixels crosses the edge. 16 is 4 x 4, what is allowed.
        assert!(!letters.rejected, "16 changes are allowed");
    }

    #[test]
    fn runs_end_at_gaps_and_at_the_ends_of_rows() {
        let finder = finder((8, 3), grey(0), |x, y| {
            let shown = match y {
                0 => x < 5,
                1 => x != 2,
                _ => x > 1,
            };
            if shown { grey(200) } else { grey(0) }
        });
        let mask: Vec<bool> = finder.grid.pixels.iter().map(|&p| p == grey(200)).collect();
        let pixels: Vec<usize> = (0..24).filter(|&index| mask[index]).collect();
        let shape = Shape {
            bounds: finder.grid.bounds(&pixels).expect("bounds"),
            deepest: 1,
            pixels,
        };
        // Row 1 has 2 and then 5, row 2 has 6. The end of row 1 and the start of
        // row 2 are not one run.
        assert_eq!(finder.longest_run(&shape, &mask), 6);
    }

    // The colours of the text.

    #[test]
    fn the_unblurred_colour_is_read_from_the_strongest_quarter() {
        let finder = stripes(1, &[250, 240, 100, 90, 80, 70, 60, 50]);
        assert_eq!(finder.unblurred(0..8), Some(grey(250)));
        // A quarter of five pixels is two, rounded up.
        assert_eq!(
            finder.unblurred([1, 2, 3, 4, 5].into_iter()),
            Some(grey(240))
        );
        assert_eq!(finder.unblurred([7].into_iter()), Some(grey(50)));
        assert_eq!(finder.unblurred(std::iter::empty()), None);
    }

    fn change(size: (usize, usize), ink: impl Fn(usize, usize) -> u8) -> Option<TextColours> {
        let finder = finder(size, grey(0), |x, y| grey(ink(x, y)));
        finder.text_colours(&vec![true; size.0 * size.1])
    }

    #[test]
    fn text_colours_run_from_top_to_bottom_or_left_to_right() {
        // Eight rows, one for each part.
        let down = change((16, 8), |_, y| 200 - 10 * y as u8).expect("changes");
        assert_eq!(down.from, Rgb8::new(200, 200, 200));
        assert_eq!(down.to, Rgb8::new(130, 130, 130));
        assert_eq!(down.change, ColourChange::TopToBottom);
        let across = change((8, 16), |x, _| 100 + 10 * x as u8).expect("changes");
        assert_eq!(across.from, Rgb8::new(100, 100, 100));
        assert_eq!(across.to, Rgb8::new(170, 170, 170));
        assert_eq!(across.change, ColourChange::LeftToRight);
    }

    #[test]
    fn the_largest_possible_change_is_described_correctly() {
        // White above black is a change of 255, the most there can be.
        let colours = change((16, 8), |_, y| if y < 4 { 255 } else { 0 }).expect("changes");
        assert_eq!((colours.from, colours.to), (Rgb8::WHITE, Rgb8::BLACK));
        assert_eq!(colours.change, ColourChange::TopToBottom);
    }

    #[test]
    fn the_thirds_of_100_rows_have_34_33_and_33() {
        let count = |place| {
            (0..100)
                .filter(|&row| GradientPlace::of(row + 7, 7, 100) == place)
                .count()
        };
        assert_eq!(GradientPlace::ALL.map(count), [34, 33, 33]);
        // Just outside the text.
        assert_eq!(GradientPlace::of(5, 7, 100), GradientPlace::Start);
        assert_eq!(GradientPlace::of(110, 7, 100), GradientPlace::End);
    }

    #[test]
    fn thirds_follow_the_nearest_text_along_the_change() {
        // Text in columns 2 to 10 of rows 1 to 6, in a picture of 14 by 9.
        let finder = finder((14, 9), grey(0), |_, _| grey(0));
        let text = mask(&finder, |x, y| (2..11).contains(&x) && (1..7).contains(&y));
        let nearest = finder.grid.nearest(&text);
        let row = |change, y: usize| -> Vec<GradientPlace> {
            let all = finder.thirds(&text, &nearest, change).expect("a change");
            assert_eq!(all.len(), 14 * 9);
            all[y * 14..(y + 1) * 14].to_vec()
        };
        use GradientPlace::{End, Middle, Start};
        // The nearest text of a pixel beside the text can be a row higher up.
        let rows = [Start, Start, Start, Middle, Middle, End, End, End, End];
        for (y, third) in rows.into_iter().enumerate() {
            assert_eq!(row(ColourChange::TopToBottom, y)[2..11], [third; 9], "{y}");
        }
        let across = [[Start; 5].as_slice(), &[Middle; 3], &[End; 6]].concat();
        assert_eq!(row(ColourChange::LeftToRight, 1), across);
        assert_eq!(row(ColourChange::LeftToRight, 6), across);
        assert_eq!(finder.thirds(&text, &nearest, ColourChange::Mixed), None);
    }

    #[test]
    fn nearly_one_colour_has_no_text_colours() {
        assert_eq!(change((16, 8), |_, y| if y < 4 { 200 } else { 176 }), None);
        assert!(change((16, 8), |_, y| if y < 4 { 200 } else { 175 }).is_some());
    }

    #[test]
    fn colours_that_come_back_are_mixed() {
        let mixed = change((16, 8), |_, y| if (3..5).contains(&y) { 100 } else { 200 });
        assert_eq!(
            mixed,
            Some(TextColours {
                from: Rgb8::new(200, 200, 200),
                to: Rgb8::new(100, 100, 100),
                change: ColourChange::Mixed,
            })
        );
        // The last part within 8 of the strongest change is still end to end.
        let last = |v: u8| {
            change((16, 8), move |_, y| match y {
                0..5 => 200,
                5 | 6 => 100,
                _ => v,
            })
            .expect("changes")
        };
        assert_eq!(last(108).change, ColourChange::TopToBottom);
        assert_eq!(last(108).to, Rgb8::new(108, 108, 108));
        assert_eq!(last(109).change, ColourChange::Mixed);
    }

    #[test]
    fn each_background_pixel_is_compared_with_the_text_next_to_it() {
        // A gentle gradient, 2 levels a row from 120 at the top of the letters.
        let ink = |_: usize, y: usize| grey((100 + 2 * y) as u8);
        let (finder, mask) = lift_finder(|_, _| false, ink);
        let letters = finder.letters(mask).expect("letters");
        let found = finder.describe(letters, Rgb8::new(120, 120, 120));
        let at = |x: usize, y: usize| found.compare_with[y * LIFT.0 + x];
        // Text, and the two pixels next to it, are not compared.
        assert_eq!(at(50, 30), None);
        assert_eq!(at(54, 30), None);
        assert_eq!(at(55, 30), None);
        // The third is. The text 3 pixels away is in rows 27 to 33, all equally
        // near, and is read 5 rows up and down (4 deep, and one more). The
        // strongest quarter of those 11 rows is the lowest three, so the middle
        // is row 31 to 37: 100 + 2 x 31 = 162 to 174.
        let near = at(56, 30).expect("compared");
        assert!((162..=174).contains(&near.r), "{near:?}");
        assert!(found.colours.is_some());
        assert!(!found.thin && !found.rejected && !found.steep);
        assert_eq!(found.text, lift_mask(&finder));
    }

    #[test]
    fn a_steep_change_in_text_of_one_colour_is_rejected() {
        let (finder, mask) = lift_finder(|_, _| false, |_, _| grey(250));
        let letters = |steep, rejected| Letters {
            text: mask.clone(),
            typical_depth: 2.0,
            rejected,
            steep,
        };
        let colour = Rgb8::new(250, 250, 250);
        let found = finder.describe(letters(true, false), colour);
        assert!(found.rejected && found.steep && found.thin);
        assert!(finder.describe(letters(false, true), colour).rejected);
        assert!(!finder.describe(letters(false, false), colour).rejected);
    }

    #[test]
    fn finds_text_from_the_image_or_from_its_colour() {
        let (finder, mask) = lift_finder(|_, _| false, |_, y| grey((100 + 2 * y) as u8));
        let mut memory = AreaMemory::default();
        let found = finder.in_image(None, &mut memory).expect("found");
        assert_eq!(found.text, mask);
        let found = finder
            .starting_from(Rgb8::new(150, 150, 150))
            .expect("found");
        assert_eq!(found.text, mask);
        assert_eq!(found.colour, Rgb8::new(150, 150, 150));
    }

    #[test]
    fn an_area_colour_comes_from_gradient_text() {
        // Between #ffdd00 and #ff9e00, the colours Contrasty must read.
        let ink = |y: usize| [255, (221 - 63 * (y - 10) / 39) as u8, 0];
        let bytes = frame_bytes(
            140,
            60,
            |x, y| {
                if lift(x, y) { ink(y) } else { [18, 52, 63] }
            },
        );
        let frame = Frame::new(140, 60, &bytes).expect("frame");
        let area = AreaBox {
            x: 4,
            y: 4,
            width: 132,
            height: 52,
            angle: 0.0,
        };
        let estimate =
            estimate_area_colour(&frame, area, &mut AreaMemory::default()).expect("estimate");
        assert_eq!(estimate.confidence, TextColourConfidence::High);
        let colour = estimate.colour.expect("a colour");
        assert!(colour.r == 255 && colour.b == 0);
        assert!((158..=221).contains(&colour.g), "{colour:?}");
    }

    #[test]
    fn a_small_group_needs_text_near_its_own_pixels() {
        // Seven pixels in an L, down the left and along the bottom. Text of the
        // same colour near the open corner is inside the box grown by 3, but 6
        // away from every pixel of the L.
        let with_text_at = |text: (usize, usize)| {
            let finder = finder((20, 20), grey(0), move |x, y| {
                let down = x == 5 && (8..12).contains(&y);
                let along = y == 11 && (5..9).contains(&x);
                if down || along {
                    grey(208)
                } else if (x, y) == text {
                    grey(200)
                } else if (x, y) == (12, 5) {
                    grey(100) // Another group, next to the first text.
                } else {
                    grey(0)
                }
            });
            finder.continue_from(grey(200))[8 * 20 + 5]
        };
        assert!(!with_text_at((11, 5)));
        assert!(with_text_at((8, 5)));
    }

    #[test]
    fn the_commonest_colour_counts_close_shades_together() {
        // Nine pixels of three shades, 192 to 194, beat four of exactly 100.
        let mut finder = stripes(
            1,
            &[
                192, 192, 192, 193, 193, 193, 194, 194, 194, 100, 100, 100, 100,
            ],
        );
        // The same contrast everywhere, so that every pixel counts.
        finder.contrast.fill(200);
        let all: Vec<usize> = (0..13).collect();
        assert_eq!(finder.commonest(&all), Some(grey(193)));
    }

    #[test]
    fn a_left_over_of_three_percent_is_another_colour() {
        // 100 pixels stand out. `small` of them are a dot of another colour, far
        // from the rest.
        let dot_is_text = |small: usize| {
            let finder = finder((60, 10), grey(0), move |x, y| {
                if (4..6).contains(&y) && (2..52).contains(&x) {
                    // Drop as many pixels as the dot has, from the end.
                    let place = (x - 2) * 2 + (y - 4);
                    if place < 100 - small {
                        grey(250)
                    } else {
                        grey(0)
                    }
                } else if y == 0 && (56..56 + small).contains(&x) {
                    grey(100)
                } else {
                    grey(0)
                }
            });
            assert_eq!(finder.standing_out.len(), 100);
            finder.standing_out().everything.expect("found").0[56]
        };
        assert!(dot_is_text(3));
        assert!(!dot_is_text(2));
    }

    #[test]
    fn text_read_again_from_an_estimate_stays_rejected() {
        // The line is dropped when everything is read. The letters span 120 of
        // 250 columns, too few to be a line of letters on their own. From the
        // estimate only the letters are found, but the picture was not clear.
        let finder = finder((250, 60), grey(0), |x, y| {
            if lift(x, y) {
                grey(250)
            } else if (54..58).contains(&y) && (10..70).contains(&x) {
                grey(120)
            } else {
                grey(0)
            }
        });
        let mut memory = AreaMemory::default();
        assert_eq!(
            finder.in_image(None, &mut memory).err(),
            Some(NotFound::NotSeparated)
        );
        let found = finder
            .in_image(Some(Rgb8::new(250, 250, 250)), &mut memory)
            .expect("found");
        assert_eq!(found.text, mask(&finder, lift));
        assert!(found.rejected);
    }

    #[test]
    fn dots_do_not_change_the_usual_stroke_depth() {
        // Eight dots of 4x4, 2 deep, outnumber the four letters.
        let (finder, mask) = lift_finder(
            |x, y| (54..58).contains(&y) && x >= 10 && (x - 10) % 12 < 4 && x < 106,
            |_, _| grey(250),
        );
        assert_eq!(finder.grid.shapes(&mask).len(), 12);
        let letters = finder.letters(mask).expect("letters");
        assert!((4.0..=5.0).contains(&letters.typical_depth));
    }

    /// The colour changes deep inside a 9x9 block with one pixel round it.
    ///
    /// Pixels at least 3 deep are the middle 5x5, columns and rows 3 to 7 of the
    /// picture. A change needs five of them in a line, so one can start at each
    /// of the 5 rows of column 3 (across) and the 5 columns of row 3 (down).
    fn block_changes(ink: impl Fn(usize, usize) -> [u8; 3]) -> Vec<Vec<[u8; 3]>> {
        let inside = |x: usize, y: usize| (1..10).contains(&x) && (1..10).contains(&y);
        let finder = finder((11, 11), grey(0), |x, y| {
            if inside(x, y) { ink(x, y) } else { grey(0) }
        });
        let mask: Vec<bool> = (0..121)
            .map(|index| inside(index % 11, index / 11))
            .collect();
        let pixels: Vec<usize> = (0..121).filter(|&index| mask[index]).collect();
        let shape = Shape {
            bounds: finder.grid.bounds(&pixels).expect("bounds"),
            deepest: 5,
            pixels,
        };
        finder.inner_changes(
            &shape,
            &mask,
            &finder.grid.depth(&mask),
            &finder.grid.pixels,
        )
    }

    #[test]
    fn inner_changes_are_read_from_the_middle_of_a_stroke() {
        // Four levels a row: rows 3 to 7 are 112 to 128.
        let down = block_changes(|_, y| grey(100 + 4 * y as u8));
        assert_eq!(down, vec![[112, 116, 120, 124, 128].map(grey).to_vec(); 5]);
        // Three levels a row is a change of 12, which is not a clear one.
        assert!(block_changes(|_, y| grey(100 + 3 * y as u8)).is_empty());
    }

    #[test]
    fn a_pixel_counts_its_more_sudden_change() {
        let sudden = |changes: &[Vec<[u8; 3]>]| {
            (changes.iter())
                .filter(|colours| is_sudden(colours))
                .count()
        };
        // Red changes gradually one way and green in one step the other way. The
        // corner pixel has both changes, so there are 9, and 5 are sudden.
        let step = |at: usize| if at > 5 { 200 } else { 100 };
        let edge_down = block_changes(|x, y| [100 + 4 * x as u8, step(y), 0]);
        assert_eq!((edge_down.len(), sudden(&edge_down)), (9, 5));
        let edge_across = block_changes(|x, y| [100 + 4 * y as u8, step(x), 0]);
        assert_eq!((edge_across.len(), sudden(&edge_across)), (9, 5));
    }

    #[test]
    fn an_equal_change_both_ways_is_described_from_top_to_bottom() {
        let both = change((8, 8), |x, y| (100 + 5 * x + 5 * y) as u8).expect("changes");
        assert_eq!(both.change, ColourChange::TopToBottom);
    }

    // Hairlines whose colour blur may have changed (`docs/THIN-FIX-DESIGN.md`,
    // fix 1).

    /// Upright strokes of these greys on grey 200, `pitch` px apart.
    fn hairlines(
        (width, height, pitch): (usize, usize, usize),
        greys: &[u8],
    ) -> TextColourEstimate {
        let (across, down) = (pitch * (greys.len() + 2), height + 20);
        let bytes = frame_bytes(across as u32, down as u32, |x, y| {
            let inside = (10..10 + height).contains(&y) && x % pitch < width;
            match greys.get((x / pitch).wrapping_sub(1)) {
                Some(&ink) if inside => grey(ink),
                _ => grey(200),
            }
        });
        let frame = Frame::new(across as u32, down as u32, &bytes).expect("frame");
        let area = AreaBox {
            x: 4,
            y: 4,
            width: across as u32 - 8,
            height: down as u32 - 8,
            angle: 0.0,
        };
        estimate_area_colour(&frame, area, &mut AreaMemory::default()).expect("estimate")
    }

    /// Ten strokes, 40 px high and 10 px apart.
    fn ten_strokes(width: usize, greys: [u8; 10]) -> TextColourEstimate {
        hairlines((width, 40, 10), &greys)
    }

    fn assert_low(estimate: &TextColourEstimate, expected: &[u8]) {
        assert_eq!(estimate.confidence, TextColourConfidence::Low);
        assert_eq!(estimate.reason, Some(EstimateReason::VeryThinText));
        let colours: Vec<Rgb8> = (estimate.candidates.iter()).map(|c| c.colour).collect();
        let expected: Vec<Rgb8> = expected.iter().map(|&v| rgb(grey(v))).collect();
        assert_eq!(colours, expected);
        assert_eq!(estimate.colour, expected.first().copied());
    }

    fn assert_high(estimate: &TextColourEstimate, expected: u8) {
        assert_eq!(estimate.confidence, TextColourConfidence::High);
        assert_eq!(estimate.reason, None);
        assert_eq!(estimate.colour, Some(rgb(grey(expected))));
    }

    #[test]
    fn a_hairline_colour_far_from_its_strongest_is_low() {
        // 400 pixels, so the strongest quarter is 100, all from the 120 of grey
        // 40. The commonest is 100, which is 60 away.
        assert_low(
            &ten_strokes(1, [100, 100, 40, 100, 100, 40, 100, 100, 40, 100]),
            &[40, 100],
        );
    }

    #[test]
    fn a_hairline_colour_that_the_strokes_reach_is_high() {
        // Commonest and strongest are both 0, with 240 of 400 pixels.
        assert_high(&ten_strokes(1, [0, 0, 100, 0, 100, 0, 100, 0, 100, 0]), 0);
    }

    #[test]
    fn a_hairline_colour_may_be_12_from_its_strongest() {
        // 3 strokes of 40 are 30% of the pixels, so only the distance decides.
        let with = |v: u8| ten_strokes(1, [v, v, 40, v, v, 40, v, v, 40, v]);
        assert_high(&with(52), 52);
        assert_low(&with(53), &[40, 53]);
    }

    #[test]
    fn a_hairline_must_hold_its_strongest_colour_in_a_fifth_of_its_pixels() {
        // 100 pixels: `strong` of grey 0, then grey 13 and lighter, over 12
        // away. The strongest quarter is 25 pixels and its middle is grey 0.
        let faint = |strong: usize, depth: f64| {
            let finder = finder((100, 1), grey(200), |x, _| {
                grey(if x < strong { 0 } else { 13 })
            });
            let letters = Letters {
                text: vec![true; 100],
                typical_depth: depth,
                rejected: false,
                steep: false,
            };
            finder.describe(letters, Rgb8::BLACK).faint
        };
        assert_eq!(faint(20, 1.0), None);
        assert_eq!(faint(19, 1.0), Some(Rgb8::BLACK));
        // The middle of two shapes 1 and 2 deep is not a hairline.
        assert_eq!(faint(19, 1.5), None);
    }

    #[test]
    fn suggestions_for_a_hairline_that_are_the_same_colour_are_given_once() {
        // 40 strokes of 10 pixels. Six are 0 and one is 12: 70 of 400 pixels are
        // within 12 of the strongest, 17.5%. The strongest quarter is 100
        // pixels, 60 of them 0, so its middle is 0. The commonest shades are 0
        // to 15 with 120 pixels: 60 of 0, 10 of 12 and 50 of 13, middle 12.
        let greys = [
            [0; 6].as_slice(),
            &[12],
            &[13; 5],
            &[20; 10],
            &[36; 10],
            &[52; 8],
        ]
        .concat();
        assert_low(&hairlines((1, 10, 5), &greys), &[0]);
    }

    #[test]
    fn strokes_three_wide_are_not_hairlines() {
        // The colours of the first case, two deep: as before, the commonest.
        assert_high(
            &ten_strokes(3, [100, 100, 40, 100, 100, 40, 100, 100, 40, 100]),
            100,
        );
    }

    /// Design section 5, "Thin strokes": an 80 x 80 white image with three
    /// strokes of `#1a4bd6`, 2 px wide and 13 px tall, along the local u-axis
    /// of the 40 x 20 box at (20, 30) turned by `angle`. A pixel is stroke when
    /// its centre has |v| <= 6 and u in [c - 1, c + 1) for c = -10, 0 or 10.
    fn thin_strokes(angle: f64) -> Vec<u8> {
        let (sin, cos) = angle.to_radians().sin_cos();
        (0..80)
            .flat_map(|y| (0..80).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let (dx, dy) = (f64::from(x) + 0.5 - 40.0, f64::from(y) + 0.5 - 40.0);
                let u = cos * dx + sin * dy;
                let v = cos * dy - sin * dx;
                let stroke = v.abs() <= 6.0
                    && [-10.0, 0.0, 10.0]
                        .iter()
                        .any(|c| (c - 1.0..c + 1.0).contains(&u));
                if stroke {
                    [0x1a, 0x4b, 0xd6, 255]
                } else {
                    [255; 4]
                }
            })
            .collect()
    }

    #[test]
    fn thin_strokes_in_a_turned_box_give_their_own_colour() {
        // The upright copy only copies pixels, so the answer is the painted
        // colour exactly.
        let stroke = Rgb8::new(0x1a, 0x4b, 0xd6);
        for angle in [10.0, 20.0, 30.0] {
            let bytes = thin_strokes(angle);
            let frame = Frame::new(80, 80, &bytes).expect("valid frame");
            let area = AreaBox {
                x: 20,
                y: 30,
                width: 40,
                height: 20,
                angle,
            };
            let plain = estimate_text_colour(&frame, area).expect("valid area");
            assert_eq!(plain.colour, Some(stroke), "Method C at {angle} degrees");
            let mut memory = AreaMemory::default();
            let found = estimate_area_colour(&frame, area, &mut memory).expect("valid area");
            assert_eq!(found.colour, Some(stroke), "the finder at {angle} degrees");
        }
    }

    // A dot is not a patch (`docs/THIN-FIX-DESIGN.md`, fix 2a).
    // Strokes are 100 px high in an area 120 px high, so small is at most 10 px.

    /// Boxes as (left, top, width, height, grey).
    type Boxes<'a> = &'a [(usize, usize, usize, usize, u8)];

    /// The grey at a place: that of the first box there, or 200.
    fn boxes(list: Boxes<'_>, x: usize, y: usize) -> u8 {
        (list.iter())
            .find(|&&(left, top, w, h, _)| {
                (left..left + w).contains(&x) && (top..top + h).contains(&y)
            })
            .map_or(200, |&(.., ink)| ink)
    }

    /// Four black strokes, 2 px wide.
    const FOUR_OF_TWO: [(usize, usize, usize, usize, u8); 4] = [
        (10, 10, 2, 100, 0),
        (30, 10, 2, 100, 0),
        (50, 10, 2, 100, 0),
        (70, 10, 2, 100, 0),
    ];

    fn has_patch(extra: Boxes<'_>) -> bool {
        let list = [&FOUR_OF_TWO, extra].concat();
        let finder = finder((140, 120), grey(200), |x, y| grey(boxes(&list, x, y)));
        finder.has_solid_patch(Rgb8::BLACK)
    }

    #[test]
    fn a_separate_dot_is_not_a_patch() {
        // The strokes are 1 deep, so the limit is 2.25 * 1 + 1 = 3.25. A block of
        // 10 is 5 deep and 10% of the tallest; a block of 11 is 6 deep and 11%.
        assert!(!has_patch(&[(90, 50, 10, 10, 0)]));
        assert!(has_patch(&[(90, 50, 11, 11, 0)]));
        // Both sides count.
        assert!(has_patch(&[(90, 50, 10, 11, 0)]));
        assert!(has_patch(&[(90, 50, 11, 10, 0)]));
        // A dot does not excuse a patch.
        assert!(has_patch(&[(90, 50, 10, 10, 0), (110, 50, 11, 11, 0)]));
    }

    #[test]
    fn a_small_patch_that_touches_a_stroke_is_a_patch() {
        // Together they are one shape 100 px high.
        assert!(has_patch(&[(72, 50, 10, 10, 0)]));
    }

    #[test]
    fn a_long_thing_beyond_the_area_does_not_make_a_patch_small() {
        // The line is 300 px high, and 20 is 6.7% of that. It counts as no
        // taller than the area, 120 px, and 20 is 16.7% of that.
        let list = [
            FOUR_OF_TWO.as_slice(),
            &[(90, 50, 20, 20, 0), (130, 5, 1, 300, 0)],
        ]
        .concat();
        let mut finder = finder((140, 310), grey(200), |x, y| grey(boxes(&list, x, y)));
        finder.area.bottom = 119;
        assert!(finder.has_solid_patch(Rgb8::BLACK));
    }

    // Two lines in one box. The rules are "Two lines in one box" in
    // `docs/DETECTOR-EVAL.md`. Everything that is not 0 is text.

    fn two_lines_in(
        size: (usize, usize),
        ink: impl Fn(usize, usize) -> u8,
    ) -> Option<[RangeInclusive<usize>; 2]> {
        let finder = finder(size, grey(0), |x, y| grey(ink(x, y)));
        let text: Vec<bool> = (finder.grid.pixels.iter())
            .map(|&pixel| pixel != grey(0))
            .collect();
        finder.two_lines(&text)
    }

    /// The number of the letter at `x`: four blocks 8 wide, from 10 to 78.
    fn letter(x: usize) -> Option<usize> {
        let x = x.checked_sub(10).filter(|x| x % 20 < 8)?;
        Some(x / 20).filter(|&number| number < 4)
    }

    const LINES: (usize, usize) = (90, 50);

    /// A line of blocks of grey 250 in rows 10 to 19, and `other` in the rest.
    fn below(other: impl Fn(usize, usize) -> u8) -> impl Fn(usize, usize) -> u8 {
        move |x, y| match y {
            10..20 if letter(x).is_some() => 250,
            10..20 => 0,
            _ => other(x, y),
        }
    }

    #[test]
    fn two_flat_colours_in_their_own_rows_are_two_lines() {
        // Each line has 10 rows of 4 * 8 = 32 pixels, 320 in all. Pixel 80 is in
        // its third row and pixel 240 in its eighth.
        for (upper, lower) in [(250, 100), (100, 250)] {
            let found = two_lines_in(LINES, |x, y| match (letter(x), y) {
                (Some(_), 10..20) => upper,
                (Some(_), 30..40) => lower,
                _ => 0,
            });
            assert_eq!(found, Some([12..=17, 32..=37]));
        }
    }

    #[test]
    fn one_line_alone_is_not_two() {
        assert_eq!(two_lines_in(LINES, below(|_, _| 0)), None);
        assert_eq!(two_lines_in(LINES, |_, _| 0), None);
    }

    #[test]
    fn two_lines_of_one_colour_are_not_two() {
        let same = below(|x, y| {
            if (30..40).contains(&y) && letter(x).is_some() {
                250
            } else {
                0
            }
        });
        assert_eq!(two_lines_in(LINES, same), None);
    }

    /// Joined script: a line 68 wide in rows 10 to 19 with a tail 4 wide down to
    /// row 35, over a line in rows 30 to 41.
    fn script(lower: u8) -> impl Fn(usize, usize) -> u8 {
        move |x, y| match (x, y) {
            (10..78, 10..20) | (30..34, 20..36) => 250,
            (10..78, 30..42) => lower,
            _ => 0,
        }
    }

    #[test]
    fn script_lines_that_touch_and_overlap_are_two_lines() {
        // The upper line has 680 + 16 * 4 = 744 pixels. Pixels 186 and 558 are in
        // its rows 2 and 8 of 68. The lower has 6 rows of 64 and 6 of 68, 792 in
        // all: pixel 198 is in row 3, and 594 is 210 after the first 384, so in
        // row 6 + 3. No row between the lines is empty.
        assert_eq!(two_lines_in(LINES, script(100)), Some([33..=39, 12..=18]));
        assert_eq!(two_lines_in(LINES, script(250)), None);
    }

    #[test]
    fn a_dot_and_tails_are_not_another_line() {
        for dot in [250, 100] {
            let line = |x: usize, y: usize| match (x, y) {
                (10..78, 20..30) => 250,
                // Two tails, as in "gy".
                (20..24 | 60..64, 30..40) => 250,
                (40..44, 12..16) => dot,
                _ => 0,
            };
            assert_eq!(two_lines_in(LINES, line), None, "{dot}");
        }
    }

    #[test]
    fn two_colours_in_the_same_rows_are_not_two_lines() {
        let found = two_lines_in(LINES, |x, y| match (letter(x), y) {
            (Some(number), 10..20) => [250, 100][number % 2],
            _ => 0,
        });
        assert_eq!(found, None);
    }

    #[test]
    fn the_middle_rows_of_two_lines_do_not_overlap() {
        // Two letters each, side by side: 10 rows of 16 pixels, 160 in all.
        // Pixels 40 and 120 are in rows 2 and 7 of the line.
        let from = |top: usize| {
            two_lines_in(LINES, move |x, y| match letter(x) {
                Some(0 | 2) if (10..20).contains(&y) => 250,
                Some(1 | 3) if (top..top + 10).contains(&y) => 100,
                _ => 0,
            })
        };
        assert_eq!(from(15), None);
        assert_eq!(from(16), Some([12..=17, 18..=23]));
    }

    /// Whether blocks of `ink` in rows 30 to 39 are another line below 250.
    fn is_line(ink: impl Fn(usize, usize) -> u8) -> bool {
        let found = two_lines_in(
            LINES,
            below(move |x, y| match (letter(x), y) {
                (Some(number), 30..40) => ink(number, y - 30),
                _ => 0,
            }),
        );
        found.is_some()
    }

    #[test]
    fn two_lines_differ_by_more_than_48() {
        assert!(!is_line(|_, _| 202));
        assert!(is_line(|_, _| 201));
    }

    #[test]
    fn a_line_that_changes_from_top_to_bottom_is_not_flat() {
        // Five rows of 100, one between and four of `last`: the lower half has 32
        // pixels of the one between and 128 of `last`, so `last` is its median.
        let line = |last: u8| {
            is_line(move |_, row| match row {
                0..5 => 100,
                5 => 112,
                _ => last,
            })
        };
        assert!(line(124));
        assert!(!line(125));
    }

    #[test]
    fn similar_letters_are_one_line_through_the_letters_between_them() {
        // 100 and 172 are far apart, but each step from 100 to 124, 148 and 172
        // is 24. With steps of 25 there are four short lines.
        assert!(is_line(|number, _| [100, 148, 124, 172][number]));
        assert!(!is_line(|number, _| [100, 150, 125, 175][number]));
    }

    #[test]
    fn a_line_reaches_across_half_of_the_text() {
        // The text is 68 wide.
        let bar = |width: usize| {
            let line = below(move |x, y| {
                if (30..40).contains(&y) && (10..10 + width).contains(&x) {
                    100
                } else {
                    0
                }
            });
            two_lines_in(LINES, line).is_some()
        };
        assert!(!bar(33));
        assert!(bar(34));
    }

    #[test]
    fn specks_are_not_a_line() {
        // One row of blocks, 8 and then 7 pixels each.
        let row = |width: usize| {
            let line = below(move |x, y| {
                let inside = letter(x).is_some() && (x - 10) % 20 < width;
                if y == 30 && inside { 100 } else { 0 }
            });
            two_lines_in(LINES, line)
        };
        assert_eq!(row(8), Some([12..=17, 30..=30]));
        assert_eq!(row(7), None);
    }

    // Round 2: a part wholly within 2 px of a stronger part is its blurred edge.

    /// The line of [`below`] with `edge(x)` in the rest of its rows, over a faint
    /// line of 100 in rows 30 and 31: 4 * 8 * 2 = 64 pixels.
    fn with_edges(edge: impl Fn(usize) -> u8) -> Option<[RangeInclusive<usize>; 2]> {
        two_lines_in(LINES, |x, y| match (letter(x), y) {
            (Some(_), 10..20) => 250,
            (Some(_), 30..32) => 100,
            (None, 10..20) => edge(x),
            _ => 0,
        })
    }

    /// The columns to the right of each of the four blocks, from 0.
    fn beside(x: usize) -> Option<usize> {
        let x = x.checked_sub(10).filter(|&x| x < 80)?;
        (x % 20).checked_sub(8)
    }

    #[test]
    fn a_pale_edge_does_not_take_the_place_of_a_line() {
        // An edge 2 wide has 4 * 2 * 10 = 80 pixels, more than the faint line. All
        // are at most 2 from a block. The third column of an edge 3 wide is not.
        let edge = |width: usize| {
            with_edges(move |x| match beside(x) {
                Some(column) if column < width => 150,
                _ => 0,
            })
        };
        // 32 pixels in each row of the faint line: pixel 16 is in the first and
        // pixel 48 in the second.
        assert_eq!(edge(2), Some([12..=17, 30..=31]));
        assert_eq!(edge(3), None);
    }

    #[test]
    fn an_edge_can_have_an_edge_of_its_own() {
        // 130 is 3 and 4 columns from the block, but 1 and 2 from the 170.
        let found = with_edges(|x| match beside(x) {
            Some(0 | 1) => 170,
            Some(2 | 3) => 130,
            _ => 0,
        });
        assert_eq!(found, Some([12..=17, 30..=31]));
    }

    #[test]
    fn an_edge_belongs_to_one_part() {
        // Strips 4 wide fill the gaps between bars 16 wide. Every pixel of a strip
        // is within 2 of a bar, but half of them of the bar on the other side.
        let found = two_lines_in(LINES, |x, y| match (x, y) {
            (18..22 | 38..42 | 58..62, 10..20) => 150,
            (10..78, 10..20) => 250,
            (_, 30..32) if letter(x).is_some() => 100,
            _ => 0,
        });
        assert_eq!(found, None);
    }

    /// Blocks of `upper` in rows 10 to 19 and of `lower` in rows 20 and 21, all of
    /// it within 2 rows of the upper line.
    fn touching(upper: [u8; 3], lower: [u8; 3]) -> Option<[RangeInclusive<usize>; 2]> {
        let finder = finder(LINES, grey(0), |x, y| match (letter(x), y) {
            (Some(_), 10..20) => upper,
            (Some(_), 20..22) => lower,
            _ => grey(0),
        });
        let text: Vec<bool> = (finder.grid.pixels.iter())
            .map(|&pixel| pixel != grey(0))
            .collect();
        finder.two_lines(&text)
    }

    #[test]
    fn only_a_stronger_part_has_an_edge() {
        let lines = Some([12..=17, 20..=21]);
        assert_eq!(touching(grey(250), grey(100)), None);
        assert_eq!(touching(grey(100), grey(250)), lines);
        // Both are 200 from black in one channel.
        assert_eq!(touching([200, 0, 0], [0, 200, 0]), lines);
    }

    #[test]
    fn a_speck_has_no_edge() {
        // Row 30 has 8 pixels a block and lies within 2 of 4 stronger ones below
        // it, which are too few to be a part.
        let found = two_lines_in(
            LINES,
            below(|x, y| match (letter(x), y) {
                (Some(_), 30) => 100,
                (Some(_), 31) if (2..6).contains(&((x - 10) % 20)) => 250,
                _ => 0,
            }),
        );
        assert_eq!(found, Some([12..=17, 30..=30]));
    }

    #[test]
    fn a_line_outside_the_area_does_not_count() {
        let mut finder = finder(LINES, grey(0), |x, y| {
            grey(match (letter(x), y) {
                (Some(_), 10..20) => 250,
                (Some(_), 30..40) => 100,
                _ => 0,
            })
        });
        let text: Vec<bool> = (finder.grid.pixels.iter())
            .map(|&pixel| pixel != grey(0))
            .collect();
        assert!(finder.two_lines(&text).is_some());
        finder.area.bottom = 29;
        assert_eq!(finder.two_lines(&text), None);
    }
}
