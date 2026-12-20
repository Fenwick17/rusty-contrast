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
//!    nearest text pixel.

use serde::Serialize;

use crate::color::Rgb8;
use crate::memory::AreaMemory;
use crate::pixel_grid::{MIN_SHAPE_PIXELS, distance};
use crate::text_finder::{FoundText, TextFinder, bytes, rgb};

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
    /// Something with the matched colours is far thicker than the strokes.
    pub(crate) has_patch: bool,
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
        let across = gradient.direction.is_across();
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
        let place = |index: usize| {
            let (x, y) = grid.position(index);
            if across {
                x as i64 - self.area.left as i64
            } else {
                y as i64 - self.area.top as i64
            }
        };

        let span = self.place_gradient(&shade, across, place, memory)?;
        let expected: Vec<[u8; 3]> = (0..grid.pixels.len())
            .map(|index| span.colour(&shade, place(index)))
            .collect();
        let matched: Vec<bool> = (0..grid.pixels.len())
            .map(|index| self.matches(index, expected[index]))
            .collect();
        let in_area = |mask: &[bool]| -> Vec<usize> {
            grid.within(self.area)
                .filter(|&index| mask[index])
                .collect()
        };
        let matched_in_area = in_area(&matched);
        if !is_all_along(&matched_in_area, place) {
            return Err(Mismatch::NotMatched);
        }

        // Inside a letter only the difference from the gradient counts, so the
        // gradient itself is not an edge and a patch behind the letter still is.
        let off: Vec<[u8; 3]> = (grid.pixels.iter().zip(&expected))
            .map(|(&pixel, &expected)| difference(pixel, expected))
            .collect();
        let letters = (self.letters_in(matched.clone(), &off)).map_err(|_| Mismatch::NotMatched)?;
        let mut shapes = vec![false; matched.len()];
        for index in grid.shapes(&letters.text).into_iter().flatten() {
            shapes[index] = true;
        }
        let shapes = in_area(&shapes);
        let places = || shapes.iter().map(|&index| place(index));
        let (Some(first), Some(last)) = (places().min(), places().max()) else {
            return Err(Mismatch::NotMatched);
        };
        if 2 * shapes.len() < matched_in_area.len() {
            return Err(Mismatch::NotMatched);
        }
        let [first, last] = [first, last].map(|place| rgb(span.colour(&shade, place)));
        let seen = if gradient.direction.is_backwards() {
            SeenGradient {
                from: last,
                to: first,
            }
        } else {
            SeenGradient {
                from: first,
                to: last,
            }
        };

        let text = &letters.text;
        let steps = grid.nearest(text);
        let nearest = grid.nearest_straight(text);
        let edge_radius = self.config.edge_radius;
        let compare_with = (grid.within(self.area))
            .map(|index| {
                let is_measured =
                    !matched[index] && steps[index].is_none_or(|(_, far)| far > edge_radius);
                nearest[index]
                    .filter(|_| is_measured)
                    .map(|source| rgb(expected[source]))
            })
            .collect();
        Ok(GradientText {
            found: FoundText {
                compare_with,
                colour: gradient.from,
                colours: None,
                thin: letters.is_thin(),
                rejected: matched_in_area.iter().any(|&index| !text[index]),
                steep: is_steep(&shade, span),
                faint: None,
                text: grid.within(self.area).map(|index| text[index]).collect(),
            },
            seen,
            has_patch: self.has_patch_in(&matched),
        })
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
        let colours: Vec<[u8; 3]> = (0..=last).map(|step| shade.at(step, last)).collect();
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
                    for (score, &colour) in at_step.iter_mut().zip(&colours) {
                        let off = distance(pixel, colour);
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

    /// Bars `height` px high on red, from black to white.
    fn black_to_white(height: usize) -> FlatAreaFinding {
        let bytes = draw(|x, y| match (x.checked_sub(AT), y.checked_sub(AT)) {
            (Some(x), Some(y)) if in_bars(x, y, 10, height) => {
                grey(((2 * y + 1) * 255 / (2 * height)) as u8)
            }
            _ => Rgb8::new(255, 0, 0),
        });
        let area = FlatArea::new(AT as u32, AT as u32, 112, height as u32, grey(0));
        check(&bytes, area.with_gradient(gradient(0, 255, TopToBottom)))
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
    }
}
