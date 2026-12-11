//! Dev-only box-tightness experiment: DBNet unclip ratio
//! (pre-registered 2026-12-11).
//!
//! This module is evaluation-only. It does not change `framecheck-core` or the
//! web app. The ratios, the definitions and the selection rule are written down
//! in `docs/DETECTOR-EVAL.md` before it was run; nothing here is tuned against
//! the corpus.
//!
//! The model boxes are regenerated from the same raw float32 probability maps
//! with `framecheck_core::boxes_from_map`, changing only the unclip ratio. The
//! matching, the correctness rule and Method C are unchanged.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use detector_eval_corpus::decode_rgb;
use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, hex_colour};
use serde::Serialize;

use crate::candidates::CandidateOutput;
use crate::colour_estimate::{self, Confidence};
use crate::colour_eval::{self, ImageData};
use crate::colour_method_c;

/// The pre-registered ratios, in report order.
pub const RATIOS: [f64; 3] = [1.5, 1.0, 0.84];

/// A label counts as covered when at least this fraction of its area is inside
/// its best model box.
pub const COVERAGE_THRESHOLD: f64 = 0.9;

/// One label line scored at one ratio.
#[derive(Debug, Clone, Serialize)]
pub struct LineResult {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub matched: String,
    pub coverage: f64,
    pub tightness: Option<f64>,
    pub method_c: String,
    pub confidence: String,
    pub correct: bool,
}

/// All measurements for one unclip ratio.
#[derive(Debug, Clone, Serialize)]
pub struct RatioResult {
    pub ratio: f64,
    pub coverage_at_least: usize,
    pub coverage_min: f64,
    pub overlap_pairs: usize,
    pub tightness_median: Option<f64>,
    pub tightness_labels: usize,
    pub lines: usize,
    pub high: usize,
    pub high_correct: usize,
    pub wrong_high: usize,
    pub low: usize,
    pub none: usize,
    pub exact_correct: usize,
    pub per_line: Vec<LineResult>,
}

/// The pre-registered selection outcome.
#[derive(Debug, Clone, Serialize)]
pub struct Selection {
    pub chosen: f64,
    pub acceptable: Vec<f64>,
    pub reason: String,
}

/// The whole experiment.
#[derive(Debug, Clone, Serialize)]
pub struct UnclipEvaluation {
    pub note: String,
    pub ratios: Vec<RatioResult>,
    pub selection: Selection,
}

/// Run the pre-registered unclip-ratio experiment on the real corpus.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read or decoded, if the model boxes
/// are unavailable, or if the raw probability maps are missing.
pub fn run(repo_root: &Path, model: Option<&CandidateOutput>) -> Result<UnclipEvaluation> {
    let images = colour_eval::load_images(repo_root)?;
    let Some(output) = model else {
        bail!(
            "the unclip-ratio experiment needs the paddle-tiny model boxes; run with the model available"
        );
    };
    if output.raw_prob_maps.is_empty() {
        bail!(
            "the unclip-ratio experiment needs the raw float32 probability maps; \
             run paddle-tiny with the raw dump enabled"
        );
    }

    // Decode each image once and reuse the RGBA buffer for every ratio. A
    // `Frame` borrows its buffer, so the buffers must outlive the frames.
    let mut buffers: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for image in &images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        buffers.insert(image.name.clone(), rgba);
    }

    let mut ratios = Vec::with_capacity(RATIOS.len());
    for &ratio in &RATIOS {
        ratios.push(evaluate_ratio(&images, &buffers, output, ratio)?);
    }
    let selection = select(&ratios);

    Ok(UnclipEvaluation {
        note: "The unclip-ratio experiment is evaluation-only. It regenerates the \
               paddle-tiny boxes from the same raw probability maps with only the \
               DBNet unclip ratio changed, and is not integrated into the app."
            .to_string(),
        ratios,
        selection,
    })
}

fn evaluate_ratio(
    images: &[ImageData],
    buffers: &BTreeMap<String, Vec<u8>>,
    output: &CandidateOutput,
    ratio: f64,
) -> Result<RatioResult> {
    let mut per_line = Vec::new();
    let mut coverage_at_least = 0;
    let mut coverage_min = f64::INFINITY;
    let mut overlap_pairs = 0;
    let mut tightness = Vec::new();
    let mut high = 0;
    let mut high_correct = 0;
    let mut low = 0;
    let mut none = 0;
    let mut exact_correct = 0;

    for image in images {
        let Some(boxes) = colour_eval::model_boxes_with_unclip(image, output, ratio)? else {
            bail!(
                "{}: no raw probability map for the unclip-ratio experiment",
                image.name
            );
        };
        let rgba = buffers.get(&image.name).expect("every image was decoded");
        let frame =
            Frame::new(image.width, image.height, rgba, 0.0).context("building the frame")?;

        // Overlap (b): unordered pairs of rounded model boxes with a positive
        // intersection area in the same image.
        let areas: Vec<AreaBox> = boxes
            .iter()
            .filter_map(|box_rect| colour_eval::model_area(box_rect, image.width, image.height))
            .collect();
        for (index, first) in areas.iter().enumerate() {
            for second in &areas[index + 1..] {
                if intersection_area(*first, *second) > 0 {
                    overlap_pairs += 1;
                }
            }
        }

        for (index, label) in image.labels.iter().enumerate() {
            let (matched, _iou, area) =
                colour_eval::best_model_match(&boxes, label.area, image.width, image.height);
            let label_area = u64::from(label.area.width) * u64::from(label.area.height);
            let coverage = area.map_or(0.0, |area| {
                intersection_area(area, label.area) as f64 / label_area as f64
            });
            if coverage >= COVERAGE_THRESHOLD {
                coverage_at_least += 1;
            }
            coverage_min = coverage_min.min(coverage);

            let tightness_ratio = area.map(|area| {
                (u64::from(area.width) * u64::from(area.height)) as f64 / label_area as f64
            });
            if let Some(value) = tightness_ratio {
                tightness.push(value);
            }

            let (method_c, confidence, correct) = match area {
                Some(area) => {
                    let estimate = colour_method_c::method_c(&frame, area).estimate;
                    let correct = colour_estimate::is_correct(&estimate, label.colour);
                    (
                        estimate.colour.map(hex_colour),
                        estimate.confidence,
                        correct,
                    )
                }
                None => (None, Confidence::None, false),
            };
            match confidence {
                Confidence::High => {
                    high += 1;
                    if correct {
                        high_correct += 1;
                    }
                }
                Confidence::Low => low += 1,
                Confidence::None => none += 1,
            }
            if correct {
                exact_correct += 1;
            }

            per_line.push(LineResult {
                image: image.name.clone(),
                line: index + 1,
                truth: hex_colour(label.colour),
                matched: matched.label().to_string(),
                coverage,
                tightness: tightness_ratio,
                method_c: method_c.unwrap_or_else(|| "none".to_string()),
                confidence: confidence.label().to_string(),
                correct,
            });
        }
    }

    Ok(RatioResult {
        ratio,
        coverage_at_least,
        coverage_min,
        overlap_pairs,
        tightness_median: median(&mut tightness),
        tightness_labels: tightness.len(),
        lines: per_line.len(),
        high,
        high_correct,
        wrong_high: high - high_correct,
        low,
        none,
        exact_correct,
        per_line,
    })
}

fn select(ratios: &[RatioResult]) -> Selection {
    let baseline = ratios
        .iter()
        .find(|result| result.ratio == 1.5)
        .expect("the 1.5 baseline is always present");

    let mut acceptable: Vec<&RatioResult> = ratios
        .iter()
        .filter(|result| result.ratio != 1.5)
        .filter(|result| {
            result.coverage_at_least >= baseline.coverage_at_least
                && result.coverage_min >= baseline.coverage_min
                && result.wrong_high == 0
                && result.high_correct > baseline.high_correct
        })
        .collect();
    acceptable.sort_by(|a, b| {
        b.exact_correct
            .cmp(&a.exact_correct)
            .then_with(|| b.ratio.total_cmp(&a.ratio))
    });

    let acceptable_ratios: Vec<f64> = acceptable.iter().map(|result| result.ratio).collect();
    match acceptable.first() {
        Some(chosen) => Selection {
            chosen: chosen.ratio,
            acceptable: acceptable_ratios,
            reason: format!(
                "Ratio {:.2} is acceptable and has the most exact-correct lines ({}); \
                 coverage {} at 0.9 or more with minimum {:.3}, no wrong High, \
                 {} correct High against the baseline's {}",
                chosen.ratio,
                chosen.exact_correct,
                chosen.coverage_at_least,
                chosen.coverage_min,
                chosen.high_correct,
                baseline.high_correct
            ),
        },
        None => Selection {
            chosen: 1.5,
            acceptable: Vec::new(),
            reason: "No tested ratio was acceptable, so the baseline is kept.".to_string(),
        },
    }
}

fn intersection_area(a: AreaBox, b: AreaBox) -> u64 {
    let ax2 = u64::from(a.x) + u64::from(a.width);
    let ay2 = u64::from(a.y) + u64::from(a.height);
    let bx2 = u64::from(b.x) + u64::from(b.width);
    let by2 = u64::from(b.y) + u64::from(b.height);
    let ix1 = u64::from(a.x).max(u64::from(b.x));
    let iy1 = u64::from(a.y).max(u64::from(b.y));
    let ix2 = ax2.min(bx2);
    let iy2 = ay2.min(by2);
    if ix2 <= ix1 || iy2 <= iy1 {
        return 0;
    }
    (ix2 - ix1) * (iy2 - iy1)
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        Some((values[middle - 1] + values[middle]) / 2.0)
    } else {
        Some(values[middle])
    }
}

/// Print a short summary (the full per-line table goes to the markdown file).
pub fn print(evaluation: &UnclipEvaluation) {
    println!(
        "\nunclip ratio experiment: {} lines",
        evaluation.ratios.first().map_or(0, |result| result.lines)
    );
    println!(
        "| Ratio | Cov>=0.9 | Min cov | Overlap | Tightness | High | High-correct | Wrong High | Low | None | Exact-correct |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for result in &evaluation.ratios {
        println!(
            "| {:.2} | {} | {:.3} | {} | {} | {} | {} | {} | {} | {} | {} |",
            result.ratio,
            result.coverage_at_least,
            result.coverage_min,
            result.overlap_pairs,
            result.tightness_median.map_or_else(
                || "n/a".to_string(),
                |value| format!("{value:.3} ({})", result.tightness_labels)
            ),
            result.high,
            result.high_correct,
            result.wrong_high,
            result.low,
            result.none,
            result.exact_correct
        );
    }
    println!("\nchosen ratio: {:.2}", evaluation.selection.chosen);
    println!("{}", evaluation.selection.reason);
}

/// Build the markdown result section appended to `docs/DETECTOR-EVAL.md`.
#[must_use]
pub fn markdown(evaluation: &UnclipEvaluation) -> String {
    let mut text = String::new();
    text.push_str("### Result (2026-12-11)\n\n");
    text.push_str(&format!(
        "The pre-registered rule chose ratio **{:.2}**. {}\n\n",
        evaluation.selection.chosen, evaluation.selection.reason
    ));

    text.push_str("| Ratio | Coverage >= 0.9 | Minimum coverage | Overlap pairs | Tightness median | High | High-correct | Wrong High | Low | None | Exact-correct |\n");
    text.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for result in &evaluation.ratios {
        text.push_str(&format!(
            "| {:.2} | {} / {} | {:.3} | {} | {} | {} | {} | {} | {} | {} | {} / {} |\n",
            result.ratio,
            result.coverage_at_least,
            result.lines,
            result.coverage_min,
            result.overlap_pairs,
            result.tightness_median.map_or_else(
                || "n/a".to_string(),
                |value| format!("{value:.3} ({})", result.tightness_labels)
            ),
            result.high,
            result.high_correct,
            result.wrong_high,
            result.low,
            result.none,
            result.exact_correct,
            result.lines
        ));
    }
    text.push_str(
        "\nTightness is the median over the labels with a model box; the count is \
         shown in brackets. Unmatched labels have no ratio and are excluded.\n\n",
    );

    let baseline = evaluation
        .ratios
        .iter()
        .find(|result| result.ratio == 1.5)
        .expect("the baseline is present");
    let chosen = evaluation
        .ratios
        .iter()
        .find(|result| result.ratio == evaluation.selection.chosen)
        .expect("the chosen ratio is present");

    text.push_str("Selection: ");
    for result in &evaluation.ratios {
        if result.ratio == 1.5 {
            continue;
        }
        let mut failures = Vec::new();
        if result.coverage_at_least < baseline.coverage_at_least {
            failures.push(format!(
                "coverage at 0.9 is {} against the baseline's {}",
                result.coverage_at_least, baseline.coverage_at_least
            ));
        }
        if result.coverage_min < baseline.coverage_min {
            failures.push(format!(
                "minimum coverage is {:.3} against the baseline's {:.3}",
                result.coverage_min, baseline.coverage_min
            ));
        }
        if result.wrong_high > 0 {
            failures.push(format!("{} wrong High", result.wrong_high));
        }
        if result.high_correct <= baseline.high_correct {
            failures.push(format!(
                "{} correct High against the baseline's {}",
                result.high_correct, baseline.high_correct
            ));
        }
        if failures.is_empty() {
            text.push_str(&format!("Ratio {:.2} is acceptable. ", result.ratio));
        } else {
            text.push_str(&format!(
                "Ratio {:.2} is rejected because {}. ",
                result.ratio,
                failures.join(", ")
            ));
        }
    }
    text.push_str("\n\n");

    if chosen.ratio == baseline.ratio {
        text.push_str("#### Per-line results, baseline 1.5 (the chosen ratio)\n\n");
    } else {
        text.push_str("#### Per-line results, baseline 1.5 and chosen ratio\n\n");
    }
    text.push_str("| Image | Line | Ratio | Truth | Method C | Correct |\n");
    text.push_str("| --- | --- | --- | --- | --- | --- |\n");
    for line in &baseline.per_line {
        push_line_row(&mut text, baseline.ratio, line);
    }
    if chosen.ratio != baseline.ratio {
        for line in &chosen.per_line {
            push_line_row(&mut text, chosen.ratio, line);
        }
    }
    text
}

fn push_line_row(text: &mut String, ratio: f64, line: &LineResult) {
    text.push_str(&format!(
        "| `{}` | {} | {:.2} | `{}` | `{}` ({}) | {} |\n",
        line.image,
        line.line,
        ratio,
        line.truth,
        line.method_c,
        line.confidence,
        if line.correct { "yes" } else { "no" }
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(
        ratio: f64,
        coverage_at_least: usize,
        coverage_min: f64,
        wrong_high: usize,
        high_correct: usize,
        exact_correct: usize,
    ) -> RatioResult {
        RatioResult {
            ratio,
            coverage_at_least,
            coverage_min,
            overlap_pairs: 0,
            tightness_median: None,
            tightness_labels: 0,
            lines: 37,
            high: high_correct + wrong_high,
            high_correct,
            wrong_high,
            low: 0,
            none: 0,
            exact_correct,
            per_line: Vec::new(),
        }
    }

    #[test]
    fn selection_keeps_the_baseline_when_coverage_falls() {
        let baseline = result(1.5, 34, 0.035, 0, 25, 32);
        let lower = result(1.0, 16, 0.026, 0, 29, 34);
        let selection = select(&[baseline, lower]);
        assert_eq!(selection.chosen, 1.5);
        assert!(selection.acceptable.is_empty());
    }

    #[test]
    fn selection_takes_the_most_exact_correct_and_ties_to_the_larger_ratio() {
        let baseline = result(1.5, 34, 0.035, 0, 25, 32);
        let one = result(1.0, 34, 0.035, 0, 29, 34);
        let tight = result(0.84, 34, 0.035, 0, 30, 34);
        let selection = select(&[baseline, one, tight]);
        assert_eq!(selection.chosen, 1.0);
        assert_eq!(selection.acceptable, vec![1.0, 0.84]);
    }

    #[test]
    fn selection_rejects_a_wrong_high() {
        let baseline = result(1.5, 34, 0.035, 0, 25, 32);
        let tight = result(0.84, 34, 0.035, 1, 32, 34);
        let selection = select(&[baseline, tight]);
        assert_eq!(selection.chosen, 1.5);
    }

    #[test]
    fn median_averages_the_two_middle_values() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0, 4.0]), Some(2.5));
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&mut []), None);
    }

    #[test]
    fn intersection_area_is_hand_computed() {
        let a = AreaBox {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        };
        let b = AreaBox {
            x: 5,
            y: 5,
            width: 10,
            height: 10,
        };
        assert_eq!(intersection_area(a, b), 25);
        let c = AreaBox {
            x: 20,
            y: 20,
            width: 5,
            height: 5,
        };
        assert_eq!(intersection_area(a, c), 0);
    }
}
