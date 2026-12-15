//! Dev-only Method J, K and K+J experiment for the wrong High answers found by
//! the box-robustness sweep (pre-registered 2026-12-12).
//!
//! This module is evaluation-only. It does not change `contrasty-core` or the
//! web app. The methods, constants and success rule are written down in
//! `docs/DETECTOR-EVAL.md` before the experiment was run; nothing here is tuned
//! against the corpus.

use std::path::Path;

use anyhow::{Context, Result, bail};
use contrasty_core::report::AreaBox;
use contrasty_core::{Frame, Rgb8, TEXT_COLOUR_TOLERANCE, hex_colour};
use detector_eval_corpus::decode_rgb;
use serde::Serialize;

use crate::colour_box_robustness::{
    self, NAMED_AREA, NAMED_IMAGE, NAMED_TRUTH, Outcome, OutcomeCounts, Perturbation,
    WrongHighRecord,
};
use crate::colour_estimate::{self, Confidence, Estimate, HIGH_MARGIN, HIGH_SCORE};
use crate::colour_eval;
use crate::colour_method_c::{self, Candidate, MethodCEstimate};

/// The two enclosure thresholds, fixed before the run.
const TAUS: [f64; 2] = [0.6, 0.7];
/// The score floors, fixed before the run.
const SCORE_FLOORS: [f64; 2] = [0.05, 0.10];
/// The margin ratios, fixed before the run.
const MARGIN_RATIOS: [f64; 3] = [2.0, 3.0, 4.0];
/// Farthest step of the outward walk, in pixels.
const WALK_MAX: u32 = 6;
/// A sample is a transition when at least one channel differs by more than this.
const WALK_THRESHOLD: u8 = 24;
/// At most this share of an outline's boundary may reach the fill.
const OUTLINE_MAX_SHARE: f64 = 0.40;

/// One method's answer on the named case.
#[derive(Debug, Clone, Serialize)]
pub struct NamedOutcome {
    pub colour: Option<String>,
    pub confidence: String,
    pub score: f64,
    pub outcome: Outcome,
}

/// The pre-registered success rule and its outcome.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct JkSuccess {
    pub no_wrong_high: bool,
    pub model_box_correct_high: usize,
    pub enough_correct_high: bool,
    pub passed: bool,
}

/// The current estimator's totals.
#[derive(Debug, Clone, Serialize)]
pub struct BaselineRow {
    pub stress: OutcomeCounts,
    pub model_box: OutcomeCounts,
    pub named: NamedOutcome,
    pub wrong_high: Vec<WrongHighRecord>,
    pub success: JkSuccess,
}

/// One Method J combination.
#[derive(Debug, Clone, Serialize)]
pub struct JRow {
    pub score_floor: f64,
    pub margin_ratio: f64,
    pub stress: OutcomeCounts,
    pub model_box: OutcomeCounts,
    pub named: NamedOutcome,
    pub wrong_high: Vec<WrongHighRecord>,
    pub success: JkSuccess,
}

/// One Method K or K+J row.
#[derive(Debug, Clone, Serialize)]
pub struct KRow {
    pub tau: f64,
    pub stress: OutcomeCounts,
    pub model_box: OutcomeCounts,
    pub named: NamedOutcome,
    pub wrong_high: Vec<WrongHighRecord>,
    pub success: JkSuccess,
}

/// The J combination used by K+J.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ChosenJ {
    pub score_floor: f64,
    pub margin_ratio: f64,
}

/// The whole Method J, K and K+J experiment.
#[derive(Debug, Clone, Serialize)]
pub struct JkEvaluation {
    pub note: String,
    pub stress_boxes: usize,
    pub current: BaselineRow,
    pub j: Vec<JRow>,
    pub k: Vec<KRow>,
    pub chosen_j: ChosenJ,
    pub k_plus_j: Vec<KRow>,
    pub any_passed: bool,
}

/// One stress box's Method K estimate, kept so K+J can reclassify it without
/// running Method C again.
#[derive(Clone)]
struct KBoxRecord {
    image: String,
    line: usize,
    perturbation: Perturbation,
    truth: Rgb8,
    estimate: Estimate,
}

/// Run the pre-registered Method J, K and K+J experiment.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read, a cached probability map is
/// missing, or a labelled line has no model box.
pub fn run(repo_root: &Path) -> Result<JkEvaluation> {
    let images = colour_eval::load_images(repo_root)?;
    if images.is_empty() {
        bail!("no labelled images found under tests/corpus/real");
    }
    let output = colour_box_robustness::cached_model_output(repo_root, &images)?;

    let combos: Vec<(f64, f64)> = SCORE_FLOORS
        .iter()
        .flat_map(|&floor| MARGIN_RATIOS.iter().map(move |&ratio| (floor, ratio)))
        .collect();

    let mut current_stress = OutcomeCounts::default();
    let mut current_model = OutcomeCounts::default();
    let mut current_wrong = Vec::new();

    let mut j_stress = vec![OutcomeCounts::default(); combos.len()];
    let mut j_model = vec![OutcomeCounts::default(); combos.len()];
    let mut j_wrong: Vec<Vec<WrongHighRecord>> = vec![Vec::new(); combos.len()];

    let mut k_stress = vec![OutcomeCounts::default(); TAUS.len()];
    let mut k_model = vec![OutcomeCounts::default(); TAUS.len()];
    let mut k_wrong: Vec<Vec<WrongHighRecord>> = vec![Vec::new(); TAUS.len()];
    let mut k_records: Vec<Vec<KBoxRecord>> = vec![Vec::new(); TAUS.len()];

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
                let stress_area = colour_box_robustness::perturb(area, kind, width, height);
                let current = colour_estimate::method_a(&frame, stress_area);
                let current_outcome = colour_box_robustness::classify(&current, label.colour);
                current_stress.add(current_outcome, &current, label.colour);
                if kind == Perturbation::Original {
                    current_model.add(current_outcome, &current, label.colour);
                }
                if current_outcome == Outcome::WrongHigh {
                    current_wrong.push(colour_box_robustness::wrong_high_record(
                        image,
                        index + 1,
                        kind,
                        &current,
                        label.colour,
                    ));
                }

                for (i, &(floor, ratio)) in combos.iter().enumerate() {
                    let estimate = reclassify(&current, floor, ratio);
                    let outcome = colour_box_robustness::classify(&estimate, label.colour);
                    j_stress[i].add(outcome, &estimate, label.colour);
                    if kind == Perturbation::Original {
                        j_model[i].add(outcome, &estimate, label.colour);
                    }
                    if outcome == Outcome::WrongHigh {
                        j_wrong[i].push(colour_box_robustness::wrong_high_record(
                            image,
                            index + 1,
                            kind,
                            &estimate,
                            label.colour,
                        ));
                    }
                }

                let method_c = colour_method_c::method_c(&frame, stress_area);
                for (i, &tau) in TAUS.iter().enumerate() {
                    let estimate =
                        method_k(&frame, stress_area, &method_c, tau, HIGH_SCORE, HIGH_MARGIN);
                    let outcome = colour_box_robustness::classify(&estimate, label.colour);
                    k_stress[i].add(outcome, &estimate, label.colour);
                    if kind == Perturbation::Original {
                        k_model[i].add(outcome, &estimate, label.colour);
                    }
                    if outcome == Outcome::WrongHigh {
                        k_wrong[i].push(colour_box_robustness::wrong_high_record(
                            image,
                            index + 1,
                            kind,
                            &estimate,
                            label.colour,
                        ));
                    }
                    k_records[i].push(KBoxRecord {
                        image: image.name.clone(),
                        line: index + 1,
                        perturbation: kind,
                        truth: label.colour,
                        estimate,
                    });
                }
            }
        }
    }

    // The named case.
    let named_image = images
        .iter()
        .find(|image| image.name == NAMED_IMAGE)
        .with_context(|| format!("{NAMED_IMAGE} is not in the corpus"))?;
    let named_truth = Rgb8::from_hex(NAMED_TRUTH).context("parsing the named truth colour")?;
    let named_rgb = decode_rgb(&named_image.path)
        .with_context(|| format!("decoding {}", named_image.path.display()))?;
    let (named_width, named_height) = named_rgb.dimensions();
    let mut named_rgba = Vec::with_capacity(named_width as usize * named_height as usize * 4);
    for pixel in named_rgb.pixels() {
        named_rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    let named_frame =
        Frame::new(named_width, named_height, &named_rgba).context("building the named frame")?;
    let named_current = colour_estimate::method_a(&named_frame, NAMED_AREA);
    let named_method_c = colour_method_c::method_c(&named_frame, NAMED_AREA);

    let current_named = named_outcome(&named_current, named_truth);
    let mut j_named = Vec::with_capacity(combos.len());
    for &(floor, ratio) in &combos {
        let estimate = reclassify(&named_current, floor, ratio);
        j_named.push(named_outcome(&estimate, named_truth));
    }
    let mut k_named = Vec::with_capacity(TAUS.len());
    let mut k_named_estimates = Vec::with_capacity(TAUS.len());
    for &tau in &TAUS {
        let estimate = method_k(
            &named_frame,
            NAMED_AREA,
            &named_method_c,
            tau,
            HIGH_SCORE,
            HIGH_MARGIN,
        );
        k_named.push(named_outcome(&estimate, named_truth));
        k_named_estimates.push(estimate);
    }

    // Choose the J combination on the 40 unperturbed model boxes.
    let chosen_index = choose_j(&j_model);
    let chosen = combos[chosen_index];

    // K+J: reclassify the stored K estimates with the chosen thresholds.
    let mut k_plus_j = Vec::with_capacity(TAUS.len());
    for (i, &tau) in TAUS.iter().enumerate() {
        let mut stress = OutcomeCounts::default();
        let mut model = OutcomeCounts::default();
        let mut wrong = Vec::new();
        for record in &k_records[i] {
            let estimate = reclassify(&record.estimate, chosen.0, chosen.1);
            let outcome = colour_box_robustness::classify(&estimate, record.truth);
            stress.add(outcome, &estimate, record.truth);
            if record.perturbation == Perturbation::Original {
                model.add(outcome, &estimate, record.truth);
            }
            if outcome == Outcome::WrongHigh {
                wrong.push(WrongHighRecord {
                    image: record.image.clone(),
                    line: record.line,
                    perturbation: record.perturbation,
                    estimate: estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(record.truth),
                    score: estimate.score,
                });
            }
        }
        let named_estimate = reclassify(&k_named_estimates[i], chosen.0, chosen.1);
        let named = named_outcome(&named_estimate, named_truth);
        let success = success_for(&stress, &model, &named);
        k_plus_j.push(KRow {
            tau,
            stress,
            model_box: model,
            named,
            wrong_high: wrong,
            success,
        });
    }

    let j: Vec<JRow> = combos
        .iter()
        .enumerate()
        .map(|(i, &(floor, ratio))| {
            let success = success_for(&j_stress[i], &j_model[i], &j_named[i]);
            JRow {
                score_floor: floor,
                margin_ratio: ratio,
                stress: j_stress[i],
                model_box: j_model[i],
                named: j_named[i].clone(),
                wrong_high: j_wrong[i].clone(),
                success,
            }
        })
        .collect();
    let k: Vec<KRow> = TAUS
        .iter()
        .enumerate()
        .map(|(i, &tau)| {
            let success = success_for(&k_stress[i], &k_model[i], &k_named[i]);
            KRow {
                tau,
                stress: k_stress[i],
                model_box: k_model[i],
                named: k_named[i].clone(),
                wrong_high: k_wrong[i].clone(),
                success,
            }
        })
        .collect();

    let current_success = success_for(&current_stress, &current_model, &current_named);
    let any_passed = j.iter().any(|row| row.success.passed)
        || k.iter().any(|row| row.success.passed)
        || k_plus_j.iter().any(|row| row.success.passed);

    Ok(JkEvaluation {
        note: "Evaluation-only Method J, K and K+J experiment for the wrong High answers \
               found by the box-robustness sweep. Correctness is every RGB channel within \
               16 of the truth fill."
            .to_string(),
        stress_boxes: current_stress.boxes,
        current: BaselineRow {
            stress: current_stress,
            model_box: current_model,
            named: current_named,
            wrong_high: current_wrong,
            success: current_success,
        },
        j,
        k,
        chosen_j: ChosenJ {
            score_floor: chosen.0,
            margin_ratio: chosen.1,
        },
        k_plus_j,
        any_passed,
    })
}

/// Method J: Method A's colour, score and runner-up with a raised confidence
/// bar.
fn reclassify(estimate: &Estimate, score_floor: f64, margin_ratio: f64) -> Estimate {
    match estimate.colour {
        None => Estimate {
            colour: None,
            confidence: Confidence::None,
            score: estimate.score,
            runner_up: estimate.runner_up,
        },
        Some(colour) => {
            let confidence = if estimate.score >= score_floor
                && estimate.score >= margin_ratio * estimate.runner_up
            {
                Confidence::High
            } else {
                Confidence::Low
            };
            Estimate {
                colour: Some(colour),
                confidence,
                score: estimate.score,
                runner_up: estimate.runner_up,
            }
        }
    }
}

/// Method K: remove Method C's outline candidates, then rank what remains.
fn method_k(
    frame: &Frame,
    area: AreaBox,
    method_c: &MethodCEstimate,
    tau: f64,
    score_floor: f64,
    margin_ratio: f64,
) -> Estimate {
    let kept: Vec<Candidate> = method_c
        .candidates
        .iter()
        .filter(|candidate| !candidate.background_like && !candidate.blend)
        .map(|candidate| Candidate {
            colour: candidate.colour,
            score: candidate.score,
        })
        .collect();
    if kept.is_empty() {
        return Estimate {
            colour: None,
            confidence: Confidence::None,
            score: 0.0,
            runner_up: 0.0,
        };
    }

    let masks: Vec<Mask> = kept
        .iter()
        .map(|candidate| Mask::new(frame, area, candidate.colour))
        .collect();
    let boundaries: Vec<Vec<(u32, u32)>> = masks.iter().map(Mask::boundary_pixels).collect();
    let neighbours: Vec<Vec<Option<Rgb8>>> = kept
        .iter()
        .zip(&masks)
        .zip(&boundaries)
        .map(|((candidate, mask), boundary)| {
            boundary
                .iter()
                .map(|&(x, y)| walk(frame, mask, x, y, candidate.colour))
                .collect()
        })
        .collect();

    let mut removed = vec![false; kept.len()];
    for (y_index, y) in kept.iter().enumerate() {
        let y_boundary = &boundaries[y_index];
        if y_boundary.is_empty() {
            continue;
        }
        for (x_index, x) in kept.iter().enumerate() {
            if x_index == y_index {
                continue;
            }
            let x_boundary = &boundaries[x_index];
            if x_boundary.is_empty() {
                continue;
            }
            let reach_y = neighbours[x_index]
                .iter()
                .filter(|neighbour| {
                    neighbour.is_some_and(|colour| {
                        colour_box_robustness::within_tolerance(colour, y.colour)
                    })
                })
                .count();
            if (reach_y as f64) / (x_boundary.len() as f64) < tau {
                continue;
            }
            let reach_x = neighbours[y_index]
                .iter()
                .filter(|neighbour| {
                    neighbour.is_some_and(|colour| {
                        colour_box_robustness::within_tolerance(colour, x.colour)
                    })
                })
                .count();
            if (reach_x as f64) / (y_boundary.len() as f64) <= OUTLINE_MAX_SHARE {
                removed[y_index] = true;
                break;
            }
        }
    }

    let remaining: Vec<Candidate> = kept
        .iter()
        .enumerate()
        .filter(|(index, _)| !removed[*index])
        .map(|(_, candidate)| *candidate)
        .collect();
    rank_with(&remaining, score_floor, margin_ratio)
}

/// A candidate's mask, stored over the box only.
struct Mask {
    x0: u32,
    y0: u32,
    width: u32,
    height: u32,
    bits: Vec<bool>,
}

impl Mask {
    fn new(frame: &Frame, area: AreaBox, colour: Rgb8) -> Self {
        let mut bits = Vec::with_capacity(area.width as usize * area.height as usize);
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                let pixel = frame.pixel(x, y).expect("area is inside the frame");
                bits.push(within(
                    pixel.r,
                    pixel.g,
                    pixel.b,
                    colour,
                    TEXT_COLOUR_TOLERANCE,
                ));
            }
        }
        Self {
            x0: area.x,
            y0: area.y,
            width: area.width,
            height: area.height,
            bits,
        }
    }

    fn contains(&self, x: i64, y: i64) -> bool {
        let local_x = x - i64::from(self.x0);
        let local_y = y - i64::from(self.y0);
        if local_x < 0
            || local_y < 0
            || local_x >= i64::from(self.width)
            || local_y >= i64::from(self.height)
        {
            return false;
        }
        self.bits[local_y as usize * self.width as usize + local_x as usize]
    }

    fn boundary_pixels(&self) -> Vec<(u32, u32)> {
        let mut result = Vec::new();
        for local_y in 0..self.height {
            for local_x in 0..self.width {
                if !self.bits[local_y as usize * self.width as usize + local_x as usize] {
                    continue;
                }
                let x = self.x0 + local_x;
                let y = self.y0 + local_y;
                let boundary = [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|&(dx, dy)| !self.contains(i64::from(x) + dx, i64::from(y) + dy));
                if boundary {
                    result.push((x, y));
                }
            }
        }
        result
    }
}

/// Walk outward from a boundary pixel and return the first colour more than 24
/// per channel from `colour`, or `None` when there is no clear transition.
fn walk(frame: &Frame, mask: &Mask, x: u32, y: u32, colour: Rgb8) -> Option<Rgb8> {
    let (direction_x, direction_y) = gradient_direction(frame, mask, x, y, colour);
    if direction_x == 0.0 && direction_y == 0.0 {
        return None;
    }
    for step in 1..=WALK_MAX {
        let sample_x = f64::from(x) + f64::from(step) * direction_x;
        let sample_y = f64::from(y) + f64::from(step) * direction_y;
        if sample_x < 0.0
            || sample_y < 0.0
            || sample_x >= f64::from(frame.width())
            || sample_y >= f64::from(frame.height())
        {
            return None;
        }
        let pixel_x = (sample_x.round() as u32).min(frame.width() - 1);
        let pixel_y = (sample_y.round() as u32).min(frame.height() - 1);
        let pixel = frame.pixel(pixel_x, pixel_y).expect("sample is inside");
        if chebyshev(pixel.r, pixel.g, pixel.b, colour) > WALK_THRESHOLD {
            return Some(Rgb8::new(pixel.r, pixel.g, pixel.b));
        }
    }
    None
}

/// The local gradient direction of the distance-from-`colour` field, with the
/// mask normal as the fallback when the gradient is flat.
fn gradient_direction(frame: &Frame, mask: &Mask, x: u32, y: u32, colour: Rgb8) -> (f64, f64) {
    let distance = |pixel_x: i64, pixel_y: i64| -> f64 {
        let pixel_x = pixel_x.clamp(0, i64::from(frame.width()) - 1) as u32;
        let pixel_y = pixel_y.clamp(0, i64::from(frame.height()) - 1) as u32;
        let pixel = frame.pixel(pixel_x, pixel_y).expect("clamped sample");
        f64::from(chebyshev(pixel.r, pixel.g, pixel.b, colour))
    };
    let x = i64::from(x);
    let y = i64::from(y);
    let gradient_x = distance(x + 1, y) - distance(x - 1, y);
    let gradient_y = distance(x, y + 1) - distance(x, y - 1);
    let length = gradient_x.hypot(gradient_y);
    if length > 0.0 {
        return (gradient_x / length, gradient_y / length);
    }

    let mut normal_x = 0.0;
    let mut normal_y = 0.0;
    for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
        if !mask.contains(x + dx, y + dy) {
            normal_x += dx as f64;
            normal_y += dy as f64;
        }
    }
    let length = normal_x.hypot(normal_y);
    if length > 0.0 {
        (normal_x / length, normal_y / length)
    } else {
        (0.0, 0.0)
    }
}

fn chebyshev(r: u8, g: u8, b: u8, colour: Rgb8) -> u8 {
    r.abs_diff(colour.r)
        .max(g.abs_diff(colour.g))
        .max(b.abs_diff(colour.b))
}

fn within(r: u8, g: u8, b: u8, colour: Rgb8, tolerance: u8) -> bool {
    r.abs_diff(colour.r) <= tolerance
        && g.abs_diff(colour.g) <= tolerance
        && b.abs_diff(colour.b) <= tolerance
}

fn rank_with(kept: &[Candidate], score_floor: f64, margin_ratio: f64) -> Estimate {
    match kept {
        [] => Estimate {
            colour: None,
            confidence: Confidence::None,
            score: 0.0,
            runner_up: 0.0,
        },
        [best, rest @ ..] => {
            let runner_up = rest.first().map_or(0.0, |candidate| candidate.score);
            let confidence = if best.score >= score_floor && best.score >= margin_ratio * runner_up
            {
                Confidence::High
            } else {
                Confidence::Low
            };
            Estimate {
                colour: Some(best.colour),
                confidence,
                score: best.score,
                runner_up,
            }
        }
    }
}

fn named_outcome(estimate: &Estimate, truth: Rgb8) -> NamedOutcome {
    NamedOutcome {
        colour: estimate.colour.map(hex_colour),
        confidence: estimate.confidence.label().to_string(),
        score: estimate.score,
        outcome: colour_box_robustness::classify(estimate, truth),
    }
}

fn success_for(stress: &OutcomeCounts, model: &OutcomeCounts, named: &NamedOutcome) -> JkSuccess {
    let no_wrong_high = stress.wrong_high == 0 && named.outcome != Outcome::WrongHigh;
    let model_box_correct_high = model.correct_high;
    let enough_correct_high = model_box_correct_high >= 28;
    JkSuccess {
        no_wrong_high,
        model_box_correct_high,
        enough_correct_high,
        passed: no_wrong_high && enough_correct_high,
    }
}

/// Choose the J combination on the unperturbed model boxes: zero wrong High,
/// then the most correct High, ties to the lower bar (the earlier combination).
fn choose_j(model: &[OutcomeCounts]) -> usize {
    let mut best: Option<usize> = None;
    for (index, counts) in model.iter().enumerate() {
        if counts.wrong_high != 0 {
            continue;
        }
        match best {
            None => best = Some(index),
            Some(current) => {
                let current_counts = &model[current];
                if counts.correct_high > current_counts.correct_high
                    || (counts.correct_high == current_counts.correct_high && index < current)
                {
                    best = Some(index);
                }
            }
        }
    }
    best.expect("the current rule has zero wrong High on the model boxes")
}

/// Print the experiment as plain-text tables.
pub fn print(evaluation: &JkEvaluation) {
    println!("\n== Wrong High fixes ==");
    println!("{}", evaluation.note);
    println!(
        "stress set: {} boxes, plus the named case",
        evaluation.stress_boxes
    );
    println!(
        "{:<20} {:>10} {:>12} {:>5} {:>5} {:>10} {:>6}",
        "method", "wrongHigh", "correctHigh", "low", "none", "modelHigh", "pass"
    );
    print_row(
        "current",
        &evaluation.current.stress,
        &evaluation.current.model_box,
        evaluation.current.success.passed,
    );
    for row in &evaluation.j {
        print_row(
            &format!("J {:.2}/{:.0}", row.score_floor, row.margin_ratio),
            &row.stress,
            &row.model_box,
            row.success.passed,
        );
    }
    for row in &evaluation.k {
        print_row(
            &format!("K tau {:.1}", row.tau),
            &row.stress,
            &row.model_box,
            row.success.passed,
        );
    }
    for row in &evaluation.k_plus_j {
        print_row(
            &format!("K+J tau {:.1}", row.tau),
            &row.stress,
            &row.model_box,
            row.success.passed,
        );
    }
    println!(
        "chosen J: floor {:.2}, ratio {:.0}",
        evaluation.chosen_j.score_floor, evaluation.chosen_j.margin_ratio
    );

    println!("\nnamed case:");
    print_named("current", &evaluation.current.named);
    for row in &evaluation.j {
        print_named(
            &format!("J {:.2}/{:.0}", row.score_floor, row.margin_ratio),
            &row.named,
        );
    }
    for row in &evaluation.k {
        print_named(&format!("K tau {:.1}", row.tau), &row.named);
    }
    for row in &evaluation.k_plus_j {
        print_named(&format!("K+J tau {:.1}", row.tau), &row.named);
    }

    println!("\nremaining wrong High:");
    let mut printed = 0;
    for (label, wrong) in wrong_high_rows(evaluation) {
        for record in wrong {
            if printed >= 20 {
                println!("  ... more (see the JSON)");
                return;
            }
            println!(
                "  {} {} line {} {}: {} (truth {})",
                label,
                record.image,
                record.line,
                record.perturbation.label(),
                record.estimate,
                record.truth
            );
            printed += 1;
        }
    }
    if printed == 0 {
        println!("  none");
    }
    println!("\nany method passes (a) and (b): {}", evaluation.any_passed);
}

fn wrong_high_rows(evaluation: &JkEvaluation) -> Vec<(String, &[WrongHighRecord])> {
    let mut rows = Vec::new();
    rows.push((
        "current".to_string(),
        evaluation.current.wrong_high.as_slice(),
    ));
    for row in &evaluation.j {
        rows.push((
            format!("J {:.2}/{:.0}", row.score_floor, row.margin_ratio),
            row.wrong_high.as_slice(),
        ));
    }
    for row in &evaluation.k {
        rows.push((format!("K tau {:.1}", row.tau), row.wrong_high.as_slice()));
    }
    for row in &evaluation.k_plus_j {
        rows.push((format!("K+J tau {:.1}", row.tau), row.wrong_high.as_slice()));
    }
    rows
}

fn print_row(label: &str, stress: &OutcomeCounts, model: &OutcomeCounts, passed: bool) {
    println!(
        "{:<20} {:>10} {:>12} {:>5} {:>5} {:>10} {:>6}",
        label,
        stress.wrong_high,
        stress.correct_high,
        stress.low,
        stress.none,
        model.correct_high,
        if passed { "yes" } else { "no" }
    );
}

fn print_named(label: &str, named: &NamedOutcome) {
    println!(
        "  {:<20} {} {} ({})",
        label,
        named.colour.as_deref().unwrap_or("none"),
        named.confidence,
        outcome_label(named.outcome)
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
    fn reclassify_raises_the_bar() {
        let estimate = Estimate {
            colour: Some(Rgb8::new(10, 20, 30)),
            confidence: Confidence::High,
            score: 0.08,
            runner_up: 0.03,
        };
        assert_eq!(
            reclassify(&estimate, 0.05, 2.0).confidence,
            Confidence::High
        );
        assert_eq!(reclassify(&estimate, 0.10, 2.0).confidence, Confidence::Low);
        assert_eq!(reclassify(&estimate, 0.05, 3.0).confidence, Confidence::Low);
    }

    #[test]
    fn reclassify_keeps_none() {
        let estimate = Estimate {
            colour: None,
            confidence: Confidence::None,
            score: 0.0,
            runner_up: 0.0,
        };
        let result = reclassify(&estimate, 0.05, 2.0);
        assert_eq!(result.colour, None);
        assert_eq!(result.confidence, Confidence::None);
    }

    #[test]
    fn mask_boundary_is_the_edge_of_the_mask() {
        // A 3x3 frame with a single centre pixel in the mask.
        let rgba = vec![0u8; 3 * 3 * 4];
        let frame = Frame::new(3, 3, &rgba).expect("frame");
        let mut mask = Mask::new(&frame, area(0, 0, 3, 3), Rgb8::BLACK);
        // `Mask::new` marks every pixel within 16 of black, so make a custom
        // mask with only the centre set.
        mask.bits = vec![false, false, false, false, true, false, false, false, false];
        assert_eq!(mask.boundary_pixels(), vec![(1, 1)]);
    }

    #[test]
    fn choose_j_prefers_the_most_correct_high_then_the_lower_bar() {
        let mut counts = vec![OutcomeCounts::default(); 6];
        for (index, count) in counts.iter_mut().enumerate() {
            count.correct_high = 30 - index;
        }
        assert_eq!(choose_j(&counts), 0);
        counts[0].wrong_high = 1;
        assert_eq!(choose_j(&counts), 1);
    }
}
