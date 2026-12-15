//! Dev-only box-robustness experiment for the shipped text-colour estimator.
//!
//! This module is evaluation-only. It does not change `contrasty-core` or the
//! web app. The stress set, Method H and the success rule are written down in
//! `docs/DETECTOR-EVAL.md` before the experiment was run; nothing here is tuned
//! against the corpus.
//!
//! The model box for a line is the best-IoU `paddle-tiny` box with the shipped
//! `boxes_from_map` post-process. The probability maps are read from the cached
//! `target/detector-eval/experiments/prob-raw/` files, so the run does not need
//! the ONNX model or Node.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use contrasty_core::report::AreaBox;
use contrasty_core::{Frame, Rgb8, hex_colour};
use detector_eval_corpus::{decode_rgb, resize_long_side_multiple};
use serde::Serialize;

use crate::candidates::{CandidateOutput, RawProbMap};
use crate::colour_estimate::{self, Confidence, Estimate, is_correct};
use crate::colour_eval::{self, EstimateRecord, ImageData};

/// The longer side cap the cached probability maps were produced with.
const LONG_SIDE_CAP: u32 = 960;
/// PP-OCRv6 input dimensions are multiples of 32.
const SIZE_MULTIPLE: u32 = 32;

/// The named case from the task: `photo-contrast-small.jpg`, line 1.
pub(crate) const NAMED_IMAGE: &str = "photo-contrast-small.jpg";
pub(crate) const NAMED_AREA: AreaBox = AreaBox {
    x: 355,
    y: 86,
    width: 156,
    height: 44,
    angle: 0.0,
};
pub(crate) const NAMED_TRUTH: &str = "fffdff";

/// One box in the stress set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Perturbation {
    Original,
    Grow4,
    Shrink4,
    Grow12,
    Shrink12,
    ShiftUp,
    ShiftDown,
    ShiftLeft,
    ShiftRight,
}

impl Perturbation {
    /// The nine boxes per line, in report order.
    pub const ALL: [Self; 9] = [
        Self::Original,
        Self::Grow4,
        Self::Shrink4,
        Self::Grow12,
        Self::Shrink12,
        Self::ShiftUp,
        Self::ShiftDown,
        Self::ShiftLeft,
        Self::ShiftRight,
    ];

    /// The label used in the tables and the JSON.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Grow4 => "grow-4",
            Self::Shrink4 => "shrink-4",
            Self::Grow12 => "grow-12",
            Self::Shrink12 => "shrink-12",
            Self::ShiftUp => "shift-up",
            Self::ShiftDown => "shift-down",
            Self::ShiftLeft => "shift-left",
            Self::ShiftRight => "shift-right",
        }
    }
}

/// How one estimate is scored against the truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    WrongHigh,
    CorrectHigh,
    Low,
    None,
}

/// Counts for one method over a set of boxes.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct OutcomeCounts {
    pub boxes: usize,
    pub wrong_high: usize,
    pub correct_high: usize,
    pub low: usize,
    pub none: usize,
    pub low_correct: usize,
}

impl OutcomeCounts {
    pub(crate) fn add(&mut self, outcome: Outcome, estimate: &Estimate, truth: Rgb8) {
        self.boxes += 1;
        match outcome {
            Outcome::WrongHigh => self.wrong_high += 1,
            Outcome::CorrectHigh => self.correct_high += 1,
            Outcome::Low => {
                self.low += 1;
                if is_correct(estimate, truth) {
                    self.low_correct += 1;
                }
            }
            Outcome::None => self.none += 1,
        }
    }
}

/// One wrong High answer, named.
#[derive(Debug, Clone, Serialize)]
pub struct WrongHighRecord {
    pub image: String,
    pub line: usize,
    pub perturbation: Perturbation,
    pub estimate: String,
    pub truth: String,
    pub score: f64,
}

/// Counts for one perturbation type.
#[derive(Debug, Clone, Serialize)]
pub struct PerturbationSummary {
    pub perturbation: Perturbation,
    pub counts: OutcomeCounts,
}

/// One method's totals and wrong High answers.
#[derive(Debug, Clone, Serialize)]
pub struct MethodSummary {
    pub total: OutcomeCounts,
    pub by_perturbation: Vec<PerturbationSummary>,
    pub wrong_high: Vec<WrongHighRecord>,
}

/// One stress box and both methods' answers.
#[derive(Debug, Clone, Serialize)]
pub struct StressRecord {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub perturbation: Perturbation,
    pub area: AreaBox,
    pub current: EstimateRecord,
    pub current_outcome: Outcome,
    pub method_h: EstimateRecord,
    pub method_h_outcome: Outcome,
    pub shrunk: EstimateRecord,
    pub grown: EstimateRecord,
}

/// The named case and both methods' answers.
#[derive(Debug, Clone, Serialize)]
pub struct NamedCaseRecord {
    pub image: String,
    pub area: AreaBox,
    pub truth: String,
    pub current: EstimateRecord,
    pub current_outcome: Outcome,
    pub method_h: EstimateRecord,
    pub method_h_outcome: Outcome,
    pub shrunk: EstimateRecord,
    pub grown: EstimateRecord,
}

/// The pre-registered success rule and its outcome.
#[derive(Debug, Clone, Serialize)]
pub struct Success {
    pub no_wrong_high: bool,
    pub model_box_correct_high: usize,
    pub enough_correct_high: bool,
    pub passed: bool,
}

/// The whole box-robustness experiment.
#[derive(Debug, Clone, Serialize)]
pub struct BoxRobustnessEvaluation {
    pub note: String,
    pub stress_boxes: usize,
    pub current: MethodSummary,
    pub method_h: MethodSummary,
    pub model_box_current: OutcomeCounts,
    pub model_box_method_h: OutcomeCounts,
    pub named_case: NamedCaseRecord,
    pub success: Success,
    pub records: Vec<StressRecord>,
}

/// Run the pre-registered box-robustness experiment.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read, a cached probability map is
/// missing, or a labelled line has no model box.
pub fn run(repo_root: &Path) -> Result<BoxRobustnessEvaluation> {
    let images = colour_eval::load_images(repo_root)?;
    if images.is_empty() {
        bail!("no labelled images found under tests/corpus/real");
    }
    let output = cached_model_output(repo_root, &images)?;

    let mut records = Vec::new();
    let mut current_by_perturbation: BTreeMap<Perturbation, OutcomeCounts> = Perturbation::ALL
        .iter()
        .map(|kind| (*kind, OutcomeCounts::default()))
        .collect();
    let mut h_by_perturbation: BTreeMap<Perturbation, OutcomeCounts> = Perturbation::ALL
        .iter()
        .map(|kind| (*kind, OutcomeCounts::default()))
        .collect();
    let mut current_total = OutcomeCounts::default();
    let mut h_total = OutcomeCounts::default();
    let mut current_wrong_high = Vec::new();
    let mut h_wrong_high = Vec::new();
    let mut model_box_current = OutcomeCounts::default();
    let mut model_box_h = OutcomeCounts::default();

    for image in &images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba).context("building the frame")?;
        let boxes = colour_eval::model_boxes(image, &output)?
            .with_context(|| format!("{}: no cached model boxes", image.name))?;

        for (index, label) in image.labels.iter().enumerate() {
            let (_, _, area) = colour_eval::best_model_match(&boxes, label.area, width, height);
            let Some(area) = area else {
                bail!("{} line {}: no model box", image.name, index + 1);
            };

            for kind in Perturbation::ALL {
                let stress_area = perturb(area, kind, width, height);
                let current = colour_estimate::method_a(&frame, stress_area);
                let current_outcome = classify(&current, label.colour);
                let (method_h, shrunk, grown) = method_h(&frame, stress_area, width, height);
                let method_h_outcome = classify(&method_h, label.colour);

                current_by_perturbation
                    .get_mut(&kind)
                    .expect("known perturbation")
                    .add(current_outcome, &current, label.colour);
                h_by_perturbation
                    .get_mut(&kind)
                    .expect("known perturbation")
                    .add(method_h_outcome, &method_h, label.colour);
                current_total.add(current_outcome, &current, label.colour);
                h_total.add(method_h_outcome, &method_h, label.colour);
                if kind == Perturbation::Original {
                    model_box_current.add(current_outcome, &current, label.colour);
                    model_box_h.add(method_h_outcome, &method_h, label.colour);
                }

                if current_outcome == Outcome::WrongHigh {
                    current_wrong_high.push(wrong_high_record(
                        image,
                        index + 1,
                        kind,
                        &current,
                        label.colour,
                    ));
                }
                if method_h_outcome == Outcome::WrongHigh {
                    h_wrong_high.push(wrong_high_record(
                        image,
                        index + 1,
                        kind,
                        &method_h,
                        label.colour,
                    ));
                }

                records.push(StressRecord {
                    image: image.name.clone(),
                    line: index + 1,
                    truth: hex_colour(label.colour),
                    perturbation: kind,
                    area: stress_area,
                    current: summary(&current, label.colour),
                    current_outcome,
                    method_h: summary(&method_h, label.colour),
                    method_h_outcome,
                    shrunk: summary(&shrunk, label.colour),
                    grown: summary(&grown, label.colour),
                });
            }
        }
    }

    let named_case = named_case(&images)?;

    let no_wrong_high =
        h_total.wrong_high == 0 && named_case.method_h_outcome != Outcome::WrongHigh;
    let model_box_correct_high = model_box_h.correct_high;
    let enough_correct_high = model_box_correct_high >= 28;
    let passed = no_wrong_high && enough_correct_high;

    Ok(BoxRobustnessEvaluation {
        note: "Evaluation-only box-robustness experiment. The model box is the best-IoU \
               paddle-tiny box with the shipped post-process. Correctness is every RGB \
               channel within 16 of the truth fill."
            .to_string(),
        stress_boxes: records.len(),
        current: MethodSummary {
            total: current_total,
            by_perturbation: summaries(&current_by_perturbation),
            wrong_high: current_wrong_high,
        },
        method_h: MethodSummary {
            total: h_total,
            by_perturbation: summaries(&h_by_perturbation),
            wrong_high: h_wrong_high,
        },
        model_box_current,
        model_box_method_h: model_box_h,
        named_case,
        success: Success {
            no_wrong_high,
            model_box_correct_high,
            enough_correct_high,
            passed,
        },
        records,
    })
}

fn summaries(counts: &BTreeMap<Perturbation, OutcomeCounts>) -> Vec<PerturbationSummary> {
    Perturbation::ALL
        .iter()
        .map(|kind| PerturbationSummary {
            perturbation: *kind,
            counts: counts[kind],
        })
        .collect()
}

fn named_case(images: &[ImageData]) -> Result<NamedCaseRecord> {
    let image = images
        .iter()
        .find(|image| image.name == NAMED_IMAGE)
        .with_context(|| format!("{NAMED_IMAGE} is not in the corpus"))?;
    let truth = Rgb8::from_hex(NAMED_TRUTH).context("parsing the named truth colour")?;
    let rgb =
        decode_rgb(&image.path).with_context(|| format!("decoding {}", image.path.display()))?;
    let (width, height) = rgb.dimensions();
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for pixel in rgb.pixels() {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    let frame = Frame::new(width, height, &rgba).context("building the frame")?;
    let current = colour_estimate::method_a(&frame, NAMED_AREA);
    let current_outcome = classify(&current, truth);
    let (method_h, shrunk, grown) = method_h(&frame, NAMED_AREA, width, height);
    let method_h_outcome = classify(&method_h, truth);
    Ok(NamedCaseRecord {
        image: image.name.clone(),
        area: NAMED_AREA,
        truth: hex_colour(truth),
        current: summary(&current, truth),
        current_outcome,
        method_h: summary(&method_h, truth),
        method_h_outcome,
        shrunk: summary(&shrunk, truth),
        grown: summary(&grown, truth),
    })
}

/// Build a `CandidateOutput` whose raw probability maps point at the cached
/// files, so the shipped post-process can reproduce the model boxes without the
/// ONNX model or Node.
pub(crate) fn cached_model_output(
    repo_root: &Path,
    images: &[ImageData],
) -> Result<CandidateOutput> {
    let raw_dir = repo_root.join("target/detector-eval/experiments/prob-raw");
    let mut raw_prob_maps = BTreeMap::new();
    for image in images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let resized = resize_long_side_multiple(&rgb, LONG_SIDE_CAP, SIZE_MULTIPLE);
        let (width, height) = resized.dimensions();
        let path = raw_dir.join(format!("{}.f32", safe_name(&image.name)));
        if !path.exists() {
            bail!(
                "missing cached probability map {}; run the paddle-tiny evaluation first",
                path.display()
            );
        }
        raw_prob_maps.insert(
            image.name.clone(),
            RawProbMap {
                width,
                height,
                path,
            },
        );
    }
    Ok(CandidateOutput {
        raw_prob_maps,
        ..CandidateOutput::default()
    })
}

fn safe_name(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '.' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

pub(crate) fn wrong_high_record(
    image: &ImageData,
    line: usize,
    perturbation: Perturbation,
    estimate: &Estimate,
    truth: Rgb8,
) -> WrongHighRecord {
    WrongHighRecord {
        image: image.name.clone(),
        line,
        perturbation,
        estimate: estimate
            .colour
            .map_or_else(|| "none".to_string(), hex_colour),
        truth: hex_colour(truth),
        score: estimate.score,
    }
}

pub(crate) fn summary(estimate: &Estimate, truth: Rgb8) -> EstimateRecord {
    EstimateRecord {
        colour: estimate.colour.map(hex_colour),
        confidence: estimate.confidence.label().to_string(),
        score: estimate.score,
        runner_up: estimate.runner_up,
        correct: is_correct(estimate, truth),
    }
}

pub(crate) fn classify(estimate: &Estimate, truth: Rgb8) -> Outcome {
    match estimate.colour {
        None => Outcome::None,
        Some(_) => match estimate.confidence {
            Confidence::High => {
                if is_correct(estimate, truth) {
                    Outcome::CorrectHigh
                } else {
                    Outcome::WrongHigh
                }
            }
            Confidence::Low => Outcome::Low,
            Confidence::None => Outcome::None,
        },
    }
}

/// Method H: the original estimate, plus the 8% shrink and 8% grow agreement
/// check. `None` stays `None`; a `High` that disagrees becomes `Low`.
fn method_h(
    frame: &Frame,
    area: AreaBox,
    image_width: u32,
    image_height: u32,
) -> (Estimate, Estimate, Estimate) {
    let original = colour_estimate::method_a(frame, area);
    let shrunk = colour_estimate::method_a(frame, shrink(area, 0.08, image_width, image_height));
    let grown = colour_estimate::method_a(frame, grow(area, 0.08, image_width, image_height));
    let Some(original_colour) = original.colour else {
        return (original, shrunk, grown);
    };
    let agrees = |other: &Estimate| match other.colour {
        None => true,
        Some(colour) => within_tolerance(colour, original_colour),
    };
    let high = original.confidence == Confidence::High && agrees(&shrunk) && agrees(&grown);
    let result = Estimate {
        colour: Some(original_colour),
        confidence: if high {
            Confidence::High
        } else {
            Confidence::Low
        },
        score: original.score,
        runner_up: original.runner_up,
    };
    (result, shrunk, grown)
}

pub(crate) fn within_tolerance(a: Rgb8, b: Rgb8) -> bool {
    a.r.abs_diff(b.r) <= colour_estimate::CORRECT_CHANNEL_TOLERANCE
        && a.g.abs_diff(b.g) <= colour_estimate::CORRECT_CHANNEL_TOLERANCE
        && a.b.abs_diff(b.b) <= colour_estimate::CORRECT_CHANNEL_TOLERANCE
}

pub(crate) fn perturb(
    area: AreaBox,
    kind: Perturbation,
    image_width: u32,
    image_height: u32,
) -> AreaBox {
    match kind {
        Perturbation::Original => area,
        Perturbation::Grow4 => grow(area, 0.04, image_width, image_height),
        Perturbation::Shrink4 => shrink(area, 0.04, image_width, image_height),
        Perturbation::Grow12 => grow(area, 0.12, image_width, image_height),
        Perturbation::Shrink12 => shrink(area, 0.12, image_width, image_height),
        Perturbation::ShiftUp => shift(
            area,
            0.0,
            -0.06 * f64::from(area.height),
            image_width,
            image_height,
        ),
        Perturbation::ShiftDown => shift(
            area,
            0.0,
            0.06 * f64::from(area.height),
            image_width,
            image_height,
        ),
        Perturbation::ShiftLeft => shift(
            area,
            -0.06 * f64::from(area.width),
            0.0,
            image_width,
            image_height,
        ),
        Perturbation::ShiftRight => shift(
            area,
            0.06 * f64::from(area.width),
            0.0,
            image_width,
            image_height,
        ),
    }
}

fn grow(area: AreaBox, fraction: f64, image_width: u32, image_height: u32) -> AreaBox {
    let dx = (fraction * f64::from(area.width)).round();
    let dy = (fraction * f64::from(area.height)).round();
    clamp_box(
        f64::from(area.x) - dx,
        f64::from(area.y) - dy,
        f64::from(area.x + area.width) + dx,
        f64::from(area.y + area.height) + dy,
        image_width,
        image_height,
    )
}

fn shrink(area: AreaBox, fraction: f64, image_width: u32, image_height: u32) -> AreaBox {
    let dx = (fraction * f64::from(area.width)).round();
    let dy = (fraction * f64::from(area.height)).round();
    clamp_box(
        f64::from(area.x) + dx,
        f64::from(area.y) + dy,
        f64::from(area.x + area.width) - dx,
        f64::from(area.y + area.height) - dy,
        image_width,
        image_height,
    )
}

fn shift(area: AreaBox, dx: f64, dy: f64, image_width: u32, image_height: u32) -> AreaBox {
    clamp_box(
        f64::from(area.x) + dx,
        f64::from(area.y) + dy,
        f64::from(area.x + area.width) + dx,
        f64::from(area.y + area.height) + dy,
        image_width,
        image_height,
    )
}

fn clamp_box(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    image_width: u32,
    image_height: u32,
) -> AreaBox {
    let left = left.round().clamp(0.0, f64::from(image_width - 1)) as u32;
    let top = top.round().clamp(0.0, f64::from(image_height - 1)) as u32;
    let right = right
        .round()
        .clamp(f64::from(left + 1), f64::from(image_width)) as u32;
    let bottom = bottom
        .round()
        .clamp(f64::from(top + 1), f64::from(image_height)) as u32;
    AreaBox {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
        angle: 0.0,
    }
}

/// Print the experiment as plain-text tables.
pub fn print(evaluation: &BoxRobustnessEvaluation) {
    println!("\n== Box robustness ==");
    println!("{}", evaluation.note);
    println!(
        "stress set: {} boxes (every line x 9), plus the named case",
        evaluation.stress_boxes
    );

    println!("\nCurrent estimator (Method A)");
    print_method(&evaluation.current);
    println!(
        "  model boxes only: {} correct High of {}",
        evaluation.model_box_current.correct_high, evaluation.model_box_current.boxes
    );

    println!("\nMethod H (agreement)");
    print_method(&evaluation.method_h);
    println!(
        "  model boxes only: {} correct High of {}",
        evaluation.model_box_method_h.correct_high, evaluation.model_box_method_h.boxes
    );

    let named = &evaluation.named_case;
    println!(
        "\nNamed case: {} box x={} y={} w={} h={} truth {}",
        named.image, named.area.x, named.area.y, named.area.width, named.area.height, named.truth
    );
    println!(
        "  current: {} {} ({})",
        named.current.colour.as_deref().unwrap_or("none"),
        named.current.confidence,
        outcome_label(named.current_outcome)
    );
    println!(
        "  method H: {} {} ({})",
        named.method_h.colour.as_deref().unwrap_or("none"),
        named.method_h.confidence,
        outcome_label(named.method_h_outcome)
    );

    let success = &evaluation.success;
    println!("\nSuccess:");
    println!(
        "  (a) no wrong High across the stress set and the named case: {}",
        success.no_wrong_high
    );
    println!(
        "  (b) at least 28 correct High on the 40 model boxes: {} ({} correct High)",
        success.enough_correct_high, success.model_box_correct_high
    );
    println!(
        "  Method H {}.",
        if success.passed { "PASSED" } else { "FAILED" }
    );
}

fn print_method(summary: &MethodSummary) {
    println!("  perturbation   boxes  wrongHigh  correctHigh  low  none  lowCorrect");
    for row in &summary.by_perturbation {
        print_counts(row.perturbation.label(), &row.counts);
    }
    print_counts("total", &summary.total);
    if summary.wrong_high.is_empty() {
        println!("  wrong High: none");
    } else {
        println!("  wrong High ({}):", summary.wrong_high.len());
        for wrong in summary.wrong_high.iter().take(40) {
            println!(
                "    {} line {} {}: {} (truth {})",
                wrong.image,
                wrong.line,
                wrong.perturbation.label(),
                wrong.estimate,
                wrong.truth
            );
        }
        if summary.wrong_high.len() > 40 {
            println!(
                "    ... {} more (see the JSON)",
                summary.wrong_high.len() - 40
            );
        }
    }
}

fn print_counts(label: &str, counts: &OutcomeCounts) {
    println!(
        "  {:<13} {:>5} {:>10} {:>12} {:>4} {:>5} {:>11}",
        label,
        counts.boxes,
        counts.wrong_high,
        counts.correct_high,
        counts.low,
        counts.none,
        counts.low_correct
    );
}

fn outcome_label(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::WrongHigh => "wrong High",
        Outcome::CorrectHigh => "correct High",
        Outcome::Low => "Low",
        Outcome::None => "None",
    }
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
    fn grow_moves_each_side_by_the_perpendicular_dimension() {
        // 100x40 box: 4% of the width is 4 px, 4% of the height is 2 px.
        let grown = grow(area(10, 20, 100, 40), 0.04, 1000, 1000);
        assert_eq!(grown, area(6, 18, 108, 44));
    }

    #[test]
    fn shrink_moves_each_side_inward() {
        let shrunk = shrink(area(10, 20, 100, 40), 0.12, 1000, 1000);
        // 12% of 100 is 12 px, 12% of 40 is 5 px (4.8 rounded).
        assert_eq!(shrunk, area(22, 25, 76, 30));
    }

    #[test]
    fn shift_uses_height_vertically_and_width_horizontally() {
        let up = perturb(area(10, 20, 100, 40), Perturbation::ShiftUp, 1000, 1000);
        assert_eq!(up, area(10, 18, 100, 40));
        let right = perturb(area(10, 20, 100, 40), Perturbation::ShiftRight, 1000, 1000);
        assert_eq!(right, area(16, 20, 100, 40));
    }

    #[test]
    fn clamp_keeps_the_box_inside_the_image_and_non_empty() {
        let clamped = clamp_box(-5.0, -5.0, 2000.0, 2000.0, 100, 50);
        assert_eq!(clamped, area(0, 0, 100, 50));
        let tiny = clamp_box(99.0, 49.0, 99.0, 49.0, 100, 50);
        assert_eq!(tiny, area(99, 49, 1, 1));
    }
}
