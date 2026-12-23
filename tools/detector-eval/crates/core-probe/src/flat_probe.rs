//! What a check used, pixel by pixel, for `docs/SURE-VERDICT-COUNT.md`.
//!
//! [`look`] takes the same way through the private functions as [`check_area`]
//! and stops when its numbers are not those of the real check.

use super::*;
use crate::text_finder::probe::{self, Neighbour, Part};

/// How the area was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Route {
    /// The text found in the image.
    Found,
    /// Followed from the given colour.
    Followed,
    /// Every pixel of one colour.
    OneColour,
    /// The gradient that was typed.
    Gradient,
}

/// One measured background pixel and the colour it was compared with.
#[derive(Debug, Clone, Copy)]
pub struct Compared {
    pub x: u32,
    pub y: u32,
    pub background: Rgb8,
    pub with: Rgb8,
}

/// What a check saw. Shares are 0 to 1, failing shares are percentages.
#[derive(Debug, Clone)]
pub struct Look {
    pub route: Route,
    pub compared: Vec<Compared>,
    /// The pixels taken as text.
    pub text: Vec<Rgb8>,
    /// The finder found the text in the image alone.
    pub separated: bool,
    /// It dropped a shape as "not a letter".
    pub rejected: bool,
    /// It kept one line and took all else that stands out as background.
    pub one_line_kept: bool,
    /// The text it found has pixels of the area's colour.
    pub holds: bool,
    pub tallest: usize,
    pub strips: [f64; 2],
    pub parts: Vec<Part>,
    pub neighbour: Neighbour,
    pub looks_outlined: bool,
}

/// The text of one colour and the measured pixels, as the check has them.
type Measured = (Route, Vec<Pixel>);

/// Look at one area again. `finding` is the real answer for it.
///
/// # Panics
///
/// When the measured pixels do not give the numbers of `finding`.
pub fn look(
    frame: &Frame,
    area: &FlatArea,
    config: &FlatConfig,
    finding: &FlatAreaFinding,
    memory: &mut AreaMemory,
) -> Look {
    let mask = AreaMask::new(frame.width(), frame.height(), area.bounds());
    let one_colour = classify_area(
        frame,
        area,
        &mask,
        config.text_tolerance,
        config.edge_radius,
    );
    let finder = finder_for(frame, area, config);
    let (route, pixels) = match area.gradient {
        Some(gradient) => (
            Route::Gradient,
            (finder.with_gradient(gradient, memory))
                .map(|text| pixels_of(&on_area(text.found, &mask)))
                .unwrap_or_default(),
        ),
        None if area.estimated => estimated(frame, area, &mask, &finder, &one_colour, config, memory),
        None => typed(frame, area, &mask, &finder, &one_colour, config, memory),
    };
    let mut text = Vec::new();
    let mut compared = Vec::new();
    for ((x, y), &pixel) in mask.pixels().zip(&pixels) {
        match pixel {
            Pixel::Text => text.push(opaque_pixel(frame, x, y)),
            Pixel::Edge => {}
            Pixel::Background(with) => compared.push(Compared {
                x,
                y,
                background: opaque_pixel(frame, x, y),
                with,
            }),
        }
    }
    let failing = failing_pct(&compared, config.threshold, |pixel| pixel.with);
    assert!(
        (failing - finding.failing_pct).abs() < 1e-9
            && text.len() == finding.text_pixel_count
            && compared.len() == finding.background_pixel_count,
        "the probe measured something else: {failing} for {finding:?}"
    );

    let seen = probe::seen(&finder, memory);
    let holds_colour = seen.text.as_ref().is_some_and(|text| {
        (probe::in_area(&finder, text).iter().zip(&one_colour))
            .any(|(&is_text, &pixel)| is_text && pixel == Pixel::Text)
    });
    let separated = seen.text.is_some();
    let on_grid = seen
        .text
        .unwrap_or_else(|| probe::text_of(&finder, area.colour));
    let parts = probe::parts(&finder, &on_grid);
    Look {
        route,
        compared,
        text,
        separated,
        rejected: seen.rejected,
        one_line_kept: seen.one_line_kept,
        holds: holds_colour,
        tallest: probe::tallest(&finder, &on_grid),
        strips: probe::empty_strips(&finder, &on_grid),
        neighbour: probe::neighbour(&parts),
        parts,
        looks_outlined: probe::looks_outlined(&finder, area.colour, memory),
    }
}

/// The failing share when each pixel is compared with the colour `with` gives.
pub fn failing_pct(
    compared: &[Compared],
    threshold: f64,
    with: impl Fn(&Compared) -> Rgb8,
) -> f64 {
    let failing = (compared.iter())
        .filter(|pixel| {
            classify(contrast_ratio(with(pixel), pixel.background), threshold) != Severity::Pass
        })
        .count();
    100.0 * failing as f64 / compared.len().max(1) as f64
}

/// As in [`measure_found`].
fn pixels_of(found: &FoundText) -> Vec<Pixel> {
    (found.text.iter().zip(&found.compare_with))
        .map(|(&is_text, &compare_with)| match compare_with {
            _ if is_text => Pixel::Text,
            Some(colour) => Pixel::Background(colour),
            None => Pixel::Edge,
        })
        .collect()
}

/// As in [`check_area`], for a given colour.
fn typed(
    frame: &Frame,
    area: &FlatArea,
    mask: &AreaMask,
    finder: &TextFinder,
    one_colour: &[Pixel],
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Measured {
    let used = |found: &FoundText| {
        !found.rejected && holds(found, one_colour) && adds_text(found, one_colour)
    };
    let found = (finder.in_image(None, memory).ok())
        .map(|found| (Route::Found, on_area(found, mask)))
        .filter(|(_, found)| used(found))
        .or_else(|| {
            (finder.starting_from(area.colour).ok())
                .map(|found| (Route::Followed, on_area(found, mask)))
                .filter(|(_, found)| used(found))
        })
        .filter(|(_, found)| measure_found(frame, mask, area, found, config).is_some());
    match found {
        Some((route, found)) => (route, pixels_of(&found)),
        None => (Route::OneColour, one_colour.to_vec()),
    }
}

/// As in [`check_estimated`].
fn estimated(
    frame: &Frame,
    area: &FlatArea,
    mask: &AreaMask,
    finder: &TextFinder,
    one_colour: &[Pixel],
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Measured {
    let found = (finder.in_image(Some(area.colour), memory).ok())
        .map(|found| on_area(found, mask))
        .filter(|found| holds(found, one_colour))
        .filter(|found| {
            measure_found(frame, mask, area, found, config)
                .is_some_and(|checked| trust(found, &checked, config) != Trust::NotSeparated)
        });
    match found {
        Some(found) => (Route::Found, pixels_of(&found)),
        None => (Route::OneColour, one_colour.to_vec()),
    }
}

/// Whether an empty row lies between the two lines of an area, when it has two.
pub fn empty_band(
    frame: &Frame,
    area: &FlatArea,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Option<bool> {
    probe::empty_band(&finder_for(frame, area, config), memory)
}
