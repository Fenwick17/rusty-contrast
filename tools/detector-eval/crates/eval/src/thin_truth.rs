//! Thin text against its clean background (`docs/THIN-TRUTH-CHECK.md`). Read-only.
//!
//! Each lettered picture has a clean photo without the text. The text coverage
//! of a pixel is worked out from the two pictures, so the true background and its
//! contrast do not come from the app. The app's numbers are put next to them.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use contrasty_core::report::AreaBox;
use contrasty_core::{
    AreaMemory, BAND_FAIL, BAND_SEVERE, CLASS_BACKGROUND, CLASS_TEXT, FlatArea, FlatConfig, Frame,
    Rgb8, TextColourConfidence, analyse_flat, contrast_ratio, estimate_area_colour, hex_colour,
};
use serde::Serialize;

use crate::background_audit::write;
use crate::colour_estimate::box_pixels;
use crate::confirm_limit::{load_areas, load_rgba};

/// Coverage below this is no text.
const MIN_COVERAGE: f64 = 0.1;
/// True background is more than this far (Chebyshev) from any text.
const EDGE: u32 = 2;
/// Text this far outside a box still makes edges inside it.
const WINDOW: u32 = 8;
/// Pixels this close to a box are not used to see whether two pictures line up.
const MARGIN: u32 = 24;
const MAX_SHIFT: i32 = 64;
/// Every shift is tried on one pixel in this many, each way; the best ones on all.
const STEP: usize = 5;
const THRESHOLDS: [f64; 2] = [4.5, 3.0];

/// Label, picture, clean photo, areas file, text colour.
const IMAGES: [(&str, &str, &str, &str, Rgb8); 3] = [
    (
        "T1",
        "thin-text.jpg",
        "thin-text-base.jpg",
        "thin-text.jpg.areas.json",
        Rgb8::new(255, 255, 255),
    ),
    (
        "T2",
        "thin-text-2.jpg",
        "thin-text-2-3-base.jpg",
        "thin-text-2.jpg.areas.json",
        Rgb8::new(0, 0, 0),
    ),
    (
        "T3",
        "thin-text-3.jpg",
        "thin-text-2-3-base.jpg",
        "thin-text-3.hand-boxes.areas.json",
        Rgb8::new(0, 0, 0),
    ),
];

struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Picture {
    fn at(&self, x: u32, y: u32) -> Rgb8 {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        Rgb8::new(self.rgba[i], self.rgba[i + 1], self.rgba[i + 2])
    }
}

fn channels(c: Rgb8) -> [f64; 3] {
    [f64::from(c.r), f64::from(c.g), f64::from(c.b)]
}

/// How much of a pixel the text covers, 0 to 1: (clean - final) / (clean - text),
/// with the three channels joined by least squares. A clean pixel that already has the
/// text's colour cannot show any text, so it is 0.
fn coverage(clean: Rgb8, last: Rgb8, text: Rgb8) -> f64 {
    let (clean, last, text) = (channels(clean), channels(last), channels(text));
    let (mut change, mut whole) = (0.0, 0.0);
    for i in 0..3 {
        change += (clean[i] - last[i]) * (clean[i] - text[i]);
        whole += (clean[i] - text[i]).powi(2);
    }
    if whole == 0.0 {
        0.0
    } else {
        (change / whole).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Truth {
    Letter,
    Edge,
    Background,
}

/// What each pixel of the box really is, row by row.
fn truth_map(clean: &Picture, last: &Picture, area: AreaBox, text: Rgb8) -> Vec<Truth> {
    let is_letter = |x, y| coverage(clean.at(x, y), last.at(x, y), text) >= MIN_COVERAGE;
    let window = grow(area, WINDOW, last);
    let letters: Vec<(u32, u32)> = pixels_of(window)
        .filter(|&(x, y)| is_letter(x, y))
        .collect();
    let mut map = vec![Truth::Background; area.width as usize * area.height as usize];
    let mut set = |x: u32, y: u32, truth| {
        if contains(area, x, y) {
            map[((y - area.y) * area.width + x - area.x) as usize] = truth;
        }
    };
    for &(x, y) in &letters {
        for near_y in y.saturating_sub(EDGE)..=y + EDGE {
            for near_x in x.saturating_sub(EDGE)..=x + EDGE {
                set(near_x, near_y, Truth::Edge);
            }
        }
    }
    for &(x, y) in &letters {
        set(x, y, Truth::Letter);
    }
    map
}

fn contains(a: AreaBox, x: u32, y: u32) -> bool {
    x >= a.x && x < a.x + a.width && y >= a.y && y < a.y + a.height
}

fn pixels_of(a: AreaBox) -> impl Iterator<Item = (u32, u32)> {
    (a.y..a.y + a.height).flat_map(move |y| (a.x..a.x + a.width).map(move |x| (x, y)))
}

/// The box with `by` pixels more on every side, inside the picture.
fn grow(a: AreaBox, by: u32, picture: &Picture) -> AreaBox {
    let (x, y) = (a.x.saturating_sub(by), a.y.saturating_sub(by));
    AreaBox {
        x,
        y,
        width: (a.x + a.width + by).min(picture.width) - x,
        height: (a.y + a.height + by).min(picture.height) - y,
        angle: 0.0,
    }
}

/// Mean absolute difference of a channel, over every `step`th pixel each way
/// outside `skip`, with the clean photo moved by `(dx, dy)`.
fn difference(
    clean: &Picture,
    last: &Picture,
    skip: &[AreaBox],
    (dx, dy): (i32, i32),
    step: usize,
) -> f64 {
    let (mut sum, mut count) = (0u64, 0u64);
    for y in (0..last.height).step_by(step) {
        for x in (0..last.width).step_by(step) {
            let from = (x.checked_add_signed(-dx), y.checked_add_signed(-dy));
            let (Some(fx), Some(fy)) = from else { continue };
            if fx >= clean.width || fy >= clean.height || skip.iter().any(|&a| contains(a, x, y)) {
                continue;
            }
            let (a, b) = (clean.at(fx, fy), last.at(x, y));
            sum += u64::from(a.r.abs_diff(b.r))
                + u64::from(a.g.abs_diff(b.g))
                + u64::from(a.b.abs_diff(b.b));
            count += 3;
        }
    }
    sum as f64 / count.max(1) as f64
}

/// The whole-pixel shift of the clean photo that fits best, and its difference.
fn best_shift(clean: &Picture, last: &Picture, skip: &[AreaBox], reach: i32) -> ((i32, i32), f64) {
    let mut shifts: Vec<((i32, i32), f64)> = (-reach..=reach)
        .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
        .map(|shift| (shift, difference(clean, last, skip, shift, STEP)))
        .collect();
    shifts.sort_by(|a, b| a.1.total_cmp(&b.1));
    (shifts.iter().take(9))
        .map(|&(shift, _)| (shift, difference(clean, last, skip, shift, 1)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("there is at least one shift")
}

#[derive(Debug, Serialize)]
struct LineUp {
    unshifted: f64,
    shift: (i32, i32),
    difference: f64,
    /// Whether the truth was worked out.
    used: bool,
}

#[derive(Debug, Clone, Serialize)]
struct Numbers {
    typical: f64,
    worst: f64,
    failing_pct: f64,
    verdict: &'static str,
}

#[derive(Debug, Serialize)]
struct TrueLine {
    threshold: f64,
    numbers: Numbers,
}

/// What the pixels the app counted as failing background really are.
#[derive(Debug, Default, Serialize)]
struct Failing {
    letter: usize,
    edge: usize,
    background: usize,
    /// True background that passes against the true colour on the clean photo.
    background_that_passes: usize,
}

#[derive(Debug, Serialize)]
struct AppLine {
    colour: &'static str,
    threshold: f64,
    numbers: Numbers,
    reason: Option<String>,
    followed: bool,
    text: usize,
    background: usize,
    failing: Option<Failing>,
    /// App background that is a letter, an edge, true background.
    background_is: Option<[usize; 3]>,
    /// True background the app left out, as text and as edge.
    left_out: Option<[usize; 2]>,
}

#[derive(Debug, Serialize)]
struct Estimate {
    colour: Option<String>,
    confidence: &'static str,
    suggestions: Vec<String>,
    /// Place of the true colour among the 5-bit colours of the box, by size.
    place: usize,
    share_pct: f64,
}

#[derive(Debug, Serialize)]
struct Line {
    image: &'static str,
    line: usize,
    area: [u32; 4],
    letters_pct: Option<f64>,
    edges_pct: Option<f64>,
    true_background: Option<usize>,
    /// In the true background: the mean and largest difference between the pictures.
    noise: Option<(f64, u8)>,
    /// Clean pixels in the box within 12 of the text colour, which hide coverage.
    same_as_text: Option<usize>,
    truth: Vec<TrueLine>,
    estimate: Estimate,
    app: Vec<AppLine>,
}

#[derive(Debug, Serialize)]
struct ImageResult {
    image: &'static str,
    line_up: LineUp,
    lines: Vec<Line>,
}

/// Typical, worst and failing share of some ratios, worked out apart from the core.
fn numbers(mut ratios: Vec<f64>, threshold: f64) -> Result<Numbers> {
    ensure!(!ratios.is_empty(), "no true background");
    ratios.sort_by(f64::total_cmp);
    let failing = ratios.iter().filter(|&&ratio| ratio < threshold).count();
    let failing_pct = 100.0 * failing as f64 / ratios.len() as f64;
    Ok(Numbers {
        typical: ratios[(ratios.len() - 1) / 2],
        worst: ratios[0],
        failing_pct,
        verdict: if failing_pct > 5.0 { "fail" } else { "pass" },
    })
}

fn place(frame: &Frame, area: AreaBox, truth: Rgb8) -> (usize, f64) {
    let bucket = |[r, g, b]: [u8; 3]| [r >> 3, g >> 3, b >> 3];
    let pixels = box_pixels(frame, area);
    let mut counts = std::collections::BTreeMap::new();
    for &pixel in &pixels {
        *counts.entry(bucket(pixel)).or_insert(0usize) += 1;
    }
    let own = (counts.get(&bucket([truth.r, truth.g, truth.b])))
        .copied()
        .unwrap_or(0);
    let larger = counts.values().filter(|&&count| count > own).count();
    (larger + 1, 100.0 * own as f64 / pixels.len() as f64)
}

fn estimate(frame: &Frame, area: AreaBox, truth: Rgb8) -> Result<(Estimate, Option<Rgb8>)> {
    let found = estimate_area_colour(frame, area, &mut AreaMemory::default())?;
    let (place, share_pct) = place(frame, area, truth);
    // The page only fills in a High answer.
    let used = found
        .colour
        .filter(|_| found.confidence == TextColourConfidence::High);
    Ok((
        Estimate {
            colour: found.colour.map(hex_colour),
            confidence: found.confidence.label(),
            suggestions: (found.candidates.iter())
                .map(|c| hex_colour(c.colour))
                .collect(),
            place,
            share_pct,
        },
        used,
    ))
}

fn check(
    frame: &Frame,
    area: FlatArea,
    config: &FlatConfig,
    colour: &'static str,
    truth: Option<(&[Truth], &[f64])>,
) -> Result<AppLine> {
    let result = analyse_flat(frame, &[area], config)?;
    let f = &result.areas[0].finding;
    let bounds = AreaBox {
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height,
        angle: 0.0,
    };
    let (mut failing, mut is, mut left_out) = (Failing::default(), [0; 3], [0; 2]);
    if let Some((map, ratios)) = truth {
        for (((x, y), &truth), &ratio) in pixels_of(bounds).zip(map).zip(ratios) {
            let i = y as usize * frame.width() as usize + x as usize;
            let class = result.classification_map[i];
            if class != CLASS_BACKGROUND {
                if truth == Truth::Background {
                    left_out[usize::from(class != CLASS_TEXT)] += 1;
                }
                continue;
            }
            let fails = matches!(result.band_map[i], BAND_FAIL | BAND_SEVERE);
            is[truth as usize] += 1;
            match truth {
                _ if !fails => {}
                Truth::Letter => failing.letter += 1,
                Truth::Edge => failing.edge += 1,
                Truth::Background => {
                    failing.background += 1;
                    failing.background_that_passes += usize::from(ratio >= config.threshold);
                }
            }
        }
    }
    let known = truth.is_some();
    Ok(AppLine {
        colour,
        threshold: config.threshold,
        numbers: Numbers {
            typical: f.median_ratio,
            worst: f.worst_ratio,
            failing_pct: f.failing_pct,
            verdict: f.status.label(),
        },
        reason: f.reason.map(|reason| format!("{reason:?}")),
        // The one-colour route counts exactly the pixels of the typed colour as text.
        followed: f.text_pixel_count
            != pixels_of(bounds)
                .filter(|&(x, y)| close(frame, x, y, area.colour, config.text_tolerance))
                .count(),
        text: f.text_pixel_count,
        background: f.background_pixel_count,
        failing: known.then_some(failing),
        background_is: known.then_some(is),
        left_out: known.then_some(left_out),
    })
}

fn close(frame: &Frame, x: u32, y: u32, colour: Rgb8, tolerance: u8) -> bool {
    frame.pixel(x, y).is_some_and(|p| {
        p.r.abs_diff(colour.r) <= tolerance
            && p.g.abs_diff(colour.g) <= tolerance
            && p.b.abs_diff(colour.b) <= tolerance
    })
}

fn check_line(
    image: &'static str,
    line: usize,
    last: &Picture,
    clean: Option<&Picture>,
    (area, text, config): (AreaBox, Rgb8, &FlatConfig),
) -> Result<Line> {
    let frame = Frame::new(last.width, last.height, &last.rgba)?;
    let map = clean.map(|clean| truth_map(clean, last, area, text));
    let ratios: Vec<f64> = clean.map_or_else(Vec::new, |clean| {
        pixels_of(area)
            .map(|(x, y)| contrast_ratio(text, clean.at(x, y)))
            .collect()
    });
    let truth = map.as_deref().map(|map| (map, ratios.as_slice()));
    let of_background: Vec<f64> = truth.map_or_else(Vec::new, |(map, ratios)| {
        (map.iter().zip(ratios))
            .filter(|&(&t, _)| t == Truth::Background)
            .map(|(_, &ratio)| ratio)
            .collect()
    });
    let share = |kind| {
        map.as_ref()
            .map(|map| 100.0 * map.iter().filter(|&&t| t == kind).count() as f64 / map.len() as f64)
    };
    let noise = clean.zip(map.as_ref()).map(|(clean, map)| {
        let off: Vec<u8> = (pixels_of(area).zip(map))
            .filter(|&(_, &t)| t == Truth::Background)
            .flat_map(|((x, y), _)| {
                let (a, b) = (clean.at(x, y), last.at(x, y));
                [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b)]
            })
            .collect();
        let sum: u64 = off.iter().map(|&d| u64::from(d)).sum();
        (
            sum as f64 / off.len().max(1) as f64,
            off.iter().copied().max().unwrap_or(0),
        )
    });
    let same_as_text = match clean {
        Some(clean) => {
            let clean = Frame::new(clean.width, clean.height, &clean.rgba)?;
            Some(
                pixels_of(area)
                    .filter(|&(x, y)| close(&clean, x, y, text, 12))
                    .count(),
            )
        }
        None => None,
    };
    let (estimate, used) = estimate(&frame, area, text)?;
    let (mut app, mut true_lines) = (Vec::new(), Vec::new());
    for threshold in THRESHOLDS {
        let mut config = *config;
        config.threshold = threshold;
        if truth.is_some() {
            true_lines.push(TrueLine {
                threshold,
                numbers: numbers(of_background.clone(), threshold)?,
            });
        }
        let mut flat = FlatArea::new(area.x, area.y, area.width, area.height, text);
        app.push(check(&frame, flat, &config, "typed", truth)?);
        if let Some(colour) = used {
            flat.colour = colour;
            flat.estimated = true;
            app.push(check(&frame, flat, &config, "estimated", truth)?);
        }
    }
    Ok(Line {
        image,
        line,
        area: [area.x, area.y, area.width, area.height],
        letters_pct: share(Truth::Letter),
        edges_pct: share(Truth::Edge),
        true_background: map.is_some().then_some(of_background.len()),
        noise,
        same_as_text,
        truth: true_lines,
        estimate,
        app,
    })
}

/// Check the three pictures in `dir` and write `thin-truth.json`.
///
/// # Errors
///
/// Returns an error if a file cannot be read, or if the primary picture does not
/// line up with its clean photo.
pub fn run(repo_root: &Path, dir: &Path) -> Result<()> {
    let mut results: Vec<ImageResult> = Vec::new();
    for (image, name, clean, areas, text) in IMAGES {
        let (last, clean) = (read(dir, name)?, read(dir, clean)?);
        let (config, boxes) = load_areas(&dir.join(areas)).context("reading the areas")?;
        let skip: Vec<AreaBox> = boxes.iter().map(|&a| grow(a, MARGIN, &last)).collect();
        let same_size = (last.width, last.height) == (clean.width, clean.height);
        let unshifted = difference(&clean, &last, &skip, (0, 0), 1);
        let (shift, best) = match results.first() {
            None => ((0, 0), unshifted),
            Some(_) => best_shift(&clean, &last, &skip, MAX_SHIFT),
        };
        // The first picture sets the noise level, which must itself be small.
        let noise = results
            .first()
            .map_or(1.0, |first| first.line_up.difference);
        let used = same_size && best <= noise;
        ensure!(
            used || !results.is_empty(),
            "{image} does not line up: {best}"
        );
        println!(
            "{image}: difference outside the text {unshifted:.3}; best shift {shift:?}: {best:.3}; truth used: {used}"
        );
        let clean = used.then(|| moved(&clean, shift));
        let lines = (boxes.iter().enumerate())
            .map(|(i, &area)| {
                check_line(image, i + 1, &last, clean.as_ref(), (area, text, &config))
            })
            .collect::<Result<Vec<_>>>()?;
        results.push(ImageResult {
            image,
            line_up: LineUp {
                unshifted,
                shift,
                difference: best,
                used,
            },
            lines,
        });
    }
    write(repo_root, "thin-truth.json", &results)
}

/// The photo moved by a whole number of pixels. Pixels from outside it are
/// repeated from its edge.
fn moved(clean: &Picture, (dx, dy): (i32, i32)) -> Picture {
    let from = |at: u32, by: i32, size: u32| {
        (i64::from(at) - i64::from(by)).clamp(0, i64::from(size) - 1) as u32
    };
    let mut rgba = Vec::with_capacity(clean.rgba.len());
    for y in 0..clean.height {
        for x in 0..clean.width {
            let c = clean.at(from(x, dx, clean.width), from(y, dy, clean.height));
            rgba.extend_from_slice(&[c.r, c.g, c.b, 255]);
        }
    }
    Picture {
        width: clean.width,
        height: clean.height,
        rgba,
    }
}

/// The thin-text sweep (`docs/THIN-SWEEP.md`): one word at several sizes on one photo.
const SWEEP_CLEAN: &str = "sweep.jpg";
const SWEEP: [&str; 6] = ["250", "200", "150", "100", "60", "mont-250"];
const SWEEP_TEXT: Rgb8 = Rgb8::new(0, 0, 0);
/// Half covered or more is text-coloured. Very thin strokes never reach the full colour.
const SOLID: f64 = 0.5;
/// A hand-drawn box is this much of the text's height larger on every side.
const HAND: f64 = 0.12;
/// Channel levels, on average, by which a pixel must change to count as changed.
const CHANGED: i32 = 10;

/// The box round every pixel that the text covers at least half.
fn text_box(clean: &Picture, last: &Picture, text: Rgb8) -> Option<AreaBox> {
    let whole = AreaBox {
        x: 0,
        y: 0,
        width: last.width,
        height: last.height,
        angle: 0.0,
    };
    let solid: Vec<(u32, u32)> = pixels_of(whole)
        .filter(|&(x, y)| coverage(clean.at(x, y), last.at(x, y), text) >= SOLID)
        .collect();
    let (left, right) = (
        solid.iter().map(|p| p.0).min()?,
        solid.iter().map(|p| p.0).max()?,
    );
    let (top, bottom) = (
        solid.iter().map(|p| p.1).min()?,
        solid.iter().map(|p| p.1).max()?,
    );
    Some(AreaBox {
        x: left,
        y: top,
        width: right - left + 1,
        height: bottom - top + 1,
        angle: 0.0,
    })
}

/// A box as a person might draw it round the text.
fn hand_box(text: AreaBox, picture: &Picture) -> AreaBox {
    grow(
        text,
        (f64::from(text.height) * HAND).round() as u32,
        picture,
    )
}

/// How many pixels count as letters, and how many of them are not near solid ink,
/// which may be noise.
fn stray_letters(clean: &Picture, last: &Picture, area: AreaBox, text: Rgb8) -> (usize, usize) {
    let covered = |x, y| coverage(clean.at(x, y), last.at(x, y), text);
    let letters: Vec<(u32, u32)> = pixels_of(area)
        .filter(|&(x, y)| covered(x, y) >= MIN_COVERAGE)
        .collect();
    let stray = (letters.iter())
        .filter(|&&(x, y)| {
            let near = AreaBox {
                x,
                y,
                width: 1,
                height: 1,
                angle: 0.0,
            };
            !pixels_of(grow(near, EDGE, last)).any(|(x, y)| covered(x, y) >= SOLID)
        })
        .count();
    (letters.len(), stray)
}

/// Of the pixels that clearly changed, the share that is lighter than the clean photo.
fn lighter_share(clean: &Picture, last: &Picture, area: AreaBox) -> f64 {
    let sum = |c: Rgb8| i32::from(c.r) + i32::from(c.g) + i32::from(c.b);
    let changes: Vec<i32> = pixels_of(area)
        .map(|(x, y)| sum(last.at(x, y)) - sum(clean.at(x, y)))
        .filter(|change| change.abs() > 3 * CHANGED)
        .collect();
    changes.iter().filter(|&&change| change > 0).count() as f64 / changes.len().max(1) as f64
}

#[derive(Debug, Serialize)]
struct SweepBox {
    name: &'static str,
    letters: usize,
    stray: usize,
    /// The truth again, with the ratios of the lettered JPEG in place of the clean photo.
    noisy_truth: Vec<TrueLine>,
    #[serde(flatten)]
    line: Line,
}

#[derive(Debug, Serialize)]
struct SweepImage {
    image: &'static str,
    difference: f64,
    lighter_share: f64,
    text_box: [u32; 4],
    used: bool,
    boxes: Vec<SweepBox>,
}

/// Check the sweep in `dir` and write `thin-sweep.json`.
///
/// # Errors
///
/// Returns an error if a file cannot be read, if a picture holds no text, or if its
/// text is lighter than the clean photo.
pub fn sweep(repo_root: &Path, dir: &Path) -> Result<()> {
    let clean = read(dir, SWEEP_CLEAN)?;
    let mut results = Vec::new();
    for image in SWEEP {
        let name = format!("sweep-{image}.jpg");
        let last = read(dir, &name)?;
        let same_size = (last.width, last.height) == (clean.width, clean.height);
        ensure!(same_size, "{name} and the clean photo differ in size");
        let text = text_box(&clean, &last, SWEEP_TEXT).context("no text")?;
        let around = grow(text, MARGIN, &last);
        let lighter = lighter_share(&clean, &last, around);
        ensure!(
            lighter < 0.5,
            "the text of {name} is lighter than the photo"
        );
        let off = difference(&clean, &last, &[around], (0, 0), 1);
        let used = off <= 1.0;
        let (config, found) = load_areas(&dir.join(format!("{name}.areas.json")))?;
        let mut boxes: Vec<(&'static str, AreaBox)> =
            found.iter().map(|&area| ("model", area)).collect();
        if boxes.is_empty() {
            boxes.push(("tight", text));
        }
        boxes.push(("hand", hand_box(text, &last)));
        println!("{name}: difference {off:.4}, lighter {lighter:.3}, truth used: {used}");
        let boxes = (boxes.into_iter().enumerate())
            .map(|(i, (kind, area))| {
                let (letters, stray) = stray_letters(&clean, &last, area, SWEEP_TEXT);
                let map = truth_map(&clean, &last, area, SWEEP_TEXT);
                let ratios: Vec<f64> = (pixels_of(area).zip(&map))
                    .filter(|&(_, &truth)| truth == Truth::Background)
                    .map(|((x, y), _)| contrast_ratio(SWEEP_TEXT, last.at(x, y)))
                    .collect();
                let noisy_truth = (THRESHOLDS.iter())
                    .map(|&threshold| {
                        Ok(TrueLine {
                            threshold,
                            numbers: numbers(ratios.clone(), threshold)?,
                        })
                    })
                    .collect::<Result<_>>()?;
                let clean = used.then_some(&clean);
                let line = check_line(image, i + 1, &last, clean, (area, SWEEP_TEXT, &config))?;
                Ok(SweepBox {
                    name: kind,
                    letters,
                    stray,
                    noisy_truth,
                    line,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        results.push(SweepImage {
            image,
            difference: off,
            lighter_share: lighter,
            text_box: [text.x, text.y, text.width, text.height],
            used,
            boxes,
        });
    }
    write(repo_root, "thin-sweep.json", &results)
}

fn read(dir: &Path, name: &str) -> Result<Picture> {
    let (width, height, rgba) = load_rgba(&dir.join(name))?;
    Ok(Picture {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgb8 = Rgb8::new(255, 255, 255);

    fn picture(width: u32, height: u32, colour: impl Fn(u32, u32) -> Rgb8) -> Picture {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let c = colour(x, y);
                rgba.extend_from_slice(&[c.r, c.g, c.b, 255]);
            }
        }
        Picture {
            width,
            height,
            rgba,
        }
    }

    fn area(x: u32, y: u32, width: u32, height: u32) -> AreaBox {
        AreaBox {
            x,
            y,
            width,
            height,
            angle: 0.0,
        }
    }

    #[test]
    fn coverage_is_the_part_of_the_way_to_the_text_colour() {
        // By hand: 55 to 155 is 100 of the 200 to white; 55 to 75 is 20 of 200.
        let clean = Rgb8::new(55, 55, 55);
        assert_eq!(coverage(clean, Rgb8::new(155, 155, 155), WHITE), 0.5);
        assert_eq!(coverage(clean, Rgb8::new(75, 75, 75), WHITE), 0.1);
        assert_eq!(coverage(clean, clean, WHITE), 0.0);
        // Away from the text colour is no text, and white on white shows none.
        assert_eq!(coverage(clean, Rgb8::new(0, 0, 0), WHITE), 0.0);
        assert_eq!(coverage(WHITE, WHITE, WHITE), 0.0);
        // Channels 0, 0 and 255 to white: only two can change, each by 51 of 255.
        let blue = Rgb8::new(0, 0, 255);
        assert_eq!(coverage(blue, Rgb8::new(51, 51, 255), WHITE), 0.2);
    }

    #[test]
    fn true_background_starts_three_pixels_from_a_letter() {
        let grey = Rgb8::new(55, 55, 55);
        let clean = picture(12, 3, |_, _| grey);
        // A faint stroke of coverage 0.1 at x = 2, outside the box, and at x = 8
        // a change of 19 of 200, which is under 0.1.
        let last = picture(12, 3, |x, _| match x {
            2 => Rgb8::new(75, 75, 75),
            8 => Rgb8::new(74, 74, 74),
            _ => grey,
        });
        let map = truth_map(&clean, &last, area(2, 1, 8, 1), WHITE);
        let (l, e, b) = (Truth::Letter, Truth::Edge, Truth::Background);
        assert_eq!(map, [l, e, e, b, b, b, b, b]);
        let cut = truth_map(&clean, &last, area(3, 1, 4, 1), WHITE);
        assert_eq!(cut, [e, e, b, b]);
    }

    #[test]
    fn a_moved_photo_is_found_again() {
        let pattern = |x: u32, y: u32| Rgb8::new((x * 37 % 251) as u8, (y * 91 % 241) as u8, 9);
        let clean = picture(60, 50, pattern);
        let last = moved(&clean, (3, -2));
        // The clean pixel (10, 10) is now at (13, 8).
        assert_eq!(last.at(13, 8), clean.at(10, 10));
        // Repeated pixels at the edge are outside the photo, so they are not compared.
        assert_eq!(best_shift(&clean, &last, &[], 4), ((3, -2), 0.0));
        assert!(difference(&clean, &last, &[], (0, 0), 1) > 1.0);
    }

    #[test]
    fn numbers_are_counted_by_hand() {
        // 1 of 20 is 5%, which passes; 2 of 20 is 10%, which fails.
        let mut ratios = vec![6.0; 19];
        ratios.push(4.0);
        let one = numbers(ratios.clone(), 4.5).unwrap();
        assert_eq!((one.failing_pct, one.verdict), (5.0, "pass"));
        assert_eq!((one.worst, one.typical), (4.0, 6.0));
        ratios[0] = 3.0;
        assert_eq!(numbers(ratios, 4.5).unwrap().verdict, "fail");
    }

    /// Grey 200 with black ink: a stroke at x 10 to 11, y 5 to 29, full at x = 10
    /// and 60 of 200 (0.3) at x = 11, and a lone faint pixel of 0.2 far away.
    fn stroke() -> (Picture, Picture) {
        let grey = Rgb8::new(200, 200, 200);
        let clean = picture(40, 40, |_, _| grey);
        let last = picture(40, 40, |x, y| match (x, y) {
            (10, 5..30) => Rgb8::new(0, 0, 0),
            (11, 5..30) => Rgb8::new(140, 140, 140),
            (30, 20) => Rgb8::new(160, 160, 160),
            _ => grey,
        });
        (clean, last)
    }

    #[test]
    fn the_hand_box_is_the_text_grown_by_12_percent_of_its_height() {
        let (clean, last) = stroke();
        let black = Rgb8::new(0, 0, 0);
        let tight = text_box(&clean, &last, black).unwrap();
        assert_eq!(tight, area(10, 5, 1, 25));
        // 12% of 25 is 3: x 7 to 13, y 2 to 32.
        assert_eq!(hand_box(tight, &last), area(7, 2, 7, 31));
        // At the picture's edge the box stops.
        assert_eq!(hand_box(area(1, 0, 4, 25), &last), area(0, 0, 8, 28));
        assert!(text_box(&clean, &clean, black).is_none());
    }

    #[test]
    fn stray_letters_are_far_from_solid_ink() {
        let (clean, last) = stroke();
        let black = Rgb8::new(0, 0, 0);
        // 25 solid and 25 faint pixels in the stroke, and the lone one is stray.
        assert_eq!(
            stray_letters(&clean, &last, area(0, 0, 40, 40), black),
            (51, 1)
        );
        assert_eq!(
            stray_letters(&clean, &last, area(0, 0, 20, 40), black),
            (50, 0)
        );
    }

    #[test]
    fn lighter_letters_are_seen() {
        let (clean, last) = stroke();
        let whole = area(0, 0, 40, 40);
        assert_eq!(lighter_share(&clean, &last, whole), 0.0);
        // The other way round every changed pixel is lighter.
        assert_eq!(lighter_share(&last, &clean, whole), 1.0);
    }
}
