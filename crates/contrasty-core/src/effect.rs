//! Whether some text needs its outline, shadow or glow to have enough contrast.
//!
//! The user says that text has such an effect. It is then never a fail, and a
//! pass only when the effect makes no difference to it ("Text that depends on its
//! outline, shadow or glow" in `docs/DECISIONS.md`).
//!
//! Where a soft effect ends is not known, so it is never asked. The background
//! is judged in rings instead, each one pixel further from the letters. Text
//! depends on its effect when its colour passes in the first ring and fails in
//! any later one.
//!
//! [`check_effect`] gives the verdicts of the experiment in `docs/DETECTOR-EVAL.md`.
//! The page uses its pass and not its fail, which missed a rule there.

use std::ops::RangeInclusive;

use crate::bands::{Severity, classify};
use crate::color::{Rgb8, contrast_ratio};
use crate::flat::{
    AreaReason, FlatArea, FlatAreaFinding, FlatConfig, FlatError, Status, analyse_flat, finder_for,
};
use crate::frame::Frame;
use crate::pixel_grid::{Bounds, Grid, distance, median};
use crate::report::AreaBox;
use crate::rotated::{Picture, Upright};
use crate::text_finder::{
    AcceptedLetters, ClearLetters, NEAR, TextFinder, brightness, bytes, outside_range, rgb,
};

/// The tallest letter must be at least this high, in pixels.
const MIN_LETTER_HEIGHT: u32 = 24;
/// An effect is looked for up to this part of the letter height, and then as far
/// as its outer edge can be blurred.
const REACH_HEIGHTS: f64 = 0.25;
/// A ring with fewer pixels, or with less than this share of the first ring's,
/// proves nothing.
const MIN_RING_PIXELS: usize = 30;
const MIN_RING_SHARE: f64 = 0.20;
/// More than this percentage of the pixels next to the letters is a sign of an
/// effect that adds contrast.
const SIGN_PCT: f64 = 5.0;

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
    let reach = reach_of(letters.tallest_px);
    let (grid, inside) = around(picture, area, reach);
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
        &grid.nearest(&text),
        Some(&left_out),
        edge + 1..=reach as usize,
        colour,
        config.threshold,
    )
}

/// The picture in and up to `reach` pixels round an upright `area`, and where the
/// area is in it.
fn around(picture: &impl Picture, area: AreaBox, reach: u32) -> (Grid, Bounds) {
    let x = area.x.saturating_sub(reach);
    let y = area.y.saturating_sub(reach);
    let window = AreaBox {
        x,
        y,
        width: (area.x + area.width + reach).min(picture.width()) - x,
        height: (area.y + area.height + reach).min(picture.height()) - y,
        angle: 0.0,
    };
    let left = (area.x - x) as usize;
    let top = (area.y - y) as usize;
    let inside = Bounds {
        left,
        right: left + area.width as usize - 1,
        top,
        bottom: top + area.height as usize - 1,
    };
    (Grid::new(picture, window), inside)
}

/// How far from letters of this height the background is judged, in pixels.
fn reach_of(tallest_px: u32) -> u32 {
    (REACH_HEIGHTS * f64::from(tallest_px)).round() as u32 + NEAR as u32
}

/// The pixels at each of these distances from the text, but for those `left_out`,
/// and how many of them have too little contrast with `colour`. `nearest` is from
/// [`Grid::nearest`].
fn rings(
    grid: &Grid,
    nearest: &[Option<(usize, usize)>],
    left_out: Option<&[bool]>,
    distances: RangeInclusive<usize>,
    colour: Rgb8,
    threshold: f64,
) -> Vec<Ring> {
    let first = *distances.start();
    let mut rings = vec![Ring::default(); distances.count()];
    for (index, nearest) in nearest.iter().enumerate() {
        let ring = nearest
            .filter(|_| left_out.is_none_or(|left_out| !left_out[index]))
            .and_then(|(_, far)| rings.get_mut(far.checked_sub(first)?));
        if let Some(ring) = ring {
            let ratio = contrast_ratio(colour, rgb(grid.pixels[index]));
            ring.pixels += 1;
            ring.failing += usize::from(classify(ratio, threshold) != Severity::Pass);
        }
    }
    rings
}

impl Ring {
    /// A ring fails as an area does: when more than `max_failing_pct` of it has
    /// too little contrast.
    fn fails(&self, max_failing_pct: f64) -> bool {
        100.0 * self.failing as f64 / self.pixels as f64 > max_failing_pct
    }

    /// Whether there are enough pixels to prove anything, given the first ring.
    fn is_enough(&self, first: &Self) -> bool {
        self.pixels >= MIN_RING_PIXELS && self.pixels as f64 >= MIN_RING_SHARE * first.pixels as f64
    }
}

/// Whether the first ring passes and any later one fails.
fn passes_then_fails(rings: &[Ring], max_failing_pct: f64) -> bool {
    let Some((first, later)) = rings.split_first() else {
        return false;
    };
    first.is_enough(first)
        && !first.fails(max_failing_pct)
        && (later.iter()).any(|ring| ring.is_enough(first) && ring.fails(max_failing_pct))
}

/// Why an area with an outline, shadow or glow gets neither a pass nor a fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EffectReason {
    /// The area is not marked as having an effect, or its text is a gradient.
    NotAsked,
    /// The colour is an estimate or a suggestion that the user has not confirmed.
    ColourNotConfirmed,
    /// No letters of the text's colour were found.
    NoLetters,
    /// The tallest letter is under the smallest height.
    LettersTooSmall,
    /// Some ring has too few pixels to prove anything.
    NotEnoughPicture,
    /// The text passes next to its letters and not further out, or fails
    /// everywhere while something next to it adds contrast.
    DependsOnEffect,
    /// The text fails next to its letters and passes further out.
    EffectNearTextColour,
    /// The rings agree, but the letters are not clear, or the check of the whole
    /// area does not agree.
    NotSure,
}

/// The answer of [`check_effect`]. It has a reason only without a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectCheck {
    pub status: Status,
    pub reason: Option<EffectReason>,
}

/// Check an area that the user marked as having an outline, shadow or glow, and
/// give a verdict when the effect makes no difference to it.
///
/// This is option C of "Text with an outline, shadow or glow" in
/// `docs/DETECTOR-EVAL.md`. Only the evaluation tool calls it: [`analyse_flat`]
/// gives such an area the same pass, and never a fail.
///
/// - **Pass:** the area passes as it would without the mark, its letters are
///   clear, and the text colour passes in every ring round them.
/// - **Fail:** the colour fails in every ring, and nothing next to the letters
///   adds contrast.
/// - **Unverified** otherwise, with a reason.
///
/// Letters lower than `smallest_letter_px` get no verdict.
///
/// # Errors
///
/// The same as [`analyse_flat`].
pub fn check_effect(
    frame: &Frame,
    area: &FlatArea,
    config: &FlatConfig,
    smallest_letter_px: u32,
) -> Result<EffectCheck, FlatError> {
    let plain = FlatArea {
        outlined: false,
        ..*area
    };
    let today = analyse_flat(frame, &[plain], config)?.areas[0].finding;
    let finder = finder_for(frame, area, config);
    let judged = verdict_for(frame, area, &finder, &today, config, smallest_letter_px);
    let (status, reason) = match judged {
        Ok(status) => (status, None),
        Err(reason) => (Status::Unverified, Some(reason)),
    };
    Ok(EffectCheck { status, reason })
}

/// Whether `area`, which the user marked as having an outline, shadow or glow,
/// passes at every distance from its letters. `unmarked` is the result of the
/// same area without its mark.
pub(crate) fn passes_with_effect(
    frame: &Frame,
    area: &FlatArea,
    finder: &TextFinder,
    unmarked: &FlatAreaFinding,
    config: &FlatConfig,
) -> bool {
    // The rings take time, and no pass is possible without this.
    unmarked.status == Status::Pass
        && verdict_for(frame, area, finder, unmarked, config, MIN_LETTER_HEIGHT) == Ok(Status::Pass)
}

/// The verdict of [`check_effect`]. `today` is the result of the same area without
/// its mark.
fn verdict_for(
    frame: &Frame,
    area: &FlatArea,
    finder: &TextFinder,
    today: &FlatAreaFinding,
    config: &FlatConfig,
    smallest_letter_px: u32,
) -> Result<Status, EffectReason> {
    if area.gradient.is_some() || !area.outlined {
        return Err(EffectReason::NotAsked);
    }
    if area.estimated || area.suggested {
        return Err(EffectReason::ColourNotConfirmed);
    }
    let letters = (finder.accepted_letters(area.colour)).ok_or(EffectReason::NoLetters)?;
    if letters.tallest_px() < smallest_letter_px {
        return Err(EffectReason::LettersTooSmall);
    }
    if area.angle == 0.0 {
        let place = (frame, area.bounds());
        judge(place, area.colour, finder, &letters, today, config)
    } else {
        let upright = Upright::new(frame, area.bounds());
        let place = (&upright, upright.area);
        judge(place, area.colour, finder, &letters, today, config)
    }
}

/// The verdict for an upright area of a picture. `today` is the result of the
/// same area without its mark.
fn judge(
    (picture, area): (&impl Picture, AreaBox),
    colour: Rgb8,
    finder: &TextFinder,
    letters: &AcceptedLetters,
    today: &FlatAreaFinding,
    config: &FlatConfig,
) -> Result<Status, EffectReason> {
    let reach = reach_of(letters.tallest_px());
    let (grid, inside) = around(picture, area, reach);
    // The finder looks at a window of its own round the same area.
    let mut text = vec![false; grid.pixels.len()];
    for (index, _) in (letters.text.iter().enumerate()).filter(|&(_, &is_text)| is_text) {
        let (x, y) = finder.grid.position(index);
        let x = (x + inside.left).checked_sub(finder.area.left);
        let y = (y + inside.top).checked_sub(finder.area.top);
        if let (Some(x), Some(y)) = (x, y)
            && x < grid.width
            && y < grid.height
        {
            text[y * grid.width + x] = true;
        }
    }
    let nearest = grid.nearest(&text);
    let reach = reach as usize;
    let distances = config.edge_radius as usize + 1..=reach;
    let rings = rings(&grid, &nearest, None, distances, colour, config.threshold);
    let is_enough = |ring: &Ring| ring.is_enough(&rings[0]);
    let fails = |ring: &Ring| ring.fails(config.max_failing_pct);
    if !rings.iter().all(is_enough) {
        return Err(EffectReason::NotEnoughPicture);
    }
    if !rings.iter().any(fails) {
        return if letters.is_clear && today.status == Status::Pass {
            Ok(Status::Pass)
        } else {
            Err(EffectReason::NotSure)
        };
    }
    if !fails(&rings[0]) {
        return Err(EffectReason::DependsOnEffect);
    }
    if !rings.iter().all(fails) {
        return Err(EffectReason::EffectNearTextColour);
    }
    if adds_contrast(&grid, &nearest, colour, reach) {
        return Err(EffectReason::DependsOnEffect);
    }
    // These stop every verdict today. The other reasons stop only a pass.
    match today.reason {
        Some(AreaReason::SteepGradient | AreaReason::OtherTextInArea) => Err(EffectReason::NotSure),
        Some(AreaReason::NoTextPixels) => Err(EffectReason::NoLetters),
        _ => Ok(Status::Fail),
    }
}

/// Whether something next to the letters is clearly darker or lighter than both
/// the text and the picture at the last ring, as an outline is that adds contrast.
fn adds_contrast(
    grid: &Grid,
    nearest: &[Option<(usize, usize)>],
    colour: Rgb8,
    last: usize,
) -> bool {
    let at = |distances: RangeInclusive<usize>| {
        (nearest.iter().enumerate())
            .filter(move |(_, near)| near.is_some_and(|(_, far)| distances.contains(&far)))
            .map(|(index, _)| grid.pixels[index])
    };
    let Some(picture) = median(at(last..=last)) else {
        return false;
    };
    let near: Vec<[u8; 3]> = at(1..=NEAR).collect();
    let own = (near.iter())
        .filter(|&&pixel| {
            outside_range(
                brightness(pixel),
                brightness(bytes(colour)),
                brightness(picture),
            )
        })
        .count();
    100.0 * own as f64 > SIGN_PCT * near.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flat::AreaNote;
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

    /// The answer of the check itself: status, reason, note and whether it says
    /// that the text depends on its effect.
    type Shown = (Status, Option<AreaReason>, Option<AreaNote>, bool);
    const SHOWN_PASS: Shown = (Status::Pass, None, Some(AreaNote::EffectNotNeeded), false);
    /// The answers of today, which say what the fill does on its own.
    const FILL_PASSES: Shown = (
        Status::Unverified,
        Some(AreaReason::OutlinedFillPasses),
        None,
        false,
    );
    const FILL_FAILS: Shown = (
        Status::Unverified,
        Some(AreaReason::OutlinedFillFails),
        None,
        false,
    );

    fn shown_with(bytes: &[u8], area: FlatArea, config: &FlatConfig) -> Shown {
        let finding = check_with(bytes, area, config);
        assert!(!finding.failed, "ticked text never fails");
        (
            finding.status,
            finding.reason,
            finding.note,
            finding.depends_on_effect,
        )
    }

    fn shown(bytes: &[u8], area: FlatArea) -> Shown {
        shown_with(bytes, area, &FlatConfig::default())
    }

    #[test]
    fn the_check_passes_text_that_does_not_need_its_effect() {
        // Rings 3 to 5 are 21:1 and the rest are 10.36:1.
        assert_eq!(shown(&with_effect(0, 5, 0x40), ticked()), SHOWN_PASS);
        // The same picture, turned a quarter.
        let upright = with_effect(0, 5, 0x40);
        let turned = draw(|x, y| upright[((SIZE - 1 - x) * SIZE + y) * 4]);
        assert_eq!(shown(&turned, ticked().with_angle(90.0)), SHOWN_PASS);
    }

    #[test]
    fn the_check_does_not_confirm_text_that_needs_its_effect() {
        // 21:1 near and 1.32:1 further out. Between the L and the I, 18 x 29 px of
        // the 124 x 44 box is bare background: over 9% of it fails.
        let expected = (
            Status::Unverified,
            Some(AreaReason::OutlinedFillFails),
            None,
            true,
        );
        assert_eq!(shown(&with_effect(0, 5, 0xe0), ticked()), expected);
    }

    #[test]
    fn the_check_does_not_confirm_what_it_is_not_sure_of() {
        // The halo of 13 px fills every ring at 13.19:1, but most of a box of the
        // whole picture is 2.16:1.
        let bytes = with_effect(0x30, 13, 0xb0);
        let all = FlatArea::new(0, 0, SIZE as u32, SIZE as u32, Rgb8::WHITE).with_outline();
        assert_eq!(shown(&bytes, all), FILL_FAILS);
        // 1.81:1 near and 16.29:1 further out: the glow may fill the letters in.
        // Only the glow is in the box.
        assert_eq!(shown(&with_effect(0xc0, 6, 0x20), ticked()), FILL_FAILS);
    }

    #[test]
    fn the_check_never_fails_text_with_an_effect() {
        // Every ring is 2.16:1, for which `check_effect` gives a fail.
        let bytes = with_effect(0, 0, 0xb0);
        assert_eq!(verdict(&bytes, ticked()), FAIL);
        assert_eq!(shown(&bytes, ticked()), FILL_FAILS);
        // Without the mark it is a fail.
        let plain = check(&bytes, FlatArea::new(28, 68, 124, 44, Rgb8::WHITE));
        assert_eq!(plain.status, Status::Fail);
    }

    #[test]
    fn the_check_passes_only_a_colour_that_the_user_typed_or_confirmed() {
        let bytes = with_effect(0, 5, 0x40);
        let estimated = ticked().with_estimated_colour();
        assert_eq!(shown(&bytes, estimated), FILL_PASSES);
        // One of the page's guesses, which can be the outline.
        let suggested = ticked().with_suggested_colour();
        assert_eq!(shown(&bytes, suggested), FILL_PASSES);
        assert_eq!(
            verdict(&bytes, suggested),
            cannot(EffectReason::ColourNotConfirmed)
        );
    }

    #[test]
    fn a_suggested_colour_changes_nothing_else() {
        let same = |bytes: &[u8], area: FlatArea| {
            let given = check(bytes, area);
            let suggested = check(bytes, area.with_suggested_colour());
            let expected = FlatAreaFinding {
                area: suggested.area,
                ..given
            };
            assert_eq!(suggested, expected);
        };
        let plain = FlatArea::new(28, 68, 124, 44, Rgb8::WHITE);
        for background in [0x40, 0xb0] {
            same(&with_effect(0, 0, background), plain);
        }
        same(&with_effect(0, 5, 0xe0), ticked());
    }

    #[test]
    fn the_check_passes_no_letters_under_24_px() {
        // Bars with a black outline on #404040: 21:1 and 10.36:1.
        for (height, expected) in [(24, SHOWN_PASS), (23, FILL_PASSES)] {
            let (mut bytes, area) = bars(height);
            for value in &mut bytes {
                if *value == 0xe0 {
                    *value = 0x40;
                }
            }
            assert_eq!(shown(&bytes, area), expected, "{height}");
        }
    }

    #[test]
    fn the_check_passes_no_colour_that_covers_too_much_of_the_box() {
        // The letters cover more than 10% and less than 40% of the box.
        let bytes = with_effect(0, 5, 0x40);
        let config = FlatConfig {
            max_text_share: 0.1,
            ..FlatConfig::default()
        };
        assert_eq!(shown_with(&bytes, ticked(), &config), FILL_PASSES);
    }

    #[test]
    fn marking_text_changes_no_number() {
        for bytes in [
            with_effect(0x30, 6, 0xb0),
            with_effect(0x30, 0, 0xb0),
            with_effect(0, 5, 0x40),
        ] {
            let plain = check(&bytes, FlatArea::new(28, 68, 124, 44, Rgb8::WHITE));
            let ticked = check(&bytes, ticked());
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

    // Option C, "Text with an outline, shadow or glow" in docs/DETECTOR-EVAL.md.
    // The letters are 40 high, so rings 3 to 13 are judged.

    type Verdict = (Status, Option<EffectReason>);
    const PASS: Verdict = (Status::Pass, None);
    const FAIL: Verdict = (Status::Fail, None);

    fn cannot(reason: EffectReason) -> Verdict {
        (Status::Unverified, Some(reason))
    }

    fn verdict_with(
        bytes: &[u8],
        (width, height): (usize, usize),
        area: FlatArea,
        config: &FlatConfig,
        smallest: u32,
    ) -> Verdict {
        let frame = Frame::new(width as u32, height as u32, bytes).expect("frame");
        let checked = check_effect(&frame, &area, config, smallest).expect("check");
        (checked.status, checked.reason)
    }

    fn verdict(bytes: &[u8], area: FlatArea) -> Verdict {
        verdict_with(bytes, (SIZE, SIZE), area, &FlatConfig::default(), 24)
    }

    #[test]
    fn a_fill_that_passes_in_every_ring_is_a_pass() {
        // Rings 3 to 5 are 21:1 and the rest are 10.36:1.
        assert_eq!(verdict(&with_effect(0, 5, 0x40), ticked()), PASS);
        // Without an effect every ring is 10.36:1.
        assert_eq!(verdict(&with_effect(0, 0, 0x40), ticked()), PASS);
    }

    #[test]
    fn a_fill_that_fails_in_every_ring_is_a_fail() {
        // Without an effect every ring is 2.16:1.
        assert_eq!(verdict(&with_effect(0, 0, 0xb0), ticked()), FAIL);
        // The glow is 1.81:1. White cannot be exceeded in brightness, and #c0c0c0 is
        // between white and #b0b0b0, so it adds nothing.
        assert_eq!(verdict(&with_effect(0xc0, 6, 0xb0), ticked()), FAIL);
    }

    #[test]
    fn a_fill_that_only_its_effect_rescues_is_neither() {
        let rescued = cannot(EffectReason::DependsOnEffect);
        // 13.19:1 near and 2.16:1 further out; 21:1 near and 1.32:1 further out.
        assert_eq!(verdict(&with_effect(0x30, 6, 0xb0), ticked()), rescued);
        assert_eq!(verdict(&with_effect(0, 5, 0xe0), ticked()), rescued);
        // Outlines of 1 and 2 px lie before the first ring, so every ring is
        // 1.32:1, but black next to the letters adds contrast.
        assert_eq!(verdict(&with_effect(0, 1, 0xe0), ticked()), rescued);
        assert_eq!(verdict(&with_effect(0, 2, 0xe0), ticked()), rescued);
    }

    #[test]
    fn an_effect_close_to_the_fill_is_neither() {
        // 1.81:1 near and 16.29:1 further out.
        let expected = cannot(EffectReason::EffectNearTextColour);
        assert_eq!(verdict(&with_effect(0xc0, 6, 0x20), ticked()), expected);
    }

    #[test]
    fn an_outline_that_contrasts_with_the_background_is_never_a_fail() {
        // #707070 is 4.24:1 on black and 4.34:1 on #f0f0f0, so every ring fails,
        // but black is darker than both.
        let bytes = draw(|x, y| match away(letter, x, y, 5) {
            0 => 0x70,
            1..=5 => 0,
            _ => 0xf0,
        });
        let area = FlatArea {
            colour: Rgb8::new(0x70, 0x70, 0x70),
            ..ticked()
        };
        assert_eq!(verdict(&bytes, area), cannot(EffectReason::DependsOnEffect));
    }

    /// White letters on `background`, but for one ring at distance `far`.
    fn one_ring(far: usize, ring: u8, background: u8) -> Vec<u8> {
        draw(|x, y| match away(letter, x, y, 14) {
            0 => WHITE,
            d if d == far => ring,
            _ => background,
        })
    }

    #[test]
    fn one_ring_is_enough_to_stop_a_verdict() {
        // White on #e0e0e0 is 1.32:1 and on black 21:1.
        for far in [4, 8, 13] {
            let bytes = one_ring(far, 0xe0, 0x40);
            assert_eq!(verdict(&bytes, ticked()).0, Status::Unverified, "{far}");
            let bytes = one_ring(far, 0, 0xb0);
            let expected = cannot(EffectReason::EffectNearTextColour);
            assert_eq!(verdict(&bytes, ticked()), expected, "{far}");
        }
        // Ring 14 is past the search distance.
        assert_eq!(verdict(&one_ring(14, 0xe0, 0x40), ticked()), PASS);
        assert_eq!(verdict(&one_ring(14, 0, 0xb0), ticked()), FAIL);
    }

    #[test]
    fn a_pass_also_needs_the_whole_area_to_pass() {
        // The halo of 13 px fills every ring at 13.19:1. The picture beyond it is
        // 2.16:1, and most of a box of the whole picture is that.
        let bytes = with_effect(0x30, 13, 0xb0);
        assert_eq!(verdict(&bytes, ticked()), PASS);
        let all = FlatArea::new(0, 0, SIZE as u32, SIZE as u32, Rgb8::WHITE).with_outline();
        assert_eq!(verdict(&bytes, all), cannot(EffectReason::NotSure));
    }

    #[test]
    fn verdicts_use_the_ratio_that_the_check_requires() {
        // White on #808080 is 3.95:1.
        let bytes = with_effect(0, 0, 0x80);
        assert_eq!(verdict(&bytes, ticked()), FAIL);
        let large = FlatConfig::large_text();
        let answer = verdict_with(&bytes, (SIZE, SIZE), ticked(), &large, 24);
        assert_eq!(answer, PASS);
    }

    #[test]
    fn verdicts_need_letters_of_the_smallest_height() {
        for (bytes, expected) in [
            (with_effect(0, 5, 0x40), PASS),
            (with_effect(0, 0, 0xb0), FAIL),
        ] {
            let at = |smallest| {
                let config = FlatConfig::default();
                verdict_with(&bytes, (SIZE, SIZE), ticked(), &config, smallest)
            };
            assert_eq!(at(40), expected);
            assert_eq!(at(41), cannot(EffectReason::LettersTooSmall));
        }
    }

    #[test]
    fn an_estimated_colour_never_gets_a_verdict() {
        for bytes in [with_effect(0, 5, 0x40), with_effect(0, 0, 0xb0)] {
            assert_eq!(
                verdict(&bytes, ticked().with_estimated_colour()),
                cannot(EffectReason::ColourNotConfirmed)
            );
            let plain = FlatArea::new(28, 68, 124, 44, Rgb8::WHITE);
            assert_eq!(verdict(&bytes, plain), cannot(EffectReason::NotAsked));
        }
    }

    #[test]
    fn the_text_colour_outside_the_letters_counts_as_failing_background() {
        // Single white pixels are no letters. They are 8 px above the box's text,
        // outside the box, and over 5% of ring 8. White on white is 1:1.
        let bytes = draw(|x, y| {
            if letter(x, y) || specks(x, y) {
                WHITE
            } else {
                0
            }
        });
        let expected = cannot(EffectReason::DependsOnEffect);
        assert_eq!(verdict(&bytes, ticked()), expected);
    }

    #[test]
    fn a_letter_that_the_box_cuts_is_still_a_whole_letter() {
        // The box starts 8 px below the top of the letters.
        let area = FlatArea::new(28, 78, 124, 44, Rgb8::WHITE).with_outline();
        for (background, expected) in [(0x40, PASS), (0xb0, FAIL)] {
            let bytes = with_effect(0, 0, background);
            let config = FlatConfig::default();
            let answer = verdict_with(&bytes, (SIZE, SIZE), area, &config, 40);
            assert_eq!(answer, expected);
        }
    }

    #[test]
    fn the_window_reaches_as_far_as_asked_on_every_side() {
        let bytes = draw(|_, _| 0);
        let frame = Frame::new(SIZE as u32, SIZE as u32, &bytes).expect("frame");
        let at = |x, y, width, height| {
            let area = FlatArea::new(x, y, width, height, Rgb8::WHITE).bounds();
            let (grid, inside) = around(&frame, area, 7);
            (grid.width, grid.height, inside)
        };
        // 7 more on both sides: 50 + 14 and 20 + 14. The edges are inclusive, so
        // the area is columns 7 to 56 and rows 7 to 26.
        let inside = Bounds {
            left: 7,
            right: 56,
            top: 7,
            bottom: 26,
        };
        assert_eq!(at(30, 40, 50, 20), (64, 34, inside));
        // It stops at the sides of the picture, here on all four.
        let inside = Bounds {
            left: 4,
            right: 175,
            top: 3,
            bottom: 176,
        };
        assert_eq!(at(4, 3, 172, 174), (SIZE, SIZE, inside));
    }

    #[test]
    fn letters_that_reach_past_the_last_ring_are_cut_there() {
        // The box is columns 28 to 120 and rows 40 to 95. The finder looks 56 / 4
        // = 14 px further, to column 134 and row 109, and sees letters 40 high.
        // The rings are 13 px, so the window ends at column 133 and row 108. The
        // stem of the T is in the column and the row just past both.
        assert!(letter(134, 108) && letter(133, 109));
        let area = FlatArea::new(28, 40, 93, 56, Rgb8::WHITE).with_outline();
        for (background, expected) in [(0x40, PASS), (0xb0, FAIL)] {
            let bytes = with_effect(0, 0, background);
            assert_eq!(verdict(&bytes, area), expected);
        }
    }

    #[test]
    fn the_blurred_edge_of_the_letters_is_not_judged() {
        // White is 3.19:1 on #909090, which is 1.05 / (0.2789 + 0.05), but only
        // in rings 1 and 2. Rings 3 to 13 are 10.36:1.
        assert_eq!(verdict(&with_effect(0x90, 2, 0x40), ticked()), PASS);
        // At 3 px it fills the first ring that is judged.
        let expected = cannot(EffectReason::EffectNearTextColour);
        assert_eq!(verdict(&with_effect(0x90, 3, 0x40), ticked()), expected);
    }

    #[test]
    fn letters_next_to_the_box_are_not_its_text() {
        // Bars 4 wide and 40 high end at row 109, and the box starts at row 112.
        // The finder looks 66 / 4 = 16 px further, so it sees their last 14 rows,
        // 96 to 109. White is 2.16:1 in every ring, but the box has no text.
        let bytes = draw(|x, y| {
            let bar = (30..154).contains(&x) && x % 30 < 4 && (70..110).contains(&y);
            if bar { WHITE } else { 0xb0 }
        });
        let area = FlatArea::new(28, 112, 128, 66, Rgb8::WHITE).with_outline();
        let at = |smallest| {
            let config = FlatConfig::default();
            verdict_with(&bytes, (SIZE, SIZE), area, &config, smallest)
        };
        assert_eq!(at(14), cannot(EffectReason::NoLetters));
        // The 14 rows were seen as letters, so the answer above is for the box.
        assert_eq!(at(15), cannot(EffectReason::LettersTooSmall));
    }

    #[test]
    fn a_picture_that_ends_before_the_last_ring_gives_no_verdict() {
        // Five bars 4 wide, 40 high and 20 apart, 2 px from every side of an image
        // of 88x44. No pixel is more than 8 px from a bar, and ring 13 is needed.
        for background in [0, 0xb0] {
            let bytes: Vec<u8> = (0..88 * 44)
                .flat_map(|index| {
                    let (x, y) = (index % 88, index / 88);
                    let bar = (2..42).contains(&y) && (2..6).contains(&(x % 20));
                    let v = if bar { WHITE } else { background };
                    [v, v, v, 255]
                })
                .collect();
            let area = FlatArea::new(0, 0, 88, 44, Rgb8::WHITE).with_outline();
            let answer = verdict_with(&bytes, (88, 44), area, &FlatConfig::default(), 24);
            assert_eq!(answer, cannot(EffectReason::NotEnoughPicture));
        }
    }

    #[test]
    fn a_pass_needs_clear_letters() {
        // Text whose colour changes from 255 to 177: not one colour.
        let fading = draw(|x, y| {
            if letter(x, y) {
                255 - 2 * (y - 70) as u8
            } else {
                0
            }
        });
        // A white patch 40 px square, far thicker than the strokes of 8 px.
        let patch = draw(|x, y| {
            let patch = (60..100).contains(&x) && (70..110).contains(&y);
            if letter(x, y) || patch { WHITE } else { 0 }
        });
        for bytes in [fading, patch] {
            assert_eq!(verdict(&bytes, ticked()).0, Status::Unverified);
        }
    }

    #[test]
    fn too_much_text_stops_a_pass_and_not_a_fail() {
        let config = FlatConfig {
            max_text_share: 0.1,
            ..FlatConfig::default()
        };
        let at = |bytes: &[u8]| verdict_with(bytes, (SIZE, SIZE), ticked(), &config, 24);
        assert_eq!(at(&with_effect(0, 0, 0x40)), cannot(EffectReason::NotSure));
        assert_eq!(at(&with_effect(0, 0, 0xb0)), FAIL);
    }

    #[test]
    fn two_lines_in_one_box_get_no_verdict() {
        // The second line starts 20 px under the first, past ring 13. Every ring is
        // 21:1 on black, and 2.16:1 on #b0b0b0.
        for (second, background) in [(0xb4, 0), (0x60, 0xb0)] {
            let bytes = draw(|x, y| {
                if letter(x, y) {
                    WHITE
                } else if y >= 60 && letter(x, y - 60) {
                    second
                } else {
                    background
                }
            });
            let both = FlatArea::new(28, 68, 124, 104, Rgb8::WHITE).with_outline();
            assert_eq!(verdict(&bytes, both), cannot(EffectReason::NotSure));
        }
    }

    #[test]
    fn steep_text_is_never_a_fail() {
        // Four levels a row, 96 to 252, on black, as in the test of steep text in
        // `flat.rs`. The colour given is the darkest, #606060, which is
        // (0.1170 + 0.05) / 0.05 = 3.34:1 in every ring.
        let bytes = draw(|x, y| {
            if letter(x, y) {
                (96 + 4 * (y - 70)) as u8
            } else {
                0
            }
        });
        let area = FlatArea {
            colour: Rgb8::new(0x60, 0x60, 0x60),
            ..ticked()
        };
        let plain = FlatArea {
            outlined: false,
            ..area
        };
        assert_eq!(check(&bytes, plain).reason, Some(AreaReason::SteepGradient));
        assert_eq!(verdict(&bytes, area), cannot(EffectReason::NotSure));
    }

    #[test]
    fn a_turned_area_gets_the_same_verdict() {
        for (width, background, expected) in [
            (5, 0x40, PASS),
            (0, 0xb0, FAIL),
            (5, 0xe0, cannot(EffectReason::DependsOnEffect)),
        ] {
            let upright = with_effect(0, width, background);
            let bytes = draw(|x, y| upright[((SIZE - 1 - x) * SIZE + y) * 4]);
            assert_eq!(verdict(&bytes, ticked().with_angle(90.0)), expected);
        }
    }

    /// A bar 4 wide and 10 high with 3 rings round it, which hold
    /// 6 x (4 + 10 + 6) = 120 pixels, `own` of them in the grey `effect`.
    fn sign(own: usize, effect: u8) -> bool {
        let bar = |x: usize, y: usize| (8..12).contains(&x) && (8..18).contains(&y);
        let mut left = own;
        let bytes: Vec<u8> = (0..20 * 26)
            .flat_map(|index| {
                let (x, y) = (index % 20, index / 20);
                let far = away(bar, x, y, 3);
                let v = if far == 0 {
                    WHITE
                } else if far <= 3 && left > 0 {
                    left -= 1;
                    effect
                } else {
                    0xb0
                };
                [v, v, v, 255]
            })
            .collect();
        let frame = Frame::new(20, 26, &bytes).expect("frame");
        let area = FlatArea::new(0, 0, 20, 26, Rgb8::WHITE);
        let grid = Grid::new(&frame, area.bounds());
        let text: Vec<bool> = (0..20 * 26).map(|i| bar(i % 20, i / 20)).collect();
        adds_contrast(&grid, &grid.nearest(&text), Rgb8::WHITE, 6)
    }

    #[test]
    fn an_effect_shows_when_over_5_percent_of_the_nearest_pixels_add_contrast() {
        // 6 of 120 is 5%.
        assert!(!sign(6, 0));
        assert!(sign(7, 0));
        // Ring 6 is #b0, 176. More than 40 under it is under 136.
        assert!(!sign(120, 137));
        assert!(sign(120, 135));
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
