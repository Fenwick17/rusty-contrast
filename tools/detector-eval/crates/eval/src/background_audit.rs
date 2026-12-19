//! Background audit (`docs/BACKGROUND-AUDIT.md`). Read-only.
//!
//! [`run`] checks every corpus line and the H1/H2 lines at seven box sizes and
//! says which pixels made a verdict change. [`run_sets`] compares the check with
//! the true background of drawn pictures, worked out by `background-truth.py`.
//! The definitions were fixed in the document before the first run.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use contrasty_core::report::AreaBox;
use contrasty_core::{
    AreaMemory, AreaReason, BAND_PASS, CLASS_BACKGROUND, CLASS_EDGE, CLASS_OUTSIDE, CLASS_TEXT,
    FlatArea, FlatConfig, FlatResult, Frame, NEAR_TEXT_TOLERANCE, Rgb8, check_flat_again,
    contrast_ratio, hex_colour,
};
use serde::{Deserialize, Serialize};

use crate::colour_eval::load_images;
use crate::confirm_limit::{load_rgba, photo_lines};
use crate::tally::{
    Estimated, Tally, WRONG_HIGH, estimated, gradient_answer, hidden_letters_outcome, outcome,
};

const SIZES: [u32; 7] = [70, 80, 90, 100, 110, 120, 130];
/// Where the unchanged box is in [`SIZES`].
const UNCHANGED: usize = 3;
const EDGE: u32 = 2;
const NEAR_LETTER: u32 = 4;

/// One picture and its lines.
pub(crate) struct Photo {
    pub(crate) name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
    pub(crate) config: FlatConfig,
    pub(crate) lines: Vec<(u32, AreaBox, Rgb8)>,
}

/// Failing pixels by where they come from, in the order of the document.
#[derive(Debug, Clone, Copy, Default, Serialize)]
struct Sources {
    other_line: usize,
    cut_letter: usize,
    near_letter: usize,
    near_text_colour: usize,
    other_picture: usize,
}

/// Background pixels of one kind of change, and how many of them fail.
#[derive(Debug, Clone, Copy, Default, Serialize)]
struct Moved {
    pixels: usize,
    failing: usize,
    sources: Sources,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
struct Change {
    came_in: Moved,
    went_out: Moved,
    reclassified_in: Moved,
    reclassified_out: Moved,
}

#[derive(Debug, Serialize)]
struct SizeResult {
    size: u32,
    area: [u32; 4],
    status: &'static str,
    reason: Option<String>,
    typical: f64,
    worst: f64,
    failing_pct: f64,
    text_share: f64,
    background: usize,
    /// Text was followed beyond the typed colour.
    followed: bool,
    cut_letter_pixels: usize,
    failing_pct_without_cut: f64,
    change: Option<Change>,
    /// The same box without a typed colour.
    estimated: Estimated,
}

#[derive(Debug, Serialize)]
struct LineResult {
    image: String,
    line: u32,
    truth: String,
    sizes: Vec<SizeResult>,
}

/// One checked box with the class and band of each of its pixels.
struct Checked {
    area: AreaBox,
    /// `(class, band)` row by row.
    maps: Vec<(u8, u8)>,
    result: SizeResult,
}

impl Checked {
    fn at(&self, x: u32, y: u32) -> Option<(u8, u8)> {
        holds(self.area, x, y).then(|| {
            let index =
                (y - self.area.y) as usize * self.area.width as usize + (x - self.area.x) as usize;
            self.maps[index]
        })
    }

    fn positions(&self) -> impl Iterator<Item = (u32, u32)> + use<> {
        let a = self.area;
        (a.y..a.y + a.height).flat_map(move |y| (a.x..a.x + a.width).map(move |x| (x, y)))
    }
}

fn holds(a: AreaBox, x: u32, y: u32) -> bool {
    x >= a.x && x < a.x + a.width && y >= a.y && y < a.y + a.height
}

fn close_to(frame: &Frame, x: u32, y: u32, colour: Rgb8, tolerance: u8) -> bool {
    frame.pixel(x, y).is_some_and(|p| {
        p.r.abs_diff(colour.r) <= tolerance
            && p.g.abs_diff(colour.g) <= tolerance
            && p.b.abs_diff(colour.b) <= tolerance
    })
}

/// Whether any pixel within `reach` of a position satisfies `test`.
fn any_near(
    frame: &Frame,
    (x, y): (u32, u32),
    reach: u32,
    mut test: impl FnMut(u32, u32) -> bool,
) -> bool {
    let columns = x.saturating_sub(reach)..=(x + reach).min(frame.width() - 1);
    (y.saturating_sub(reach)..=(y + reach).min(frame.height() - 1))
        .any(|row| columns.clone().any(|column| test(column, row)))
}

/// The box with both sides multiplied by `size` percent about its centre.
fn resize(area: AreaBox, size: u32, width: u32, height: u32) -> AreaBox {
    let side = |start: u32, length: u32, limit: u32| {
        let half = f64::from(length) * f64::from(size) / 200.0;
        let centre = f64::from(start) + f64::from(length) / 2.0;
        let low = (centre - half).round().max(0.0) as u32;
        let high = ((centre + half).round() as u32).min(limit);
        (low, high - low)
    };
    let (x, w) = side(area.x, area.width, width);
    let (y, h) = side(area.y, area.height, height);
    AreaBox {
        x,
        y,
        width: w,
        height: h,
        angle: 0.0,
    }
}

fn check(
    frame: &Frame,
    area: AreaBox,
    size: u32,
    truth: Rgb8,
    config: &FlatConfig,
) -> Result<Checked> {
    let flat = FlatArea::new(area.x, area.y, area.width, area.height, truth);
    let memory = &mut AreaMemory::default();
    let result = check_flat_again(frame, &[flat], config, memory)?;
    let f = &result.areas[0].finding;
    let width = frame.width() as usize;
    let mut checked = Checked {
        area,
        maps: Vec::new(),
        result: SizeResult {
            size,
            area: [area.x, area.y, area.width, area.height],
            status: f.status.label(),
            reason: f.reason.map(|r| format!("{r:?}")),
            typical: f.median_ratio,
            worst: f.worst_ratio,
            failing_pct: f.failing_pct,
            text_share: f.text_share,
            background: f.background_pixel_count,
            followed: false,
            cut_letter_pixels: 0,
            failing_pct_without_cut: 0.0,
            change: None,
            estimated: estimated(frame, area, truth, config, memory)?,
        },
    };
    checked.maps = (checked.positions())
        .map(|(x, y)| {
            let index = y as usize * width + x as usize;
            (result.classification_map[index], result.band_map[index])
        })
        .collect();
    let (mut cut, mut cut_failing, mut failing) = (0, 0, 0);
    for ((x, y), &(class, band)) in checked.positions().zip(&checked.maps) {
        if class == CLASS_TEXT && !close_to(frame, x, y, truth, config.text_tolerance) {
            checked.result.followed = true;
        }
        if class == CLASS_BACKGROUND {
            let fails = usize::from(band != BAND_PASS);
            failing += fails;
            if is_cut_letter(frame, area, (x, y), truth, config) {
                cut += 1;
                cut_failing += fails;
            }
        }
    }
    checked.result.cut_letter_pixels = cut;
    let left = checked.result.background - cut;
    checked.result.failing_pct_without_cut = if left == 0 {
        0.0
    } else {
        100.0 * (failing - cut_failing) as f64 / left as f64
    };
    Ok(checked)
}

/// Whether a text-coloured pixel lies outside the box within the edge radius.
fn is_cut_letter(
    frame: &Frame,
    area: AreaBox,
    (x, y): (u32, u32),
    truth: Rgb8,
    config: &FlatConfig,
) -> bool {
    let deep = x >= area.x + EDGE
        && y >= area.y + EDGE
        && x + EDGE < area.x + area.width
        && y + EDGE < area.y + area.height;
    !deep
        && any_near(frame, (x, y), EDGE, |column, row| {
            !holds(area, column, row) && close_to(frame, column, row, truth, config.text_tolerance)
        })
}

/// Which background pixels differ between the unchanged box and another size.
fn compare(
    frame: &Frame,
    old: &Checked,
    new: &Checked,
    truth: Rgb8,
    others: &[AreaBox],
    config: &FlatConfig,
) -> Change {
    let mut change = Change::default();
    let mut look = |from: &Checked, to: &Checked, grew: bool| {
        for ((x, y), &(class, band)) in from.positions().zip(&from.maps) {
            let there = to.at(x, y);
            if class != CLASS_BACKGROUND
                || there.is_some_and(|(class, _)| class == CLASS_BACKGROUND)
            {
                continue;
            }
            let moved = match (there.is_some(), grew) {
                (false, true) => &mut change.came_in,
                (false, false) => &mut change.went_out,
                (true, true) => &mut change.reclassified_in,
                (true, false) => &mut change.reclassified_out,
            };
            moved.pixels += 1;
            if band == BAND_PASS {
                continue;
            }
            moved.failing += 1;
            let sources = &mut moved.sources;
            let letter = |column, row| from.at(column, row).is_some_and(|(c, _)| c == CLASS_TEXT);
            *(if others.iter().any(|&other| holds(other, x, y)) {
                &mut sources.other_line
            } else if is_cut_letter(frame, from.area, (x, y), truth, config) {
                &mut sources.cut_letter
            } else if any_near(frame, (x, y), NEAR_LETTER, letter) {
                &mut sources.near_letter
            } else if close_to(frame, x, y, truth, NEAR_TEXT_TOLERANCE) {
                &mut sources.near_text_colour
            } else {
                &mut sources.other_picture
            }) += 1;
        }
    };
    look(new, old, true);
    look(old, new, false);
    change
}

fn check_line(photo: &Photo, index: usize) -> Result<LineResult> {
    let frame = Frame::new(photo.width, photo.height, &photo.rgba)?;
    let (line, area, truth) = photo.lines[index];
    let others: Vec<AreaBox> = (photo.lines.iter().enumerate())
        .filter(|&(other, _)| other != index)
        .map(|(_, &(_, area, _))| area)
        .collect();
    let mut checked = (SIZES.iter())
        .map(|&size| {
            let area = resize(area, size, photo.width, photo.height);
            check(&frame, area, size, truth, &photo.config)
        })
        .collect::<Result<Vec<_>>>()?;
    for at in 0..checked.len() {
        if checked[at].result.status != checked[UNCHANGED].result.status {
            let (old, new) = (&checked[UNCHANGED], &checked[at]);
            let change = compare(&frame, old, new, truth, &others, &photo.config);
            checked[at].result.change = Some(change);
        }
    }
    Ok(LineResult {
        image: photo.name.clone(),
        line,
        truth: hex_colour(truth),
        sizes: checked.into_iter().map(|c| c.result).collect(),
    })
}

/// Do every job on half of the cores and give the answers in order.
pub(crate) fn share_out<J: Sync, A: Send>(
    jobs: &[J],
    work: impl Fn(&J) -> Result<A> + Sync,
) -> Result<Vec<A>> {
    let threads = (std::thread::available_parallelism()?.get() / 2).max(1);
    let next = AtomicUsize::new(0);
    let one_thread = || -> Result<Vec<(usize, A)>> {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(index) else {
                return Ok(done);
            };
            done.push((index, work(job)?));
        }
    };
    let mut answers = Vec::new();
    let parts: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(one_thread)).collect();
        (workers.into_iter())
            .map(|worker| worker.join().expect("a worker panicked"))
            .collect()
    });
    for part in parts {
        answers.extend(part?);
    }
    answers.sort_by_key(|&(index, _)| index);
    Ok(answers.into_iter().map(|(_, answer)| answer).collect())
}

/// The corpus images and the H1/H2 images in `dir`, with the box and truth colour of each line.
pub(crate) fn load_photos(repo_root: &Path, dir: &Path) -> Result<Vec<Photo>> {
    let mut photos = Vec::new();
    for image in load_images(repo_root)? {
        let (width, height, rgba) = load_rgba(&image.path)?;
        photos.push(Photo {
            name: image.name,
            width,
            height,
            rgba,
            config: FlatConfig::default(),
            lines: (image.labels.iter().zip(1..))
                .map(|(label, line)| (line, label.area, label.colour))
                .collect(),
        });
    }
    for (name, path, config, lines) in photo_lines(dir)? {
        let (width, height, rgba) = load_rgba(&path)?;
        photos.push(Photo {
            name,
            width,
            height,
            rgba,
            config,
            lines,
        });
    }
    Ok(photos)
}

/// Check every line at every size and write `background-audit.json`.
///
/// # Errors
///
/// Returns an error if an input cannot be read or the core rejects a box.
pub fn run(repo_root: &Path, dir: &Path) -> Result<()> {
    let photos = load_photos(repo_root, dir)?;
    let mut jobs: Vec<(&Photo, usize)> = (photos.iter())
        .flat_map(|photo| (0..photo.lines.len()).map(move |line| (photo, line)))
        .collect();
    // The largest boxes first, so that no thread ends with a long one.
    jobs.sort_by_key(|&(photo, line)| {
        let area = photo.lines[line].1;
        std::cmp::Reverse(u64::from(area.width) * u64::from(area.height))
    });
    let mut lines = share_out(&jobs, |&(photo, line)| check_line(photo, line))?;
    lines.sort_by(|a, b| (&a.image, a.line).cmp(&(&b.image, b.line)));
    let mut tally = Tally::default();
    for size in lines.iter().flat_map(|line| &line.sizes) {
        tally.add("estimated", size.estimated.answer);
    }
    tally.print();
    for (route, is_estimated) in [("typed", false), ("estimated", true)] {
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        for size in lines.iter().flat_map(|line| &line.sizes) {
            let answer = if is_estimated {
                (size.estimated.verdict.as_ref()).map_or("no colour", |v| v.status)
            } else {
                size.status
            };
            *counts.entry(answer).or_default() += 1;
        }
        println!("{route}: {counts:?}");
    }
    write(repo_root, "background-audit.json", &lines)
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Truth {
    pub(crate) failing_pct: f64,
    pub(crate) worst: f64,
    pub(crate) median: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Drawn {
    pub(crate) set: String,
    pub(crate) name: String,
    pub(crate) group: String,
    pub(crate) fill: String,
    pub(crate) colour: String,
    #[serde(rename = "box")]
    pub(crate) box_kind: String,
    pub(crate) area: [u32; 4],
    pub(crate) truth: Truth,
    pub(crate) kinds: Option<String>,
    /// The map of the patch over hidden letters. Only pictures with hidden letters have one.
    pub(crate) cover: Option<String>,
}

impl Drawn {
    /// Text that has no single colour. Only `gradient-dev` has any.
    fn is_gradient(&self) -> bool {
        self.set == "gradient-dev" && self.fill != "solid"
    }
}

/// True kind against counted kind, in pixels.
#[derive(Debug, Default, Serialize)]
struct Mistakes {
    /// True background, and how much of it was left out as text or as edge.
    background: usize,
    left_out_as_text: usize,
    left_out_as_edge: usize,
    /// Measured pixels with ink, or within 2 px of it.
    measured: usize,
    ink_measured: usize,
    beside_ink_measured: usize,
    /// Failing pixels by true kind.
    failing_background: usize,
    failing_ink: usize,
    failing_beside_ink: usize,
}

#[derive(Debug, Serialize)]
struct DrawnResult {
    case: Drawn,
    extension: &'static str,
    status: &'static str,
    reason: Option<String>,
    typical: f64,
    worst: f64,
    failing_pct: f64,
    /// The same measured pixels, all against the typed colour.
    failing_pct_typed: f64,
    /// Text was followed beyond the typed colour.
    followed: bool,
    mistakes: Option<Mistakes>,
    /// The verdict against the true background.
    outcome: &'static str,
    /// The same box without a typed colour.
    estimated: Estimated,
    estimated_outcome: Option<&'static str>,
    /// Both outcomes with FAIL as the truth where letters are hidden.
    outcome_hidden: &'static str,
    estimated_outcome_hidden: Option<&'static str>,
    /// The failing shares without the visible letters, for a FAIL where letters are hidden.
    without_visible_pct: [Option<f64>; 2],
    /// The same when only visible letters that touch the patch are left out.
    without_joined_pct: [Option<f64>; 2],
    /// How the colour counts. Gradient text goes by its verdict.
    colour_answer: &'static str,
}

/// The failing share when the letters outside the patch are not counted. `kinds` and
/// `cover` are the maps of `background-truth.py`, one byte for each pixel.
fn without_visible_letters(classes: &[u8], bands: &[u8], kinds: &[u8], cover: &[u8]) -> f64 {
    let (mut measured, mut failing) = (0usize, 0usize);
    for (((&class, &band), &kind), &patch) in classes.iter().zip(bands).zip(kinds).zip(cover) {
        let visible = patch == 0;
        if class != CLASS_BACKGROUND || (visible && kind == 0) {
            continue;
        }
        measured += 1;
        failing += usize::from(band != BAND_PASS && !(visible && kind == 128));
    }
    100.0 * failing as f64 / measured.max(1) as f64
}

/// `kinds` with every visible letter that does not touch the patch turned into background.
/// Letters touch when their ink does, corners included, also through other letters.
fn only_joined_letters(kinds: &[u8], cover: &[u8], width: usize) -> Vec<u8> {
    let mut joined: Vec<bool> = (kinds.iter().zip(cover))
        .map(|(&kind, &patch)| kind == 0 && patch != 0)
        .collect();
    let mut open: Vec<usize> = (0..joined.len()).filter(|&i| joined[i]).collect();
    while let Some(i) = open.pop() {
        let (x, y) = (i % width, i / width);
        for next_y in y.saturating_sub(1)..(y + 2).min(kinds.len() / width) {
            for next_x in x.saturating_sub(1)..(x + 2).min(width) {
                let next = next_y * width + next_x;
                if kinds[next] == 0 && !joined[next] {
                    joined[next] = true;
                    open.push(next);
                }
            }
        }
    }
    (kinds.iter().zip(joined))
        .map(|(&kind, joined)| if kind == 0 && !joined { 255 } else { kind })
        .collect()
}

/// Check the drawn cases and write `background-audit-sets.json`.
///
/// # Errors
///
/// Returns an error if `background-truth.py` was not run or a picture cannot be
/// read.
pub fn run_sets(repo_root: &Path) -> Result<()> {
    let out = repo_root.join("target/detector-eval");
    let maps = out.join("background-audit");
    let cases: Vec<Drawn> = serde_json::from_str(
        &std::fs::read_to_string(maps.join("truth.json"))
            .context("reading truth.json; run background-truth.py first")?,
    )?;
    let mut jobs: Vec<(&Drawn, &'static str)> = (cases.iter())
        .flat_map(|case| [(case, "png"), (case, "jpg")])
        .collect();
    // The largest boxes first, so that no thread ends with a long one.
    jobs.sort_by_key(|(case, _)| std::cmp::Reverse(case.area[2] * case.area[3]));
    let results = share_out(&jobs, |&(case, extension)| {
        let picture = out
            .join(&case.set)
            .join(format!("{}.{extension}", case.name));
        let (width, height, rgba) = load_rgba(&picture)?;
        let frame = Frame::new(width, height, &rgba)?;
        let [x, y, w, h] = case.area;
        let area = FlatArea::new(x, y, w, h, Rgb8::from_hex(&case.colour)?);
        let config = FlatConfig::default();
        let memory = &mut AreaMemory::default();
        let result = check_flat_again(&frame, &[area], &config, memory)?;
        let mistakes = match &case.kinds {
            None => None,
            Some(name) => {
                let (map_width, map_height, kinds) = load_rgba(&maps.join(name))?;
                anyhow::ensure!((map_width, map_height) == (width, height), "map size");
                let mut found = Mistakes::default();
                let maps = result.classification_map.iter().zip(&result.band_map);
                for ((&class, &band), kind) in maps.zip(kinds.chunks(4)) {
                    if class == CLASS_OUTSIDE {
                        continue;
                    }
                    let measured = class == CLASS_BACKGROUND;
                    if measured && band != BAND_PASS {
                        *(match kind[0] {
                            0 => &mut found.failing_ink,
                            128 => &mut found.failing_beside_ink,
                            _ => &mut found.failing_background,
                        }) += 1;
                    }
                    found.measured += usize::from(measured);
                    match kind[0] {
                        0 => found.ink_measured += usize::from(measured),
                        128 => found.beside_ink_measured += usize::from(measured),
                        _ => {
                            found.background += 1;
                            found.left_out_as_text += usize::from(class == CLASS_TEXT);
                            found.left_out_as_edge += usize::from(class == CLASS_EDGE);
                        }
                    }
                }
                Some(found)
            }
        };
        let typed = area.colour;
        let (mut measured, mut failing, mut followed) = (0usize, 0usize, false);
        for (&class, p) in result.classification_map.iter().zip(rgba.chunks(4)) {
            let pixel = Rgb8::new(p[0], p[1], p[2]);
            if class == CLASS_BACKGROUND {
                measured += 1;
                failing += usize::from(contrast_ratio(typed, pixel) < config.threshold);
            }
            let furthest = (pixel.r.abs_diff(typed.r))
                .max(pixel.g.abs_diff(typed.g))
                .max(pixel.b.abs_diff(typed.b));
            followed |= class == CLASS_TEXT && furthest > config.text_tolerance;
        }
        let f = &result.areas[0].finding;
        let bounds = AreaBox {
            x,
            y,
            width: w,
            height: h,
            angle: 0.0,
        };
        let estimated = estimated(&frame, bounds, typed, &config, memory)?;
        let estimated_outcome =
            (estimated.verdict.as_ref()).map(|v| outcome(v.status, case.truth.failing_pct));
        let colour_answer = if case.is_gradient() {
            gradient_answer(estimated.answer, estimated_outcome)
        } else {
            estimated.answer
        };
        let verdict = estimated.verdict.as_ref();
        let typed_outcome = outcome(f.status.label(), case.truth.failing_pct);
        let (mut outcome_hidden, mut estimated_outcome_hidden) = (typed_outcome, estimated_outcome);
        let mut without_visible_pct = [None; 2];
        let mut without_joined_pct = [None; 2];
        if let (Some(cover), Some(kinds)) = (&case.cover, &case.kinds) {
            let map = |name: &str| -> Result<Vec<u8>> {
                let (map_width, map_height, rgba) = load_rgba(&maps.join(name))?;
                anyhow::ensure!((map_width, map_height) == (width, height), "map size");
                Ok(rgba.chunks(4).map(|p| p[0]).collect())
            };
            let (kinds, cover) = (map(kinds)?, map(cover)?);
            let joined = only_joined_letters(&kinds, &cover, width as usize);
            let shares = |result: &FlatResult| {
                let (classes, bands) = (&result.classification_map, &result.band_map);
                [&kinds, &joined].map(|k| without_visible_letters(classes, bands, k, &cover))
            };
            let status = f.status.label();
            let [typed_share, typed_joined] = shares(&result);
            let cautious = f.reason == Some(AreaReason::LettersMayBeHidden);
            outcome_hidden = hidden_letters_outcome(status, typed_joined, cautious);
            without_visible_pct[0] = (status == "fail").then_some(typed_share);
            without_joined_pct[0] = (status == "fail").then_some(typed_joined);
            if let (Some(verdict), Some(colour)) = (verdict, &estimated.colour) {
                let mut again = FlatArea::new(x, y, w, h, Rgb8::from_hex(colour)?);
                again.estimated = true;
                let result = check_flat_again(&frame, &[again], &config, memory)?;
                let same = result.areas[0].finding.failing_pct == verdict.failing_pct;
                anyhow::ensure!(same, "{}: the second check differs", case.name);
                let [share, joined] = shares(&result);
                estimated_outcome_hidden =
                    Some(hidden_letters_outcome(verdict.status, joined, false));
                without_visible_pct[1] = (verdict.status == "fail").then_some(share);
                without_joined_pct[1] = (verdict.status == "fail").then_some(joined);
            }
        }
        Ok(DrawnResult {
            case: case.clone(),
            extension,
            status: f.status.label(),
            reason: f.reason.map(|r| format!("{r:?}")),
            typical: f.median_ratio,
            worst: f.worst_ratio,
            failing_pct: f.failing_pct,
            failing_pct_typed: 100.0 * failing as f64 / measured.max(1) as f64,
            followed,
            mistakes,
            outcome: typed_outcome,
            estimated,
            estimated_outcome,
            outcome_hidden,
            estimated_outcome_hidden,
            without_visible_pct,
            without_joined_pct,
            colour_answer,
        })
    })?;
    let mut tally = Tally::default();
    let mut far_gradients = 0;
    for result in &results {
        for set in [result.case.set.as_str(), "all"] {
            tally.add(&format!("{set} typed"), result.outcome);
            tally.add(&format!("{set} typed, hidden"), result.outcome_hidden);
            let row = format!("{set} estimated");
            if let Some(outcome) = result.estimated_outcome {
                tally.add(&row, outcome);
            }
            if let Some(outcome) = result.estimated_outcome_hidden {
                tally.add(&format!("{row}, hidden"), outcome);
            }
            tally.add(&row, result.colour_answer);
        }
        far_gradients +=
            usize::from(result.case.is_gradient() && result.estimated.answer == WRONG_HIGH);
    }
    tally.print();
    for (route, name) in ["typed", "estimated"].iter().enumerate() {
        let apart = (results.iter())
            .filter(|r| r.without_visible_pct[route].is_some_and(|share| share <= 5.0))
            .filter(|r| r.without_joined_pct[route].is_some_and(|share| share > 5.0))
            .count();
        println!("{name}: right FAIL only through visible letters away from the patch: {apart}");
    }
    println!("gradient text, High and over 16 from the stored colour: {far_gradients}");
    write(repo_root, "background-audit-sets.json", &results)
}

pub(crate) fn write<T: Serialize>(repo_root: &Path, name: &str, results: &[T]) -> Result<()> {
    let out = repo_root.join("target/detector-eval").join(name);
    std::fs::write(&out, serde_json::to_string_pretty(results)?)?;
    println!("{} results in {}", results.len(), out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_box_is_resized_about_its_centre_and_clipped() {
        // Centre (200, 120): 70% is 140 x 28 and 130% is 260 x 52.
        let whole = area(100, 100, 200, 40);
        assert_eq!(resize(whole, 100, 1000, 1000), whole);
        assert_eq!(resize(whole, 70, 1000, 1000), area(130, 106, 140, 28));
        assert_eq!(resize(whole, 130, 1000, 1000), area(70, 94, 260, 52));
        assert_eq!(resize(whole, 130, 310, 130), area(70, 94, 240, 36));
    }

    #[test]
    fn letters_outside_the_patch_are_left_out() {
        let fails = BAND_PASS + 1;
        // Letter, beside it and background outside the patch, then all three under it,
        // then a pixel that passes and one that was not measured.
        let kinds = [0, 128, 255, 0, 128, 255, 255, 0];
        let cover = [0, 0, 0, 255, 255, 255, 0, 255];
        let mut bands = [fails; 8];
        bands[6] = BAND_PASS;
        let mut classes = [CLASS_BACKGROUND; 8];
        classes[7] = CLASS_TEXT;
        // Six are left, and four of them fail: 100 x 4 / 6.
        let share = without_visible_letters(&classes, &bands, &kinds, &cover);
        assert!((share - 66.666_666).abs() < 0.001, "{share}");
    }

    #[test]
    fn only_letters_that_touch_the_patch_are_joined() {
        // The patch covers the first column. The ink of columns 0 to 2 touches it by a
        // corner; the ink of column 4 does not.
        let kinds = [0, 0, 255, 255, 0, 255, 255, 0, 255, 0];
        let cover = [255, 0, 0, 0, 0, 255, 0, 0, 0, 0];
        let expected = [0, 0, 255, 255, 255, 255, 255, 0, 255, 255];
        assert_eq!(only_joined_letters(&kinds, &cover, 5), expected);
    }

    #[test]
    fn a_letter_cut_by_the_box_is_seen_only_within_two_pixels() {
        // White 20 x 20 with a black column at x = 12; the box ends at x = 9.
        let rgba: Vec<u8> = (0..400)
            .flat_map(|i| {
                if i % 20 == 12 {
                    [0, 0, 0, 255]
                } else {
                    [255; 4]
                }
            })
            .collect();
        let frame = Frame::new(20, 20, &rgba).expect("frame");
        let config = FlatConfig::default();
        let cut = |right: u32, x: u32| {
            is_cut_letter(
                &frame,
                area(2, 2, right - 2, 10),
                (x, 5),
                Rgb8::BLACK,
                &config,
            )
        };
        assert!(cut(12, 11));
        assert!(cut(12, 10));
        assert!(!cut(12, 9));
        // A letter inside the box is not cut.
        assert!(!cut(14, 11));
    }
}
