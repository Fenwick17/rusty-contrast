//! Stage 1 of `docs/SURE-VERDICT-DESIGN.md`: count, change nothing.
//!
//! [`run`] checks drawn sets as the page does today, and records for every PASS
//! or FAIL what the conditions of section 3 would say. Nothing acts on it.
//! `sure-verdict-count.py` makes the tables. [`time`] measures one full check.
//!
//! The core comes from `core-probe`, which is the same source with a probe.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use core_probe::flat::probe::{Compared, Look, Route, failing_pct, look};
use core_probe::text_finder::probe::Neighbour;
use core_probe::{
    AreaBox, AreaMemory, FlatArea, FlatAreaFinding, FlatConfig, FlatError, Frame, Gradient,
    GradientDirection, Rgb8, Status, TextColourConfidence, check_flat_again, contrast_ratio,
    estimate_area_colour, hex_colour,
};
use serde::{Deserialize, Serialize};

use crate::colour_eval::load_images;
use crate::confirm_limit::load_rgba;
use crate::gradient_typed::fill_colours;
use crate::jpeg_copy::jpeg_copy;
use crate::thin_truth::saved_again;

/// The opened drawn sets. `neighbour-held-out` was opened by "Two lines in one box".
const SETS: [&str; 15] = [
    "gradient-dev",
    "gradient-held-out",
    "gradient-large-held-out",
    "neighbour-dev",
    "neighbour-held-out",
    "patch-dev",
    "patch-held-out",
    "shadow-dev",
    "shadow-held-out",
    "sky-dev",
    "sky-held-out",
    "steep-dev",
    "steep-final",
    "steep-held-out",
    "text-variety",
];
/// Row 17 of the design: boxes on the first word of the fading lines of one set.
const FIRST_WORDS: &str = "first-words";
const FIRST_WORDS_SET: &str = "gradient-large-held-out";
/// Compare our JPEG copies with those of Pillow.
const JPEG_CHECK: &str = "jpeg-check";
/// The cases of the background audit, a sample of three of the sets.
const AUDIT: &str = "audit";
const CORPUS: &str = "corpus";

/// Of the patch sets, one picture in seven is checked from this height of capitals. A
/// picture has three boxes.
const LARGE_PATCH_LETTERS: u32 = 130;

/// One box in this many gets the slow changes for its right verdicts.
const SAMPLED: u64 = 6;

/// How far the text colour moves in every channel.
const COLOUR_STEP: i16 = 8;
const EDGES: [u32; 2] = [3, 4];
const QUALITIES: [u8; 2] = [90, 75];
/// An estimate stays the same colour within this much.
const SAME_COLOUR: u8 = 16;
/// The exact case: levels round the median, and round the typed colour.
const EXACT_LEVELS: u8 = 2;

#[derive(Debug, Deserialize)]
pub(crate) struct Case {
    pub(crate) name: String,
    pub(crate) group: String,
    #[serde(default)]
    pub(crate) font: String,
    #[serde(default)]
    pub(crate) size: String,
    fill: String,
    colour: String,
    #[serde(rename = "box", default)]
    pub(crate) box_kind: String,
    pub(crate) area: [u32; 4],
    truth: serde_json::Value,
    /// The picture's own set, in the audit.
    set: Option<String>,
    /// Its right verdicts also get the slow changes. Wrong ones always do.
    #[serde(skip)]
    sampled: bool,
}

impl Case {
    /// A box in a real picture, which has no true verdict.
    pub(crate) fn unknown(name: String, box_kind: &str, area: [u32; 4]) -> Self {
        Self {
            name,
            group: String::new(),
            font: String::new(),
            size: String::new(),
            fill: String::new(),
            colour: String::new(),
            box_kind: box_kind.to_string(),
            area,
            truth: serde_json::Value::Null,
            set: None,
            sampled: true,
        }
    }

    /// The true failing share where the set has it, and whether FAIL is right.
    pub(crate) fn truth(&self) -> Result<(Option<f64>, bool)> {
        let truth = self.truth.get("box").unwrap_or(&self.truth);
        let share = truth.get("failing_pct").and_then(|share| share.as_f64());
        let status = truth.get("status").and_then(|status| status.as_str());
        let fails = match (share, status) {
            (Some(share), _) => share > 5.0,
            (None, Some("fail")) => true,
            (None, Some("pass")) => false,
            _ => bail!("{} has no truth", self.name),
        };
        Ok((share, fails || self.is_hidden()))
    }

    /// Letters are hidden by a patch of their own colour, so FAIL is the truth.
    pub(crate) fn is_hidden(&self) -> bool {
        self.group.ends_with(" hidden") && self.group != "0 hidden"
    }

    /// The other line's colour in the sets that `neighbour-cases.py` draws.
    fn other_line(&self) -> Option<Rgb8> {
        let held_out = ["#a8ff78", "#6b5a7a"].contains(&self.colour.as_str());
        let colour = match (self.group.as_str(), held_out) {
            ("faint by strong", false) => "#ffffff",
            ("strong by faint", false) => "#50606e",
            ("strong by strong", false) => "#ffd000",
            ("faint by faint", false) => "#7a4a52",
            ("faint by strong", true) => "#a8ff78",
            ("strong by faint", true) => "#6b5a7a",
            ("strong by strong", true) => "#ffc1f0",
            ("faint by faint", true) => "#3f6a6a",
            _ => return None,
        };
        Rgb8::from_hex(colour).ok()
    }
}

/// One of the changes a verdict must survive, and what came of it.
#[derive(Debug, Clone, Serialize)]
struct Changed {
    name: String,
    /// "pass", "fail", "unverified" or why there is no answer.
    status: String,
    failing_pct: f64,
    /// Only the limit on the share of text stopped a pass.
    text_share_only: bool,
    /// The estimate is High and the same colour. Always true for a given colour.
    same_colour: bool,
}

/// Where the numbers of a verdict come from, for the traces.
#[derive(Debug, Serialize)]
struct Trace {
    /// Failing pixels, and those compared with a colour nearer to the other line's.
    failing: usize,
    failing_by_other: usize,
    measured: usize,
    measured_by_other: usize,
    text: usize,
    text_of_other: usize,
    colour_is_other: bool,
    /// Text pixels of each line in cut and in whole parts.
    own_cut: usize,
    own_whole: usize,
    other_cut: usize,
    other_whole: usize,
}

#[derive(Debug, Serialize)]
struct Row {
    set: &'static str,
    name: String,
    file: &'static str,
    group: String,
    size: String,
    fill: String,
    #[serde(rename = "box")]
    box_kind: String,
    area: [u32; 4],
    hidden: bool,
    sampled: bool,
    true_failing_pct: Option<f64>,
    truth_fails: Option<bool>,
    /// "typed", "estimated" or "gradient".
    given: &'static str,
    colour: Option<String>,
    status: &'static str,
    reason: Option<String>,
    failing_pct: f64,
    typical: f64,
    seen: Option<[String; 2]>,
    #[serde(flatten)]
    look: Option<Seen>,
    changes: Vec<Changed>,
    trace: Option<Trace>,
    /// For a wrong FAIL of a typed gradient: the colours that failing pixels were
    /// compared with, and how many pixels each: those with about the colour of the
    /// background, and those far from it, which are ink.
    failing_with: BTreeMap<String, [usize; 2]>,
}

impl Row {
    /// Whether this is a PASS or a FAIL that gets the changes that search the text again.
    /// Every wrong one does. Of the right ones a sample does, and none on hidden letters,
    /// for which the design's rules have no limit.
    fn needs_changes(&self) -> bool {
        let fails = self.status == "fail";
        let is_wrong = self.truth_fails.is_some_and(|truth| truth != fails);
        (fails || self.status == "pass") && (is_wrong || (self.sampled && !self.hidden))
    }
}

/// What the conditions need to know about one measured area.
#[derive(Debug, Serialize)]
struct Seen {
    route: Route,
    /// The finder found the text in the image alone. An estimate is then its own, and
    /// not that of the fallback.
    separated: bool,
    rejected: bool,
    one_line_kept: bool,
    holds: bool,
    /// The text is not one colour.
    gradient: bool,
    mixed: bool,
    failing_pct_one_colour: f64,
    failing_pct_shifted: [f64; 2],
    /// Shares of the measured background near its median, and of the text near its colour.
    flat_background: f64,
    text_at_colour: f64,
    /// The largest difference from the median of 95% of the background.
    background_spread: u8,
    tallest: usize,
    strips: [f64; 2],
    neighbour: Neighbour,
    looks_outlined: bool,
    background: usize,
}

/// What the area is given: a colour, a gradient, or nothing.
#[derive(Clone, Copy)]
pub(crate) enum Given {
    Colour(Rgb8),
    Gradient(Gradient),
    Nothing,
}

/// Further from the median background than this is ink: what the finder calls standing out.
const INK_LEVELS: u8 = 48;

pub(crate) type Way = (Given, &'static str);

fn furthest(a: Rgb8, b: Rgb8) -> u8 {
    (a.r.abs_diff(b.r))
        .max(a.g.abs_diff(b.g))
        .max(a.b.abs_diff(b.b))
}

fn shifted(colour: Rgb8, by: i16) -> Rgb8 {
    let channel = |value: u8| (i16::from(value) + by).clamp(0, 255) as u8;
    Rgb8::new(channel(colour.r), channel(colour.g), channel(colour.b))
}

fn median(colours: &[Rgb8]) -> Rgb8 {
    let middle = |channel: fn(&Rgb8) -> u8| {
        let mut values: Vec<u8> = colours.iter().map(channel).collect();
        values.sort_unstable();
        values.get(values.len() / 2).copied().unwrap_or(0)
    };
    Rgb8::new(middle(|c| c.r), middle(|c| c.g), middle(|c| c.b))
}

fn share_near(colours: &[Rgb8], colour: Rgb8, levels: u8) -> f64 {
    let near = (colours.iter())
        .filter(|&&other| furthest(other, colour) <= levels)
        .count();
    near as f64 / colours.len().max(1) as f64
}

/// The area the page checks for what is given: `None` without a High colour.
pub(crate) fn flat_area(
    frame: &Frame,
    area: AreaBox,
    given: Given,
    memory: &mut AreaMemory,
) -> Result<Option<FlatArea>> {
    let of = |colour| FlatArea::new(area.x, area.y, area.width, area.height, colour);
    Ok(match given {
        Given::Colour(colour) => Some(of(colour)),
        Given::Gradient(gradient) => Some(of(gradient.from).with_gradient(gradient)),
        Given::Nothing => {
            let found = estimate_area_colour(frame, area, memory)?;
            (found.colour)
                .filter(|_| found.confidence == TextColourConfidence::High)
                .map(|colour| of(colour).with_estimated_colour())
        }
    })
}

/// The real answer. `None` when no background is left to measure.
fn check(
    frame: &Frame,
    area: FlatArea,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Result<Option<FlatAreaFinding>> {
    match check_flat_again(frame, &[area], config, memory) {
        Ok(result) => Ok(Some(result.areas[0].finding)),
        Err(FlatError::NoBackgroundPixels { .. }) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The eight changes of the box, inside the image (section 2 of the design).
fn moved_boxes(area: AreaBox, width: u32, height: u32) -> Vec<(String, AreaBox)> {
    let side = f64::from(area.width.min(area.height));
    let by = |part: f64, least: u32| ((part * side).round() as u32).max(least);
    let (small, large) = (by(0.06, 2), by(0.12, 4));
    let mut boxes = Vec::new();
    for (name, by) in [("6%", small), ("12%", large)] {
        // At least one pixel is left of a very small box.
        let across = by.min((area.width - 1) / 2);
        let down = by.min((area.height - 1) / 2);
        let smaller = AreaBox {
            x: area.x + across,
            y: area.y + down,
            width: area.width - 2 * across,
            height: area.height - 2 * down,
            angle: 0.0,
        };
        let (x, y) = (area.x.saturating_sub(by), area.y.saturating_sub(by));
        let larger = AreaBox {
            x,
            y,
            width: (area.x + area.width + by).min(width) - x,
            height: (area.y + area.height + by).min(height) - y,
            angle: 0.0,
        };
        boxes.push((format!("box in {name}"), smaller));
        boxes.push((format!("box out {name}"), larger));
    }
    let up = AreaBox {
        y: area.y.saturating_sub(large),
        ..area
    };
    let down = AreaBox {
        y: (area.y + large).min(height - area.height),
        ..area
    };
    let left = AreaBox {
        x: area.x.saturating_sub(large),
        ..area
    };
    let right = AreaBox {
        x: (area.x + large).min(width - area.width),
        ..area
    };
    for (name, moved) in [("up", up), ("down", down), ("left", left), ("right", right)] {
        boxes.push((format!("box {name}"), moved));
    }
    boxes
}

fn changed(
    name: String,
    frame: &Frame,
    area: AreaBox,
    given: Given,
    was: Rgb8,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Result<Changed> {
    let Some(flat) = flat_area(frame, area, given, memory)? else {
        return Ok(Changed {
            name,
            status: "no High colour".to_string(),
            failing_pct: 0.0,
            text_share_only: false,
            same_colour: false,
        });
    };
    let same_colour = !flat.estimated || furthest(flat.colour, was) <= SAME_COLOUR;
    let finding = check(frame, flat, config, memory)?;
    Ok(answer_to(name, finding, same_colour, config))
}

fn answer_to(
    name: String,
    finding: Option<FlatAreaFinding>,
    same_colour: bool,
    config: &FlatConfig,
) -> Changed {
    Changed {
        name,
        status: finding
            .map_or("no background", |f| f.status.label())
            .to_string(),
        failing_pct: finding.map_or(0.0, |f| f.failing_pct),
        text_share_only: finding.is_some_and(|f| {
            f.status == Status::Unverified
                && f.reason.is_none()
                && f.text_share > config.max_text_share
        }),
        same_colour,
    }
}

/// One picture, as it is and saved again.
struct Pictures {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    copies: Vec<(u8, Vec<u8>)>,
}

impl Pictures {
    fn load(path: &Path) -> Result<Self> {
        let (width, height, rgba) = load_rgba(path)?;
        let copies = (QUALITIES.iter())
            .map(|&quality| (quality, jpeg_copy(&rgba, width, quality)))
            .collect();
        Ok(Self {
            width,
            height,
            rgba,
            copies,
        })
    }
}

fn seen(area: &FlatArea, finding: &FlatAreaFinding, look: &Look, config: &FlatConfig) -> Seen {
    let share = |by: i16| failing_pct(&look.compared, config.threshold, |p| shifted(p.with, by));
    let behind: Vec<Rgb8> = look.compared.iter().map(|p| p.background).collect();
    let middle = median(&behind);
    let mut off: Vec<u8> = behind.iter().map(|&c| furthest(c, middle)).collect();
    off.sort_unstable();
    Seen {
        route: look.route,
        separated: look.separated,
        rejected: look.rejected,
        one_line_kept: look.one_line_kept,
        holds: look.holds,
        gradient: finding.text_colours.is_some() || area.gradient.is_some(),
        mixed: (finding.text_colours)
            .is_some_and(|colours| colours.change == core_probe::ColourChange::Mixed),
        failing_pct_one_colour: failing_pct(&look.compared, config.threshold, |_| area.colour),
        failing_pct_shifted: [share(COLOUR_STEP), share(-COLOUR_STEP)],
        flat_background: share_near(&behind, middle, EXACT_LEVELS),
        text_at_colour: share_near(&look.text, area.colour, EXACT_LEVELS),
        background_spread: off.get(off.len() * 95 / 100).copied().unwrap_or(0),
        tallest: look.tallest,
        strips: look.strips,
        neighbour: look.neighbour,
        looks_outlined: look.looks_outlined,
        background: look.compared.len(),
    }
}

fn fails(pixel: &Compared, config: &FlatConfig) -> bool {
    contrast_ratio(pixel.with, pixel.background) < config.threshold
}

fn trace(case: &Case, area: &FlatArea, look: &Look, config: &FlatConfig) -> Option<Trace> {
    let other = case.other_line()?;
    let own = Rgb8::from_hex(&case.colour).ok()?;
    let is_other = |colour: Rgb8| furthest(colour, other) < furthest(colour, own);
    let inside = |cut: bool, others: bool| {
        (look.parts.iter())
            .filter(|part| part.is_cut() == cut)
            .filter(|part| {
                let [r, g, b] = part.colour;
                is_other(Rgb8::new(r, g, b)) == others
            })
            .map(|part| part.inside)
            .sum()
    };
    Some(Trace {
        failing: look.compared.iter().filter(|p| fails(p, config)).count(),
        failing_by_other: (look.compared.iter())
            .filter(|p| fails(p, config) && is_other(p.with))
            .count(),
        measured: look.compared.len(),
        measured_by_other: look.compared.iter().filter(|p| is_other(p.with)).count(),
        text: look.text.len(),
        text_of_other: look.text.iter().filter(|&&c| is_other(c)).count(),
        colour_is_other: is_other(area.colour),
        own_cut: inside(true, false),
        own_whole: inside(false, false),
        other_cut: inside(true, true),
        other_whole: inside(false, true),
    })
}

/// Check one box in one way, and all the changes when it is a PASS or a FAIL.
fn check_one(
    set: &'static str,
    file: &'static str,
    case: &Case,
    pictures: &Pictures,
    (given, given_name): Way,
    has_truth: bool,
    memory: &mut AreaMemory,
) -> Result<Row> {
    let config = FlatConfig::default();
    let frame = Frame::new(pictures.width, pictures.height, &pictures.rgba)?;
    let [x, y, width, height] = case.area;
    let bounds = AreaBox {
        x,
        y,
        width,
        height,
        angle: 0.0,
    };
    let (true_failing_pct, truth_fails) = if has_truth {
        let (share, fails) = case.truth()?;
        (share, Some(fails))
    } else {
        (None, None)
    };
    let mut row = Row {
        set,
        name: case.name.clone(),
        file,
        group: case.group.clone(),
        size: case.size.clone(),
        fill: case.fill.clone(),
        box_kind: case.box_kind.clone(),
        area: case.area,
        hidden: case.is_hidden(),
        sampled: case.sampled,
        true_failing_pct,
        truth_fails,
        given: given_name,
        colour: None,
        status: "no High colour",
        reason: None,
        failing_pct: 0.0,
        typical: 0.0,
        seen: None,
        look: None,
        changes: Vec::new(),
        trace: None,
        failing_with: BTreeMap::new(),
    };
    let Some(flat) = flat_area(&frame, bounds, given, memory)? else {
        return Ok(row);
    };
    row.colour = Some(hex_colour(flat.colour));
    let Some(finding) = check(&frame, flat, &config, memory)? else {
        row.status = "no background";
        return Ok(row);
    };
    row.status = finding.status.label();
    row.reason = finding.reason.map(|reason| format!("{reason:?}"));
    row.failing_pct = finding.failing_pct;
    row.typical = finding.median_ratio;
    row.seen = (finding.seen_gradient).map(|seen| [seen.from, seen.to].map(hex_colour));
    if finding.background_pixel_count == 0 {
        return Ok(row);
    }
    let looked = look(&frame, &flat, &config, &finding, memory);
    let facts = seen(&flat, &finding, &looked, &config);
    row.look = Some(facts);
    row.trace = trace(case, &flat, &looked, &config);
    if flat.gradient.is_some() && finding.failed && truth_fails == Some(false) {
        let behind: Vec<Rgb8> = looked.compared.iter().map(|p| p.background).collect();
        let middle = median(&behind);
        for pixel in looked.compared.iter().filter(|p| fails(p, &config)) {
            let is_ink = furthest(pixel.background, middle) > INK_LEVELS;
            let counts = row.failing_with.entry(hex_colour(pixel.with)).or_default();
            counts[usize::from(is_ink)] += 1;
        }
    }
    if finding.status != Status::Unverified {
        for edge in EDGES {
            let mut wider = config;
            wider.edge_radius = edge;
            let finding = check(&frame, flat, &wider, memory)?;
            (row.changes).push(answer_to(format!("edge {edge}"), finding, true, &wider));
        }
    }
    Ok(row)
}

/// The changes of the box and of the file, for the rows of one box that are a PASS or a
/// FAIL. The ways share the text search of each changed box, which does not depend on them.
fn check_changes(rows: &mut [Row], ways: &[Way], pictures: &Pictures) -> Result<()> {
    let needed: Vec<usize> = (0..rows.len())
        .filter(|&row| rows[row].needs_changes())
        .collect();
    if needed.is_empty() {
        return Ok(());
    }
    let [x, y, width, height] = rows[0].area;
    let bounds = AreaBox {
        x,
        y,
        width,
        height,
        angle: 0.0,
    };
    let config = FlatConfig::default();
    let mut again = |name: String, rgba: &[u8], area: AreaBox| -> Result<()> {
        let frame = Frame::new(pictures.width, pictures.height, rgba)?;
        let memory = &mut AreaMemory::default();
        for &row in &needed {
            let was = Rgb8::from_hex(rows[row].colour.as_deref().context("a colour")?)?;
            let change = changed(
                name.clone(),
                &frame,
                area,
                ways[row].0,
                was,
                &config,
                memory,
            )?;
            rows[row].changes.push(change);
        }
        Ok(())
    };
    for (name, area) in moved_boxes(bounds, pictures.width, pictures.height) {
        again(name, &pictures.rgba, area)?;
    }
    for (quality, copy) in &pictures.copies {
        again(format!("jpeg {quality}"), copy, bounds)?;
    }
    Ok(())
}

/// Every way to check a box: its colour typed, estimated and, where the set has one,
/// its gradient typed.
pub(crate) fn ways_for(set: &str, case: &Case) -> Result<Vec<Way>> {
    let colour = Rgb8::from_hex(&format!("#{}", case.colour.trim_start_matches('#')))?;
    let mut ways = vec![
        (Given::Colour(colour), "typed"),
        (Given::Nothing, "estimated"),
    ];
    if let Some((from, to, across)) = fill_colours(set, &case.fill) {
        let gradient = Gradient {
            from: Rgb8::from_hex(from)?,
            to: Rgb8::from_hex(to)?,
            direction: if across {
                GradientDirection::LeftToRight
            } else {
                GradientDirection::TopToBottom
            },
        };
        ways.push((Given::Gradient(gradient), "gradient"));
    }
    Ok(ways)
}

/// All boxes of one picture file, in every way that applies.
fn check_picture(
    folder: &Path,
    set: &'static str,
    file: &'static str,
    cases: &[&Case],
) -> Result<Vec<Row>> {
    let first = cases[0];
    let own = first.set.as_deref().unwrap_or(set);
    let path = folder.join(own).join(format!("{}.{file}", first.name));
    let pictures = Pictures::load(&path).with_context(|| path.display().to_string())?;
    let mut rows = Vec::new();
    for case in cases {
        let memory = &mut AreaMemory::default();
        let ways = ways_for(if set == AUDIT { AUDIT } else { own }, case)?;
        let mut checked = (ways.iter())
            .map(|&way| check_one(set, file, case, &pictures, way, true, memory))
            .collect::<Result<Vec<_>>>()?;
        check_changes(&mut checked, &ways, &pictures)?;
        rows.extend(checked);
    }
    Ok(rows)
}

pub(crate) fn read_cases(output: &Path, set: &str) -> Result<Vec<Case>> {
    let file = if set == AUDIT {
        output.join("background-audit/truth.json")
    } else {
        output.join(set).join("cases.json")
    };
    let text = std::fs::read_to_string(&file)
        .with_context(|| format!("reading {}; draw the set first", file.display()))?;
    Ok(serde_json::from_str(&text)?)
}

/// Do the jobs on `threads` threads, and say now and then how far it is.
pub(crate) fn on_threads<J: Sync, R: Send>(
    jobs: &[J],
    threads: usize,
    work: impl Fn(&J) -> Result<Vec<R>> + Sync,
) -> Result<Vec<R>> {
    let next = AtomicUsize::new(0);
    let one_thread = || -> Result<Vec<(usize, Vec<R>)>> {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(index) else {
                return Ok(done);
            };
            if index.is_multiple_of(200) {
                eprintln!("{index} of {}", jobs.len());
            }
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
    Ok(answers.into_iter().flat_map(|(_, rows)| rows).collect())
}

fn write(output: &Path, set: &str, rows: &[Row]) -> Result<()> {
    let folder = output.join("sure-count");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(format!("{set}.json"));
    std::fs::write(&path, serde_json::to_string(rows)?)?;
    println!("{} checks in {}", rows.len(), path.display());
    Ok(())
}

/// Record the conditions on the named sets: drawn ones, `audit` or `corpus`.
///
/// # Errors
///
/// Returns an error for a set that is not opened yet or was not drawn.
pub fn run(repo_root: &Path, names: &[String]) -> Result<()> {
    let output = repo_root.join("target/detector-eval");
    let threads = std::thread::available_parallelism()?.get();
    for name in names {
        if name == CORPUS {
            write(&output, name, &corpus(repo_root, threads)?)?;
            continue;
        }
        if name == JPEG_CHECK {
            jpeg_check(repo_root, &output)?;
            continue;
        }
        if name == FIRST_WORDS {
            write(&output, name, &first_words(&output, threads)?)?;
            continue;
        }
        let set = (SETS.iter().chain([&AUDIT]))
            .find(|set| *set == name)
            .with_context(|| format!("{name} is not an opened set"))?;
        let mut cases = read_cases(&output, set)?;
        if set.starts_with("patch") {
            // Letters this large are nearly all of the work, and mistakes are in small ones.
            let mut large = 0..;
            cases.retain(|case| {
                case.size
                    .parse()
                    .is_ok_and(|cap: u32| cap < LARGE_PATCH_LETTERS)
                    || large
                        .next()
                        .is_some_and(|at: usize| (at / 3).is_multiple_of(7))
            });
        }
        for (index, case) in cases.iter_mut().enumerate() {
            // Mixed first, because a list goes through sizes and boxes in turn.
            let mixed = (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32;
            case.sampled = *set == AUDIT || mixed.is_multiple_of(SAMPLED);
        }
        let mut pictures: BTreeMap<(&str, &str), Vec<&Case>> = BTreeMap::new();
        for case in &cases {
            let own = case.set.as_deref().unwrap_or(set);
            pictures.entry((own, &case.name)).or_default().push(case);
        }
        let mut jobs: Vec<(&Vec<&Case>, &'static str)> = (pictures.values())
            .flat_map(|cases| [(cases, "png"), (cases, "jpg")])
            .collect();
        // The largest first, so that no thread ends with a long one.
        jobs.sort_by_key(|(cases, _)| {
            let size = |case: &&Case| u64::from(case.area[2]) * u64::from(case.area[3]);
            std::cmp::Reverse(cases.iter().map(size).sum::<u64>())
        });
        let rows = on_threads(&jobs, threads, |&(cases, file)| {
            check_picture(&output, set, file, cases)
        })?;
        write(&output, name, &rows)?;
    }
    Ok(())
}

/// How far our JPEG copies are from those of Pillow, on ten pictures of each of two sets.
fn jpeg_check(repo_root: &Path, output: &Path) -> Result<()> {
    for quality in QUALITIES {
        let (mut close, mut channels, mut sum) = (0usize, 0usize, 0u64);
        for set in ["gradient-dev", "sky-dev"] {
            let cases = read_cases(output, set)?;
            for case in cases.iter().step_by(cases.len() / 10).take(10) {
                let path = output.join(set).join(format!("{}.png", case.name));
                let (width, _, rgba) = load_rgba(&path)?;
                let theirs = saved_again(repo_root, &path, quality)?.rgba;
                let ours = jpeg_copy(&rgba, width, quality);
                let is_colour = |&(index, _): &(usize, _)| index % 4 != 3;
                let pairs = ours.iter().zip(&theirs).enumerate();
                for (_, (a, b)) in pairs.filter(is_colour) {
                    channels += 1;
                    sum += u64::from(a.abs_diff(*b));
                    close += usize::from(a.abs_diff(*b) <= 2);
                }
            }
        }
        println!(
            "quality {quality}: {:.2}% of the values are within 2 levels, mean difference {:.3}",
            100.0 * close as f64 / channels as f64,
            sum as f64 / channels as f64
        );
    }
    Ok(())
}

/// The first words of fading lines with the typed gradient, without the slow changes.
fn first_words(output: &Path, threads: usize) -> Result<Vec<Row>> {
    let cases: Vec<Case> = (read_cases(output, FIRST_WORDS_SET)?.into_iter())
        .filter(|case| case.fill == "vanish" && case.box_kind == "word")
        .collect();
    let jobs: Vec<(&Case, &'static str)> = (cases.iter())
        .flat_map(|case| [(case, "png"), (case, "jpg")])
        .collect();
    on_threads(&jobs, threads, |&(case, file)| {
        let path = output
            .join(FIRST_WORDS_SET)
            .join(format!("{}.{file}", case.name));
        let pictures = Pictures::load(&path)?;
        let (from, to, _) = fill_colours(FIRST_WORDS_SET, &case.fill).context("two colours")?;
        let gradient = Gradient {
            from: Rgb8::from_hex(from)?,
            to: Rgb8::from_hex(to)?,
            direction: GradientDirection::LeftToRight,
        };
        let way = (Given::Gradient(gradient), "gradient");
        let memory = &mut AreaMemory::default();
        let row = check_one(FIRST_WORDS, file, case, &pictures, way, true, memory)?;
        Ok(vec![row])
    })
}

/// The labelled lines of the corpus. They have no true verdict.
fn corpus(repo_root: &Path, threads: usize) -> Result<Vec<Row>> {
    let images = load_images(repo_root)?;
    on_threads(&images, threads, |image| {
        let pictures = Pictures::load(&image.path)?;
        let mut rows = Vec::new();
        for (index, label) in image.labels.iter().enumerate() {
            let a = label.area;
            let case = Case::unknown(
                format!("{} line {}", image.name, index + 1),
                "labelled",
                [a.x, a.y, a.width, a.height],
            );
            let colour = Rgb8::new(label.colour.r, label.colour.g, label.colour.b);
            let memory = &mut AreaMemory::default();
            let ways = [
                (Given::Colour(colour), "typed"),
                (Given::Nothing, "estimated"),
            ];
            let mut checked = (ways.iter())
                .map(|&way| check_one(CORPUS, "", &case, &pictures, way, false, memory))
                .collect::<Result<Vec<_>>>()?;
            check_changes(&mut checked, &ways, &pictures)?;
            rows.extend(checked);
        }
        Ok(rows)
    })
}

/// Rounds of the time measurement for the lines of about the median size, of which the
/// middle one counts. The other lines are timed once.
const ROUNDS: usize = 7;
/// So many lines on each side of the median.
const NEAR_MEDIAN: usize = 1;

#[derive(Debug, Clone, Copy)]
struct Times {
    pixels: u64,
    /// Milliseconds: a whole check with an estimate, one with a given colour, one more
    /// measurement of the same text, and one JPEG copy of the picture.
    estimated: f64,
    typed: f64,
    edge: f64,
    jpeg: f64,
    /// The twelve changes that repeat something, one after the other, on one thread.
    changes: [f64; 2],
}

fn middle(mut values: Vec<f64>) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    values[values.len() / 2]
}

fn milliseconds(rounds: usize, mut work: impl FnMut() -> Result<()>) -> Result<f64> {
    let mut times = Vec::new();
    for _ in 0..rounds {
        let start = Instant::now();
        work()?;
        times.push(1000.0 * start.elapsed().as_secs_f64());
    }
    Ok(middle(times))
}

/// Time the check of every labelled corpus line on one thread, and print the
/// middle of all lines and the line whose area is the median.
///
/// # Errors
///
/// Returns an error if a picture cannot be read.
pub fn time(repo_root: &Path) -> Result<()> {
    let config = FlatConfig::default();
    let images = load_images(repo_root)?;
    let mut sizes: Vec<u64> = (images.iter().flat_map(|image| &image.labels))
        .map(|label| u64::from(label.area.width) * u64::from(label.area.height))
        .collect();
    sizes.sort_unstable();
    let half = sizes.len() / 2;
    let near = sizes[half - NEAR_MEDIAN]..=sizes[half + NEAR_MEDIAN];
    let mut all: Vec<Times> = Vec::new();
    for image in images {
        let (width, height, rgba) = load_rgba(&image.path)?;
        let frame = Frame::new(width, height, &rgba)?;
        let jpeg = milliseconds(ROUNDS, || {
            std::hint::black_box(jpeg_copy(&rgba, width, 90));
            Ok(())
        })?;
        for label in &image.labels {
            let a = label.area;
            let pixels = u64::from(a.width) * u64::from(a.height);
            let rounds = if near.contains(&pixels) { ROUNDS } else { 1 };
            let area = AreaBox {
                x: a.x,
                y: a.y,
                width: a.width,
                height: a.height,
                angle: 0.0,
            };
            let colour = Rgb8::new(label.colour.r, label.colour.g, label.colour.b);
            let one = |area: AreaBox, given: Given| -> Result<()> {
                let memory = &mut AreaMemory::default();
                if let Some(flat) = flat_area(&frame, area, given, memory)? {
                    std::hint::black_box(check(&frame, flat, &config, memory)?);
                }
                Ok(())
            };
            let ways = [Given::Colour(colour), Given::Nothing];
            let memory = &mut AreaMemory::default();
            let flat = FlatArea::new(a.x, a.y, a.width, a.height, colour);
            check(&frame, flat, &config, memory)?;
            let mut edge_radius = 2;
            let edge = milliseconds(rounds, || {
                // A new radius every time, so that no answer comes from memory.
                edge_radius += 1;
                let mut wider = config;
                wider.edge_radius = edge_radius;
                check(&frame, flat, &wider, memory).map(|_| ())
            })?;
            let mut changes = [0.0; 2];
            for (total, given) in changes.iter_mut().zip(ways) {
                let boxes = moved_boxes(area, width, height);
                let moved = milliseconds(rounds, || {
                    (boxes.iter()).try_for_each(|&(_, area)| one(area, given))
                })?;
                let same = milliseconds(rounds, || one(area, given))?;
                *total = moved + 2.0 * edge + 2.0 * (jpeg + same);
            }
            all.push(Times {
                pixels,
                typed: milliseconds(rounds, || one(area, ways[0]))?,
                estimated: milliseconds(rounds, || one(area, ways[1]))?,
                edge,
                jpeg,
                changes,
            });
        }
    }
    all.sort_by_key(|times| times.pixels);
    println!(
        "{:26} {:>9} {:>9} {:>9} {:>7} {:>7} {:>13} {:>13}",
        "ms, one thread",
        "pixels",
        "estimated",
        "typed",
        "edge",
        "jpeg",
        "14 estimated",
        "14 typed"
    );
    let show = |name: &str, t: Times| {
        println!(
            "{name:26} {:>9} {:>9.1} {:>9.1} {:>7.1} {:>7.1} {:>13.0} {:>13.0}",
            t.pixels, t.estimated, t.typed, t.edge, t.jpeg, t.changes[1], t.changes[0]
        );
    };
    let of = |part: fn(&Times) -> f64| middle(all.iter().map(part).collect());
    show("the median area", all[all.len() / 2]);
    show("one area smaller", all[all.len() / 2 - 1]);
    show("one area larger", all[all.len() / 2 + 1]);
    show("the largest area", all[all.len() - 1]);
    let typical = Times {
        pixels: all[all.len() / 2].pixels,
        estimated: of(|t| t.estimated),
        typed: of(|t| t.typed),
        edge: of(|t| t.edge),
        jpeg: of(|t| t.jpeg),
        changes: [of(|t| t.changes[0]), of(|t| t.changes[1])],
    };
    show("the middle of each column", typical);
    for (name, which) in [("typed", 0), ("estimated", 1)] {
        let slow = all.iter().filter(|t| t.changes[which] > 2000.0).count();
        println!(
            "{name}: {slow} of {} areas take over 2 s for the changes",
            all.len()
        );
    }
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
    fn a_box_is_changed_by_its_shorter_side_and_stays_in_the_image() {
        // 6% of 100 is 6 and 12% is 12.
        let boxes = moved_boxes(area(50, 5, 200, 100), 255, 1000);
        let expected = [
            area(56, 11, 188, 88),
            area(44, 0, 211, 111),
            area(62, 17, 176, 76),
            area(38, 0, 217, 117),
            area(50, 0, 200, 100),
            area(50, 17, 200, 100),
            area(38, 5, 200, 100),
            area(55, 5, 200, 100),
        ];
        assert_eq!(boxes.into_iter().map(|b| b.1).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_small_box_changes_by_two_and_four_pixels() {
        // 6% and 12% of 20 are 1.2 and 2.4, so the least amounts count.
        let boxes = moved_boxes(area(50, 50, 60, 20), 500, 500);
        assert_eq!(boxes[0].1, area(52, 52, 56, 16));
        assert_eq!(boxes[2].1, area(54, 54, 52, 12));
        assert_eq!(boxes[4].1, area(50, 46, 60, 20));
    }

    #[test]
    fn a_colour_moves_in_every_channel_and_stops_at_the_ends() {
        let colour = Rgb8::new(3, 100, 250);
        assert_eq!(shifted(colour, 8), Rgb8::new(11, 108, 255));
        assert_eq!(shifted(colour, -8), Rgb8::new(0, 92, 242));
    }
}
