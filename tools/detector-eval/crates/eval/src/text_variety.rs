//! Dev-only baseline: what today's app does with fonts, gradients and turned text.
//!
//! See "Text variety" in `docs/DETECTOR-EVAL.md`. The cases and their correct
//! results come from `tools/detector-eval/text-variety-cases.py`.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use detector_eval_corpus::{CorpusImage, Kind, decode_rgb};
use framecheck_core::report::AreaBox;
use framecheck_core::{
    DetectorParams, FlatArea, FlatConfig, Frame, Rgb8, analyse_flat, estimate_text_colour,
};
use serde::{Deserialize, Serialize};

use crate::candidates::{self, EvalPaths};
use crate::colour_eval;

/// A line counts as found when one box overlaps the true box at least this much.
const FOUND_IOU: f64 = 0.5;
/// Text counts as covered when the boxes together hold this share of its pixels.
const COVERED_SHARE: f64 = 0.9;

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
    direction: String,
    area: [u32; 4],
    colour: String,
    truth: Truth,
}

#[derive(Debug, Serialize)]
struct Row {
    file: String,
    boxes: usize,
    best_iou: f64,
    covered: f64,
    truth: String,
    estimate: String,
    today: &'static str,
    today_failing_pct: f64,
}

#[derive(Debug, Default)]
struct Tally {
    files: usize,
    found: usize,
    covered: usize,
    high_colour: usize,
    correct: usize,
    false_pass: usize,
    false_fail: usize,
}

/// Run the model, the colour estimator and today's measurement on every case.
///
/// # Errors
///
/// Returns an error if the cases were not drawn or the model cannot run.
pub fn run(paths: &EvalPaths) -> Result<()> {
    let folder = paths.output_dir.join("text-variety");
    let cases: Vec<Case> = serde_json::from_str(
        &std::fs::read_to_string(folder.join("cases.json"))
            .context("reading cases.json; run text-variety-cases.py first")?,
    )?;
    let mut images = Vec::new();
    for case in &cases {
        for extension in ["png", "jpg"] {
            let file = format!("{}.{extension}", case.name);
            let path = folder.join(&file);
            let (width, height) = decode_rgb(&path)?.dimensions();
            images.push(CorpusImage {
                name: file,
                path,
                width,
                height,
                labels: Vec::new(),
                tags: Vec::new(),
                scene_text: false,
                kind: Kind::Synthetic,
            });
        }
    }
    let output = candidates::run("paddle-tiny", &images, paths)?;

    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let mut rows = Vec::new();
    for (index, image) in images.iter().enumerate() {
        let case = &cases[index / 2];
        let mask = decode_rgb(&folder.join(format!("{}.mask.png", case.name)))?;
        let boxes = colour_eval::boxes_for(
            &image.name,
            image.width,
            image.height,
            &output,
            DetectorParams::default(),
        )?
        .context("the model gave no output")?;
        let [x, y, width, height] = case.area;
        let (left, top) = (f64::from(x), f64::from(y));
        let (right, bottom) = (left + f64::from(width), top + f64::from(height));
        let best_iou = boxes
            .iter()
            .map(|b| {
                let across = (right.min(b.x + b.width) - left.max(b.x)).max(0.0);
                let down = (bottom.min(b.y + b.height) - top.max(b.y)).max(0.0);
                let shared = across * down;
                shared / (f64::from(width) * f64::from(height) + b.width * b.height - shared)
            })
            .fold(0.0, f64::max);
        let (mut text, mut inside) = (0usize, 0usize);
        for (px, py, pixel) in mask.enumerate_pixels() {
            if pixel[0] > 128 {
                let (px, py) = (f64::from(px) + 0.5, f64::from(py) + 0.5);
                text += 1;
                inside += usize::from(boxes.iter().any(|b| {
                    (b.x..b.x + b.width).contains(&px) && (b.y..b.y + b.height).contains(&py)
                }));
            }
        }
        let covered = inside as f64 / text as f64;

        let rgb = decode_rgb(&image.path)?;
        let rgba: Vec<u8> = rgb.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        let frame = Frame::new(image.width, image.height, &rgba, 0.0)?;
        let area = AreaBox {
            x,
            y,
            width,
            height,
        };
        let estimate = estimate_text_colour(&frame, area)?;
        let value = u32::from_str_radix(&case.colour, 16).context("case colour")?;
        let [_, r, g, b] = value.to_be_bytes();
        let flat = analyse_flat(
            &frame,
            &[FlatArea::new(x, y, width, height, Rgb8::new(r, g, b))],
            &FlatConfig::default(),
        )?;
        let finding = flat.areas[0].finding;
        let today = finding.status.label();
        let confidence = format!("{:?}", estimate.confidence);

        for key in [
            format!("group {}", case.group),
            format!("group {}, font {}", case.group, case.font),
            format!("group {}, size {}", case.group, case.size),
            format!("group {}, fill {}", case.group, case.fill),
            format!("group {}, direction {}", case.group, case.direction),
        ] {
            let tally = tallies.entry(key).or_default();
            tally.files += 1;
            tally.found += usize::from(best_iou >= FOUND_IOU);
            tally.covered += usize::from(covered >= COVERED_SHARE);
            tally.high_colour += usize::from(confidence == "High");
            let expected = case.truth.whole_box.status.as_str();
            tally.correct += usize::from(today == expected);
            tally.false_pass += usize::from(today == "pass" && expected == "fail");
            tally.false_fail += usize::from(today == "fail" && expected == "pass");
        }
        rows.push(Row {
            file: image.name.clone(),
            boxes: boxes.len(),
            best_iou,
            covered,
            truth: case.truth.whole_box.status.clone(),
            estimate: confidence,
            today,
            today_failing_pct: finding.failing_pct,
        });
    }

    println!(
        "{:44} files found covered high-colour | correct false-pass false-fail",
        ""
    );
    for (key, t) in &tallies {
        println!(
            "{key:44} {:5} {:5} {:7} {:11} | {:7} {:10} {:10}",
            t.files, t.found, t.covered, t.high_colour, t.correct, t.false_pass, t.false_fail
        );
    }
    let path = paths.output_dir.join("text-variety.json");
    std::fs::write(&path, serde_json::to_string_pretty(&rows)?)?;
    println!("wrote {}", path.display());
    Ok(())
}
