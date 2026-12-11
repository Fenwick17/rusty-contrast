//! Dev-only box-tightness experiment with the corrected metric
//! (pre-registered 2026-12-11).
//!
//! This module is evaluation-only. It does not change `framecheck-core` or the
//! web app. It repeats the unclip-ratio experiment with text-pixel recall
//! instead of label-box coverage, because coverage penalises tight boxes by
//! construction. The ratios, the definitions and the selection rule are written
//! down in `docs/DETECTOR-EVAL.md` before it was run; nothing here is tuned
//! against the corpus.
//!
//! The model boxes are regenerated from the same raw float32 probability maps
//! with `framecheck_core::boxes_from_map`, changing only the unclip ratio. The
//! matching, the correctness rule and Method C are unchanged.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use detector_eval_corpus::decode_rgb;
use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, Rgb8, hex_colour};
use serde::Serialize;

use crate::candidates::CandidateOutput;
use crate::colour_estimate::{self, Confidence};
use crate::colour_eval::{self, ImageData};
use crate::colour_method_c;

/// The pre-registered ratios, in report order.
pub const RATIOS: [f64; 4] = [1.5, 1.2, 1.0, 0.84];

/// A line's recall may not fall more than this below its 1.5 recall.
pub const RECALL_DROP_LIMIT: f64 = 0.05;

/// The median recall may not fall more than this below the 1.5 median.
pub const MEDIAN_DROP_LIMIT: f64 = 0.02;

/// Slack for comparing fractions built from integer pixel counts.
const EPSILON: f64 = 1e-9;

/// One label line scored at one ratio.
#[derive(Debug, Clone, Serialize)]
pub struct LineResult {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub matched: String,
    /// `None` for a detection miss at the 1.5 baseline, or when the label box
    /// contains no text pixel.
    pub recall: Option<f64>,
    pub method_c: String,
    pub confidence: String,
    pub correct: bool,
}

/// All measurements for one unclip ratio.
#[derive(Debug, Clone, Serialize)]
pub struct RatioResult {
    pub ratio: f64,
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
    pub recall_median: Option<f64>,
    pub recall_lines: usize,
    pub per_line: Vec<LineResult>,
}

/// One line whose recall fell by more than the pre-registered limit.
#[derive(Debug, Clone, Serialize)]
pub struct RecallDrop {
    pub image: String,
    pub line: usize,
    pub ratio: f64,
    pub baseline: f64,
    pub recall: f64,
    pub drop: f64,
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
pub struct RecallEvaluation {
    pub note: String,
    pub ratios: Vec<RatioResult>,
    pub selection: Selection,
    pub drops: Vec<RecallDrop>,
}

/// Run the pre-registered corrected-metric experiment on the real corpus.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read or decoded, if the model boxes
/// are unavailable, or if the raw probability maps are missing.
pub fn run(repo_root: &Path, model: Option<&CandidateOutput>) -> Result<RecallEvaluation> {
    let images = colour_eval::load_images(repo_root)?;
    let Some(output) = model else {
        bail!(
            "the unclip-recall experiment needs the paddle-tiny model boxes; run with the model available"
        );
    };
    if output.raw_prob_maps.is_empty() {
        bail!(
            "the unclip-recall experiment needs the raw float32 probability maps; \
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

    // A label with no model box at the 1.5 baseline is a detection miss. It is
    // excluded from the recall metric at every ratio.
    let baseline = ratios
        .iter()
        .find(|result| result.ratio == 1.5)
        .expect("the 1.5 baseline is always present");
    let included: BTreeSet<(String, usize)> = baseline
        .per_line
        .iter()
        .filter(|line| line.matched != "missing")
        .map(|line| (line.image.clone(), line.line))
        .collect();

    for result in &mut ratios {
        for line in &mut result.per_line {
            if !included.contains(&(line.image.clone(), line.line)) {
                line.recall = None;
            }
        }
        let mut recalls: Vec<f64> = result
            .per_line
            .iter()
            .filter_map(|line| line.recall)
            .collect();
        result.recall_lines = recalls.len();
        result.recall_median = median(&mut recalls);
    }

    let drops = recall_drops(&ratios);
    let selection = select(&ratios);

    Ok(RecallEvaluation {
        note: "The corrected-metric experiment is evaluation-only. It regenerates \
               the paddle-tiny boxes from the same raw probability maps with only \
               the DBNet unclip ratio changed, and is not integrated into the app."
            .to_string(),
        ratios,
        selection,
        drops,
    })
}

fn evaluate_ratio(
    images: &[ImageData],
    buffers: &BTreeMap<String, Vec<u8>>,
    output: &CandidateOutput,
    ratio: f64,
) -> Result<RatioResult> {
    let mut per_line = Vec::new();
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
                "{}: no raw probability map for the unclip-recall experiment",
                image.name
            );
        };
        let rgba = buffers.get(&image.name).expect("every image was decoded");
        let frame =
            Frame::new(image.width, image.height, rgba, 0.0).context("building the frame")?;

        // Overlap: unordered pairs of rounded model boxes with a positive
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

            let tightness_ratio = area.map(|area| {
                (u64::from(area.width) * u64::from(area.height)) as f64 / label_area as f64
            });
            if let Some(value) = tightness_ratio {
                tightness.push(value);
            }

            let recall = text_pixel_recall(&frame, label.area, label.recall_fill, area);

            let (method_c, confidence, correct) = match area {
                Some(area) => {
                    let estimate = colour_method_c::method_c(&frame, area).estimate;
                    let correct = colour_estimate::is_correct(&estimate, label.recall_fill);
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
                truth: hex_colour(label.recall_fill),
                matched: matched.label().to_string(),
                recall,
                method_c: method_c.unwrap_or_else(|| "none".to_string()),
                confidence: confidence.label().to_string(),
                correct,
            });
        }
    }

    Ok(RatioResult {
        ratio,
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
        recall_median: None,
        recall_lines: 0,
        per_line,
    })
}

/// The fraction of a label's text pixels that lie inside its best model box.
///
/// A text pixel is a pixel inside the label box whose every channel is within
/// 16 of the truth fill. Returns `None` when the label box has no text pixel.
fn text_pixel_recall(
    frame: &Frame,
    label: AreaBox,
    truth: Rgb8,
    model: Option<AreaBox>,
) -> Option<f64> {
    let mut total = 0u64;
    let mut inside = 0u64;
    for y in label.y..label.y + label.height {
        for x in label.x..label.x + label.width {
            let Some(pixel) = frame.pixel(x, y) else {
                continue;
            };
            if pixel.r.abs_diff(truth.r) <= 16
                && pixel.g.abs_diff(truth.g) <= 16
                && pixel.b.abs_diff(truth.b) <= 16
            {
                total += 1;
                if let Some(model) = model
                    && x >= model.x
                    && x < model.x + model.width
                    && y >= model.y
                    && y < model.y + model.height
                {
                    inside += 1;
                }
            }
        }
    }
    if total == 0 {
        None
    } else {
        Some(inside as f64 / total as f64)
    }
}

fn recall_drops(ratios: &[RatioResult]) -> Vec<RecallDrop> {
    let baseline = ratios
        .iter()
        .find(|result| result.ratio == 1.5)
        .expect("the 1.5 baseline is always present");
    let baseline_recall: BTreeMap<(&str, usize), f64> = baseline
        .per_line
        .iter()
        .filter_map(|line| {
            line.recall
                .map(|recall| ((line.image.as_str(), line.line), recall))
        })
        .collect();

    let mut drops = Vec::new();
    for result in ratios {
        if result.ratio == 1.5 {
            continue;
        }
        for line in &result.per_line {
            let key = (line.image.as_str(), line.line);
            let Some(&base) = baseline_recall.get(&key) else {
                continue;
            };
            let Some(recall) = line.recall else {
                continue;
            };
            let drop = base - recall;
            if drop > RECALL_DROP_LIMIT + EPSILON {
                drops.push(RecallDrop {
                    image: line.image.clone(),
                    line: line.line,
                    ratio: result.ratio,
                    baseline: base,
                    recall,
                    drop,
                });
            }
        }
    }
    drops
}

fn select(ratios: &[RatioResult]) -> Selection {
    let baseline = ratios
        .iter()
        .find(|result| result.ratio == 1.5)
        .expect("the 1.5 baseline is always present");
    let baseline_recall: BTreeMap<(&str, usize), f64> = baseline
        .per_line
        .iter()
        .filter_map(|line| {
            line.recall
                .map(|recall| ((line.image.as_str(), line.line), recall))
        })
        .collect();

    let mut acceptable: Vec<&RatioResult> = ratios
        .iter()
        .filter(|result| result.ratio != 1.5)
        .filter(|result| {
            let no_line_drop = result.per_line.iter().all(|line| {
                let key = (line.image.as_str(), line.line);
                match (baseline_recall.get(&key), line.recall) {
                    (Some(&base), Some(recall)) => base - recall <= RECALL_DROP_LIMIT + EPSILON,
                    _ => true,
                }
            });
            let median_ok = match (result.recall_median, baseline.recall_median) {
                (Some(median), Some(base)) => median >= base - MEDIAN_DROP_LIMIT - EPSILON,
                _ => false,
            };
            no_line_drop
                && median_ok
                && result.wrong_high == 0
                && result.high_correct > baseline.high_correct
        })
        .collect();
    acceptable.sort_by(|a, b| {
        b.exact_correct
            .cmp(&a.exact_correct)
            .then_with(|| a.overlap_pairs.cmp(&b.overlap_pairs))
            .then_with(|| b.ratio.total_cmp(&a.ratio))
    });

    let acceptable_ratios: Vec<f64> = acceptable.iter().map(|result| result.ratio).collect();
    match acceptable.first() {
        Some(chosen) => Selection {
            chosen: chosen.ratio,
            acceptable: acceptable_ratios,
            reason: format!(
                "Ratio {:.2} is acceptable and has the most exact-correct lines ({}); \
                 {} overlap pairs, no wrong High, {} correct High against the baseline's {}",
                chosen.ratio,
                chosen.exact_correct,
                chosen.overlap_pairs,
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
pub fn print(evaluation: &RecallEvaluation) {
    println!(
        "\nunclip-recall experiment: {} lines",
        evaluation.ratios.first().map_or(0, |result| result.lines)
    );
    println!(
        "| Ratio | Overlap | Tightness | High | High-correct | Wrong High | Low | None | Exact-correct | Median recall |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for result in &evaluation.ratios {
        println!(
            "| {:.2} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            result.ratio,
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
            result.recall_median.map_or_else(
                || "n/a".to_string(),
                |value| format!("{value:.3} ({})", result.recall_lines)
            )
        );
    }
    println!("\nchosen ratio: {:.2}", evaluation.selection.chosen);
    println!("{}", evaluation.selection.reason);
    if !evaluation.drops.is_empty() {
        println!("\nlines whose recall drops by more than 0.05:");
        for drop in &evaluation.drops {
            println!(
                "  {} line {} at {:.2}: {:.3} -> {:.3} (drop {:.3})",
                drop.image, drop.line, drop.ratio, drop.baseline, drop.recall, drop.drop
            );
        }
    }
}

/// Build the markdown result section appended to `docs/DETECTOR-EVAL.md`.
#[must_use]
pub fn markdown(evaluation: &RecallEvaluation) -> String {
    let mut text = String::new();
    text.push_str("### Result (2026-12-11)\n\n");
    text.push_str(&format!(
        "The pre-registered rule chose ratio **{:.2}**. {}\n\n",
        evaluation.selection.chosen, evaluation.selection.reason
    ));

    text.push_str(
        "| Ratio | Overlap pairs | Tightness median | High | High-correct | Wrong High | Low | None | Exact-correct | Median recall |\n",
    );
    text.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for result in &evaluation.ratios {
        text.push_str(&format!(
            "| {:.2} | {} | {} | {} | {} | {} | {} | {} | {} / {} | {} |\n",
            result.ratio,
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
            result.lines,
            result.recall_median.map_or_else(
                || "n/a".to_string(),
                |value| format!("{value:.3} ({})", result.recall_lines)
            )
        ));
    }
    text.push_str(
        "\nTightness is the median over the labels with a model box; the count is \
         shown in brackets. Recall is the median over the lines matched at 1.5, \
         with the count in brackets; detection misses at 1.5 are excluded.\n\n",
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
        let worst_drop = result
            .per_line
            .iter()
            .filter_map(|line| {
                let base = baseline
                    .per_line
                    .iter()
                    .find(|other| other.image == line.image && other.line == line.line)?
                    .recall?;
                let recall = line.recall?;
                Some(base - recall)
            })
            .fold(0.0_f64, f64::max);
        if worst_drop > RECALL_DROP_LIMIT + EPSILON {
            failures.push(format!(
                "a line recall drops by {worst_drop:.3} against the 0.05 limit"
            ));
        }
        if let (Some(median), Some(base)) = (result.recall_median, baseline.recall_median)
            && median < base - MEDIAN_DROP_LIMIT - EPSILON
        {
            failures.push(format!(
                "median recall is {median:.3} against the baseline's {base:.3}"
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
    text.push_str("| Image | Line | Ratio | Truth | Method C | Recall | Correct |\n");
    text.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
    for line in &baseline.per_line {
        push_line_row(&mut text, baseline.ratio, line);
    }
    if chosen.ratio != baseline.ratio {
        for line in &chosen.per_line {
            push_line_row(&mut text, chosen.ratio, line);
        }
    }

    text.push_str("\n#### Lines whose recall drops by more than 0.05\n\n");
    if evaluation.drops.is_empty() {
        text.push_str("None.\n");
    } else {
        text.push_str("| Image | Line | Ratio | Recall at 1.5 | Recall | Drop |\n");
        text.push_str("| --- | --- | --- | --- | --- | --- |\n");
        for drop in &evaluation.drops {
            text.push_str(&format!(
                "| `{}` | {} | {:.2} | {:.3} | {:.3} | {:.3} |\n",
                drop.image, drop.line, drop.ratio, drop.baseline, drop.recall, drop.drop
            ));
        }
    }
    text
}

fn push_line_row(text: &mut String, ratio: f64, line: &LineResult) {
    text.push_str(&format!(
        "| `{}` | {} | {:.2} | `{}` | `{}` ({}) | {} | {} |\n",
        line.image,
        line.line,
        ratio,
        line.truth,
        line.method_c,
        line.confidence,
        line.recall
            .map_or_else(|| "n/a".to_string(), |value| format!("{value:.3}")),
        if line.correct { "yes" } else { "no" }
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(
        ratio: f64,
        wrong_high: usize,
        high_correct: usize,
        exact_correct: usize,
    ) -> RatioResult {
        RatioResult {
            ratio,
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
            recall_median: Some(0.9),
            recall_lines: 36,
            per_line: Vec::new(),
        }
    }

    fn line(image: &str, line: usize, recall: Option<f64>) -> LineResult {
        LineResult {
            image: image.to_string(),
            line,
            truth: "#000000".to_string(),
            matched: "full".to_string(),
            recall,
            method_c: "none".to_string(),
            confidence: "none".to_string(),
            correct: false,
        }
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

    #[test]
    fn recall_is_the_fraction_of_text_pixels_inside_the_box() {
        // 4x1 frame: two text pixels, one inside the model box.
        let buffer = [
            0, 0, 0, 255, 0, 0, 0, 255, 200, 200, 200, 255, 200, 200, 200, 255,
        ];
        let frame = Frame::new(4, 1, &buffer, 0.0).expect("valid frame");
        let label = AreaBox {
            x: 0,
            y: 0,
            width: 4,
            height: 1,
        };
        let model = AreaBox {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        let recall = text_pixel_recall(&frame, label, Rgb8::BLACK, Some(model));
        assert_eq!(recall, Some(0.5));
    }

    #[test]
    fn recall_is_none_when_the_label_has_no_text_pixel() {
        let buffer = [255, 255, 255, 255];
        let frame = Frame::new(1, 1, &buffer, 0.0).expect("valid frame");
        let label = AreaBox {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        assert_eq!(text_pixel_recall(&frame, label, Rgb8::BLACK, None), None);
    }

    #[test]
    fn selection_keeps_the_baseline_when_a_line_drops_too_far() {
        let mut baseline = result(1.5, 0, 25, 32);
        baseline.per_line = vec![line("a.jpg", 1, Some(0.9))];
        let mut lower = result(1.2, 0, 29, 34);
        lower.per_line = vec![line("a.jpg", 1, Some(0.8))];
        let selection = select(&[baseline, lower]);
        assert_eq!(selection.chosen, 1.5);
        assert!(selection.acceptable.is_empty());
    }

    #[test]
    fn selection_takes_the_most_exact_correct_then_fewer_overlaps() {
        let mut baseline = result(1.5, 0, 25, 32);
        baseline.per_line = vec![line("a.jpg", 1, Some(0.9))];
        let mut one = result(1.2, 0, 29, 34);
        one.per_line = vec![line("a.jpg", 1, Some(0.9))];
        one.overlap_pairs = 2;
        let mut tight = result(1.0, 0, 30, 34);
        tight.per_line = vec![line("a.jpg", 1, Some(0.9))];
        tight.overlap_pairs = 1;
        let selection = select(&[baseline, one, tight]);
        assert_eq!(selection.chosen, 1.0);
        assert_eq!(selection.acceptable, vec![1.0, 1.2]);
    }

    #[test]
    fn selection_rejects_a_wrong_high() {
        let mut baseline = result(1.5, 0, 25, 32);
        baseline.per_line = vec![line("a.jpg", 1, Some(0.9))];
        let mut tight = result(0.84, 1, 32, 34);
        tight.per_line = vec![line("a.jpg", 1, Some(0.9))];
        let selection = select(&[baseline, tight]);
        assert_eq!(selection.chosen, 1.5);
    }
}
