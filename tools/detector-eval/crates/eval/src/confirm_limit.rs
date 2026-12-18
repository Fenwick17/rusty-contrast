//! Rule S for the typed-colour text-share limit (`docs/CONFIRM-LIMIT-NOTE.md`,
//! "Experiment: rule S"). Evaluation-only; it changes nothing in the core.
//!
//! Every line is checked twice, with its truth colour typed and with the
//! background (the median of the estimator's ring) typed, under the current
//! rule and with the 40% limit off. Rule S lets a PASS that only the limit
//! blocks through when the typed colour passes the estimator's stroke test.
//! That test is private to the core, so it is reached through the public
//! `estimate_text_colour` on a two-colour copy of the frame (see
//! [`passes_stroke_test`]).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use contrasty_core::report::AreaBox;
use contrasty_core::{
    AreaMemory, FlatArea, FlatConfig, Frame, Rgb8, TEXT_COLOUR_RING_FRACTION, TEXT_COLOUR_RING_MIN,
    TEXT_COLOUR_TOLERANCE, check_flat_again, estimate_text_colour, hex_colour,
};
use detector_eval_corpus::decode_rgb;
use serde::{Deserialize, Serialize};

use crate::colour_estimate::CORRECT_CHANNEL_TOLERANCE;
use crate::colour_eval::load_images;

/// Smallest inside-minus-ring share for a truth line to claim a model box.
const MIN_MATCH_SCORE: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Verdict {
    Pass,
    Fail,
    CantConfirm,
}

#[derive(Debug, Serialize)]
struct Case {
    image: String,
    line: u32,
    typed: &'static str,
    colour: String,
    area: [u32; 4],
    text_share: f64,
    current: Verdict,
    current_reason: Option<String>,
    no_limit: Verdict,
    no_limit_reason: Option<String>,
    stroke: bool,
    rule_s: Verdict,
}

#[derive(Debug, Deserialize)]
struct AreasFile {
    areas: Vec<AreasBox>,
    settings: Option<AreasSettings>,
}

#[derive(Debug, Deserialize)]
struct AreasBox {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct AreasSettings {
    threshold: Option<f64>,
    text_tolerance: Option<u8>,
    edge_radius: Option<u32>,
    max_failing_pct: Option<f64>,
}

/// Run over the corpus and the photos in `dir` (`truth.md` and areas files),
/// write `target/detector-eval/confirm-limit.json` and print a summary.
///
/// # Errors
///
/// Returns an error if an input cannot be read, a box does not match, or the
/// typed tolerance differs from the estimator's.
pub fn run(repo_root: &Path, dir: &Path) -> Result<()> {
    let mut cases = Vec::new();
    let config = FlatConfig::default();
    for image in load_images(repo_root)? {
        let (width, height, rgba) = load_rgba(&image.path)?;
        let frame = Frame::new(width, height, &rgba).context("building the frame")?;
        for (index, label) in image.labels.iter().enumerate() {
            let line = u32::try_from(index + 1)?;
            check_line(
                &frame,
                &image.name,
                line,
                label.area,
                label.colour,
                &config,
                &mut cases,
            )?;
        }
    }

    for (label, path, config, lines) in photo_lines(dir)? {
        let (width, height, rgba) = load_rgba(&path)?;
        let frame = Frame::new(width, height, &rgba).context("building the frame")?;
        for (line, area, fill) in lines {
            check_line(&frame, &label, line, area, fill, &config, &mut cases)?;
        }
    }

    let out_dir = repo_root.join("target/detector-eval");
    std::fs::create_dir_all(&out_dir)?;
    let out = out_dir.join("confirm-limit.json");
    std::fs::write(&out, serde_json::to_string_pretty(&cases)?)?;
    summarise(&cases);
    println!("wrote {}", out.display());
    Ok(())
}

/// A photo's label and path, its settings, and each line's number, box and fill.
type PhotoLines = (String, PathBuf, FlatConfig, Vec<(u32, AreaBox, Rgb8)>);

/// The photos in `dir`, each line matched to its box in the areas file.
pub(crate) fn photo_lines(dir: &Path) -> Result<Vec<PhotoLines>> {
    let truth_text = std::fs::read_to_string(dir.join("truth.md")).context("reading truth.md")?;
    let mut photos = Vec::new();
    for (number, (name, lines)) in parse_truth(&truth_text)?.into_iter().enumerate() {
        let label = format!("H{}", number + 1);
        let path = dir.join(format!("{name}.areas.json"));
        let (config, boxes) = load_areas(&path)?;
        let image = dir.join(&name);
        let (width, height, rgba) = load_rgba(&image)?;
        let frame = Frame::new(width, height, &rgba).context("building the frame")?;
        let matched = (lines.iter().zip(assign(&frame, &lines, &boxes)))
            .map(|(&(line, fill), chosen)| {
                let chosen = chosen.with_context(|| format!("{label} line {line} has no box"))?;
                Ok((line, boxes[chosen], fill))
            })
            .collect::<Result<Vec<_>>>()?;
        photos.push((label, image, config, matched));
    }
    Ok(photos)
}

/// The settings and boxes of one areas file.
pub(crate) fn load_areas(path: &Path) -> Result<(FlatConfig, Vec<AreaBox>)> {
    let file: AreasFile = serde_json::from_str(
        &std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("parsing {}", path.display()))?;
    let boxes = (file.areas.iter())
        .map(|a| AreaBox {
            x: a.x,
            y: a.y,
            width: a.width,
            height: a.height,
            angle: 0.0,
        })
        .collect();
    Ok((config_from(file.settings.as_ref()), boxes))
}

pub(crate) fn load_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let rgb = decode_rgb(path)?;
    let (width, height) = rgb.dimensions();
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for pixel in rgb.pixels() {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    Ok((width, height, rgba))
}

fn config_from(settings: Option<&AreasSettings>) -> FlatConfig {
    let mut config = FlatConfig::default();
    if let Some(s) = settings {
        if let Some(v) = s.threshold {
            config.threshold = v;
        }
        if let Some(v) = s.text_tolerance {
            config.text_tolerance = v;
        }
        if let Some(v) = s.edge_radius {
            config.edge_radius = v;
        }
        if let Some(v) = s.max_failing_pct {
            config.max_failing_pct = v;
        }
    }
    config
}

fn check_line(
    frame: &Frame,
    image: &str,
    line: u32,
    area: AreaBox,
    truth: Rgb8,
    config: &FlatConfig,
    cases: &mut Vec<Case>,
) -> Result<()> {
    if config.text_tolerance != TEXT_COLOUR_TOLERANCE {
        bail!("{image}: typed tolerance differs from the estimator's");
    }
    self_check(frame, area, image, line)?;
    let background = ring_median(frame, area).context("empty ring")?;
    for (typed, colour) in [("truth", truth), ("background", background)] {
        let (current, current_reason, text_share) = verdict(frame, area, colour, config)?;
        let mut no_limit_config = *config;
        no_limit_config.max_text_share = 1.0;
        let (no_limit, no_limit_reason, _) = verdict(frame, area, colour, &no_limit_config)?;
        let stroke = passes_stroke_test(frame, area, colour, config.text_tolerance)?;
        let rule_s = if no_limit == Verdict::Pass && current != Verdict::Pass {
            if stroke { Verdict::Pass } else { current }
        } else {
            no_limit
        };
        cases.push(Case {
            image: image.to_string(),
            line,
            typed,
            colour: hex_colour(colour),
            area: [area.x, area.y, area.width, area.height],
            text_share,
            current,
            current_reason,
            no_limit,
            no_limit_reason,
            stroke,
            rule_s,
        });
    }
    Ok(())
}

fn verdict(
    frame: &Frame,
    area: AreaBox,
    colour: Rgb8,
    config: &FlatConfig,
) -> Result<(Verdict, Option<String>, f64)> {
    let flat = FlatArea::new(area.x, area.y, area.width, area.height, colour);
    let mut memory = AreaMemory::default();
    let result = check_flat_again(frame, &[flat], config, &mut memory)?;
    let finding = &result.areas[0].finding;
    let verdict = match finding.status.label() {
        "pass" => Verdict::Pass,
        "fail" => Verdict::Fail,
        _ => Verdict::CantConfirm,
    };
    Ok((
        verdict,
        finding.reason.map(|r| format!("{r:?}")),
        finding.text_share,
    ))
}

/// Whether `colour` passes the estimator's stroke test in `area`.
///
/// The copy keeps the frame size and the box; inside the box every pixel within
/// `tolerance` of `colour` becomes exactly `colour` and everything else a far
/// colour. The test's mask, box and image height are then those of the photo,
/// the colour's bucket holds only `colour`, and the ring median is the far
/// colour, so `colour` is a returned candidate exactly when the test accepts it.
fn passes_stroke_test(frame: &Frame, area: AreaBox, colour: Rgb8, tolerance: u8) -> Result<bool> {
    let far = |c: u8| if c < 128 { 255 } else { 0 };
    let far = [far(colour.r), far(colour.g), far(colour.b), 255];
    let (width, height) = (frame.width(), frame.height());
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for _ in 0..width as usize * height as usize {
        rgba.extend_from_slice(&far);
    }
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let p = frame.pixel(x, y).context("pixel")?.rgb();
            if p.r.abs_diff(colour.r) <= tolerance
                && p.g.abs_diff(colour.g) <= tolerance
                && p.b.abs_diff(colour.b) <= tolerance
            {
                let i = (y as usize * width as usize + x as usize) * 4;
                rgba[i..i + 3].copy_from_slice(&[colour.r, colour.g, colour.b]);
            }
        }
    }
    let copy = Frame::new(width, height, &rgba).context("copy frame")?;
    let estimate = estimate_text_colour(&copy, area)?;
    Ok(estimate.candidates.iter().any(|c| c.colour == colour))
}

/// Every candidate the estimator returns on the photo passed the stroke test
/// there, so it must pass on its copy too.
fn self_check(frame: &Frame, area: AreaBox, image: &str, line: u32) -> Result<()> {
    let estimate = estimate_text_colour(frame, area)?;
    for candidate in &estimate.candidates {
        if !passes_stroke_test(frame, area, candidate.colour, TEXT_COLOUR_TOLERANCE)? {
            bail!(
                "{image} line {line}: self-check failed for {}",
                hex_colour(candidate.colour)
            );
        }
    }
    Ok(())
}

/// Per-channel median of the estimator's ring round the box.
fn ring_median(frame: &Frame, area: AreaBox) -> Option<Rgb8> {
    let pad = ((TEXT_COLOUR_RING_FRACTION * f64::from(area.height)).round() as u32)
        .max(TEXT_COLOUR_RING_MIN);
    let left = area.x.saturating_sub(pad);
    let top = area.y.saturating_sub(pad);
    let right = (area.x + area.width + pad).min(frame.width());
    let bottom = (area.y + area.height + pad).min(frame.height());
    let mut channels: [Vec<u8>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for y in top..bottom {
        for x in left..right {
            let inside =
                x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height;
            if inside {
                continue;
            }
            let p = frame.pixel(x, y)?.rgb();
            channels[0].push(p.r);
            channels[1].push(p.g);
            channels[2].push(p.b);
        }
    }
    if channels[0].is_empty() {
        return None;
    }
    let [r, g, b] = channels.map(|mut values| {
        values.sort_unstable();
        let n = values.len();
        if n % 2 == 1 {
            values[n / 2]
        } else {
            (u16::from(values[n / 2 - 1]) + u16::from(values[n / 2])).div_ceil(2) as u8
        }
    });
    Some(Rgb8::new(r, g, b))
}

/// Match truth lines to boxes as in the solid baseline: the one-to-one match
/// with the largest total of (truth colour inside minus around), each pair at
/// least [`MIN_MATCH_SCORE`]; lines with the same fill take their boxes in
/// reading order.
fn assign(frame: &Frame, lines: &[(u32, Rgb8)], boxes: &[AreaBox]) -> Vec<Option<usize>> {
    let scores: Vec<Vec<f64>> = (lines.iter())
        .map(|&(_, fill)| {
            (boxes.iter())
                .map(|&area| share(frame, area, fill, false) - share(frame, area, fill, true))
                .collect()
        })
        .collect();
    let mut best = (0.0, vec![None; lines.len()]);
    let mut current = vec![None; lines.len()];
    let mut used = vec![false; boxes.len()];
    search(0, 0.0, &scores, &mut current, &mut used, &mut best);
    let mut assignment = best.1;
    for l in 0..lines.len() {
        let same: Vec<usize> = (0..lines.len())
            .filter(|&o| lines[o].1 == lines[l].1 && assignment[o].is_some())
            .collect();
        if same.len() < 2 || same[0] != l {
            continue;
        }
        let mut chosen: Vec<usize> = same.iter().filter_map(|&o| assignment[o]).collect();
        chosen.sort_by_key(|&b| (boxes[b].y, boxes[b].x));
        for (o, b) in same.into_iter().zip(chosen) {
            assignment[o] = Some(b);
        }
    }
    assignment
}

fn search(
    line: usize,
    total: f64,
    scores: &[Vec<f64>],
    current: &mut Vec<Option<usize>>,
    used: &mut Vec<bool>,
    best: &mut (f64, Vec<Option<usize>>),
) {
    if line == scores.len() {
        if total > best.0 {
            *best = (total, current.clone());
        }
        return;
    }
    current[line] = None;
    search(line + 1, total, scores, current, used, best);
    for (b, &score) in scores[line].iter().enumerate() {
        if score >= MIN_MATCH_SCORE && !used[b] {
            used[b] = true;
            current[line] = Some(b);
            search(line + 1, total + score, scores, current, used, best);
            used[b] = false;
        }
    }
    current[line] = None;
}

/// Share of `fill` (within 16 per channel) inside the box, or in a band round
/// it as wide as the box is high when `ring` is set.
fn share(frame: &Frame, area: AreaBox, fill: Rgb8, ring: bool) -> f64 {
    let pad = if ring { area.height } else { 0 };
    let (x0, y0) = (area.x.saturating_sub(pad), area.y.saturating_sub(pad));
    let x1 = (area.x + area.width + pad).min(frame.width());
    let y1 = (area.y + area.height + pad).min(frame.height());
    let (mut hits, mut total) = (0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let inside =
                x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height;
            if inside == ring {
                continue;
            }
            total += 1;
            let close = frame.pixel(x, y).is_some_and(|p| {
                let p = p.rgb();
                p.r.abs_diff(fill.r) <= CORRECT_CHANNEL_TOLERANCE
                    && p.g.abs_diff(fill.g) <= CORRECT_CHANNEL_TOLERANCE
                    && p.b.abs_diff(fill.b) <= CORRECT_CHANNEL_TOLERANCE
            });
            hits += usize::from(close);
        }
    }
    if total == 0 {
        0.0
    } else {
        hits as f64 / total as f64
    }
}

/// An image name and its `(line number, fill)` pairs.
type TruthImage = (String, Vec<(u32, Rgb8)>);

/// Parse `truth.md`: an image name line, then `N "text" font #hex (note)`.
fn parse_truth(text: &str) -> Result<Vec<TruthImage>> {
    let mut images: Vec<TruthImage> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let first = line.split_whitespace().next().unwrap_or_default();
        let Ok(number) = first.parse::<u32>() else {
            images.push((line.to_string(), Vec::new()));
            continue;
        };
        let hash = line.rfind('#').context("truth line has no #hex")?;
        let hex = line.get(hash + 1..hash + 7).context("short #hex")?;
        let value = u32::from_str_radix(hex, 16).context("bad truth hex")?;
        let fill = Rgb8::new((value >> 16) as u8, (value >> 8) as u8, value as u8);
        let image = images.last_mut().context("truth line before an image")?;
        image.1.push((number, fill));
    }
    // Entries without numbered lines are notes or other photos.
    images.retain(|(_, lines)| !lines.is_empty());
    Ok(images)
}

fn summarise(cases: &[Case]) {
    let background: Vec<&Case> = cases.iter().filter(|c| c.typed == "background").collect();
    let count = |list: &[&Case], f: &dyn Fn(&Case) -> bool| list.iter().filter(|c| f(c)).count();
    println!(
        "lines {}  background typed: current PASS {}  no-limit PASS {}  S PASS {}",
        background.len(),
        count(&background, &|c| c.current == Verdict::Pass),
        count(&background, &|c| c.no_limit == Verdict::Pass),
        count(&background, &|c| c.rule_s == Verdict::Pass),
    );
    for c in cases {
        if c.current != c.no_limit || c.current != c.rule_s || c.text_share > 0.40 {
            println!(
                "{} line {} {} {} share {:.3}: current {:?} no-limit {:?} stroke {} S {:?}",
                c.image,
                c.line,
                c.typed,
                c.colour,
                c.text_share,
                c.current,
                c.no_limit,
                c.stroke,
                c.rule_s
            );
        }
    }
    let h2 = cases
        .iter()
        .find(|c| c.image == "H2" && c.line == 1 && c.typed == "truth");
    let changed = cases
        .iter()
        .filter(|c| c.current != c.rule_s)
        .filter(|c| !(c.image == "H2" && c.line == 1 && c.typed == "truth"))
        .count();
    let c1 = h2.is_some_and(|c| c.rule_s == Verdict::Pass);
    let c2 = background.iter().all(|c| c.rule_s != Verdict::Pass);
    println!(
        "success: (1) H2 line 1 PASS {c1}  (2) no background PASS {c2}  (3) other changes {changed}"
    );
}
