//! Extra measurements for the detector evaluation report.
//!
//! These are still development tooling. They answer the questions the first
//! evaluation left open: which DBNet thresholds to use, why
//! `photo-contrast-1.jpg` fails, how box padding changes the metrics, and what
//! the unlabelled detections on `scene_text` images are.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use detector_eval_corpus::{BoxRect, CorpusImage, Kind, decode_rgb};
use serde::Serialize;

use crate::candidates::paddle::{
    self, CHOSEN_THRESHOLDS, Options, PADDLEOCR_DEFAULT_THRESHOLDS, SLICE_5C2_1_THRESHOLDS,
    Thresholds,
};
use crate::candidates::{CandidateOutput, EvalPaths, ProbMap};
use crate::refine;
use crate::score::{self, Aggregate, ImageScore};

/// The image the diagnosis section looks at.
const DIAGNOSIS_IMAGE: &str = "photo-contrast-1.jpg";

/// One image's score for a grouped aggregate.
#[derive(Debug, Clone, Copy)]
struct Scored {
    kind: Kind,
    scene_text: bool,
    score: ImageScore,
    time_ms: Option<f64>,
}

fn score_output(images: &[CorpusImage], output: &CandidateOutput) -> Vec<(String, Scored)> {
    images
        .iter()
        .map(|image| {
            let boxes = output
                .detections
                .get(&image.name)
                .cloned()
                .unwrap_or_default();
            let score = score::score_image(&image.labels, &boxes, image.scene_text);
            let time_ms = output.times_ms.get(&image.name).copied();
            (
                image.name.clone(),
                Scored {
                    kind: image.kind,
                    scene_text: image.scene_text,
                    score,
                    time_ms,
                },
            )
        })
        .collect()
}

fn aggregate_scored(scored: &[Scored], kind: Option<Kind>) -> Aggregate {
    let selected: Vec<&Scored> = scored
        .iter()
        .filter(|item| kind.is_none_or(|wanted| item.kind == wanted))
        .collect();
    let scores: Vec<ImageScore> = selected.iter().map(|item| item.score).collect();
    let times: Vec<f64> = selected.iter().filter_map(|item| item.time_ms).collect();
    score::aggregate(&scores, &times)
}

// ---------------------------------------------------------------------------
// Threshold comparison
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ThresholdRow {
    pub candidate: String,
    pub setting: String,
    pub image: String,
    pub kind: String,
    pub scene_text: bool,
    pub score: ImageScore,
    pub time_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThresholdSummary {
    pub candidate: String,
    pub setting: String,
    pub real: Aggregate,
    pub synthetic: Aggregate,
    pub all: Aggregate,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThresholdComparison {
    pub available: bool,
    pub error: Option<String>,
    pub rows: Vec<ThresholdRow>,
    pub summaries: Vec<ThresholdSummary>,
    pub chosen: String,
    pub reason: String,
}

/// Run both paddle models under the current settings and the PaddleOCR
/// reference defaults over every image.
pub fn threshold_comparison(images: &[CorpusImage], paths: &EvalPaths) -> ThresholdComparison {
    let candidates = [
        ("paddle-tiny", "paddle-tiny-det.onnx"),
        ("paddle-small", "paddle-small-det.onnx"),
    ];
    let settings = [
        ("Slice 5c.2-1 (0.2 / 0.4 / 1.4)", SLICE_5C2_1_THRESHOLDS),
        (
            "PaddleOCR defaults (0.3 / 0.6 / 1.5)",
            PADDLEOCR_DEFAULT_THRESHOLDS,
        ),
    ];

    let mut rows = Vec::new();
    let mut summaries = Vec::new();
    let mut errors = Vec::new();
    let mut per_candidate: BTreeMap<String, Vec<ThresholdSummary>> = BTreeMap::new();

    for (candidate, file) in candidates {
        let model = paths.models_dir.join(file);
        for (label, thresholds) in settings {
            let slug = slugify(label);
            let input_dir = paths
                .output_dir
                .join("experiments/thresholds")
                .join(format!("{candidate}-{slug}"));
            let out_path = paths
                .output_dir
                .join("experiments/thresholds")
                .join(format!("{candidate}-{slug}.json"));
            let options = Options {
                cap: paddle::LONG_SIDE_CAP,
                thresholds,
                prob_dir: None,
                prob_raw_dir: None,
            };
            match paddle::run_with(
                images, &model, candidate, paths, &options, &input_dir, &out_path,
            ) {
                Ok(output) => {
                    let scored = score_output(images, &output);
                    for (name, item) in &scored {
                        rows.push(ThresholdRow {
                            candidate: candidate.to_string(),
                            setting: label.to_string(),
                            image: name.clone(),
                            kind: item.kind.label().to_string(),
                            scene_text: item.scene_text,
                            score: item.score,
                            time_ms: item.time_ms,
                        });
                    }
                    let values: Vec<Scored> = scored.iter().map(|(_, item)| *item).collect();
                    let summary = ThresholdSummary {
                        candidate: candidate.to_string(),
                        setting: label.to_string(),
                        real: aggregate_scored(&values, Some(Kind::Real)),
                        synthetic: aggregate_scored(&values, Some(Kind::Synthetic)),
                        all: aggregate_scored(&values, None),
                    };
                    summaries.push(summary.clone());
                    per_candidate
                        .entry(candidate.to_string())
                        .or_default()
                        .push(summary);
                }
                Err(error) => errors.push(format!("{candidate} / {label}: {error:#}")),
            }
        }
    }

    let (chosen, reason) = choose_setting(&per_candidate);
    ThresholdComparison {
        available: errors.is_empty() && !summaries.is_empty(),
        error: if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        },
        rows,
        summaries,
        chosen,
        reason,
    }
}

/// Decide between the two settings without looking at the real corpus alone.
///
/// The defaults are chosen only when they do not lose real or synthetic
/// recall@0.5, do not lose more than 0.01 real precision, and gain on the sum
/// of real recall, synthetic recall and real coverage. Otherwise the current
/// settings stay. Both candidates must agree before the shared setting moves.
fn choose_setting(per_candidate: &BTreeMap<String, Vec<ThresholdSummary>>) -> (String, String) {
    let mut decisions = Vec::new();
    let mut both_prefer_defaults = true;
    for (candidate, summaries) in per_candidate {
        if summaries.len() != 2 {
            both_prefer_defaults = false;
            continue;
        }
        let current = &summaries[0];
        let defaults = &summaries[1];
        let real_gain = defaults.real.recall_50 - current.real.recall_50;
        let synthetic_gain = defaults.synthetic.recall_50 - current.synthetic.recall_50;
        let coverage_gain = defaults.real.coverage_recall - current.real.coverage_recall;
        let precision_gain = defaults.real.precision_30 - current.real.precision_30;
        let prefer_defaults = real_gain >= 0.0
            && synthetic_gain >= 0.0
            && precision_gain >= -0.01
            && (real_gain + synthetic_gain + coverage_gain) > 0.0;
        both_prefer_defaults &= prefer_defaults;
        decisions.push(format!(
            "{candidate}: {} (real r@0.5 {real_gain:+.2}, synthetic r@0.5 {synthetic_gain:+.2}, \
             coverage {coverage_gain:+.2}, precision {precision_gain:+.2})",
            if prefer_defaults {
                "PaddleOCR defaults"
            } else {
                "Slice 5c.2-1 settings"
            }
        ));
    }

    if decisions.is_empty() {
        return ("unavailable".to_string(), "no paddle model ran".to_string());
    }

    let chosen = if both_prefer_defaults {
        "PaddleOCR defaults (0.3 / 0.6 / 1.5)"
    } else {
        "Slice 5c.2-1 settings (0.2 / 0.4 / 1.4)"
    };
    let reason = format!(
        "Chosen from both real and synthetic images. {}.",
        decisions.join("; ")
    );
    (chosen.to_string(), reason)
}

// ---------------------------------------------------------------------------
// photo-contrast-1 diagnosis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosisRow {
    pub candidate: String,
    pub condition: String,
    pub score: ImageScore,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProbImage {
    pub candidate: String,
    /// Path relative to the report's `index.html`.
    pub png: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Diagnosis {
    pub available: bool,
    pub error: Option<String>,
    pub image: String,
    pub rows: Vec<DiagnosisRow>,
    pub prob_images: Vec<ProbImage>,
    pub conclusion: String,
}

/// Test the 960 px cap, a 640 + 960 merge, and lower pixel thresholds on
/// `photo-contrast-1.jpg`, and dump the raw probability maps.
pub fn diagnosis(images: &[CorpusImage], paths: &EvalPaths) -> Diagnosis {
    let Some(image) = images.iter().find(|image| image.name == DIAGNOSIS_IMAGE) else {
        return Diagnosis {
            available: false,
            error: Some(format!("{DIAGNOSIS_IMAGE} is not in the corpus")),
            image: DIAGNOSIS_IMAGE.to_string(),
            rows: Vec::new(),
            prob_images: Vec::new(),
            conclusion: String::new(),
        };
    };
    let single = std::slice::from_ref(image);
    let candidates = [
        ("paddle-tiny", "paddle-tiny-det.onnx"),
        ("paddle-small", "paddle-small-det.onnx"),
    ];

    let experiments = paths.output_dir.join("experiments");
    let prob_dir = experiments.join("prob");
    if let Err(error) = std::fs::create_dir_all(&prob_dir) {
        return Diagnosis {
            available: false,
            error: Some(format!("creating {}: {error}", prob_dir.display())),
            image: DIAGNOSIS_IMAGE.to_string(),
            rows: Vec::new(),
            prob_images: Vec::new(),
            conclusion: String::new(),
        };
    }

    let mut rows = Vec::new();
    let mut prob_images = Vec::new();
    let mut errors = Vec::new();

    for (candidate, file) in candidates {
        let model = paths.models_dir.join(file);
        let mut by_cap: BTreeMap<u32, CandidateOutput> = BTreeMap::new();

        for cap in [640u32, 960, 1280] {
            let input_dir = experiments
                .join("diagnosis")
                .join(format!("{candidate}-cap{cap}"));
            let out_path = experiments
                .join("diagnosis")
                .join(format!("{candidate}-cap{cap}.json"));
            let options = Options {
                cap,
                thresholds: CHOSEN_THRESHOLDS,
                prob_dir: if cap == 960 {
                    Some(prob_dir.clone())
                } else {
                    None
                },
                prob_raw_dir: None,
            };
            match paddle::run_with(
                single, &model, candidate, paths, &options, &input_dir, &out_path,
            ) {
                Ok(output) => {
                    let boxes = output
                        .detections
                        .get(&image.name)
                        .cloned()
                        .unwrap_or_default();
                    rows.push(DiagnosisRow {
                        candidate: candidate.to_string(),
                        condition: format!("cap {cap} px"),
                        score: score::score_image(&image.labels, &boxes, image.scene_text),
                    });
                    if cap == 960 {
                        match output.prob_maps.get(&image.name) {
                            Some(prob) => {
                                let file_name = format!(
                                    "{candidate}-{}.png",
                                    DIAGNOSIS_IMAGE.replace('.', "-")
                                );
                                let png = prob_dir.join(&file_name);
                                match write_prob_png(prob, &png) {
                                    Ok(()) => prob_images.push(ProbImage {
                                        candidate: candidate.to_string(),
                                        png: format!("experiments/prob/{file_name}"),
                                        width: prob.width,
                                        height: prob.height,
                                    }),
                                    Err(error) => errors
                                        .push(format!("{candidate} probability map: {error:#}")),
                                }
                            }
                            None => {
                                errors.push(format!("{candidate} did not return a probability map"))
                            }
                        }
                    }
                    by_cap.insert(cap, output);
                }
                Err(error) => errors.push(format!("{candidate} cap {cap}: {error:#}")),
            }
        }

        if let (Some(low), Some(mid)) = (by_cap.get(&640), by_cap.get(&960)) {
            let mut boxes = low.detections.get(&image.name).cloned().unwrap_or_default();
            boxes.extend(mid.detections.get(&image.name).cloned().unwrap_or_default());
            let merged = merge_line_boxes(&boxes);
            rows.push(DiagnosisRow {
                candidate: candidate.to_string(),
                condition: "merge 640 + 960".to_string(),
                score: score::score_image(&image.labels, &merged, image.scene_text),
            });
        }

        // 640 and 1280 each recovered a different line in the first pass, so
        // test that pair as well as all three scales together.
        if let (Some(low), Some(high)) = (by_cap.get(&640), by_cap.get(&1280)) {
            let mut boxes = low.detections.get(&image.name).cloned().unwrap_or_default();
            boxes.extend(
                high.detections
                    .get(&image.name)
                    .cloned()
                    .unwrap_or_default(),
            );
            let merged = merge_line_boxes(&boxes);
            rows.push(DiagnosisRow {
                candidate: candidate.to_string(),
                condition: "merge 640 + 1280".to_string(),
                score: score::score_image(&image.labels, &merged, image.scene_text),
            });
        }

        if by_cap.len() == 3 {
            let mut boxes = Vec::new();
            for output in by_cap.values() {
                boxes.extend(
                    output
                        .detections
                        .get(&image.name)
                        .cloned()
                        .unwrap_or_default(),
                );
            }
            let merged = merge_line_boxes(&boxes);
            rows.push(DiagnosisRow {
                candidate: candidate.to_string(),
                condition: "merge 640 + 960 + 1280".to_string(),
                score: score::score_image(&image.labels, &merged, image.scene_text),
            });
        }

        for thresh in [0.10f64, 0.05] {
            let thresholds = Thresholds {
                thresh,
                ..CHOSEN_THRESHOLDS
            };
            let input_dir = experiments
                .join("diagnosis")
                .join(format!("{candidate}-thresh{thresh:.2}"));
            let out_path = experiments
                .join("diagnosis")
                .join(format!("{candidate}-thresh{thresh:.2}.json"));
            let options = Options {
                cap: paddle::LONG_SIDE_CAP,
                thresholds,
                prob_dir: None,
                prob_raw_dir: None,
            };
            match paddle::run_with(
                single, &model, candidate, paths, &options, &input_dir, &out_path,
            ) {
                Ok(output) => {
                    let boxes = output
                        .detections
                        .get(&image.name)
                        .cloned()
                        .unwrap_or_default();
                    rows.push(DiagnosisRow {
                        candidate: candidate.to_string(),
                        condition: format!("cap 960 px, THRESH {thresh:.2}"),
                        score: score::score_image(&image.labels, &boxes, image.scene_text),
                    });
                }
                Err(error) => {
                    errors.push(format!("{candidate} THRESH {thresh:.2}: {error:#}"));
                }
            }
        }
    }

    let conclusion = diagnosis_conclusion(&rows);
    Diagnosis {
        available: errors.is_empty() && !rows.is_empty(),
        error: if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        },
        image: DIAGNOSIS_IMAGE.to_string(),
        rows,
        prob_images,
        conclusion,
    }
}

fn diagnosis_conclusion(rows: &[DiagnosisRow]) -> String {
    let mut parts = Vec::new();
    for candidate in ["paddle-tiny", "paddle-small"] {
        let find = |condition: &str| {
            rows.iter()
                .find(|row| row.candidate == candidate && row.condition == condition)
                .map(|row| row.score)
        };
        if let Some(base) = find("cap 960 px") {
            let mut sentence = format!(
                "{candidate} at 960 px: recall@0.5 {:.2}, recall@0.3 {:.2}, coverage {:.2}",
                base.recall_50, base.recall_30, base.coverage_recall
            );
            if let Some(merged) = find("merge 640 + 960") {
                sentence.push_str(&format!(
                    "; merging 640 + 960 gives recall@0.5 {:.2}, coverage {:.2}",
                    merged.recall_50, merged.coverage_recall
                ));
            }
            if let Some(merged) = find("merge 640 + 1280") {
                sentence.push_str(&format!(
                    "; merging 640 + 1280 gives recall@0.5 {:.2}, coverage {:.2}",
                    merged.recall_50, merged.coverage_recall
                ));
            }
            if let Some(merged) = find("merge 640 + 960 + 1280") {
                sentence.push_str(&format!(
                    "; merging all three scales gives recall@0.5 {:.2}, coverage {:.2}",
                    merged.recall_50, merged.coverage_recall
                ));
            }
            if let Some(low) = find("cap 960 px, THRESH 0.10") {
                sentence.push_str(&format!(
                    "; THRESH 0.10 gives recall@0.5 {:.2}, coverage {:.2}",
                    low.recall_50, low.coverage_recall
                ));
            }
            parts.push(sentence);
        }
    }
    parts.join(". ")
}

// ---------------------------------------------------------------------------
// Box padding
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PaddingRow {
    pub candidate: String,
    pub padding_percent: u32,
    pub real: Aggregate,
    pub synthetic: Aggregate,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaddingComparison {
    pub rows: Vec<PaddingRow>,
    /// The smallest padding, per candidate, with real coverage >= 0.90 and no
    /// loss of real precision@0.3 against 0 percent.
    pub smallest: BTreeMap<String, Option<u32>>,
    pub note: String,
}

/// Measure coverage, recall@0.5 and precision@0.3 after padding every detected
/// box by a fraction of its own height.
pub fn padding(
    outputs: &BTreeMap<String, CandidateOutput>,
    images: &[CorpusImage],
) -> PaddingComparison {
    let mut rows = Vec::new();
    let mut smallest = BTreeMap::new();

    for (candidate, output) in outputs {
        let mut baseline_precision = None;
        let mut first_acceptable = None;
        for padding_percent in [0u32, 10, 20, 30] {
            let fraction = f64::from(padding_percent) / 100.0;
            let scored: Vec<Scored> = images
                .iter()
                .map(|image| {
                    let boxes = output
                        .detections
                        .get(&image.name)
                        .cloned()
                        .unwrap_or_default();
                    let padded = score::pad_boxes(&boxes, fraction);
                    Scored {
                        kind: image.kind,
                        scene_text: image.scene_text,
                        score: score::score_image(&image.labels, &padded, image.scene_text),
                        time_ms: output.times_ms.get(&image.name).copied(),
                    }
                })
                .collect();
            let real = aggregate_scored(&scored, Some(Kind::Real));
            if padding_percent == 0 {
                baseline_precision = Some(real.precision_30);
            }
            if first_acceptable.is_none()
                && real.coverage_recall >= 0.9
                && baseline_precision.is_some_and(|baseline| real.precision_30 + 1e-9 >= baseline)
            {
                first_acceptable = Some(padding_percent);
            }
            rows.push(PaddingRow {
                candidate: candidate.clone(),
                padding_percent,
                real,
                synthetic: aggregate_scored(&scored, Some(Kind::Synthetic)),
            });
        }
        smallest.insert(candidate.clone(), first_acceptable);
    }

    PaddingComparison {
        rows,
        smallest,
        note: "Padding moves every edge outward by the stated percentage of the detected line \
               height. The smallest padding is the first value with real coverage >= 0.90 and \
               real precision@0.3 no lower than at 0 percent."
            .to_string(),
    }
}

// ---------------------------------------------------------------------------
// Unlabelled detections
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct UnlabelledImage {
    pub image: String,
    pub candidate: String,
    pub boxes: Vec<BoxRect>,
    pub precision_with: f64,
    pub precision_without: f64,
}

/// For each `scene_text` image, list every detection that reaches no label.
pub fn unlabelled(
    outputs: &BTreeMap<String, CandidateOutput>,
    images: &[CorpusImage],
) -> Vec<UnlabelledImage> {
    let mut report = Vec::new();
    for image in images.iter().filter(|image| image.scene_text) {
        for (candidate, output) in outputs {
            let boxes = output
                .detections
                .get(&image.name)
                .cloned()
                .unwrap_or_default();
            let unmatched: Vec<BoxRect> = boxes
                .iter()
                .copied()
                .filter(|box_rect| {
                    image
                        .labels
                        .iter()
                        .all(|label| score::iou(box_rect, label) < 0.3)
                })
                .collect();
            let score = score::score_image(&image.labels, &boxes, image.scene_text);
            report.push(UnlabelledImage {
                image: image.name.clone(),
                candidate: candidate.clone(),
                boxes: unmatched,
                precision_with: score.precision_30,
                precision_without: score.precision_30_labelled,
            });
        }
    }
    report
}

// ---------------------------------------------------------------------------
// Large-text refinement
// ---------------------------------------------------------------------------

/// The real images used to write and test the refinement.
const SEEN_REAL: [&str; 3] = [
    "photo-contrast-1.jpg",
    "photo-contrast-small.jpg",
    "photo-contrast-outline.jpg",
];

/// The four `large` images held out from the refinement work.
const HELD_OUT_REAL: [&str; 4] = [
    "photo-contrast-4.jpg",
    "photo-contrast-5.jpg",
    "photo-contrast-6.jpg",
    "photo-contrast-7.jpg",
];

#[derive(Debug, Clone, Serialize)]
pub struct RefinementRow {
    pub image: String,
    pub kind: String,
    pub split: String,
    pub before_iou: f64,
    pub after_iou: f64,
    pub before: ImageScore,
    pub after: ImageScore,
    pub boxes_before: Vec<BoxRect>,
    pub boxes_after: Vec<BoxRect>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RefinementSummary {
    pub split: String,
    pub images: usize,
    pub before_iou: f64,
    pub after_iou: f64,
    pub before: Aggregate,
    pub after: Aggregate,
}

#[derive(Debug, Clone, Serialize)]
pub struct Refinement {
    pub available: bool,
    pub error: Option<String>,
    pub rows: Vec<RefinementRow>,
    pub summaries: Vec<RefinementSummary>,
    pub note: String,
}

/// Refine `paddle-tiny`'s boxes with the fixed large-text method.
///
/// The method and its constants are documented in `docs/DETECTOR-EVAL.md`
/// (Slice 5c.2-1c) and were fixed before this ran.
pub fn refinement(
    outputs: &BTreeMap<String, CandidateOutput>,
    images: &[CorpusImage],
) -> Refinement {
    let note = "Each paddle-tiny box is a seed. The method and its constants are fixed in \
                docs/DETECTOR-EVAL.md (Slice 5c.2-1c) and were not tuned against the corpus. \
                Mean IoU is the mean over labels of the best IoU with any detection."
        .to_string();
    let Some(output) = outputs.get("paddle-tiny") else {
        return Refinement {
            available: false,
            error: Some("paddle-tiny did not run".to_string()),
            rows: Vec::new(),
            summaries: Vec::new(),
            note,
        };
    };

    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for image in images {
        let boxes = output
            .detections
            .get(&image.name)
            .cloned()
            .unwrap_or_default();
        let rgb = match decode_rgb(&image.path) {
            Ok(rgb) => rgb,
            Err(error) => {
                errors.push(format!("{}: {error:#}", image.name));
                continue;
            }
        };
        let refined = refine::refine_boxes(rgb.as_raw(), image.width, image.height, &boxes);
        rows.push(RefinementRow {
            image: image.name.clone(),
            kind: image.kind.label().to_string(),
            split: split_for(image).to_string(),
            before_iou: score::mean_label_iou(&image.labels, &boxes),
            after_iou: score::mean_label_iou(&image.labels, &refined),
            before: score::score_image(&image.labels, &boxes, image.scene_text),
            after: score::score_image(&image.labels, &refined, image.scene_text),
            boxes_before: boxes,
            boxes_after: refined,
        });
    }

    let seen_real: Vec<&RefinementRow> = rows
        .iter()
        .filter(|row| row.kind == "real" && row.split == "seen")
        .collect();
    let seen_synthetic: Vec<&RefinementRow> =
        rows.iter().filter(|row| row.kind == "synthetic").collect();
    let held_out: Vec<&RefinementRow> = rows.iter().filter(|row| row.split == "held-out").collect();
    let all_real: Vec<&RefinementRow> = rows.iter().filter(|row| row.kind == "real").collect();
    let other_real: Vec<&RefinementRow> = rows
        .iter()
        .filter(|row| row.kind == "real" && row.split == "other")
        .collect();
    let mut summaries = Vec::new();
    for (label, selected) in [
        ("seen real", seen_real),
        ("seen synthetic", seen_synthetic),
        ("held-out", held_out),
        ("all real", all_real),
        ("other real", other_real),
    ] {
        if let Some(summary) = summarise_refinement(&selected, label) {
            summaries.push(summary);
        }
    }

    Refinement {
        available: errors.is_empty() && !rows.is_empty(),
        error: if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        },
        rows,
        summaries,
        note,
    }
}

fn split_for(image: &CorpusImage) -> &'static str {
    if image.kind == Kind::Synthetic {
        return "seen";
    }
    if SEEN_REAL.contains(&image.name.as_str()) {
        return "seen";
    }
    if HELD_OUT_REAL.contains(&image.name.as_str()) {
        return "held-out";
    }
    "other"
}

fn summarise_refinement(rows: &[&RefinementRow], label: &str) -> Option<RefinementSummary> {
    if rows.is_empty() {
        return None;
    }
    let before_scores: Vec<ImageScore> = rows.iter().map(|row| row.before).collect();
    let after_scores: Vec<ImageScore> = rows.iter().map(|row| row.after).collect();
    let count = rows.len() as f64;
    Some(RefinementSummary {
        split: label.to_string(),
        images: rows.len(),
        before_iou: rows.iter().map(|row| row.before_iou).sum::<f64>() / count,
        after_iou: rows.iter().map(|row| row.after_iou).sum::<f64>() / count,
        before: score::aggregate(&before_scores, &[]),
        after: score::aggregate(&after_scores, &[]),
    })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn write_prob_png(prob: &ProbMap, destination: &Path) -> Result<()> {
    let bytes =
        std::fs::read(&prob.path).with_context(|| format!("reading {}", prob.path.display()))?;
    let expected = prob.width as usize * prob.height as usize;
    ensure!(
        bytes.len() == expected,
        "probability map {} has {} bytes, expected {}",
        prob.path.display(),
        bytes.len(),
        expected
    );
    let image = image::GrayImage::from_raw(prob.width, prob.height, bytes)
        .context("building the probability map image")?;
    image
        .save(destination)
        .with_context(|| format!("writing {}", destination.display()))?;
    Ok(())
}

/// Merge boxes that sit on the same line, mirroring the Node post-process.
fn merge_line_boxes(boxes: &[BoxRect]) -> Vec<BoxRect> {
    let mut groups: Vec<BoxRect> = Vec::new();
    for &candidate in boxes {
        let mut merged = false;
        for group in &mut groups {
            let taller = group.height.max(candidate.height);
            let centre_a = group.y + group.height / 2.0;
            let centre_b = candidate.y + candidate.height / 2.0;
            let vertical_gap = (centre_a - centre_b).abs();
            let horizontal_gap = if candidate.x > group.right() {
                candidate.x - group.right()
            } else if group.x > candidate.right() {
                group.x - candidate.right()
            } else {
                0.0
            };
            if vertical_gap <= taller / 2.0 && horizontal_gap <= taller * 1.5 {
                let x0 = group.x.min(candidate.x);
                let y0 = group.y.min(candidate.y);
                let x1 = group.right().max(candidate.right());
                let y1 = group.bottom().max(candidate.bottom());
                *group = BoxRect::new(x0, y0, x1 - x0, y1 - y0, group.score.max(candidate.score));
                merged = true;
                break;
            }
        }
        if !merged {
            groups.push(candidate);
        }
    }
    groups
}

fn slugify(label: &str) -> String {
    label
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}
