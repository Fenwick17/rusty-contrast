//! Whether some text needs its outline, shadow or glow to have enough contrast.
//!
//! The user says that text has such an effect, and it is then never a pass or a
//! fail. This module only decides which message goes with that: it never
//! changes a status, a ratio or a reason ("Text that depends on its outline,
//! shadow or glow" in `docs/DECISIONS.md`).
//!
//! Where a soft effect ends is not known, so it is never asked. The background
//! is judged in rings instead, each one pixel further from the letters. Text
//! depends on its effect when its colour passes in the first ring and fails in
//! any later one.

use std::ops::RangeInclusive;

use crate::bands::{Severity, classify};
use crate::color::{Rgb8, contrast_ratio};
use crate::flat::{FlatArea, FlatConfig};
use crate::frame::Frame;
use crate::pixel_grid::{Bounds, Grid, distance};
use crate::report::AreaBox;
use crate::rotated::{Picture, Upright};
use crate::text_finder::{ClearLetters, NEAR, TextFinder, bytes, rgb};

/// The tallest letter must be at least this high, in pixels.
const MIN_LETTER_HEIGHT: u32 = 24;
/// An effect is looked for up to this part of the letter height, and then as far
/// as its outer edge can be blurred.
const REACH_HEIGHTS: f64 = 0.25;
/// A ring with fewer pixels, or with less than this share of the first ring's,
/// proves nothing.
const MIN_RING_PIXELS: usize = 30;
const MIN_RING_SHARE: f64 = 0.20;

/// Whether the text of `area` passes next to its letters and fails further out.
///
/// `false` when that is not known, because the letters are small or not clear.
/// Only the colour of the area is looked at, so the text must be one colour.
pub(crate) fn depends_on_effect(
    frame: &Frame,
    area: &FlatArea,
    finder: &TextFinder,
    config: &FlatConfig,
) -> bool {
    let Some(letters) = (finder.clear_letters(area.colour))
        .filter(|letters| letters.tallest_px >= MIN_LETTER_HEIGHT)
    else {
        return false;
    };
    let rings = if area.angle == 0.0 {
        rings_near(frame, area.bounds(), &letters, area.colour, config)
    } else {
        let upright = Upright::new(frame, area.bounds());
        rings_near(&upright, upright.area, &letters, area.colour, config)
    };
    passes_then_fails(&rings, config.max_failing_pct)
}

/// The background at one distance from the letters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Ring {
    pixels: usize,
    failing: usize,
}

/// The rings round the letters of an upright `area` of `picture`, also outside
/// the area.
///
/// Outside it, pixels of the text's colour and their blurred edges are left out,
/// because the next line of text is not background (Adam, 2026-12-24). This is
/// for the message only: the experiment registered in `docs/DETECTOR-EVAL.md`
/// counts them, which is [`rings`] with nothing left out.
fn rings_near(
    picture: &impl Picture,
    area: AreaBox,
    letters: &ClearLetters,
    colour: Rgb8,
    config: &FlatConfig,
) -> Vec<Ring> {
    let reach = (REACH_HEIGHTS * f64::from(letters.tallest_px)).round() as u32 + NEAR as u32;
    let x = area.x.saturating_sub(reach);
    let y = area.y.saturating_sub(reach);
    let window = AreaBox {
        x,
        y,
        width: (area.x + area.width + reach).min(picture.width()) - x,
        height: (area.y + area.height + reach).min(picture.height()) - y,
        angle: 0.0,
    };
    let grid = Grid::new(picture, window);
    let left = (area.x - x) as usize;
    let top = (area.y - y) as usize;
    let inside = Bounds {
        left,
        right: left + area.width as usize - 1,
        top,
        bottom: top + area.height as usize - 1,
    };
    let mut text = vec![false; grid.pixels.len()];
    for (index, &is_text) in grid.within(inside).zip(&letters.text) {
        text[index] = is_text;
    }
    let edge = config.edge_radius as usize;
    let same_outside: Vec<bool> = (grid.pixels.iter().enumerate())
        .map(|(index, &pixel)| {
            !grid.outside[index]
                && !inside.contains(grid.position(index))
                && distance(pixel, bytes(colour)) <= config.text_tolerance
        })
        .collect();
    let left_out: Vec<bool> = (grid.nearest(&same_outside).into_iter())
        .map(|nearest| nearest.is_some_and(|(_, far)| far <= edge))
        .collect();
    rings(
        &grid,
        &text,
        &left_out,
        edge + 1..=reach as usize,
        colour,
        config.threshold,
    )
}

/// The pixels at each of these distances from `text`, but for those `left_out`,
/// and how many of them have too little contrast with `colour`.
fn rings(
    grid: &Grid,
    text: &[bool],
    left_out: &[bool],
    distances: RangeInclusive<usize>,
    colour: Rgb8,
    threshold: f64,
) -> Vec<Ring> {
    let first = *distances.start();
    let mut rings = vec![Ring::default(); distances.count()];
    for (index, nearest) in grid.nearest(text).into_iter().enumerate() {
        let ring = nearest
            .filter(|_| !left_out[index])
            .and_then(|(_, far)| rings.get_mut(far.checked_sub(first)?));
        if let Some(ring) = ring {
            let ratio = contrast_ratio(colour, rgb(grid.pixels[index]));
            ring.pixels += 1;
            ring.failing += usize::from(classify(ratio, threshold) != Severity::Pass);
        }
    }
    rings
}

/// Whether the first ring passes and any later one fails. A ring fails as an
/// area does: when more than `max_failing_pct` of it has too little contrast.
fn passes_then_fails(rings: &[Ring], max_failing_pct: f64) -> bool {
    let Some((first, later)) = rings.split_first() else {
        return false;
    };
    let fails = |ring: &Ring| 100.0 * ring.failing as f64 / ring.pixels as f64 > max_failing_pct;
    let is_enough = |ring: &Ring| {
        ring.pixels >= MIN_RING_PIXELS && ring.pixels as f64 >= MIN_RING_SHARE * first.pixels as f64
    };
    is_enough(first) && !fails(first) && later.iter().any(|ring| is_enough(ring) && fails(ring))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb8;
    use crate::flat::{AreaReason, FlatAreaFinding, Status, analyse_flat};
    use crate::test_letters::lift;

    // The letters L, I, F and T: 40 high with strokes 8 thick, at x 30 to 149
    // and y 70 to 109 of a 180x180 picture. The search distance is a quarter of
    // 40, plus 3: 13 px. The background is at least 30 px wide on every side.
    //
    // The ratios are from the table in section 3 of docs/OUTLINE-DESIGN.md.
    // White is 21.00 on black, 13.19 on #303030, 10.36 on #404040, 2.16 on
    // #b0b0b0 and 1.32 on #e0e0e0.

    const SIZE: usize = 180;
    const WHITE: u8 = 0xff;

    fn letter(x: usize, y: usize) -> bool {
        x >= 20 && y >= 60 && lift(x - 20, y - 60)
    }

    /// How far a pixel is from the nearest letter pixel, up to `most`. Diagonal
    /// steps count as one.
    fn away(is_letter: impl Fn(usize, usize) -> bool, x: usize, y: usize, most: usize) -> usize {
        (0..=most)
            .find(|&far| {
                (y.saturating_sub(far)..=y + far)
                    .any(|b| (x.saturating_sub(far)..=x + far).any(|a| is_letter(a, b)))
            })
            .unwrap_or(most + 1)
    }

    fn draw(grey: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        (0..SIZE * SIZE)
            .flat_map(|index| {
                let v = grey(index % SIZE, index / SIZE);
                [v, v, v, 255]
            })
            .collect()
    }

    /// White letters with an effect `width` px wide in a grey, on another grey.
    fn with_effect(effect: u8, width: usize, background: u8) -> Vec<u8> {
        draw(|x, y| match away(letter, x, y, width) {
            0 => WHITE,
            far if far <= width => effect,
            _ => background,
        })
    }

    /// The box, 2 px larger than the letters on every side.
    fn ticked() -> FlatArea {
        FlatArea::new(28, 68, 124, 44, Rgb8::WHITE).with_outline()
    }

    fn check_with(bytes: &[u8], area: FlatArea, config: &FlatConfig) -> FlatAreaFinding {
        let frame = Frame::new(SIZE as u32, SIZE as u32, bytes).expect("frame");
        let result = analyse_flat(&frame, &[area], config).expect("analysis");
        result.areas[0].finding
    }

    fn check(bytes: &[u8], area: FlatArea) -> FlatAreaFinding {
        check_with(bytes, area, &FlatConfig::default())
    }

    fn depends(bytes: &[u8], area: FlatArea) -> bool {
        check(bytes, area).depends_on_effect
    }

    #[test]
    fn a_dark_halo_on_a_pale_background_is_needed() {
        // Rings 3 to 6 are 13.19:1 and rings 7 to 13 are 2.16:1.
        assert!(depends(&with_effect(0x30, 6, 0xb0), ticked()));
    }

    #[test]
    fn without_a_halo_there_is_no_effect_to_depend_on() {
        // Every ring is 2.16:1, so the text fails next to the letters too.
        assert!(!depends(&with_effect(0x30, 0, 0xb0), ticked()));
    }

    #[test]
    fn a_solid_outline_on_a_pale_background_is_needed() {
        // Rings 3 to 5 are 21:1 and the rest are 1.32:1.
        assert!(depends(&with_effect(0, 5, 0xe0), ticked()));
        // An outline of 2 px is never measured: every ring is 1.32:1.
        assert!(!depends(&with_effect(0, 2, 0xe0), ticked()));
        // One of 3 px fills the first ring.
        assert!(depends(&with_effect(0, 3, 0xe0), ticked()));
    }

    #[test]
    fn a_fill_that_passes_everywhere_needs_no_effect() {
        // Rings 3 to 5 are 21:1 and the rest are 10.36:1.
        assert!(!depends(&with_effect(0, 5, 0x40), ticked()));
    }

    #[test]
    fn a_glow_near_the_text_colour_does_not_help() {
        // White on #c0c0c0 is 1.81:1 near, and on #202020 16.29:1 further out.
        assert!(!depends(&with_effect(0xc0, 6, 0x20), ticked()));
    }

    #[test]
    fn the_last_ring_is_a_quarter_of_the_letter_height_plus_3() {
        // At 12 px wide, only ring 13 is in the picture. At 13 px wide the
        // effect fills every ring, so it looks like a panel.
        assert!(depends(&with_effect(0, 12, 0xe0), ticked()));
        assert!(!depends(&with_effect(0, 13, 0xe0), ticked()));
    }

    #[test]
    fn it_uses_the_ratio_that_the_check_requires() {
        // White on #808080 is 1.05 / (0.2159 + 0.05) = 3.95:1.
        let bytes = with_effect(0x30, 6, 0x80);
        assert!(depends(&bytes, ticked()));
        let large = check_with(&bytes, ticked(), &FlatConfig::large_text());
        assert!(!large.depends_on_effect);
    }

    #[test]
    fn only_ticked_text_with_a_colour_from_the_user_is_looked_at() {
        let bytes = with_effect(0x30, 6, 0xb0);
        assert!(!depends(&bytes, ticked().with_estimated_colour()));
        let plain = FlatArea::new(28, 68, 124, 44, Rgb8::WHITE);
        assert!(!depends(&bytes, plain));
    }

    #[test]
    fn it_changes_no_other_answer() {
        for bytes in [
            with_effect(0x30, 6, 0xb0),
            with_effect(0x30, 0, 0xb0),
            with_effect(0, 5, 0x40),
        ] {
            let plain = check(&bytes, FlatArea::new(28, 68, 124, 44, Rgb8::WHITE));
            let ticked = check(&bytes, ticked());
            let expected = if plain.failing_pct > 5.0 {
                AreaReason::OutlinedFillFails
            } else {
                AreaReason::OutlinedFillPasses
            };
            assert_eq!(ticked.status, Status::Unverified);
            assert_eq!(ticked.reason, Some(expected));
            assert!(!ticked.failed);
            assert_eq!(ticked.worst_ratio, plain.worst_ratio);
            assert_eq!(ticked.median_ratio, plain.median_ratio);
            assert_eq!(ticked.failing_pct, plain.failing_pct);
        }
    }

    /// A row of single white pixels 8 px above the letters, two apart, so that
    /// none is a letter. There are 60, and ring 8 has fewer than 600 pixels.
    fn specks(x: usize, y: usize) -> bool {
        y == 62 && (30..150).contains(&x) && x.is_multiple_of(2)
    }

    #[test]
    fn the_text_colour_counts_as_failing_inside_the_box_only() {
        // White letters on black pass everywhere but at the white pixels.
        let bytes = draw(|x, y| {
            if letter(x, y) || specks(x, y) {
                WHITE
            } else {
                0
            }
        });
        let holds_them = FlatArea::new(28, 60, 124, 52, Rgb8::WHITE).with_outline();
        assert!(depends(&bytes, holds_them));
        assert!(!depends(&bytes, ticked()));
    }

    #[test]
    fn the_next_line_of_text_is_not_background() {
        // A second line starts 8 px under the first, outside the box, with a
        // blurred edge of 2 px in #808080, on which white is 3.95:1.
        let next = |x: usize, y: usize| y >= 48 && letter(x, y - 48);
        let bytes = draw(|x, y| {
            if letter(x, y) {
                WHITE
            } else {
                match away(next, x, y, 2) {
                    0 => WHITE,
                    1 | 2 => 0x80,
                    _ => 0,
                }
            }
        });
        assert!(!depends(&bytes, ticked()));
        // The picture outside the box still counts: this blur is wider.
        let bytes = draw(|x, y| {
            if letter(x, y) {
                WHITE
            } else {
                match away(next, x, y, 4) {
                    0 => WHITE,
                    1..=4 => 0x80,
                    _ => 0,
                }
            }
        });
        assert!(depends(&bytes, ticked()));
    }

    /// Five white bars 4 wide and `height` high, 30 apart, with a black outline
    /// of 5 px on #e0e0e0.
    fn bars(height: usize) -> (Vec<u8>, FlatArea) {
        let bar = |x: usize, y: usize| {
            (20..160).contains(&x) && (20..24).contains(&(x % 30)) && (70..70 + height).contains(&y)
        };
        let bytes = draw(|x, y| match away(bar, x, y, 5) {
            0 => WHITE,
            1..=5 => 0,
            _ => 0xe0,
        });
        let area = FlatArea::new(18, 68, 128, height as u32 + 4, Rgb8::WHITE);
        (bytes, area.with_outline())
    }

    #[test]
    fn letters_under_24_px_are_not_looked_at() {
        let (bytes, area) = bars(24);
        assert!(depends(&bytes, area));
        let (bytes, area) = bars(23);
        assert!(!depends(&bytes, area));
    }

    #[test]
    fn text_that_is_not_clear_is_not_looked_at() {
        let halo = |ink: fn(usize, usize) -> u8| {
            draw(move |x, y| match away(letter, x, y, 6) {
                0 => ink(x, y),
                1..=6 => 0x30,
                _ => 0xb0,
            })
        };
        assert!(depends(&halo(|_, _| WHITE), ticked()));
        // Text whose colour changes from 255 to 177 is not one colour.
        let fading = halo(|_, y| 255 - 2 * (y - 70) as u8);
        assert!(!depends(&fading, ticked()));
        // A white patch 40 px square, far thicker than the strokes of 8 px.
        let patch = draw(|x, y| {
            let patch = |x, y| letter(x, y) || ((60..100).contains(&x) && (70..110).contains(&y));
            match away(patch, x, y, 6) {
                0 => WHITE,
                1..=6 => 0x30,
                _ => 0xb0,
            }
        });
        assert!(!depends(&patch, ticked()));
        // Over the limit for the share of the box that may be text.
        let config = FlatConfig {
            max_text_share: 0.1,
            ..FlatConfig::default()
        };
        let bytes = halo(|_, _| WHITE);
        assert!(!check_with(&bytes, ticked(), &config).depends_on_effect);
    }

    #[test]
    fn a_turned_area_gives_the_same_answer() {
        // The picture turned a quarter clockwise: what was at (a, b) is now at
        // (179 - b, a). The box turns about its centre, (90, 90).
        for (background, expected) in [(0xe0, true), (0x40, false)] {
            let upright = with_effect(0, 5, background);
            let bytes = draw(|x, y| upright[((SIZE - 1 - x) * SIZE + y) * 4]);
            assert_eq!(depends(&bytes, ticked().with_angle(90.0)), expected);
        }
    }

    #[test]
    fn text_at_the_side_of_the_image_is_measured_on_what_there_is() {
        // Only the part of the picture from (28, 68) on: 2 px of background to
        // the left of the letters and above them.
        for (background, expected) in [(0xe0, true), (0x40, false)] {
            let whole = with_effect(0, 5, background);
            let bytes = draw(|x, y| {
                let (x, y) = ((x + 28).min(SIZE - 1), (y + 68).min(SIZE - 1));
                whole[(y * SIZE + x) * 4]
            });
            let area = FlatArea::new(0, 0, 124, 44, Rgb8::WHITE).with_outline();
            assert_eq!(depends(&bytes, area), expected);
        }
    }

    fn ring(pixels: usize, failing: usize) -> Ring {
        Ring { pixels, failing }
    }

    #[test]
    fn a_ring_passes_when_at_most_5_percent_of_it_fails() {
        assert!(passes_then_fails(&[ring(100, 5), ring(100, 6)], 5.0));
        assert!(!passes_then_fails(&[ring(100, 6), ring(100, 6)], 5.0));
        assert!(!passes_then_fails(&[ring(100, 5), ring(100, 5)], 5.0));
    }

    #[test]
    fn any_later_ring_can_fail() {
        let pass = ring(100, 0);
        let fail = ring(100, 100);
        assert!(passes_then_fails(&[pass, pass, fail, pass], 5.0));
        assert!(!passes_then_fails(&[fail, pass, fail], 5.0));
        assert!(!passes_then_fails(&[pass], 5.0));
        assert!(!passes_then_fails(&[], 5.0));
    }

    #[test]
    fn a_ring_with_few_pixels_proves_nothing() {
        // At least 30 pixels in each ring.
        assert!(passes_then_fails(&[ring(30, 0), ring(30, 30)], 5.0));
        assert!(!passes_then_fails(&[ring(29, 0), ring(30, 30)], 5.0));
        assert!(!passes_then_fails(&[ring(30, 0), ring(29, 29)], 5.0));
        // And at least 20% of the first: 40 of 200.
        assert!(passes_then_fails(&[ring(200, 0), ring(40, 40)], 5.0));
        assert!(!passes_then_fails(&[ring(200, 0), ring(39, 39)], 5.0));
    }
}
