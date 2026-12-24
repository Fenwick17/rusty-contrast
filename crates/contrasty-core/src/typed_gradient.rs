//! Text whose gradient the user gives: two colours and a direction.
//!
//! The design is `docs/GRADIENT-TYPED-DESIGN.md`, section "G1". In short:
//!
//! 1. **Where the gradient starts and ends.** The box is looser than the text,
//!    so the span is that of the text the finder sees, or, when that fits the
//!    image clearly better, the best of many spans scored with the typed colours.
//! 2. **Does the text have this gradient?** The other way round must fit far
//!    worse, the colours must be there all along the text, and most of what has
//!    them must look like letters. Otherwise nothing is measured.
//! 3. **What to compare with.** Text is what has the colour expected at its
//!    place. Each background pixel is compared with the gradient's colour at the
//!    nearest text pixel inside the area. Text outside it, such as the next word,
//!    only keeps its own blurred edge from being measured.
//! 4. **Letters that did not match.** Shapes that stand out, did not match and look
//!    like letters are given too, because an area must not fail for them alone.
//!
//! JPEG keeps the brightness of thin letters but not their colour, which runs
//! towards the surroundings. So a pixel may also have lost up to half of its
//! colour that way (`docs/GRADIENT-G1-ROUND2-DESIGN.md`, option A). Such pixels
//! count as text next to text of the typed colours, and anywhere only when
//! there is no other way to find the text.
//!
//! Only large letters are measured (`docs/GRADIENT-TYPED-LARGE-DESIGN.md`):
//! the tallest letter must cover at least [`TALLEST_LETTER_PX`] rows of the
//! area, in its own frame. Small text failed on pictures never seen before.

use serde::Serialize;

use crate::color::Rgb8;
use crate::memory::AreaMemory;
use crate::pixel_grid::{MIN_SHAPE_PIXELS, distance};
use crate::text_finder::{FoundText, GradientPlace, NEAR, TextFinder, bytes, rgb};

/// Text with a typed gradient is measured only when its tallest letter covers
/// at least this many rows of the area, in image pixels.
pub const TALLEST_LETTER_PX: u32 = 64;
/// How many colours of the gradient a pixel is compared with to place the span.
const STEPS: usize = 256;
/// At most this many positions, and pixels at each, are looked at for that.
const SAMPLES: usize = 200;
/// Starts and ends are tried in this many steps, then pixel by pixel.
const COARSE: i64 = 64;
/// The search must score more than this many tenths of the finder's span.
const CLEARLY_BETTER_TENTHS: u64 = 11;
/// The typed direction must fit this many times better than the other way.
const DIRECTION_FACTOR: u64 = 2;
/// The colours must be there in each of this many parts of the text.
const PARTS: usize = 8;
/// A change of more than this many levels over this many pixels is steep: a
/// span that is off by so much would be off the tolerance too.
const STEEP_LEVELS: i64 = 12;
const STEEP_PIXELS: i64 = 2;
/// A pixel may have lost up to this many sixteenths of its colour.
const MOST_LOST: i64 = 8;
const SIXTEENTHS: i64 = 16;
/// The weights of brightness in thousandths, as JPEG keeps it.
const BRIGHTNESS: [i64; 3] = [299, 587, 114];
/// Colours times this are whole numbers for every loss.
const SCALE: i64 = 1000 * SIXTEENTHS;

/// Which way a typed gradient runs. `from` is where it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientDirection {
    TopToBottom,
    LeftToRight,
    BottomToTop,
    RightToLeft,
}

impl GradientDirection {
    /// Every direction with its name in JSON.
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::TopToBottom, "top_to_bottom"),
        (Self::LeftToRight, "left_to_right"),
        (Self::BottomToTop, "bottom_to_top"),
        (Self::RightToLeft, "right_to_left"),
    ];

    /// The direction with this name in JSON.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        (Self::ALL.iter())
            .find(|(_, known)| *known == name)
            .map(|&(direction, _)| direction)
    }

    fn is_across(self) -> bool {
        matches!(self, Self::LeftToRight | Self::RightToLeft)
    }

    fn is_backwards(self) -> bool {
        matches!(self, Self::BottomToTop | Self::RightToLeft)
    }
}

/// A gradient of two colours, given by the user. The colour changes along a
/// straight line in sRGB, as CSS and image editors draw it. On a turned area the
/// direction is that of its own box before it was turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gradient {
    pub from: Rgb8,
    pub to: Rgb8,
    pub direction: GradientDirection,
}

/// The colours of a typed gradient at the two ends of the letters, in the typed
/// order. They differ from the typed ones when the letters show part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenGradient {
    pub from: Rgb8,
    pub to: Rgb8,
}

/// Why text does not have a typed gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mismatch {
    /// It fits far better the other way round.
    Reversed,
    NotMatched,
}

/// The text with a typed gradient.
#[derive(Debug)]
pub(crate) struct GradientText {
    pub(crate) found: FoundText,
    pub(crate) seen: SeenGradient,
    /// The most rows of the area that one letter covers.
    pub(crate) tallest_letter_px: u32,
    /// For each area pixel, whether it is a letter that did not match the gradient,
    /// or the blurred edge of one.
    pub(crate) not_matched: Vec<bool>,
}

/// A typed gradient placed on the area.
struct Typed {
    gradient: Gradient,
    across: bool,
    shade: Shade,
    span: Span,
    /// The colour expected at each pixel of the grid.
    expected: Vec<[u8; 3]>,
}

/// Two colours that change from the first row or column to the last.
#[derive(Debug, Clone, Copy)]
struct Shade {
    first: [u8; 3],
    last: [u8; 3],
}

impl Shade {
    /// The colour `part / whole` of the way, rounded, halves up.
    fn at(&self, part: i64, whole: i64) -> [u8; 3] {
        std::array::from_fn(|channel| {
            let (first, last) = (self.first[channel], self.last[channel]);
            let change = i64::from(last) - i64::from(first);
            let by = (2 * part * change + whole).div_euclid(2 * whole);
            // `part` is at most `whole`, so this lies between the two colours.
            (i64::from(first) + by) as u8
        })
    }
}

/// Where a gradient lies along its direction, in pixels from the box's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: i64,
    length: i64,
}

impl Span {
    /// How far along the middle of a pixel is, as a part of `2 * length`.
    /// Before the start is 0 and past the end is all of it.
    fn part(&self, position: i64) -> i64 {
        (2 * (position - self.start) + 1).clamp(0, 2 * self.length)
    }

    fn colour(&self, shade: &Shade, position: i64) -> [u8; 3] {
        shade.at(self.part(position), 2 * self.length)
    }
}

/// How well each position of the box fits each step of a gradient.
struct Scores {
    /// Sampled positions and, for each, the score at every step.
    rows: Vec<(i64, Vec<u32>)>,
    /// The box's length along the gradient.
    length: i64,
}

impl Scores {
    /// The score of a span, and with `reversed` that of the colours swapped.
    fn of(&self, span: Span, reversed: bool) -> u64 {
        let last = STEPS as i64 - 1;
        let whole = 2 * span.length;
        (self.rows.iter())
            .map(|(position, at_step)| {
                let part = span.part(*position);
                let step = (2 * part * last + whole) / (2 * whole);
                let step = if reversed { last - step } else { step };
                u64::from(at_step[step as usize])
            })
            .sum()
    }

    /// The best span and its score. A span may start up to half a box before the
    /// box and end up to half a box after it, and is at least half a box long.
    /// Of equals, the first wins.
    fn best(&self, reversed: bool) -> (Span, u64) {
        let half = self.length / 2;
        let shortest = self.length - half;
        // The first end is the shortest span after the first start. Both can
        // move on by as much.
        let first = -half;
        let room = self.length + 2 * half - shortest;
        let better = |best: (Span, u64), (from, to): (i64, i64)| {
            if to < from {
                return best;
            }
            let span = Span {
                start: first + from,
                length: to - from + shortest,
            };
            let score = self.of(span, reversed);
            if score > best.1 { (span, score) } else { best }
        };
        let whole_box = Span {
            start: 0,
            length: self.length,
        };
        let coarse = (0..=COARSE)
            .flat_map(|from| (0..=COARSE).map(move |to| (from, to)))
            .map(|(from, to)| (from * room / COARSE, to * room / COARSE))
            .fold((whole_box, 0), better);
        let near = (room as u64).div_ceil(COARSE as u64) as i64;
        let from = coarse.0.start - first;
        let to = from + coarse.0.length - shortest;
        let round = |at: i64| (at - near).max(0)..=(at + near).min(room);
        round(from)
            .flat_map(|from| round(to).map(move |to| (from, to)))
            .fold(coarse, better)
    }
}

/// At most [`SAMPLES`] numbers below `count`, evenly spaced.
fn evenly(count: usize) -> impl Iterator<Item = usize> {
    let samples = count.min(SAMPLES);
    (0..samples).map(move |sample| (2 * sample + 1) * count / (2 * samples))
}

/// How far a pixel is from the colour `expected`, when it may have lost up to
/// half of its colour to its `surroundings` without changing its brightness:
/// the smallest largest-channel difference over the losses, rounded up to a
/// whole level. With nothing lost this is [`distance`].
pub(crate) fn lost_colour_off(pixel: [u8; 3], expected: [u8; 3], surroundings: [u8; 3]) -> u8 {
    let towards: [i64; 3] =
        std::array::from_fn(|c| i64::from(surroundings[c]) - i64::from(expected[c]));
    let brightness: i64 = (0..3).map(|c| BRIGHTNESS[c] * towards[c]).sum();
    // The same change of brightness is taken off every channel, so the loss
    // changes the colour and keeps the brightness.
    let shift = towards.map(|channel| 1000 * channel - brightness);
    let smallest = (0..=MOST_LOST)
        .map(|lost| {
            (0..3)
                .map(|c| {
                    let goal = SCALE * i64::from(expected[c]) + lost * shift[c];
                    (SCALE * i64::from(pixel[c]) - goal).abs()
                })
                .fold(0, i64::max)
        })
        .fold(i64::MAX, i64::min);
    u8::try_from((smallest + SCALE - 1) / SCALE).unwrap_or(u8::MAX)
}

/// The brightness of a colour, in thousandths of a level.
fn brightness(colour: [u8; 3]) -> i64 {
    (0..3).map(|c| BRIGHTNESS[c] * i64::from(colour[c])).sum()
}

/// Whether the colour changes so quickly that a span two pixels out would give
/// colours beyond the tolerance.
fn is_steep(shade: &Shade, span: Span) -> bool {
    let levels = i64::from(distance(shade.first, shade.last));
    levels * STEEP_PIXELS > STEEP_LEVELS * span.length
}

impl TextFinder {
    /// Find the text with a typed gradient.
    ///
    /// The text and what to compare with are given for the area's pixels, and
    /// for a turned area for those of its upright copy. A shape of the right
    /// colours that does not look like a letter is neither text nor background.
    pub(crate) fn with_gradient(
        &self,
        gradient: Gradient,
        memory: &mut AreaMemory,
    ) -> Result<GradientText, Mismatch> {
        let grid = &self.grid;
        let (from, to) = (bytes(gradient.from), bytes(gradient.to));
        let shade = if gradient.direction.is_backwards() {
            Shade {
                first: to,
                last: from,
            }
        } else {
            Shade {
                first: from,
                last: to,
            }
        };
        let across = gradient.direction.is_across();
        let span =
            self.place_gradient(&shade, across, |index| self.place(across, index), memory)?;
        let typed = Typed {
            gradient,
            across,
            expected: (0..grid.pixels.len())
                .map(|index| span.colour(&shade, self.place(across, index)))
                .collect(),
            shade,
            span,
        };
        let tolerance = self.config.tolerance;
        let exact: Vec<bool> = (0..grid.pixels.len())
            .map(|index| self.matches(index, typed.expected[index]))
            .collect();
        let lost: Vec<bool> = (0..grid.pixels.len())
            .map(|index| {
                let surroundings = self.local[index];
                !grid.outside[index]
                    && lost_colour_off(grid.pixels[index], typed.expected[index], surroundings)
                        <= tolerance
            })
            .collect();
        // First the colours as typed, and what lost colour right next to them.
        let near_exact = grid.nearest(&exact);
        let close: Vec<bool> = (lost.iter().zip(&near_exact))
            .map(|(&is_lost, near)| is_lost && near.is_some_and(|(_, far)| far <= NEAR))
            .collect();
        match self.text_from(&typed, close, &exact) {
            Err(Mismatch::NotMatched) => self.text_from(&typed, lost.clone(), &lost),
            found => found,
        }
    }

    /// How far along the gradient a pixel of the grid is, from the area's start.
    fn place(&self, across: bool, index: usize) -> i64 {
        let (x, y) = self.grid.position(index);
        if across {
            x as i64 - self.area.left as i64
        } else {
            y as i64 - self.area.top as i64
        }
    }

    /// The text, when it is what `matched` holds and `along` is there all along
    /// it.
    fn text_from(
        &self,
        typed: &Typed,
        matched: Vec<bool>,
        along: &[bool],
    ) -> Result<GradientText, Mismatch> {
        let grid = &self.grid;
        let place = |index: usize| self.place(typed.across, index);
        let in_area = |mask: &[bool]| -> Vec<usize> {
            grid.within(self.area)
                .filter(|&index| mask[index])
                .collect()
        };
        if !is_all_along(&in_area(along), place) {
            return Err(Mismatch::NotMatched);
        }
        let matched_in_area = in_area(&matched);

        // Inside a letter only the difference from the gradient counts, so the
        // gradient itself is not an edge and a patch behind the letter still is.
        let off: Vec<[u8; 3]> = (grid.pixels.iter().zip(&typed.expected))
            .map(|(&pixel, &expected)| difference(pixel, expected))
            .collect();
        let letters = (self.letters_in(matched.clone(), &off)).map_err(|_| Mismatch::NotMatched)?;
        let mut shapes = vec![false; matched.len()];
        let mut tallest_letter_px = 0;
        for letter in grid.shapes(&letters.text) {
            tallest_letter_px = tallest_letter_px.max(self.rows_covered(&letter));
            for index in letter {
                shapes[index] = true;
            }
        }
        let shapes = in_area(&shapes);
        let places = || shapes.iter().map(|&index| place(index));
        let (Some(first), Some(last)) = (places().min(), places().max()) else {
            return Err(Mismatch::NotMatched);
        };
        if 2 * shapes.len() < matched_in_area.len() {
            return Err(Mismatch::NotMatched);
        }
        let colour_at = |place: i64| rgb(typed.span.colour(&typed.shade, place));
        let seen = if typed.gradient.direction.is_backwards() {
            SeenGradient {
                from: colour_at(last),
                to: colour_at(first),
            }
        } else {
            SeenGradient {
                from: colour_at(first),
                to: colour_at(last),
            }
        };

        let text = &letters.text;
        let steps = grid.nearest(text);
        let mut inside = vec![false; text.len()];
        for index in grid.within(self.area) {
            inside[index] = text[index];
        }
        let nearest = grid.nearest_straight(&inside);
        let edge_radius = self.config.edge_radius;
        let compare_with = (grid.within(self.area))
            .map(|index| {
                let is_measured =
                    !matched[index] && steps[index].is_none_or(|(_, far)| far > edge_radius);
                nearest[index]
                    .filter(|_| is_measured)
                    .map(|source| rgb(typed.expected[source]))
            })
            .collect();
        // Each pixel is in the third of the letters that it is compared with.
        let third = |source: usize| {
            let at = place(source) - first;
            GradientPlace::of(at.max(0) as usize, 0, (last + 1 - first) as usize)
        };
        let thirds = (grid.within(self.area))
            .map(|index| nearest[index].map(third))
            .collect::<Option<Vec<_>>>();
        let not_matched = self.not_matched(&matched, &off);
        Ok(GradientText {
            not_matched,
            found: FoundText {
                compare_with,
                colour: typed.gradient.from,
                colours: None,
                thirds,
                thin: letters.is_thin(),
                rejected: matched_in_area.iter().any(|&index| !text[index]),
                steep: is_steep(&typed.shade, typed.span),
                two_lines: false,
                has_patch: self.has_patch_in(&matched),
                faint: None,
                text: grid.within(self.area).map(|index| text[index]).collect(),
            },
            seen,
            tallest_letter_px,
        })
    }

    /// The area's pixels that are, or are the blurred edge of, something that stands
    /// out, is not `matched` and looks like letters. `off` is how far each pixel is
    /// from the gradient.
    fn not_matched(&self, matched: &[bool], off: &[[u8; 3]]) -> Vec<bool> {
        let letters = self.letters_in(self.left_unmatched(matched), off);
        let edge = self.config.edge_radius;
        let steps = letters.map_or_else(
            |_| vec![None; matched.len()],
            |letters| self.grid.nearest(&self.without_specks(&letters.text)),
        );
        (self.grid.within(self.area))
            .map(|index| steps[index].is_some_and(|(_, far)| far <= edge))
            .collect()
    }

    /// The pixels of `text` that belong to a shape, not a speck.
    fn without_specks(&self, text: &[bool]) -> Vec<bool> {
        let mut shapes = vec![false; text.len()];
        for index in self.grid.shapes(text).into_iter().flatten() {
            shapes[index] = true;
        }
        shapes
    }

    /// How many rows of the area hold pixels of `shape`.
    pub(crate) fn rows_covered(&self, shape: &[usize]) -> u32 {
        let area = self.area;
        let mut rows: Vec<usize> = (shape.iter())
            .map(|&index| self.grid.position(index))
            .filter(|&(x, y)| {
                (area.left..=area.right).contains(&x) && (area.top..=area.bottom).contains(&y)
            })
            .map(|(_, y)| y)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        rows.len() as u32
    }

    /// Where the gradient starts and ends, when the area has it this way round.
    fn place_gradient(
        &self,
        shade: &Shade,
        across: bool,
        place: impl Fn(usize) -> i64,
        memory: &mut AreaMemory,
    ) -> Result<Span, Mismatch> {
        let scores = self.scores(shade, across);
        let mut chosen = scores.best(false);
        if let Some(span) = self.span_of_found_text(place, memory) {
            let score = scores.of(span, false);
            if !is_clearly_better(chosen.1, score) {
                chosen = (span, score);
            }
        }
        let (_, opposite) = scores.best(true);
        let (span, typed) = chosen;
        check_direction(typed, opposite).map(|()| span)
    }

    /// Compare the pixels of the area with every step of the gradient.
    fn scores(&self, shade: &Shade, across: bool) -> Scores {
        let (along, beside) = if across {
            (self.area.width(), self.area.height())
        } else {
            (self.area.height(), self.area.width())
        };
        let last = STEPS as i64 - 1;
        let colours: Vec<([u8; 3], i64)> = (0..=last)
            .map(|step| shade.at(step, last))
            .map(|colour| (colour, brightness(colour)))
            .collect();
        let tolerance = self.config.tolerance;
        let rows = evenly(along)
            .map(|position| {
                let mut at_step = vec![0; STEPS];
                for other in evenly(beside) {
                    let (x, y) = if across {
                        (position, other)
                    } else {
                        (other, position)
                    };
                    let index = (self.area.top + y) * self.grid.width + self.area.left + x;
                    if self.grid.outside[index] {
                        continue;
                    }
                    let pixel = self.grid.pixels[index];
                    let (surroundings, bright) = (self.local[index], brightness(pixel));
                    for (score, &(colour, colour_bright)) in at_step.iter_mut().zip(&colours) {
                        // Every loss keeps the brightness, so a pixel that is far
                        // brighter or darker cannot match.
                        if (bright - colour_bright).abs() > 1000 * i64::from(tolerance) {
                            continue;
                        }
                        let off = lost_colour_off(pixel, colour, surroundings);
                        if off <= tolerance {
                            *score += u32::from(tolerance - off) + 1;
                        }
                    }
                }
                (position as i64, at_step)
            })
            .collect();
        Scores {
            rows,
            length: along as i64,
        }
    }

    /// From the first to the last pixel of the text that the finder sees by
    /// itself, when nothing in it was rejected.
    fn span_of_found_text(
        &self,
        place: impl Fn(usize) -> i64,
        memory: &mut AreaMemory,
    ) -> Option<Span> {
        let found = self.in_image(None, memory).ok()?;
        if found.rejected {
            return None;
        }
        let places = || {
            (self.grid.within(self.area).zip(&found.text))
                .filter(|&(_, &is_text)| is_text)
                .map(|(index, _)| place(index))
        };
        let start = places().min()?;
        Some(Span {
            start,
            length: places().max()? + 1 - start,
        })
    }
}

/// Whether the best span of the search beats the finder's by more than a tenth.
fn is_clearly_better(search: u64, finder: u64) -> bool {
    10 * search > CLEARLY_BETTER_TENTHS * finder
}

/// Compare the score of the typed direction with the best of the other way.
fn check_direction(typed: u64, opposite: u64) -> Result<(), Mismatch> {
    if typed > 0 && typed >= DIRECTION_FACTOR * opposite {
        Ok(())
    } else if opposite > 0 && opposite >= DIRECTION_FACTOR * typed {
        Err(Mismatch::Reversed)
    } else {
        Err(Mismatch::NotMatched)
    }
}

/// Whether there are enough pixels in every part of the text they make up.
fn is_all_along(pixels: &[usize], place: impl Fn(usize) -> i64) -> bool {
    let places = || pixels.iter().map(|&index| place(index));
    let (Some(first), Some(last)) = (places().min(), places().max()) else {
        return false;
    };
    let mut parts = [0; PARTS];
    for place in places() {
        parts[(place - first) as usize * PARTS / (last + 1 - first) as usize] += 1;
    }
    parts.iter().all(|&count| count >= MIN_SHAPE_PIXELS)
}

/// How far a colour is from another, as a colour round middle grey.
fn difference(colour: [u8; 3], from: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|channel| {
        let off = i16::from(colour[channel]) - i16::from(from[channel]);
        (128 + off).clamp(0, 255) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flat::{
        AreaNote, AreaReason, CLASS_EDGE, CLASS_OUTSIDE, FlatArea, FlatAreaFinding, FlatConfig,
        FlatResult, Status, analyse_flat,
    };
    use crate::frame::Frame;
    use crate::text_finder::FinderConfig;
    use GradientDirection::{BottomToTop, LeftToRight, RightToLeft, TopToBottom};
    use proptest::prelude::*;

    const CONFIG: FinderConfig = FinderConfig {
        tolerance: 12,
        edge_radius: 2,
    };
    const WIDTH: usize = 300;
    const HEIGHT: usize = 220;
    /// Where the bars start, across and down.
    const AT: usize = 60;

    fn grey(v: u8) -> Rgb8 {
        Rgb8::new(v, v, v)
    }

    /// A picture from a colour for every pixel.
    fn draw(colour: impl Fn(usize, usize) -> Rgb8) -> Vec<u8> {
        (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let Rgb8 { r, g, b } = colour(x, y);
                [r, g, b, 255]
            })
            .collect()
    }

    /// Whether a point is in one of `count` bars 4 px wide with 8 px between
    /// them. Both numbers are from the first bar's corner.
    fn in_bars(x: usize, y: usize, count: usize, height: usize) -> bool {
        x / 12 < count && x % 12 < 4 && y < height
    }

    /// Ten bars on white, 112 x 100 px, with the grey given for each place.
    fn bars(ink: impl Fn(usize, usize) -> usize) -> Vec<u8> {
        bars_and(ink, 10, |_, _| false)
    }

    /// `count` bars and something else with the same colours.
    fn bars_and(
        ink: impl Fn(usize, usize) -> usize,
        count: usize,
        also: impl Fn(usize, usize) -> bool,
    ) -> Vec<u8> {
        draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
            (Some(x), Some(y)) if in_bars(x, y, count, 100) || also(x, y) => grey(ink(x, y) as u8),
            _ => grey(255),
        })
    }

    fn gradient(from: u8, to: u8, direction: GradientDirection) -> Gradient {
        Gradient {
            from: grey(from),
            to: grey(to),
            direction,
        }
    }

    /// The box `by` px outside 112 x 100 px of bars.
    fn round_bars(by: u32, gradient: Gradient) -> FlatArea {
        let at = AT as u32 - by;
        FlatArea::new(at, at, 112 + 2 * by, 100 + 2 * by, grey(0)).with_gradient(gradient)
    }

    fn analyse(bytes: &[u8], area: FlatArea, threshold: f64) -> FlatResult {
        let frame = Frame::new(WIDTH as u32, HEIGHT as u32, bytes).expect("frame");
        let config = FlatConfig {
            threshold,
            ..FlatConfig::default()
        };
        analyse_flat(&frame, &[area], &config).expect("a result")
    }

    fn check(bytes: &[u8], area: FlatArea) -> FlatAreaFinding {
        analyse(bytes, area, 4.5).areas[0].finding
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.005
    }

    /// Nothing was measured, and this is why.
    fn assert_not_measured(finding: &FlatAreaFinding, reason: AreaReason) {
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(reason));
        assert!(!finding.failed);
        assert_eq!(finding.background_pixel_count, 0);
        assert_eq!(finding.text_pixel_count, 0);
        assert_eq!(finding.worst_ratio, 0.0);
        assert_eq!(finding.seen_gradient, None);
    }

    #[test]
    fn every_row_of_a_tight_box_counts_the_same() {
        // Row i is grey 2i + 1. On white, 117 is 4.61:1 and 119 is 4.48:1, so
        // rows 59 to 99 fail, and at 3:1 rows 74 (grey 149) to 99. 4 of the 8 px
        // between bars are measured: 9 x 4 x 100.
        let bytes = bars(|_, y| 2 * y + 1);
        let area = round_bars(0, gradient(0, 200, TopToBottom));
        let finding = check(&bytes, area);
        assert_eq!(finding.status, Status::Fail);
        assert_eq!(finding.reason, None);
        assert_eq!(finding.note, None);
        assert_eq!(finding.background_pixel_count, 3600);
        assert_eq!(finding.text_pixel_count, 4000);
        assert!(near(finding.failing_pct, 41.0), "{}", finding.failing_pct);
        // Grey 199 is 1.69:1. Half way between rows 49 and 50 is 5.92:1.
        assert!(near(finding.worst_ratio, 1.69), "{}", finding.worst_ratio);
        assert!(near(finding.median_ratio, 5.92), "{}", finding.median_ratio);
        assert_eq!(finding.text_colours, None);
        let large = analyse(&bytes, area, 3.0).areas[0].finding;
        assert!(near(large.failing_pct, 26.0), "{}", large.failing_pct);
    }

    #[test]
    fn a_looser_box_does_not_move_the_gradient() {
        // 152 x 140 is 21,280 px, less ten blocks of 8 x 104 is 12,960. Failing:
        // 43 rows of 152 - 80 px beside the bars, and 18 rows of 152 below.
        let bytes = bars(|_, y| 2 * y + 1);
        for typed in [gradient(0, 200, TopToBottom), gradient(200, 0, BottomToTop)] {
            let finding = check(&bytes, round_bars(20, typed));
            assert_eq!(finding.status, Status::Fail);
            assert_eq!(finding.background_pixel_count, 12_960);
            assert!(near(finding.failing_pct, 45.0), "{}", finding.failing_pct);
            // The first row of letters is grey 1 and the last 199, in the order
            // the colours were typed.
            let seen = finding.seen_gradient.expect("it was measured");
            let ends = if typed.from == grey(0) {
                (1, 199)
            } else {
                (199, 1)
            };
            assert_eq!((seen.from, seen.to), (grey(ends.0), grey(ends.1)));
        }
    }

    #[test]
    fn the_wrong_way_round_is_not_measured() {
        // Over the letters the typed colours score 1,680 and the opposite
        // 4,000 x 13 = 52,000.
        let bytes = bars(|_, y| 2 * y + 1);
        let area = round_bars(20, gradient(200, 0, TopToBottom));
        assert_not_measured(&check(&bytes, area), AreaReason::GradientReversed);
        let result = analyse(&bytes, area, 4.5);
        assert!(
            result
                .classification_map
                .iter()
                .all(|&c| c == CLASS_OUTSIDE)
        );
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn text_that_is_dark_enough_everywhere_passes() {
        // Row i is grey i + 1, at most 100, which is 5.92:1.
        let bytes = bars(|_, y| y + 1);
        for by in [0, 20] {
            let finding = check(&bytes, round_bars(by, gradient(0, 100, TopToBottom)));
            assert_eq!(finding.status, Status::Pass, "{:?}", finding.reason);
            assert_eq!(finding.failing_pct, 0.0);
            assert!(near(finding.worst_ratio, 5.92), "{}", finding.worst_ratio);
        }
    }

    #[test]
    fn the_letters_may_show_the_middle_of_a_longer_gradient() {
        // The gradient runs from row -50 to 149, so row i is grey 51 + i and rows
        // 68 (grey 119) to 99 fail.
        let bytes = bars(|_, y| 51 + y);
        let finding = check(&bytes, round_bars(0, gradient(0, 200, TopToBottom)));
        assert_eq!(finding.status, Status::Fail);
        assert!(near(finding.failing_pct, 32.0), "{}", finding.failing_pct);
        let seen = finding.seen_gradient.expect("it was measured");
        assert_eq!((seen.from, seen.to), (grey(0x33), grey(0x96)));
    }

    #[test]
    fn text_of_one_colour_has_no_gradient() {
        let bytes = bars(|_, _| 100);
        for typed in [
            gradient(0, 200, TopToBottom),
            gradient(100, 100, TopToBottom),
        ] {
            assert_not_measured(
                &check(&bytes, round_bars(0, typed)),
                AreaReason::GradientNotMatched,
            );
        }
    }

    #[test]
    fn a_third_colour_in_the_middle_is_not_a_gradient_of_two() {
        // Black, then 200 half way, then black again.
        let bytes = bars(|_, y| 2 * (2 * y).abs_diff(99));
        let bytes_back = bars(|_, y| 198 - 2 * (2 * y).abs_diff(99));
        for bytes in [bytes, bytes_back] {
            for typed in [gradient(0, 200, TopToBottom), gradient(200, 0, TopToBottom)] {
                assert_not_measured(
                    &check(&bytes, round_bars(0, typed)),
                    AreaReason::GradientNotMatched,
                );
            }
        }
    }

    #[test]
    fn a_colour_missing_from_the_middle_is_seen() {
        // Black to 200, but rows 37 to 62 are grey 250 in every bar. The fourth
        // eighth is rows 38 to 49.
        let bytes = bars(|_, y| {
            if (37..63).contains(&y) {
                250
            } else {
                2 * y + 1
            }
        });
        let area = round_bars(0, gradient(0, 200, TopToBottom));
        assert_not_measured(&check(&bytes, area), AreaReason::GradientNotMatched);
    }

    #[test]
    fn nothing_with_these_colours_is_not_matched() {
        let bytes = bars(|_, _| 0);
        let blue = Gradient {
            from: Rgb8::new(0, 0, 255),
            to: Rgb8::new(0, 200, 255),
            direction: TopToBottom,
        };
        assert_not_measured(
            &check(&bytes, round_bars(0, blue)),
            AreaReason::GradientNotMatched,
        );
    }

    /// Bars 100 px high on red, from black to white left to right over `width`
    /// px of text. Every column is text but each fifth, and the last always is,
    /// so no eighth of the text is empty. The box is 20 px looser.
    fn black_to_white(width: usize) -> FlatAreaFinding {
        let bytes = draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
            (Some(x), Some(y)) if x < width && y < 100 && (x % 5 < 4 || x == width - 1) => {
                grey(((2 * x + 1) * 255 / (2 * width)) as u8)
            }
            _ => Rgb8::new(255, 0, 0),
        });
        let at = AT as u32 - 20;
        let area = FlatArea::new(at, at, width as u32 + 40, 140, grey(0));
        check(&bytes, area.with_gradient(gradient(0, 255, LeftToRight)))
    }

    #[test]
    fn a_change_of_more_than_12_levels_in_2_px_is_steep() {
        // 255 / 40 x 2 = 12.75 and 255 / 43 x 2 = 11.86.
        let steep = black_to_white(40);
        assert_eq!(steep.status, Status::Unverified);
        assert_eq!(steep.reason, Some(AreaReason::SteepGradient));
        assert!(steep.background_pixel_count > 0);
        assert_eq!(black_to_white(43).reason, None);

        let shade = Shade {
            first: [0; 3],
            last: [120; 3],
        };
        // Exactly 12 levels is not steep.
        for (length, expected) in [(19, true), (20, false)] {
            assert_eq!(is_steep(&shade, Span { start: 0, length }), expected);
        }
    }

    #[test]
    fn a_block_with_the_same_colours_stops_a_pass() {
        // 60 px square, so 30 deep, and no letter 100 px high is over 22. Nine
        // bars have as many pixels as the block, which is just enough.
        let block = |x: usize, y: usize| (130..190).contains(&x) && (20..80).contains(&y);
        let area = FlatArea::new(50, 50, 210, 120, grey(0));
        let area = area.with_gradient(gradient(0, 100, TopToBottom));
        let result = analyse(&bars_and(|_, y| y + 1, 9, block), area, 4.5);
        let finding = result.areas[0].finding;
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::TextNotSeparated));
        assert_eq!(finding.failing_pct, 0.0);
        // The block is neither text nor background.
        assert_eq!(finding.text_pixel_count, 3600);
        let middle = (AT + 50) * WIDTH + AT + 160;
        assert_eq!(result.classification_map[middle], CLASS_EDGE);

        let eight = check(&bars_and(|_, y| y + 1, 8, block), area);
        assert_not_measured(&eight, AreaReason::GradientNotMatched);
    }

    #[test]
    fn a_block_beyond_the_box_stops_nothing() {
        // The box ends 4 px after the bars, and the block is 18 px after them.
        let block = |x: usize, y: usize| (130..190).contains(&x) && (20..80).contains(&y);
        let area = FlatArea::new(56, 56, 120, 108, grey(0));
        let area = area.with_gradient(gradient(0, 100, TopToBottom));
        let finding = check(&bars_and(|_, y| y + 1, 10, block), area);
        assert_eq!((finding.status, finding.reason), (Status::Pass, None));
    }

    #[test]
    fn a_fail_stands_beside_a_block() {
        let block = |x: usize, y: usize| (130..190).contains(&x) && (20..80).contains(&y);
        let area = FlatArea::new(50, 50, 210, 120, grey(0));
        let area = area.with_gradient(gradient(0, 200, TopToBottom));
        let finding = check(&bars_and(|_, y| 2 * y + 1, 10, block), area);
        assert_eq!((finding.status, finding.reason), (Status::Fail, None));
    }

    #[test]
    fn a_thick_part_of_a_letter_may_hide_another() {
        // Two bars, 2 deep, and on the first a block of 12 x 24 px, 6 deep. The
        // limit is 2.25 x 2 + 1 = 5.5.
        let block = |width: usize| move |x: usize, y: usize| x < width && (40..64).contains(&y);
        let area = FlatArea::new(50, 50, 50, 120, grey(0));
        let area = area.with_gradient(gradient(0, 100, TopToBottom));
        let spaced = |x: usize, y: usize| (24..28).contains(&x) && y < 100;
        let draw = |width: usize| {
            check(
                &bars_and(|_, y| y + 1, 1, |x, y| spaced(x, y) || block(width)(x, y)),
                area,
            )
        };
        let hidden = draw(12);
        assert_eq!(hidden.status, Status::Unverified);
        assert_eq!(hidden.reason, Some(AreaReason::LettersMayBeHidden));
        // 8 px wide is 4 deep.
        assert_eq!(draw(8).status, Status::Pass);
    }

    #[test]
    fn outlined_text_is_measured_and_never_confirmed() {
        for (last, reason) in [
            (100, AreaReason::OutlinedFillPasses),
            (200, AreaReason::OutlinedFillFails),
        ] {
            let bytes = bars(|_, y| (2 * y + 1) * last / 200);
            let area = round_bars(0, gradient(0, last as u8, TopToBottom)).with_outline();
            let finding = check(&bytes, area);
            assert_eq!(finding.status, Status::Unverified);
            assert_eq!(finding.reason, Some(reason));
            assert!(!finding.failed);
            assert_eq!(finding.background_pixel_count, 3600);
        }
    }

    #[test]
    fn a_small_fail_of_thin_text_gets_a_note() {
        // Row i is 1.3i + 0.65, which rounds to 119 or more from row 91 on.
        let bytes = bars(|_, y| (26 * y + 13 + 10) / 20);
        let finding = check(&bytes, round_bars(0, gradient(0, 130, TopToBottom)));
        assert_eq!(finding.status, Status::Fail);
        assert!(near(finding.failing_pct, 9.0), "{}", finding.failing_pct);
        assert_eq!(finding.note, Some(AreaNote::ThinTextFail));
    }

    #[test]
    fn a_gradient_across_is_compared_column_by_column() {
        // Column i is grey 2i + 1. Between bars k and k + 1, two measured columns
        // are nearest to column 12k + 3, grey 24k + 7, and two to column 12k + 12,
        // grey 24k + 25. Of the nine gaps, 4 and 5 are at 119 or more: 18 of 36.
        let bytes = bars(|x, _| 2 * x + 1);
        for typed in [gradient(0, 224, LeftToRight), gradient(224, 0, RightToLeft)] {
            let finding = check(&bytes, round_bars(0, typed));
            assert_eq!(finding.status, Status::Fail, "{:?}", finding.reason);
            assert!(near(finding.failing_pct, 50.0), "{}", finding.failing_pct);
            assert_eq!(finding.background_pixel_count, 3600);
        }
        for typed in [gradient(224, 0, LeftToRight), gradient(0, 224, RightToLeft)] {
            assert_not_measured(
                &check(&bytes, round_bars(0, typed)),
                AreaReason::GradientReversed,
            );
        }
    }

    #[test]
    fn a_turned_picture_and_box_give_the_same_result() {
        // Turned 90 degrees clockwise, pixel (x, y) goes to (219 - y, x), and the
        // box's centre from (116, 110) to (110, 116).
        let upright = bars(|_, y| 2 * y + 1);
        let turned: Vec<u8> = (0..WIDTH)
            .flat_map(|y| (0..HEIGHT).map(move |x| (y, HEIGHT - 1 - x)))
            .flat_map(|(x, y)| upright[4 * (y * WIDTH + x)..][..4].to_vec())
            .collect();
        let frame = Frame::new(HEIGHT as u32, WIDTH as u32, &turned).expect("frame");
        let typed = gradient(0, 200, TopToBottom);
        let area = FlatArea::new(54, 66, 112, 100, grey(0))
            .with_gradient(typed)
            .with_angle(90.0);
        let result = analyse_flat(&frame, &[area], &FlatConfig::default()).expect("a result");
        let expected = check(&upright, round_bars(0, typed));
        let found = result.areas[0].finding;
        assert_eq!(found.status, Status::Fail);
        assert_eq!(
            FlatAreaFinding {
                area: expected.area,
                ..found
            },
            expected
        );
    }

    #[test]
    fn background_is_compared_with_the_row_next_to_it() {
        // The first measured pixels beside a bar are 3 to 6 px from one, and the
        // nearest text to a pixel level with row 30 is on row 30, grey 61.
        let bytes = bars(|_, y| 2 * y + 1);
        let frame = Frame::new(WIDTH as u32, HEIGHT as u32, &bytes).expect("frame");
        let area = round_bars(0, gradient(0, 200, TopToBottom));
        let finder = TextFinder::new(&frame, area.bounds(), CONFIG);
        let typed = area.gradient.expect("it was given");
        let text = finder
            .with_gradient(typed, &mut AreaMemory::default())
            .expect("it matches");
        let row = &text.found.compare_with[30 * 112..][..12];
        let own = Some(grey(61));
        let edge = None;
        assert_eq!(
            row,
            [
                edge, edge, edge, edge, edge, edge, own, own, own, own, edge, edge
            ]
        );
    }

    #[test]
    fn a_colour_part_of_the_way_is_rounded_half_up() {
        let up = Shade {
            first: [0, 10, 255],
            last: [1, 20, 0],
        };
        assert_eq!(up.at(0, 2), [0, 10, 255]);
        // 0.5, 15 and 127.5.
        assert_eq!(up.at(1, 2), [1, 15, 128]);
        assert_eq!(up.at(2, 2), [1, 20, 0]);
        // 0.25, 12.5 and 191.25.
        assert_eq!(up.at(1, 4), [0, 13, 191]);
    }

    #[test]
    fn a_span_stops_at_its_ends() {
        // Pixel middles at 0.5, 1.5, 2.5 and 3.5 of 4.
        let span = Span {
            start: 10,
            length: 4,
        };
        let parts = [5, 9, 10, 11, 13, 14, 99].map(|position| span.part(position));
        assert_eq!(parts, [0, 0, 1, 3, 7, 8, 8]);
    }

    #[test]
    fn samples_are_even_and_at_most_200() {
        assert_eq!(evenly(3).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(
            evenly(200).collect::<Vec<_>>(),
            (0..200).collect::<Vec<_>>()
        );
        // Every other one, from the middle of each pair.
        let half: Vec<usize> = (0..200).map(|sample| 2 * sample + 1).collect();
        assert_eq!(evenly(400).collect::<Vec<_>>(), half);
    }

    /// Scores for which exactly the pixels from `start` to `end` fit, and each
    /// only at its own step of a gradient between those.
    fn fitting(length: i64, start: i64, end: i64) -> Scores {
        let span = Span {
            start,
            length: end - start,
        };
        let rows = (0..length)
            .map(|position| {
                let mut at_step = vec![0; STEPS];
                let step = (2 * span.part(position) * 255 + 2 * span.length) / (4 * span.length);
                at_step[step as usize] = 1;
                (position, at_step)
            })
            .collect();
        Scores { rows, length }
    }

    #[test]
    fn the_best_span_may_reach_half_a_box_beyond_it() {
        for (start, end) in [
            (0, 100),
            (-50, 150),
            (-50, 0),
            (13, 87),
            (100, 150),
            (31, 81),
        ] {
            // A span that ends before the box has every pixel at the last step.
            if start >= 100 || end <= 0 {
                continue;
            }
            let scores = fitting(100, start, end);
            let (span, score) = scores.best(false);
            assert_eq!((span.start, span.length), (start, end - start));
            assert_eq!(score, 100);
            assert_eq!(scores.of(span, false), 100);
        }
        // Shorter than half a box, or starting too early, is never tried.
        for (start, end) in [(30, 70), (-60, 100), (0, 160)] {
            assert!(fitting(100, start, end).best(false).1 < 100);
        }
    }

    #[test]
    fn the_best_span_stays_within_half_a_box() {
        // In a box of 100, a span starts at -50 or later, ends at 150 or
        // earlier and is at least 50 long, even when what fits reaches further.
        for (start, end) in [(0, 160), (-60, 100), (-80, 200), (30, 70), (0, 100)] {
            let (span, _) = fitting(100, start, end).best(false);
            assert!(span.start >= -50, "{start} {end}: {span:?}");
            assert!(span.start + span.length <= 150, "{start} {end}: {span:?}");
            assert!(span.length >= 50, "{start} {end}: {span:?}");
        }
    }

    #[test]
    fn a_span_just_after_the_earliest_start_is_found_exactly() {
        // The search steps by about 2 px over 150 at first, then tries every
        // pixel near the best, which here is the earliest start itself.
        for (start, end) in [(-49, 100), (-49, 150), (-48, 148)] {
            let (span, score) = fitting(100, start, end).best(false);
            assert_eq!((span.start, span.length, score), (start, end - start, 100));
        }
    }

    #[test]
    fn the_whole_box_stands_when_nothing_fits() {
        let nothing = Scores {
            rows: vec![(50, vec![0; STEPS])],
            length: 100,
        };
        let whole = Span {
            start: 0,
            length: 100,
        };
        assert_eq!(nothing.best(false), (whole, 0));
    }

    #[test]
    fn a_pixel_scores_13_less_its_difference() {
        // Against black, 0, 5, 12 and 13 score 13, 8, 1 and 0.
        let values = [0, 5, 12, 13, 13, 5, 0, 5];
        let bytes: Vec<u8> = values.iter().flat_map(|&v| [v, v, v, 255]).collect();
        let frame = Frame::new(4, 2, &bytes).expect("frame");
        let area = FlatArea::new(0, 0, 4, 2, grey(0)).bounds();
        let finder = TextFinder::new(&frame, area, CONFIG);
        let black = Shade {
            first: [0; 3],
            last: [0; 3],
        };
        let scores = |across: bool| -> Vec<u32> {
            let scores = finder.scores(&black, across);
            (scores.rows.iter())
                .map(|(_, at_step)| {
                    assert!(at_step.iter().all(|&score| score == at_step[0]));
                    at_step[0]
                })
                .collect()
        };
        assert_eq!(scores(false), [22, 29]);
        assert_eq!(scores(true), [13, 16, 14, 8]);
    }

    #[test]
    fn pixels_from_outside_the_image_score_nothing() {
        // A grey image, and a box 10 x 4 turned upright about (5, 2), so that its
        // left end is above the image. Outside pixels are stored as black.
        let frame_bytes = [200, 200, 200, 255].repeat(100);
        let frame = Frame::new(10, 10, &frame_bytes).expect("frame");
        let area = FlatArea::new(0, 0, 10, 4, grey(0)).with_angle(90.0);
        let finder = TextFinder::new(&frame, area.bounds(), CONFIG);
        assert!(finder.grid.outside.contains(&true));
        let black = Shade {
            first: [0; 3],
            last: [0; 3],
        };
        let scores = finder.scores(&black, false);
        assert!(scores.rows.iter().all(|(_, at_step)| at_step[0] == 0));
    }

    #[test]
    fn the_other_way_round_reads_the_steps_backwards() {
        let scores = fitting(100, 0, 100);
        let whole = Span {
            start: 0,
            length: 100,
        };
        // Only where a step is its own opposite would both fit, and none is.
        assert_eq!(scores.of(whole, true), 0);
        let mut backwards = fitting(100, 0, 100);
        for (_, at_step) in &mut backwards.rows {
            at_step.reverse();
        }
        assert_eq!(backwards.of(whole, true), 100);
        assert_eq!(backwards.best(true), (whole, 100));
    }

    #[test]
    fn the_search_wins_only_by_more_than_a_tenth() {
        assert!(!is_clearly_better(110, 100));
        assert!(is_clearly_better(111, 100));
        assert!(!is_clearly_better(0, 0));
    }

    #[test]
    fn the_typed_direction_needs_twice_the_score_of_the_other() {
        assert_eq!(check_direction(200, 100), Ok(()));
        assert_eq!(check_direction(1, 0), Ok(()));
        assert_eq!(check_direction(199, 100), Err(Mismatch::NotMatched));
        assert_eq!(check_direction(100, 199), Err(Mismatch::NotMatched));
        assert_eq!(check_direction(100, 200), Err(Mismatch::Reversed));
        assert_eq!(check_direction(0, 1), Err(Mismatch::Reversed));
        assert_eq!(check_direction(0, 0), Err(Mismatch::NotMatched));
    }

    #[test]
    fn every_eighth_needs_eight_pixels() {
        let place = |index: usize| index as i64 / 8 + 5;
        // 64 pixels, eight on each of eight rows.
        let all: Vec<usize> = (0..64).collect();
        assert!(is_all_along(&all, place));
        for missing in [1, 20, 62] {
            let fewer: Vec<usize> = (0..64).filter(|&index| index != missing).collect();
            assert!(!is_all_along(&fewer, place));
        }
        assert!(!is_all_along(&[], place));
    }

    #[test]
    fn a_difference_is_round_middle_grey() {
        assert_eq!(difference([10, 20, 255], [12, 15, 0]), [126, 133, 255]);
        assert_eq!(difference([0; 3], [255; 3]), [0; 3]);
    }

    #[test]
    fn directions_have_the_names_of_the_json() {
        for (direction, name) in GradientDirection::ALL {
            assert_eq!(GradientDirection::from_name(name), Some(direction));
        }
        assert_eq!(GradientDirection::from_name("down"), None);
    }

    #[test]
    fn a_gradient_takes_the_place_of_an_estimate() {
        let area = FlatArea::new(0, 0, 1, 1, grey(9)).with_estimated_colour();
        let area = area.with_gradient(gradient(3, 7, TopToBottom));
        assert!(!area.estimated);
        assert_eq!(area.colour, grey(3));
    }

    // Round 2: colour lost to the surroundings (`docs/GRADIENT-G1-ROUND2-DESIGN.md`).

    const YELLOW: [u8; 3] = [255, 221, 0];
    const DARK: Rgb8 = Rgb8::new(0x12, 0x34, 0x3f);

    #[test]
    fn a_pixel_may_lose_up_to_half_its_colour_to_its_surroundings() {
        // Half lost is (217.9, 217.9, 112.9). Worked out with exact fractions.
        let dark = bytes(DARK);
        let cases = [
            ([218, 218, 113], 1),
            ([218, 218, 124], 12),
            ([218, 218, 126], 14),
            // As bright as the text, but grey: 93.1 at best.
            ([206, 206, 206], 94),
            // All of the colour lost: 113.1 at best.
            ([181, 215, 226], 114),
        ];
        for (pixel, off) in cases {
            assert_eq!(lost_colour_off(pixel, YELLOW, dark), off, "{pixel:?}");
        }
        // As in G1, this pixel is 113 off.
        assert_eq!(distance([218, 218, 113], YELLOW), 113);
        // White text on grey has no tint to lose.
        let white = [255; 3];
        assert_eq!(lost_colour_off([243; 3], white, [128; 3]), 12);
        assert_eq!(lost_colour_off([242; 3], white, [128; 3]), 13);
    }

    #[test]
    fn nothing_lost_is_the_difference_of_g1() {
        for (pixel, expected) in [([10, 20, 30], [22, 20, 30]), ([200, 0, 9], [0, 255, 9])] {
            assert_eq!(
                lost_colour_off(pixel, expected, expected),
                distance(pixel, expected)
            );
        }
        assert_eq!(lost_colour_off([0; 3], [255; 3], [255; 3]), 255);
    }

    #[test]
    fn brightness_is_in_thousandths() {
        assert_eq!(brightness([255, 0, 0]), 76_245);
        assert_eq!(brightness([0, 1, 0]), 587);
        assert_eq!(brightness([0, 0, 2]), 228);
    }

    /// `#ffdd00` at the top to `#ff9e00` at the bottom of 100 rows, at the
    /// middle of row `y`, with half of its colour lost to [`DARK`].
    fn yellow_half_lost(y: usize) -> Rgb8 {
        lose_half(yellow(y))
    }

    fn yellow(y: usize) -> [f64; 3] {
        [255.0, 221.0 - 63.0 * (2 * y + 1) as f64 / 200.0, 0.0]
    }

    fn lose_half(colour: [f64; 3]) -> Rgb8 {
        let dark = bytes(DARK).map(f64::from);
        let towards: [f64; 3] = std::array::from_fn(|c| dark[c] - colour[c]);
        let brightness = 0.299 * towards[0] + 0.587 * towards[1] + 0.114 * towards[2];
        let [r, g, b] =
            std::array::from_fn(|c| (colour[c] + (towards[c] - brightness) / 2.0).round() as u8);
        Rgb8::new(r, g, b)
    }

    fn full(colour: [f64; 3]) -> Rgb8 {
        let [r, g, b] = colour.map(|channel| channel.round() as u8);
        Rgb8::new(r, g, b)
    }

    /// The ten bars, all half lost, on [`DARK`], with a line `line` px high
    /// across the picture 10 px under them.
    fn faded_bars(line: usize, line_colour: Rgb8) -> Vec<u8> {
        draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
            (Some(x), Some(y)) if in_bars(x, y, 10, 100) => yellow_half_lost(y),
            (_, Some(y)) if (110..110 + line).contains(&y) => line_colour,
            _ => DARK,
        })
    }

    fn yellow_gradient() -> Gradient {
        Gradient {
            from: Rgb8::new(0xff, 0xdd, 0x00),
            to: Rgb8::new(0xff, 0x9e, 0x00),
            direction: TopToBottom,
        }
    }

    #[test]
    fn letters_that_lost_half_their_colour_are_text() {
        // G1 matches nothing here. 12,960 px are measured, as on white.
        let finding = check(&faded_bars(0, DARK), round_bars(20, yellow_gradient()));
        assert_eq!(finding.status, Status::Pass, "{:?}", finding.reason);
        assert_eq!(finding.background_pixel_count, 12_960);
        assert_eq!(finding.failing_pct, 0.0);
        // The bottom row, #ff9e00 on #12343f, is 6.386:1 by hand.
        assert!(
            (6.37..6.40).contains(&finding.worst_ratio),
            "{}",
            finding.worst_ratio
        );
    }

    #[test]
    fn up_to_3_percent_failing_passes() {
        // Grey 169 is as bright as the text and 1.13:1 against #ff9e00. Each row
        // of the line is 152 px of the box.
        let grey_line = |height: usize| {
            let bytes = faded_bars(height, grey(169));
            check(&bytes, round_bars(20, yellow_gradient()))
        };
        let two = grey_line(2);
        assert_eq!(two.status, Status::Pass, "{:?}", two.reason);
        assert!(near(two.failing_pct, 304.0 / 129.6), "{}", two.failing_pct);
        let four = grey_line(4);
        assert_eq!(
            (four.status, four.reason),
            (Status::Unverified, Some(AreaReason::TooCloseToCall))
        );
        assert!(
            near(four.failing_pct, 608.0 / 129.6),
            "{}",
            four.failing_pct
        );
        let five = grey_line(5);
        assert_eq!((five.status, five.reason), (Status::Fail, None));
        assert!(
            near(five.failing_pct, 760.0 / 129.6),
            "{}",
            five.failing_pct
        );
    }

    #[test]
    fn a_share_of_exactly_the_close_limit_still_passes() {
        // Two grey rows fail 304 of 12,960 px. A limit of that share / 0.6 puts
        // it exactly on the "too close to call" line, which is not over it.
        let share = 100.0 * 304.0 / 12_960.0;
        let limit = share / 0.6;
        assert_eq!(0.6 * limit, share);
        let bytes = faded_bars(2, grey(169));
        let with_limit = |max_failing_pct: f64| {
            let frame = Frame::new(WIDTH as u32, HEIGHT as u32, &bytes).expect("frame");
            let config = FlatConfig {
                max_failing_pct,
                ..FlatConfig::default()
            };
            let area = round_bars(20, yellow_gradient());
            analyse_flat(&frame, &[area], &config)
                .expect("a result")
                .areas[0]
                .finding
        };
        let on = with_limit(limit);
        assert_eq!((on.status, on.reason), (Status::Pass, None));
        assert_eq!(on.failing_pct, share);
        // 0.6 x 3.9 is 2.34, just under the share.
        let over = with_limit(3.9);
        assert_eq!(
            (over.status, over.reason),
            (Status::Unverified, Some(AreaReason::TooCloseToCall))
        );
    }

    #[test]
    fn a_line_of_faded_text_colour_is_never_a_pass() {
        // It matches with lost colour, but 152 px is far longer than a letter.
        let bytes = faded_bars(5, Rgb8::new(200, 168, 94));
        let finding = check(&bytes, round_bars(20, yellow_gradient()));
        assert_eq!(
            (finding.status, finding.reason),
            (Status::Unverified, Some(AreaReason::TextNotSeparated))
        );
    }

    /// Four bars 12 px wide with 24 px between them on [`DARK`], half lost in
    /// the outer `faded` px, and a line of `#c8a85e` 5 px high 10 px under them
    /// when `line`.
    fn wide_bars(faded: usize, line: bool) -> Vec<u8> {
        draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
            (Some(x), Some(y)) if x < 120 && x % 36 < 12 && y < 100 => {
                let across = (x % 36).min(11 - x % 36);
                let down = y.min(99 - y);
                if across.min(down) < faded {
                    yellow_half_lost(y)
                } else {
                    full(yellow(y))
                }
            }
            (_, Some(y)) if line && (110..115).contains(&y) => Rgb8::new(200, 168, 94),
            _ => DARK,
        })
    }

    fn round_wide_bars() -> FlatArea {
        let at = AT as u32 - 20;
        FlatArea::new(at, at, 160, 140, Rgb8::new(0xff, 0xdd, 0x00))
            .with_gradient(yellow_gradient())
    }

    #[test]
    fn faded_text_far_from_the_letters_is_background() {
        // 160 x 140 is 22,400 px, less four blocks of 16 x 104 is 15,744. The
        // line is 5 x 160 = 800 px, 5.08%.
        let finding = check(&wide_bars(2, true), round_wide_bars());
        assert_eq!((finding.status, finding.reason), (Status::Fail, None));
        assert_eq!(finding.background_pixel_count, 15_744);
        assert!(
            near(finding.failing_pct, 800.0 / 157.44),
            "{}",
            finding.failing_pct
        );
        let finding = check(&wide_bars(2, false), round_wide_bars());
        assert_eq!(finding.status, Status::Pass, "{:?}", finding.reason);
        assert_eq!(finding.failing_pct, 0.0);
    }

    #[test]
    fn a_colour_edge_inside_a_stroke_is_not_matched() {
        // A limit of the method, on the safe side.
        let finding = check(&wide_bars(3, false), round_wide_bars());
        assert_not_measured(&finding, AreaReason::GradientNotMatched);
    }

    #[test]
    fn each_third_of_a_typed_gradient_is_measured_on_its_own() {
        // As for a found gradient: failing rows none of 34, 59 to 66 of 33, and
        // all of 33. The middle rows are 16 and 17, 50 and 83: greys 33 and 35,
        // 101 and 167.
        let bytes = bars(|_, y| 2 * y + 1);
        let finding = check(&bytes, round_bars(0, gradient(0, 200, TopToBottom)));
        let expected = [
            (GradientPlace::Start, 15.91, 0.0, 34 * 36),
            (GradientPlace::Middle, 5.83, 800.0 / 33.0, 33 * 36),
            (GradientPlace::End, 2.41, 100.0, 33 * 36),
        ];
        for (part, (place, typical, failing, pixels)) in
            finding.gradient_parts.into_iter().zip(expected)
        {
            let part = part.expect("background next to it");
            assert_eq!(part.part, place);
            assert!(near(part.median_ratio, typical), "{part:?}");
            assert!((part.failing_pct - failing).abs() < 1e-9, "{part:?}");
            assert_eq!(part.background_pixel_count, pixels);
        }
        // The other way round, the parts are still from the top.
        let finding = check(&bytes, round_bars(0, gradient(200, 0, BottomToTop)));
        let part = finding.gradient_parts[2].expect("the bottom");
        assert_eq!(part.failing_pct, 100.0);
    }

    #[test]
    fn a_typed_gradient_across_has_thirds_from_the_left() {
        // Bars of one grey each, 1 + 20 k, left to right. The text is 112 px
        // wide, so the thirds start at 0, 38 and 75.
        let bytes = bars(|x, _| 1 + 20 * (x / 12));
        let finding = check(&bytes, round_bars(0, gradient(1, 181, LeftToRight)));
        let parts = finding
            .gradient_parts
            .map(|part| part.map(|part| part.part));
        assert_eq!(
            parts,
            [
                Some(GradientPlace::Start),
                Some(GradientPlace::Middle),
                Some(GradientPlace::End)
            ]
        );
    }

    #[test]
    fn thirds_are_from_the_text_not_from_the_box() {
        // The text starts 20 px into the box and is 112 px wide, so the thirds
        // start at 0, 38 and 75 px into the text. Grey 100 fills the gap from
        // 40 to 47, which is over 12 from the gradient there (about 69). Its
        // nearest letters, at 39 and 48, are both in the middle third. The
        // first third is dark bars on white, which pass.
        let failing = |patch: bool| {
            let bytes = draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
                (Some(x), Some(y)) if in_bars(x, y, 10, 100) => grey((1 + 20 * (x / 12)) as u8),
                (Some(x), Some(y)) if patch && (40..48).contains(&x) && y < 100 => grey(100),
                _ => grey(255),
            });
            let finding = check(&bytes, round_bars(20, gradient(1, 181, LeftToRight)));
            finding
                .gradient_parts
                .map(|part| part.expect("each third").failing_pct)
        };
        let (with, without) = (failing(true), failing(false));
        assert_eq!(with[0], 0.0, "{with:?}");
        assert!(with[1] > without[1], "{with:?} {without:?}");
        assert_eq!(with[2], without[2], "{with:?} {without:?}");
    }

    #[test]
    fn a_typed_gradient_has_its_own_words() {
        let area = round_bars(0, gradient(0, 200, TopToBottom));
        let words = |reason: AreaReason| reason.message_for(&area, 12);
        assert_eq!(
            words(AreaReason::TextNotSeparated),
            "Some of the letters could not be told apart from the picture, so this can't be confirmed. Check the two gradient colours and the direction, or draw the box closer to the text."
        );
        assert_eq!(
            words(AreaReason::TooCloseToCall),
            "The contrast is close to the limit, so this can't be confirmed. Check the two gradient colours and the direction, or look at it by eye."
        );
        for reason in [AreaReason::TextNotSeparated, AreaReason::TooCloseToCall] {
            assert!(!words(reason).contains("text colour yourself"));
            let one = FlatArea::new(0, 0, 1, 1, grey(0));
            assert_eq!(reason.message_for(&one, 12), reason.message(grey(0), 12));
            assert!(
                reason
                    .message(grey(0), 12)
                    .contains("set the text colour yourself")
            );
        }
    }

    /// `count` bars on white, bar k `height(k)` px high, black down to grey 100
    /// over `over` rows: row y is grey (2y + 1) x 100 / (2 `over`), rounded
    /// down. `also` marks other pixels in the same colours, the last row's
    /// below the bars.
    fn bars_high(
        count: usize,
        height: impl Fn(usize) -> usize,
        over: usize,
        also: impl Fn(usize, usize) -> bool,
    ) -> Vec<u8> {
        let ink = |y: usize| grey(((2 * y.min(over - 1) + 1) * 100 / (2 * over)) as u8);
        draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
            (Some(x), Some(y)) if x / 12 < count && x % 12 < 4 && y < height(x / 12) => ink(y),
            (Some(x), Some(y)) if also(x, y) => ink(y),
            _ => grey(255),
        })
    }

    fn no_more(_: usize, _: usize) -> bool {
        false
    }

    /// Ten bars of `height`, black down to grey 100 over their own height.
    fn ten_bars(height: usize) -> Vec<u8> {
        bars_high(10, |_| height, height, no_more)
    }

    /// The box 20 px outside 112 x 64 px of bars: 152 x 104.
    fn round_64(gradient: Gradient) -> FlatArea {
        FlatArea::new(40, 40, 152, 104, grey(0)).with_gradient(gradient)
    }

    #[test]
    fn letters_64_px_tall_are_measured() {
        // The last row is grey (127 x 100) / 128 = 99: 1.05 / 0.1748 = 6.01:1 on
        // white (design, "Hand-worked tests").
        let finding = check(&ten_bars(64), round_64(gradient(0, 100, TopToBottom)));
        assert_eq!((finding.status, finding.reason), (Status::Pass, None));
        assert_eq!(finding.failing_pct, 0.0);
        assert!(near(finding.worst_ratio, 6.01), "{}", finding.worst_ratio);
        assert_eq!(finding.tallest_letter_px, Some(64));
    }

    #[test]
    fn letters_63_px_tall_are_too_small() {
        // The same box, 20 px above the bars and 21 below.
        let finding = check(&ten_bars(63), round_64(gradient(0, 100, TopToBottom)));
        assert_not_measured(&finding, AreaReason::GradientTextTooSmall);
        assert_eq!(finding.tallest_letter_px, Some(63));
    }

    #[test]
    fn a_box_under_64_px_is_too_small_before_anything_else() {
        // Bars 40 px high, typed the wrong way round, in a box 63 px high.
        let area = FlatArea::new(AT as u32, AT as u32 - 10, 112, 63, grey(0))
            .with_gradient(gradient(100, 0, TopToBottom));
        let finding = check(&ten_bars(40), area);
        assert_not_measured(&finding, AreaReason::GradientTextTooSmall);
        assert_eq!(finding.tallest_letter_px, None);
        // Ticked as outlined, it is still too small.
        let finding = check(&ten_bars(40), area.with_outline());
        assert_not_measured(&finding, AreaReason::GradientTextTooSmall);
    }

    #[test]
    fn a_box_64_px_high_goes_on_to_the_letters() {
        // Bars 40 px high, typed the right way round, in a box exactly 64 px
        // high: the box is not too low, so the letters are looked at and their
        // 40 px are reported.
        let area = FlatArea::new(AT as u32, AT as u32 - 10, 112, 64, grey(0))
            .with_gradient(gradient(0, 100, TopToBottom));
        let finding = check(&ten_bars(40), area);
        assert_not_measured(&finding, AreaReason::GradientTextTooSmall);
        assert_eq!(finding.tallest_letter_px, Some(40));
    }

    #[test]
    fn the_tallest_letter_decides() {
        // Nine bars 40 px high and one 64 px high: every text colour is at most
        // grey 100, 5.92:1 or more on white.
        let bytes = bars_high(10, |k| if k == 9 { 64 } else { 40 }, 64, no_more);
        let finding = check(&bytes, round_64(gradient(0, 100, TopToBottom)));
        assert_eq!((finding.status, finding.reason), (Status::Pass, None));
        assert_eq!(finding.tallest_letter_px, Some(64));
    }

    /// Ten bars 50 px high and beside them a block `width` px wide and 80 px
    /// high in their colours, 18 px after the last bar, in one box 20 px looser.
    fn bars_and_block(width: usize) -> FlatAreaFinding {
        let block = |x: usize, y: usize| (130..130 + width).contains(&x) && y < 80;
        let bytes = bars_high(10, |_| 50, 50, block);
        let area = FlatArea::new(40, 40, 130 + width as u32 + 40, 120, grey(0));
        check(&bytes, area.with_gradient(gradient(0, 100, TopToBottom)))
    }

    #[test]
    fn a_tall_block_of_the_same_colours_does_not_make_letters_large() {
        // 20 px wide, the block is 10 deep, and the bars 2: over 2 + 2 is too
        // thick, so it is no letter and the tallest letter is 50. The bars have
        // 2,000 px and the block 1,600, so more than half of what matches is
        // letters.
        let finding = bars_and_block(20);
        assert_not_measured(&finding, AreaReason::GradientTextTooSmall);
        assert_eq!(finding.tallest_letter_px, Some(50));
        // 80 x 80 is 6,400 px: then less than half is letters (2 x 2,000 is
        // under 8,400), so the text is not matched at all. Never a PASS.
        assert_not_measured(&bars_and_block(80), AreaReason::GradientNotMatched);
    }

    #[test]
    fn rows_cut_off_by_the_box_do_not_count() {
        // Bars 64 px high and a box from their second row: 63 rows inside.
        let area = FlatArea::new(40, AT as u32 + 1, 152, 83, grey(0)).with_gradient(gradient(
            0,
            100,
            TopToBottom,
        ));
        let finding = check(&ten_bars(64), area);
        assert_not_measured(&finding, AreaReason::GradientTextTooSmall);
        assert_eq!(finding.tallest_letter_px, Some(63));
    }

    #[test]
    fn a_turned_area_is_measured_in_its_own_frame() {
        // Turned 90 degrees clockwise, (x, y) goes to (220 - y, x), so the box's
        // centre goes from (116, 92) to (128, 116).
        for height in [63, 64] {
            let upright = ten_bars(height);
            let turned: Vec<u8> = (0..WIDTH)
                .flat_map(|y| (0..HEIGHT).map(move |x| (y, HEIGHT - 1 - x)))
                .flat_map(|(x, y)| upright[4 * (y * WIDTH + x)..][..4].to_vec())
                .collect();
            let frame = Frame::new(HEIGHT as u32, WIDTH as u32, &turned).expect("frame");
            let typed = gradient(0, 100, TopToBottom);
            let area = FlatArea::new(52, 64, 152, 104, grey(0))
                .with_gradient(typed)
                .with_angle(90.0);
            let result = analyse_flat(&frame, &[area], &FlatConfig::default()).expect("a result");
            let expected = check(&upright, round_64(typed));
            let found = result.areas[0].finding;
            assert_eq!(found.tallest_letter_px, Some(height as u32));
            assert_eq!(
                FlatAreaFinding {
                    area: expected.area,
                    ..found
                },
                expected
            );
        }
    }

    #[test]
    fn small_text_has_its_own_words() {
        let words = "This text is too small to check against a gradient: letters must be at least 64 px tall in the image. Make it larger, or use one colour.";
        let reason = AreaReason::GradientTextTooSmall;
        assert_eq!(reason.message(grey(0), 12), words);
        let area = round_64(gradient(0, 100, TopToBottom));
        assert_eq!(reason.message_for(&area, 12), words);
        assert!(!words.contains('#'));
        assert!(!words.contains("set the text colour"));
    }

    proptest! {
        #[test]
        fn any_box_and_gradient_gives_an_answer(
            values in proptest::collection::vec(0u8..4, 24 * 18),
            (x, y, width, height) in (0u32..12, 0u32..9, 1u32..=12, 1u32..=9),
            (from, to, way) in (any::<u8>(), any::<u8>(), 0usize..4),
            angle in -180.0f64..=180.0,
        ) {
            let bytes: Vec<u8> = values.iter().flat_map(|&v| [v * 85, v * 85, v * 85, 255]).collect();
            let frame = Frame::new(24, 18, &bytes).expect("frame");
            let typed = gradient(from, to, GradientDirection::ALL[way].0);
            let area = FlatArea::new(x, y, width, height, grey(0))
                .with_gradient(typed)
                .with_angle(angle);
            if let Ok(result) = analyse_flat(&frame, &[area], &FlatConfig::default()) {
                let finding = result.areas[0].finding;
                prop_assert!(finding.status != Status::Pass || finding.seen_gradient.is_some());
                prop_assert!(finding.failing_pct <= 100.0);
            }
        }

        #[test]
        fn any_box_tall_enough_gives_an_answer(
            values in proptest::collection::vec(0u8..4, 24 * 80),
            (x, y, width, height) in (0u32..12, 0u32..16, 1u32..=12, 64u32..=80),
            (from, to, way) in (any::<u8>(), any::<u8>(), 0usize..4),
            angle in -180.0f64..=180.0,
        ) {
            let bytes: Vec<u8> = values.iter().flat_map(|&v| [v * 85, v * 85, v * 85, 255]).collect();
            let frame = Frame::new(24, 80, &bytes).expect("frame");
            let typed = gradient(from, to, GradientDirection::ALL[way].0);
            let area = FlatArea::new(x, y, width, height, grey(0))
                .with_gradient(typed)
                .with_angle(angle);
            if let Ok(result) = analyse_flat(&frame, &[area], &FlatConfig::default()) {
                let finding = result.areas[0].finding;
                prop_assert!(finding.status != Status::Pass || finding.seen_gradient.is_some());
                prop_assert!(finding.status != Status::Pass || finding.tallest_letter_px >= Some(64));
                prop_assert!(finding.failing_pct <= 100.0);
            }
        }
    }

    /// Ten bars whose grey is 14 at the left and one more for every column, and a
    /// box that ends where the tenth bar starts.
    fn first_word() -> (Vec<u8>, FlatArea) {
        let bytes = bars(|x, _| x + 14);
        let at = AT as u32;
        let area = FlatArea::new(at, at, 108, 100, grey(14));
        (bytes, area.with_gradient(gradient(14, 125, LeftToRight)))
    }

    #[test]
    fn background_is_compared_with_text_in_the_box_only() {
        // The gap between the ninth bar, grey 113 at its end, and the tenth, grey 122
        // at its start, is 8 px wide, and its middle 4 columns are measured. Two of
        // them are nearer to the tenth bar, on which white is 4.29:1. That bar is
        // outside the box, so they count for the ninth, on which it is 4.88:1. With
        // the tenth bar, 200 of 3,600 pixels would fail, 5.56%.
        let (bytes, area) = first_word();
        let finding = check(&bytes, area);
        assert_eq!(finding.status, Status::Pass);
        assert_eq!(finding.failing_pct, 0.0);
        assert!(near(finding.worst_ratio, 4.88), "{}", finding.worst_ratio);
        // Nine gaps of 4 columns. The 2 px next to the tenth bar are its blurred
        // edge, and still not measured.
        assert_eq!(finding.background_pixel_count, 9 * 4 * 100);
    }

    /// Ten bars whose row i is grey i + 1, but for the sixth, which is 40 lighter.
    /// Then 9 bars match and the sixth, 60 to 63 px across, is background.
    fn one_letter_off() -> Vec<u8> {
        let sixth = |x: usize| (60..64).contains(&x);
        bars(|x, y| y + 1 + if sixth(x) { 40 } else { 0 })
    }

    #[test]
    fn letters_that_did_not_match_are_no_reason_to_fail() {
        // Seven gaps of 4 columns are measured, and 16 between the fifth and the
        // seventh bar. The sixth bar is 4 of those 44, and grey i + 41 has less than
        // 4.5:1 with grey i + 1. On white, grey 100 is 5.92:1.
        let finding = check(
            &one_letter_off(),
            round_bars(0, gradient(0, 100, TopToBottom)),
        );
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::TextNotSeparated));
        assert!(!finding.failed);
        // The numbers keep the letter.
        assert_eq!(finding.background_pixel_count, 4400);
        assert!(
            near(finding.failing_pct, 400.0 / 44.0),
            "{}",
            finding.failing_pct
        );
    }

    #[test]
    fn a_turned_box_leaves_out_the_same_letters() {
        // A half turn: the first row is the last, and so is the first column.
        let upright = one_letter_off();
        let bytes: Vec<u8> = (upright.as_chunks::<4>().0.iter().rev().flatten().copied()).collect();
        let area = round_bars(0, gradient(0, 100, TopToBottom));
        let area = FlatArea {
            x: WIDTH as u32 - area.x - area.width,
            y: HEIGHT as u32 - area.y - area.height,
            ..area
        };
        let finding = check(&bytes, area.with_angle(180.0));
        assert_eq!(finding.reason, Some(AreaReason::TextNotSeparated));
        assert!(
            near(finding.failing_pct, 400.0 / 44.0),
            "{}",
            finding.failing_pct
        );
    }

    #[test]
    fn a_fail_stands_when_it_does_not_need_the_letters_that_did_not_match() {
        // At 7:1 white needs grey 89 or darker, so rows 89 to 99 fail everywhere:
        // 11% without the sixth bar.
        let area = round_bars(0, gradient(0, 100, TopToBottom));
        let finding = analyse(&one_letter_off(), area, 7.0).areas[0].finding;
        assert_eq!(finding.status, Status::Fail);
        assert_eq!(finding.reason, None);
    }

    #[test]
    fn something_that_is_no_letter_still_fails() {
        // A stripe 8 rows high right across, 8 px under the bars, in grey 141. Its
        // rows are 112 px long, far more than 1.2 times its height, so it is no
        // letter. It is 896 of 12,960 measured pixels, 6.91%.
        let stripe = |x: usize, y: usize| x < 112 && (108..116).contains(&y);
        let ink = |_, y: usize| if y < 100 { y + 1 } else { 141 };
        let bytes = bars_and(ink, 10, stripe);
        let finding = check(&bytes, round_bars(20, gradient(0, 100, TopToBottom)));
        assert_eq!(finding.status, Status::Fail);
        assert_eq!(finding.background_pixel_count, 12_960);
        assert!(
            near(finding.failing_pct, 89_600.0 / 12_960.0),
            "{}",
            finding.failing_pct
        );
    }

    #[test]
    fn outlined_text_keeps_its_own_reason() {
        let area = round_bars(0, gradient(0, 100, TopToBottom)).with_outline();
        let finding = check(&one_letter_off(), area);
        assert_eq!(finding.reason, Some(AreaReason::OutlinedFillFails));
    }
}
