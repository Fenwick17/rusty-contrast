//! Dev-only: how the shipped check does on drawn gradient text and on the corpus.
//!
//! See "Gradient text from the image alone" in `docs/DETECTOR-EVAL.md`. The sets
//! are drawn by `tools/detector-eval/gradient-cases.py`. The sets with two lines
//! close together are from `neighbour-cases.py`, text on a sky is from
//! `sky-cases.py`, lines with a shadow or an outline from `shadow-cases.py`, and
//! letters hidden by their own colour from `patch-cases.py`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use framecheck_core::report::AreaBox;
use framecheck_core::{
    AreaMemory, FlatArea, FlatConfig, Frame, Rgb8, TextColourConfidence, check_flat_again,
    estimate_area_colour,
};
use serde::Deserialize;

use crate::candidates::EvalPaths;
use crate::colour_box_robustness::{Perturbation, cached_model_output, perturb};
use crate::colour_eval;
use detector_eval_corpus::decode_rgb;

#[derive(Debug, Deserialize)]
struct Measurement {
    status: String,
}

#[derive(Debug, Deserialize)]
struct Truth {
    #[serde(rename = "box")]
    whole_box: Measurement,
}

#[derive(Debug, Deserialize)]
struct Case {
    name: String,
    group: String,
    font: String,
    size: String,
    fill: String,
    /// One of the colours of the fill, as a user would give it.
    colour: String,
    #[serde(rename = "box")]
    box_kind: String,
    area: [u32; 4],
    truth: Truth,
}

/// The largest difference between two colours in any one channel.
fn furthest_channel(a: Rgb8, b: Rgb8) -> u8 {
    (a.r.abs_diff(b.r))
        .max(a.g.abs_diff(b.g))
        .max(a.b.abs_diff(b.b))
}

/// Whether the colour estimated for an area is close to its true colour.
fn estimate_answer(
    frame: &Frame,
    area: AreaBox,
    truth: Rgb8,
    memory: &mut AreaMemory,
) -> Result<&'static str> {
    let estimate = estimate_area_colour(frame, area, memory)?;
    let right = (estimate.colour).is_some_and(|colour| furthest_channel(colour, truth) <= 16);
    Ok(match (estimate.confidence, right) {
        (TextColourConfidence::High, true) => "High, right",
        (TextColourConfidence::High, false) => "High, wrong",
        _ => "not High",
    })
}

/// Answers per row: pass, fail, unverified, no colour.
type Tally = BTreeMap<String, [usize; 4]>;

/// What a run found: the answers counted, and a line for each one worth a look.
#[derive(Default)]
struct Findings {
    tally: Tally,
    colours: BTreeMap<&'static str, usize>,
    lines: Vec<String>,
}

/// Check every item, shared between all of the cores, and print the lines in a
/// fixed order so that two runs can be compared.
fn check_all<T: Sync>(
    items: &[T],
    check_one: impl Fn(&T, &mut Findings) -> Result<()> + Sync,
) -> Result<Findings> {
    let next = AtomicUsize::new(0);
    let work = || -> Result<Findings> {
        let mut found = Findings::default();
        while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
            check_one(item, &mut found)?;
        }
        Ok(found)
    };
    let threads = std::thread::available_parallelism()?.get();
    let parts: Vec<Result<Findings>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        (workers.into_iter())
            .map(|worker| worker.join().expect("a worker panicked"))
            .collect()
    });
    let mut all = Findings::default();
    for part in parts {
        let part = part?;
        for (key, counts) in part.tally {
            let total = all.tally.entry(key).or_default();
            for (total, count) in total.iter_mut().zip(counts) {
                *total += count;
            }
        }
        for (answer, count) in part.colours {
            *all.colours.entry(answer).or_default() += count;
        }
        all.lines.extend(part.lines);
    }
    all.lines.sort();
    for line in &all.lines {
        println!("{line}");
    }
    Ok(all)
}

fn check(
    frame: &Frame,
    area: AreaBox,
    colour: Rgb8,
    estimated: bool,
    memory: &mut AreaMemory,
) -> Result<&'static str> {
    let mut flat = FlatArea::new(area.x, area.y, area.width, area.height, colour);
    flat.estimated = estimated;
    let result = check_flat_again(frame, &[flat], &FlatConfig::default(), memory)?;
    Ok(result.areas[0].finding.status.label())
}

/// What the page shows when nobody gives a colour.
fn automatic(frame: &Frame, area: AreaBox, memory: &mut AreaMemory) -> Result<&'static str> {
    let estimate = estimate_area_colour(frame, area, memory)?;
    match (estimate.confidence, estimate.colour) {
        (TextColourConfidence::High, Some(colour)) => check(frame, area, colour, true, memory),
        _ => Ok("no colour"),
    }
}

fn add(tally: &mut Tally, key: String, status: &str) {
    let column = match status {
        "pass" => 0,
        "fail" => 1,
        "unverified" => 2,
        _ => 3,
    };
    tally.entry(key).or_default()[column] += 1;
}

fn print(title: &str, tally: &Tally) {
    println!("\n{title:44}  pass  fail unver  none");
    for (key, [pass, fail, unverified, none]) in tally {
        println!("{key:44} {pass:5} {fail:5} {unverified:5} {none:5}");
    }
}

/// Run one drawn set, or the corpus with `--real`.
///
/// # Errors
///
/// Returns an error if the set was not drawn or an image cannot be read.
pub fn run(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let asked = |flag: &str| std::env::args().any(|arg| arg == flag);
    if asked("--real") {
        return real_images(repo_root);
    }
    let name = match (asked("--steep"), asked("--held-out"), asked("--final")) {
        (_, false, _) if asked("--patch") => "patch-dev",
        (_, true, _) if asked("--patch") => "patch-held-out",
        (_, false, _) if asked("--shadow") => "shadow-dev",
        (_, true, _) if asked("--shadow") => "shadow-held-out",
        (_, false, _) if asked("--sky") => "sky-dev",
        (_, true, _) if asked("--sky") => "sky-held-out",
        (_, false, _) if asked("--neighbour") => "neighbour-dev",
        (_, true, _) if asked("--neighbour") => "neighbour-held-out",
        (_, _, true) => "steep-final",
        (true, false, _) => "steep-dev",
        (true, true, _) => "steep-held-out",
        (false, false, _) => "gradient-dev",
        (false, true, _) => "gradient-held-out",
    };
    let folder = paths.output_dir.join(name);
    let cases: Vec<Case> = serde_json::from_str(
        &std::fs::read_to_string(folder.join("cases.json"))
            .context("reading cases.json; run gradient-cases.py first")?,
    )?;
    let found = check_all(&cases, |case, found| check_case(&folder, case, found))?;
    print(name, &found.tally);
    Ok(())
}

fn check_case(folder: &Path, case: &Case, found: &mut Findings) -> Result<()> {
    let is = |set: &str| {
        folder.ends_with(format!("{set}-dev")) || folder.ends_with(format!("{set}-held-out"))
    };
    for extension in ["png", "jpg"] {
        let path = folder.join(format!("{}.{extension}", case.name));
        let (width, height, rgba) = load(&path)?;
        let frame = Frame::new(width, height, &rgba, 0.0)?;
        let memory = &mut AreaMemory::default();
        let [x, y, width, height] = case.area;
        let area = AreaBox {
            x,
            y,
            width,
            height,
        };
        let colour = Rgb8::from_hex(&case.colour)?;
        if is("sky") || is("shadow") {
            let answer = estimate_answer(&frame, area, colour, memory)?;
            add(
                &mut found.tally,
                format!("colour: {answer}, {}", case.group),
                &case.truth.whole_box.status,
            );
        }
        let truth = format!("{} {}", case.group, case.truth.whole_box.status);
        for (route, status) in [
            ("automatic", automatic(&frame, area, memory)?),
            ("given colour", check(&frame, area, colour, false, memory)?),
        ] {
            add(&mut found.tally, format!("{route}: {truth}"), status);
            if is("sky") || is("shadow") {
                for part in [&case.size, &case.font, &case.fill] {
                    add(
                        &mut found.tally,
                        format!("{route}: {truth}, {part}"),
                        status,
                    );
                }
            }
            if is("patch") && route == "given colour" {
                for part in [&case.size, &case.font, &case.fill, &case.box_kind] {
                    add(
                        &mut found.tally,
                        format!("{route}: {truth}, {part}"),
                        status,
                    );
                }
            }
            if is("neighbour") {
                let box_kind = &case.box_kind;
                add(
                    &mut found.tally,
                    format!("{route}: {truth}, {box_kind}"),
                    status,
                );
            }
            if truth == "readable pass" {
                for part in [&case.box_kind, &case.font, &case.size, &case.fill] {
                    add(
                        &mut found.tally,
                        format!("{route}: {truth}, {part}"),
                        status,
                    );
                }
                if case.box_kind == "neat" {
                    for part in [&case.font, &case.size, &case.fill] {
                        add(&mut found.tally, format!("{route}: neat, {part}"), status);
                    }
                }
            }
            if is("shadow") && route == "automatic" {
                let estimate = estimate_area_colour(&frame, area, memory)?;
                let off = estimate.colour.map_or(0, |c| furthest_channel(c, colour));
                if estimate.confidence == TextColourConfidence::High && off > 64 {
                    let group = &case.group;
                    add(
                        &mut found.tally,
                        format!("High, over 64 off: {group}"),
                        status,
                    );
                }
                if std::env::args().any(|arg| arg == "--each") {
                    let answer = estimate_answer(&frame, area, colour, memory)?;
                    found.lines.push(format!(
                        "each {}.{extension} {} {off}: {answer}, {status}",
                        case.name, case.box_kind
                    ));
                }
            }
            let missed = truth == "readable pass" && status != "pass" && route == "automatic";
            if std::env::args().any(|arg| arg == "--missed") && missed {
                found.lines.push(format!(
                    "missed, {status}: {}.{extension} {}",
                    case.name, case.box_kind
                ));
            }
            if (truth.ends_with("fail") && status == "pass")
                || (truth == "readable pass" && status == "fail" && route == "automatic")
            {
                found.lines.push(format!(
                    "wrong {status}, {route}: {}.{extension} {}",
                    case.name, case.box_kind
                ));
            }
        }
    }
    Ok(())
}

/// The corpus check: every labelled line, each with nine boxes. "Plain" is the given
/// colour matched exactly, which is right for this corpus of solid text.
fn real_images(repo_root: &Path) -> Result<()> {
    let images = colour_eval::load_images(repo_root)?;
    let output = cached_model_output(repo_root, &images)?;
    let found = check_all(&images, |image, found| {
        let (width, height, rgba) = load(&image.path)?;
        let frame = Frame::new(width, height, &rgba, 0.0)?;
        let memory = &mut AreaMemory::default();
        let boxes = colour_eval::model_boxes(image, &output)?.context("no cached boxes")?;
        for (index, label) in image.labels.iter().enumerate() {
            let (_, _, area) = colour_eval::best_model_match(&boxes, label.area, width, height);
            let area = area.context("labelled line has no model box")?;
            for kind in Perturbation::ALL {
                let area = perturb(area, kind, width, height);
                let given = check(&frame, area, label.colour, false, memory)?;
                let alone = automatic(&frame, area, memory)?;
                add(&mut found.tally, "given colour".to_string(), given);
                add(
                    &mut found.tally,
                    format!("automatic: given colour says {given}"),
                    alone,
                );
                let answer = estimate_answer(&frame, area, label.colour, memory)?;
                *found.colours.entry(answer).or_insert(0) += 1;
                if std::env::args().any(|arg| arg == "--each") {
                    found.lines.push(format!(
                        "each {} line {} {}: {alone}, given colour {given}",
                        image.name,
                        index + 1,
                        kind.label()
                    ));
                }
                if answer == "High, wrong" || (alone == "fail" && given == "pass") {
                    found.lines.push(format!(
                        "{} line {} {}: {answer}, {alone}, given colour {given}",
                        image.name,
                        index + 1,
                        kind.label()
                    ));
                }
            }
        }
        Ok(())
    })?;
    print("corpus", &found.tally);
    println!("\ncolours: {:?}", found.colours);
    Ok(())
}

fn load(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let rgb = decode_rgb(path).with_context(|| format!("decoding {}", path.display()))?;
    let rgba = rgb.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    Ok((rgb.width(), rgb.height(), rgba))
}
