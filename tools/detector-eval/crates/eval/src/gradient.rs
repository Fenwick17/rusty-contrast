//! Dev-only: how the shipped check does on drawn gradient text and on the corpus.
//!
//! See "Gradient text from the image alone" in `docs/DETECTOR-EVAL.md`. The sets
//! are drawn by `tools/detector-eval/gradient-cases.py`. The sets with two lines
//! close together are from `neighbour-cases.py`, text on a sky is from
//! `sky-cases.py` and lines with a shadow or an outline from `shadow-cases.py`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use framecheck_core::report::AreaBox;
use framecheck_core::{
    AreaMemory, FlatArea, FlatConfig, Frame, Rgb8, TextColourConfidence, analyse_flat,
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
fn estimate_answer(frame: &Frame, area: AreaBox, truth: Rgb8) -> Result<&'static str> {
    let estimate = estimate_area_colour(frame, area, &mut AreaMemory::default())?;
    let right = (estimate.colour).is_some_and(|colour| furthest_channel(colour, truth) <= 16);
    Ok(match (estimate.confidence, right) {
        (TextColourConfidence::High, true) => "High, right",
        (TextColourConfidence::High, false) => "High, wrong",
        _ => "not High",
    })
}

/// Answers per row: pass, fail, unverified, no colour.
type Tally = BTreeMap<String, [usize; 4]>;

fn check(frame: &Frame, area: AreaBox, colour: Rgb8, estimated: bool) -> Result<&'static str> {
    let mut flat = FlatArea::new(area.x, area.y, area.width, area.height, colour);
    flat.estimated = estimated;
    let result = analyse_flat(frame, &[flat], &FlatConfig::default())?;
    Ok(result.areas[0].finding.status.label())
}

/// What the page shows when nobody gives a colour.
fn automatic(frame: &Frame, area: AreaBox) -> Result<&'static str> {
    let estimate = estimate_area_colour(frame, area, &mut AreaMemory::default())?;
    match (estimate.confidence, estimate.colour) {
        (TextColourConfidence::High, Some(colour)) => check(frame, area, colour, true),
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
    let threads = std::thread::available_parallelism()?.get();
    let parts: Vec<Result<Tally>> = std::thread::scope(|scope| {
        let workers: Vec<_> = cases
            .chunks(cases.len().div_ceil(threads).max(1))
            .map(|part| scope.spawn(|| check_cases(&folder, part)))
            .collect();
        (workers.into_iter())
            .map(|worker| worker.join().expect("a worker panicked"))
            .collect()
    });
    let mut tally = Tally::new();
    for part in parts {
        for (key, counts) in part? {
            let total = tally.entry(key).or_default();
            for (total, count) in total.iter_mut().zip(counts) {
                *total += count;
            }
        }
    }
    print(name, &tally);
    Ok(())
}

fn check_cases(folder: &Path, cases: &[Case]) -> Result<Tally> {
    let mut tally = Tally::new();
    let is = |set: &str| {
        folder.ends_with(format!("{set}-dev")) || folder.ends_with(format!("{set}-held-out"))
    };
    for case in cases {
        for extension in ["png", "jpg"] {
            let path = folder.join(format!("{}.{extension}", case.name));
            let (width, height, rgba) = load(&path)?;
            let frame = Frame::new(width, height, &rgba, 0.0)?;
            let [x, y, width, height] = case.area;
            let area = AreaBox {
                x,
                y,
                width,
                height,
            };
            let colour = Rgb8::from_hex(&case.colour)?;
            if is("sky") || is("shadow") {
                let answer = estimate_answer(&frame, area, colour)?;
                add(
                    &mut tally,
                    format!("colour: {answer}, {}", case.group),
                    &case.truth.whole_box.status,
                );
            }
            let truth = format!("{} {}", case.group, case.truth.whole_box.status);
            for (route, status) in [
                ("automatic", automatic(&frame, area)?),
                ("given colour", check(&frame, area, colour, false)?),
            ] {
                add(&mut tally, format!("{route}: {truth}"), status);
                if is("sky") || is("shadow") {
                    for part in [&case.size, &case.font, &case.fill] {
                        add(&mut tally, format!("{route}: {truth}, {part}"), status);
                    }
                }
                if is("neighbour") {
                    let box_kind = &case.box_kind;
                    add(&mut tally, format!("{route}: {truth}, {box_kind}"), status);
                }
                if truth == "readable pass" {
                    for part in [&case.box_kind, &case.font, &case.size, &case.fill] {
                        add(&mut tally, format!("{route}: {truth}, {part}"), status);
                    }
                    if case.box_kind == "neat" {
                        for part in [&case.font, &case.size, &case.fill] {
                            add(&mut tally, format!("{route}: neat, {part}"), status);
                        }
                    }
                }
                if is("shadow") && route == "automatic" {
                    let estimate = estimate_area_colour(&frame, area, &mut AreaMemory::default())?;
                    let off = estimate.colour.map_or(0, |c| furthest_channel(c, colour));
                    if estimate.confidence == TextColourConfidence::High && off > 64 {
                        let group = &case.group;
                        add(&mut tally, format!("High, over 64 off: {group}"), status);
                    }
                    if std::env::args().any(|arg| arg == "--each") {
                        let answer = estimate_answer(&frame, area, colour)?;
                        println!(
                            "each {}.{extension} {} {off}: {answer}, {status}",
                            case.name, case.box_kind
                        );
                    }
                }
                let missed = truth == "readable pass" && status != "pass" && route == "automatic";
                if std::env::args().any(|arg| arg == "--missed") && missed {
                    println!(
                        "missed, {status}: {}.{extension} {}",
                        case.name, case.box_kind
                    );
                }
                if (truth.ends_with("fail") && status == "pass")
                    || (truth == "readable pass" && status == "fail" && route == "automatic")
                {
                    println!(
                        "wrong {status}, {route}: {}.{extension} {}",
                        case.name, case.box_kind
                    );
                }
            }
        }
    }
    Ok(tally)
}

/// The corpus check: every labelled line, each with nine boxes. "Plain" is the given
/// colour matched exactly, which is right for this corpus of solid text.
fn real_images(repo_root: &Path) -> Result<()> {
    let images = colour_eval::load_images(repo_root)?;
    let output = cached_model_output(repo_root, &images)?;
    let mut tally = Tally::new();
    let mut colours: BTreeMap<&'static str, usize> = BTreeMap::new();
    for image in &images {
        let (width, height, rgba) = load(&image.path)?;
        let frame = Frame::new(width, height, &rgba, 0.0)?;
        let boxes = colour_eval::model_boxes(image, &output)?.context("no cached boxes")?;
        for (index, label) in image.labels.iter().enumerate() {
            let (_, _, area) = colour_eval::best_model_match(&boxes, label.area, width, height);
            let area = area.context("labelled line has no model box")?;
            for kind in Perturbation::ALL {
                let area = perturb(area, kind, width, height);
                let given = check(&frame, area, label.colour, false)?;
                let alone = automatic(&frame, area)?;
                add(&mut tally, "given colour".to_string(), given);
                add(
                    &mut tally,
                    format!("automatic: given colour says {given}"),
                    alone,
                );
                let answer = estimate_answer(&frame, area, label.colour)?;
                *colours.entry(answer).or_insert(0) += 1;
                if std::env::args().any(|arg| arg == "--each") {
                    println!(
                        "each {} line {} {}: {alone}, given colour {given}",
                        image.name,
                        index + 1,
                        kind.label()
                    );
                }
                if answer == "High, wrong" || (alone == "fail" && given == "pass") {
                    println!(
                        "{} line {} {}: {answer}, {alone}, given colour {given}",
                        image.name,
                        index + 1,
                        kind.label()
                    );
                }
            }
        }
    }
    print("corpus", &tally);
    println!("\ncolours: {colours:?}");
    Ok(())
}

fn load(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let rgb = decode_rgb(path).with_context(|| format!("decoding {}", path.display()))?;
    let rgba = rgb.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    Ok((rgb.width(), rgb.height(), rgba))
}
