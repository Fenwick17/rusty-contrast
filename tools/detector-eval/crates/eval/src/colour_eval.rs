//! Dev-only evaluation of the two text-colour estimators (Slice 5c.2-3a).
//!
//! It reads every `*.areas.json` under `tests/corpus/real/` for the boxes and
//! settings, and `tests/corpus/colours.toml` for the truth fill colour. It uses
//! the labelled boxes (and the model boxes where the evaluation already
//! produces them) and reports coverage, exact-correct rates and the downstream
//! `analyse_flat` effect. Outlined images are reported only under the `outline`
//! group so they do not hide the plain-text result. Nothing here is shipped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use detector_eval_corpus::{BoxRect, decode_rgb};
use framecheck_core::report::AreaBox;
use framecheck_core::{
    DetectorParams, FlatArea, FlatConfig, Frame, Rgb8, analyse_flat, boxes_from_map, hex_colour,
};
use serde::{Deserialize, Serialize};

use crate::candidates::CandidateOutput;
use crate::colour_estimate::{self, Confidence, Estimate, is_correct};
use crate::colour_method_b;
use crate::colour_method_c;
use crate::colour_method_d;
use crate::colour_method_e;

/// The two methods, in report order.
pub const METHODS: [&str; 2] = ["palette-stroke", "two-clusters"];

/// A labelled area with its truth colour.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Label {
    pub(crate) area: AreaBox,
    pub(crate) colour: Rgb8,
    /// The per-line truth fill used by the text-pixel recall metric. It is the
    /// image `fill` unless `colours.toml` gives a `line_fills` entry.
    pub(crate) recall_fill: Rgb8,
}

/// One image and its labels.
#[derive(Debug, Clone)]
pub(crate) struct ImageData {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) width: u32,
    pub(crate) height: u32,
    tags: Vec<String>,
    outlined: bool,
    pub(crate) labels: Vec<Label>,
    settings: Settings,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
struct Settings {
    threshold: Option<f64>,
    text_tolerance: Option<u8>,
    edge_radius: Option<u32>,
    max_failing_pct: Option<f64>,
    max_text_share: Option<f64>,
    region_gap: Option<u32>,
}

impl Settings {
    fn config(self) -> FlatConfig {
        let mut config = FlatConfig::default();
        if let Some(value) = self.threshold {
            config.threshold = value;
        }
        if let Some(value) = self.text_tolerance {
            config.text_tolerance = value;
        }
        if let Some(value) = self.edge_radius {
            config.edge_radius = value;
        }
        if let Some(value) = self.max_failing_pct {
            config.max_failing_pct = value;
        }
        if let Some(value) = self.max_text_share {
            config.max_text_share = value;
        }
        if let Some(value) = self.region_gap {
            config.region_gap = value;
        }
        config
    }
}

#[derive(Debug, Deserialize)]
struct AreasFile {
    schema_version: u32,
    image: AreasImage,
    areas: Vec<Area>,
    #[serde(default)]
    settings: Option<Settings>,
}

#[derive(Debug, Deserialize)]
struct AreasImage {
    name: String,
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct Area {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    image: Vec<ManifestEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    file: String,
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ColoursFile {
    image: Vec<ColourEntry>,
}

#[derive(Debug, Deserialize)]
struct ColourEntry {
    file: String,
    fill: String,
    #[serde(default)]
    line_fills: Option<Vec<String>>,
    #[serde(default)]
    outline: Option<String>,
}

/// One estimate with its downstream comparison.
#[derive(Debug, Clone, Serialize)]
pub struct EstimateRecord {
    pub colour: Option<String>,
    pub confidence: String,
    pub score: f64,
    pub runner_up: f64,
    pub correct: bool,
    pub downstream: Option<DownstreamRecord>,
}

/// The `analyse_flat` comparison for one estimated colour.
#[derive(Debug, Clone, Serialize)]
pub struct DownstreamRecord {
    pub estimated_status: Option<String>,
    pub true_status: Option<String>,
    pub agree: bool,
    pub estimated_median: Option<f64>,
    pub true_median: Option<f64>,
    pub median_difference: Option<f64>,
    pub error: Option<String>,
}

/// One labelled line and both methods' answers.
#[derive(Debug, Clone, Serialize)]
pub struct LineRecord {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub method_a: EstimateRecord,
    pub method_b: EstimateRecord,
}

/// A wrong high-confidence answer, named.
#[derive(Debug, Clone, Serialize)]
pub struct WrongHigh {
    pub image: String,
    pub line: usize,
    pub method: String,
    pub estimate: String,
    pub truth: String,
    pub score: f64,
}

/// Counts for one method over a set of lines.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Counts {
    pub lines: usize,
    pub returned: usize,
    pub correct: usize,
    pub high: usize,
    pub high_correct: usize,
    pub low: usize,
    pub low_correct: usize,
    pub none: usize,
}

impl Counts {
    fn add(&mut self, estimate: &Estimate, truth: Rgb8) {
        self.lines += 1;
        match estimate.colour {
            None => self.none += 1,
            Some(_) => {
                self.returned += 1;
                let correct = is_correct(estimate, truth);
                if correct {
                    self.correct += 1;
                }
                match estimate.confidence {
                    Confidence::High => {
                        self.high += 1;
                        if correct {
                            self.high_correct += 1;
                        }
                    }
                    Confidence::Low => {
                        self.low += 1;
                        if correct {
                            self.low_correct += 1;
                        }
                    }
                    Confidence::None => {}
                }
            }
        }
    }

    #[must_use]
    pub fn coverage(&self) -> f64 {
        ratio(self.returned, self.lines)
    }

    #[must_use]
    pub fn correct_rate(&self) -> f64 {
        ratio(self.correct, self.returned)
    }

    #[must_use]
    pub fn high_rate(&self) -> f64 {
        ratio(self.high_correct, self.high)
    }

    #[must_use]
    pub fn low_rate(&self) -> f64 {
        ratio(self.low_correct, self.low)
    }
}

fn ratio(numerator: usize, denominator: usize) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f64 / denominator as f64
    }
}

/// Downstream agreement counts.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Downstream {
    pub compared: usize,
    pub agree: usize,
    pub signed_difference_sum: f64,
    pub absolute_difference_sum: f64,
    pub max_absolute_difference: f64,
    pub errors: usize,
    pub disagreements: Vec<String>,
}

impl Downstream {
    fn add(&mut self, record: &DownstreamRecord, label: &str) {
        if record.error.is_some() {
            self.errors += 1;
            return;
        }
        self.compared += 1;
        if record.agree {
            self.agree += 1;
        } else {
            self.disagreements.push(label.to_string());
        }
        if let Some(difference) = record.median_difference {
            self.signed_difference_sum += difference;
            self.absolute_difference_sum += difference.abs();
            self.max_absolute_difference = self.max_absolute_difference.max(difference.abs());
        }
    }

    #[must_use]
    pub fn agreement_rate(&self) -> f64 {
        ratio(self.agree, self.compared)
    }

    #[must_use]
    pub fn mean_signed_difference(&self) -> f64 {
        if self.compared == 0 {
            0.0
        } else {
            self.signed_difference_sum / self.compared as f64
        }
    }

    #[must_use]
    pub fn mean_absolute_difference(&self) -> f64 {
        if self.compared == 0 {
            0.0
        } else {
            self.absolute_difference_sum / self.compared as f64
        }
    }
}

/// Per-image result for one method.
#[derive(Debug, Clone, Serialize)]
pub struct ImageResult {
    pub image: String,
    pub tags: Vec<String>,
    pub method: String,
    pub counts: Counts,
    pub downstream: Downstream,
}

/// Per-tag result for one method.
#[derive(Debug, Clone, Serialize)]
pub struct TagResult {
    pub tag: String,
    pub images: usize,
    pub method: String,
    pub counts: Counts,
    pub downstream: Downstream,
}

/// Overall downstream figures for one method.
#[derive(Debug, Clone, Serialize)]
pub struct MethodDownstream {
    pub method: String,
    pub downstream: Downstream,
}

/// How a labelled line matched the model's own box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelMatch {
    /// The best-IoU box overlaps the line with IoU above 0.5.
    Full,
    /// A box overlaps the line, but only part of it (IoU at most 0.5).
    Partial,
    /// No model box overlaps the line.
    Missing,
}

impl ModelMatch {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Partial => "partial",
            Self::Missing => "missing",
        }
    }
}

/// Counts for one method over the model's own boxes.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ModelCounts {
    pub lines: usize,
    pub full: usize,
    pub partial: usize,
    pub missing: usize,
    pub returned: usize,
    pub correct: usize,
    pub high: usize,
    pub high_correct: usize,
    pub low: usize,
    pub low_correct: usize,
    pub none: usize,
}

impl ModelCounts {
    fn add(&mut self, matched: ModelMatch, estimate: Option<&Estimate>, truth: Rgb8) {
        self.lines += 1;
        match matched {
            ModelMatch::Full => self.full += 1,
            ModelMatch::Partial => self.partial += 1,
            ModelMatch::Missing => self.missing += 1,
        }
        let Some(estimate) = estimate else {
            self.none += 1;
            return;
        };
        if estimate.colour.is_none() {
            self.none += 1;
            return;
        }
        self.returned += 1;
        let correct = is_correct(estimate, truth);
        if correct {
            self.correct += 1;
        }
        match estimate.confidence {
            Confidence::High => {
                self.high += 1;
                if correct {
                    self.high_correct += 1;
                }
            }
            Confidence::Low => {
                self.low += 1;
                if correct {
                    self.low_correct += 1;
                }
            }
            Confidence::None => {}
        }
    }

    #[must_use]
    pub fn coverage(&self) -> f64 {
        ratio(self.returned, self.lines)
    }

    #[must_use]
    pub fn correct_rate(&self) -> f64 {
        ratio(self.correct, self.returned)
    }
}

/// One labelled line scored against the model's own box.
#[derive(Debug, Clone, Serialize)]
pub struct ModelLine {
    pub image: String,
    pub line: usize,
    pub method: String,
    pub truth: String,
    pub matched: ModelMatch,
    pub iou: f64,
    pub area: Option<AreaBox>,
    pub estimate: Option<EstimateRecord>,
}

/// Per-image model-box counts for one method.
#[derive(Debug, Clone, Serialize)]
pub struct ModelImage {
    pub image: String,
    pub tags: Vec<String>,
    pub method: String,
    pub counts: ModelCounts,
}

/// All model-box results for one method.
#[derive(Debug, Clone, Serialize)]
pub struct ModelMethod {
    pub method: String,
    pub images: Vec<ModelImage>,
    pub overall: ModelCounts,
    pub lines: Vec<ModelLine>,
}

/// The model-box evaluation, which is the case the app will use.
#[derive(Debug, Clone, Serialize)]
pub struct ModelBoxEvaluation {
    pub note: String,
    pub methods: Vec<ModelMethod>,
}

/// One line in the Method B experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodBLine {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub tags: Vec<String>,
    pub outlined: bool,
    pub matched: ModelMatch,
    pub iou: f64,
    pub area: Option<AreaBox>,
    pub method_a: EstimateRecord,
    pub method_b: MethodBRecord,
    pub method_a_correct: bool,
    pub method_b_correct: bool,
    pub diagnostic: Vec<CandidateDiagnosticRecord>,
}

/// Method B's answer and both variants' evidence.
#[derive(Debug, Clone, Serialize)]
pub struct MethodBRecord {
    pub colour: Option<String>,
    pub confidence: String,
    pub correct: bool,
    pub variants: Vec<VariantRecord>,
}

/// One Method B variant.
#[derive(Debug, Clone, Serialize)]
pub struct VariantRecord {
    pub fraction: f64,
    pub background: String,
    pub candidate: Option<String>,
    pub accepted: bool,
    pub considered: usize,
}

/// One Method A candidate in the diagnostic.
#[derive(Debug, Clone, Serialize)]
pub struct CandidateDiagnosticRecord {
    pub colour: String,
    pub inside_share: f64,
    pub ring_share: f64,
    pub score: f64,
    pub stroke_accepted: bool,
    pub distance_to_truth: f64,
    pub truth_match: bool,
}

/// The pre-registered success rule and its outcome.
#[derive(Debug, Clone, Serialize)]
pub struct MethodBSuccess {
    pub more_high: bool,
    pub no_wrong_high: bool,
    pub keeps_method_a_correct: bool,
    pub passed: bool,
    pub method_a_wrong_high: Vec<WrongHigh>,
    pub method_b_wrong_high: Vec<WrongHigh>,
    pub lost_correct: Vec<String>,
}

/// The whole Method B experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodBEvaluation {
    pub note: String,
    pub lines: Vec<MethodBLine>,
    pub method_a: ModelCounts,
    pub method_b: ModelCounts,
    pub success: MethodBSuccess,
}

/// One line in the Method C experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodCLine {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub tags: Vec<String>,
    pub outlined: bool,
    pub matched: ModelMatch,
    pub iou: f64,
    pub area: Option<AreaBox>,
    pub method_a: EstimateRecord,
    pub method_c: EstimateRecord,
    pub method_a_correct: bool,
    pub method_c_correct: bool,
    pub ring_median: String,
    pub candidates: Vec<CandidateRemovalRecord>,
}

/// One Method A candidate and Method C's removal decision.
#[derive(Debug, Clone, Serialize)]
pub struct CandidateRemovalRecord {
    pub colour: String,
    pub score: f64,
    pub background_like: bool,
    pub blend: bool,
}

/// The pre-registered Method C success rule and its outcome.
#[derive(Debug, Clone, Serialize)]
pub struct MethodCSuccess {
    pub no_wrong_high: bool,
    pub keeps_method_a_high: bool,
    pub more_correct_high: bool,
    pub passed: bool,
    pub method_a_high_correct: usize,
    pub method_c_high_correct: usize,
    pub method_a_wrong_high: Vec<WrongHigh>,
    pub method_c_wrong_high: Vec<WrongHigh>,
    pub lost_high: Vec<String>,
}

/// The whole Method C experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodCEvaluation {
    pub note: String,
    pub lines: Vec<MethodCLine>,
    pub method_a: ModelCounts,
    pub method_c: ModelCounts,
    pub success: MethodCSuccess,
}

/// Method C's correct-High count on the 37 lines, fixed before Method D ran.
pub const METHOD_C_BASELINE_HIGH: usize = 25;

/// One line in the Method D experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodDLine {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub tags: Vec<String>,
    pub outlined: bool,
    pub matched: ModelMatch,
    pub iou: f64,
    pub area: Option<AreaBox>,
    pub method_a: EstimateRecord,
    pub method_c: EstimateRecord,
    pub method_d1: EstimateRecord,
    pub method_d2: EstimateRecord,
    pub method_d3: EstimateRecord,
    pub method_d: EstimateRecord,
    pub method_a_correct: bool,
    pub method_c_correct: bool,
    pub method_d1_correct: bool,
    pub method_d2_correct: bool,
    pub method_d3_correct: bool,
    pub method_d_correct: bool,
    pub ring_median: String,
    pub candidates: Vec<MethodDCandidateRecord>,
    pub d2_removed: Vec<String>,
    pub d3_removed: Vec<String>,
    pub d3_only_removed: Vec<String>,
}

/// One Method D candidate and its removal decisions.
#[derive(Debug, Clone, Serialize)]
pub struct MethodDCandidateRecord {
    pub colour: String,
    pub score: f64,
    pub background_like: bool,
    pub blend: bool,
    pub blurry: bool,
    pub outline: bool,
}

/// The pre-registered Method D success rule and its outcome.
#[derive(Debug, Clone, Serialize)]
pub struct MethodDSuccess {
    pub no_wrong_high: bool,
    pub keeps_method_c_high: bool,
    pub more_correct_high: bool,
    pub passed: bool,
    pub method_c_high_correct: usize,
    pub method_d_high_correct: usize,
    pub baseline_high: usize,
    pub method_d_wrong_high: Vec<WrongHigh>,
    pub lost_high: Vec<String>,
}

/// The whole Method D experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodDEvaluation {
    pub note: String,
    pub lines: Vec<MethodDLine>,
    pub method_a: ModelCounts,
    pub method_c: ModelCounts,
    pub method_d1: ModelCounts,
    pub method_d2: ModelCounts,
    pub method_d3: ModelCounts,
    pub method_d: ModelCounts,
    pub success: MethodDSuccess,
    pub d3_high_changes: usize,
    pub d3_high_changed_lines: Vec<String>,
    pub d3_removed_lines: Vec<String>,
}

/// One line in the Method E experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodELine {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub tags: Vec<String>,
    pub outlined: bool,
    pub matched: ModelMatch,
    pub iou: f64,
    pub area: Option<AreaBox>,
    pub method_a: EstimateRecord,
    pub method_c: EstimateRecord,
    pub method_d1: EstimateRecord,
    pub method_d3_prime: EstimateRecord,
    pub method_e: EstimateRecord,
    pub method_a_correct: bool,
    pub method_c_correct: bool,
    pub method_d1_correct: bool,
    pub method_d3_prime_correct: bool,
    pub method_e_correct: bool,
    pub ring_median: String,
    pub candidates: Vec<MethodECandidateRecord>,
    pub d3_prime_removed: Vec<String>,
    pub d3_prime_only_removed: Vec<String>,
}

/// One Method E candidate and its removal decisions.
#[derive(Debug, Clone, Serialize)]
pub struct MethodECandidateRecord {
    pub colour: String,
    pub score: f64,
    pub background_like: bool,
    pub blend: bool,
    pub outline: bool,
}

/// The pre-registered Method E success rule and its outcome.
#[derive(Debug, Clone, Serialize)]
pub struct MethodESuccess {
    pub no_wrong_high: bool,
    pub keeps_method_c_high: bool,
    pub more_correct_high: bool,
    pub passed: bool,
    pub method_c_high_correct: usize,
    pub method_e_high_correct: usize,
    pub baseline_high: usize,
    pub method_e_wrong_high: Vec<WrongHigh>,
    pub lost_high: Vec<String>,
}

/// One row of the enclosure diagnostic. Explanation only.
#[derive(Debug, Clone, Serialize)]
pub struct EnclosureDiagnosticRow {
    pub image: String,
    pub line: usize,
    pub truth: String,
    pub candidate: String,
    pub outline: Option<String>,
    pub enclosure_d3: f64,
    pub enclosure_d3_prime: f64,
    pub neither_d3_prime: f64,
}

/// The whole Method E experiment.
#[derive(Debug, Clone, Serialize)]
pub struct MethodEEvaluation {
    pub note: String,
    pub lines: Vec<MethodELine>,
    pub method_a: ModelCounts,
    pub method_c: ModelCounts,
    pub method_d1: ModelCounts,
    pub method_d3_prime: ModelCounts,
    pub method_e: ModelCounts,
    pub success: MethodESuccess,
    pub d3_prime_fired_lines: Vec<String>,
    pub d3_prime_confidence_changes: Vec<String>,
    pub diagnostic: Vec<EnclosureDiagnosticRow>,
}

/// The selection decision.
#[derive(Debug, Clone, Serialize)]
pub struct Selection {
    pub method_a: Counts,
    pub method_b: Counts,
    pub chosen: Option<String>,
    pub reason: String,
}

/// The whole evaluation.
#[derive(Debug, Clone, Serialize)]
pub struct ColourEvaluation {
    pub note: String,
    pub lines: Vec<LineRecord>,
    pub images: Vec<ImageResult>,
    pub tags: Vec<TagResult>,
    pub selection: Selection,
    pub downstream: Vec<MethodDownstream>,
    pub wrong_high: Vec<WrongHigh>,
    pub model_boxes: Option<ModelBoxEvaluation>,
}

/// Run the evaluation over every labelled real image.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read or decoded.
pub fn run(repo_root: &Path, model: Option<&CandidateOutput>) -> Result<ColourEvaluation> {
    let images = load_images(repo_root)?;
    if images.is_empty() {
        bail!("no labelled images found under tests/corpus/real");
    }

    let mut lines = Vec::new();
    let mut totals: BTreeMap<&str, Counts> = METHODS
        .iter()
        .map(|method| (*method, Counts::default()))
        .collect();
    let mut downstreams: BTreeMap<&str, Downstream> = METHODS
        .iter()
        .map(|method| (*method, Downstream::default()))
        .collect();
    let mut per_image: Vec<ImageResult> = Vec::new();
    let mut tag_counts: BTreeMap<(String, &str), (usize, Counts, Downstream)> = BTreeMap::new();
    let mut wrong_high = Vec::new();

    for image in &images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        if width != image.width || height != image.height {
            bail!(
                "{}: areas file is {}x{} but the image is {}x{}",
                image.name,
                image.width,
                image.height,
                width,
                height
            );
        }
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        let mut image_counts: BTreeMap<&str, Counts> = METHODS
            .iter()
            .map(|method| (*method, Counts::default()))
            .collect();
        let mut image_downstream: BTreeMap<&str, Downstream> = METHODS
            .iter()
            .map(|method| (*method, Downstream::default()))
            .collect();

        // Outlined images are reported only under `outline`, so the outline
        // treatment cannot hide the plain-text result in the other groups.
        let groups: Vec<String> = if image.outlined {
            vec!["outline".to_string()]
        } else {
            image.tags.clone()
        };
        for group in &groups {
            for method in METHODS {
                let entry = tag_counts
                    .entry((group.clone(), method))
                    .or_insert_with(|| (0, Counts::default(), Downstream::default()));
                entry.0 += 1;
            }
        }

        for (index, label) in image.labels.iter().enumerate() {
            let (estimate_a, method_a) =
                estimate_with("palette-stroke", &frame, label, &image.settings);
            let (estimate_b, method_b) =
                estimate_with("two-clusters", &frame, label, &image.settings);
            for (method, estimate, record) in [
                ("palette-stroke", &estimate_a, &method_a),
                ("two-clusters", &estimate_b, &method_b),
            ] {
                totals
                    .get_mut(method)
                    .expect("known method")
                    .add(estimate, label.colour);
                image_counts
                    .get_mut(method)
                    .expect("known method")
                    .add(estimate, label.colour);
                if let Some(downstream) = &record.downstream {
                    let label_name = format!("{} line {}", image.name, index + 1);
                    downstreams
                        .get_mut(method)
                        .expect("known method")
                        .add(downstream, &label_name);
                    image_downstream
                        .get_mut(method)
                        .expect("known method")
                        .add(downstream, &label_name);
                }
                if estimate.confidence == Confidence::High && !is_correct(estimate, label.colour) {
                    wrong_high.push(WrongHigh {
                        image: image.name.clone(),
                        line: index + 1,
                        method: method.to_string(),
                        estimate: estimate
                            .colour
                            .map_or_else(|| "none".to_string(), hex_colour),
                        truth: hex_colour(label.colour),
                        score: estimate.score,
                    });
                }
                for group in &groups {
                    let entry = tag_counts
                        .entry((group.clone(), method))
                        .or_insert_with(|| (0, Counts::default(), Downstream::default()));
                    entry.1.add(estimate, label.colour);
                    if let Some(downstream) = &record.downstream {
                        entry
                            .2
                            .add(downstream, &format!("{} line {}", image.name, index + 1));
                    }
                }
            }
            lines.push(LineRecord {
                image: image.name.clone(),
                line: index + 1,
                truth: hex_colour(label.colour),
                method_a,
                method_b,
            });
        }

        for method in METHODS {
            per_image.push(ImageResult {
                image: image.name.clone(),
                tags: image.tags.clone(),
                method: method.to_string(),
                counts: image_counts[method].clone(),
                downstream: image_downstream[method].clone(),
            });
        }
    }

    let tags = tag_counts
        .into_iter()
        .map(|((tag, method), (images, counts, downstream))| TagResult {
            tag,
            images,
            method: method.to_string(),
            counts,
            downstream,
        })
        .collect();

    let selection = select(&totals);
    let downstream = METHODS
        .iter()
        .map(|method| MethodDownstream {
            method: (*method).to_string(),
            downstream: downstreams[method].clone(),
        })
        .collect();
    let model_boxes = model
        .map(|output| evaluate_model_boxes(&images, output))
        .transpose()?;

    Ok(ColourEvaluation {
        note: "The truth colours are sampled with an eyedropper from the exported JPEGs, so a value can be a few units off the colour originally chosen; the 16-per-channel correctness rule allows for that, but they are not exact. The corpus is small, so conclusions are indicative.".to_string(),
        lines,
        images: per_image,
        tags,
        selection,
        downstream,
        wrong_high,
        model_boxes,
    })
}

fn estimate_only(method: &str, frame: &Frame, label: &Label) -> Estimate {
    match method {
        "palette-stroke" => colour_estimate::method_a(frame, label.area),
        "two-clusters" => colour_estimate::method_b(frame, label.area),
        _ => unreachable!("only the two registered methods are scored"),
    }
}

fn estimate_with(
    method: &str,
    frame: &Frame,
    label: &Label,
    settings: &Settings,
) -> (Estimate, EstimateRecord) {
    let estimate = estimate_only(method, frame, label);
    let downstream = estimate
        .colour
        .map(|colour| downstream(frame, label, colour, settings));
    let record = EstimateRecord {
        colour: estimate.colour.map(hex_colour),
        confidence: estimate.confidence.label().to_string(),
        score: estimate.score,
        runner_up: estimate.runner_up,
        correct: is_correct(&estimate, label.colour),
        downstream,
    };
    (estimate, record)
}

fn downstream(frame: &Frame, label: &Label, colour: Rgb8, settings: &Settings) -> DownstreamRecord {
    let config = settings.config();
    let area = FlatArea::new(
        label.area.x,
        label.area.y,
        label.area.width,
        label.area.height,
        colour,
    );
    let estimated = analyse_flat(frame, &[area], &config);
    let true_area = FlatArea::new(
        label.area.x,
        label.area.y,
        label.area.width,
        label.area.height,
        label.colour,
    );
    let truth = analyse_flat(frame, &[true_area], &config);
    match (estimated, truth) {
        (Ok(estimated), Ok(truth)) => {
            let estimated_status = estimated.areas[0].finding.status;
            let true_status = truth.areas[0].finding.status;
            let estimated_median = estimated.areas[0].finding.median_ratio;
            let true_median = truth.areas[0].finding.median_ratio;
            DownstreamRecord {
                estimated_status: Some(estimated_status.label().to_string()),
                true_status: Some(true_status.label().to_string()),
                agree: estimated_status == true_status,
                estimated_median: Some(estimated_median),
                true_median: Some(true_median),
                median_difference: Some(estimated_median - true_median),
                error: None,
            }
        }
        (estimated, truth) => DownstreamRecord {
            estimated_status: None,
            true_status: None,
            agree: false,
            estimated_median: None,
            true_median: None,
            median_difference: None,
            error: Some(format!(
                "estimated: {}; truth: {}",
                estimated
                    .err()
                    .map_or_else(|| "ok".to_string(), |error| error.to_string()),
                truth
                    .err()
                    .map_or_else(|| "ok".to_string(), |error| error.to_string()),
            )),
        },
    }
}

fn select(totals: &BTreeMap<&str, Counts>) -> Selection {
    let a = &totals["palette-stroke"];
    let b = &totals["two-clusters"];
    let a_ok = a.coverage() >= 0.70;
    let b_ok = b.coverage() >= 0.70;
    let (chosen, reason) = match (a_ok, b_ok) {
        (false, false) => (
            None,
            format!(
                "both methods fall below the 70 percent coverage floor (A {:.1}%, B {:.1}%); ship neither",
                a.coverage() * 100.0,
                b.coverage() * 100.0
            ),
        ),
        (true, false) => (
            Some("palette-stroke".to_string()),
            format!(
                "palette-stroke is the only method above the 70 percent coverage floor (A {:.1}%, B {:.1}%)",
                a.coverage() * 100.0,
                b.coverage() * 100.0
            ),
        ),
        (false, true) => (
            Some("two-clusters".to_string()),
            format!(
                "two-clusters is the only method above the 70 percent coverage floor (A {:.1}%, B {:.1}%)",
                a.coverage() * 100.0,
                b.coverage() * 100.0
            ),
        ),
        (true, true) => {
            if a.correct_rate() > b.correct_rate() {
                (
                    Some("palette-stroke".to_string()),
                    format!(
                        "palette-stroke has the higher exact-correct rate ({:.1}% vs {:.1}%)",
                        a.correct_rate() * 100.0,
                        b.correct_rate() * 100.0
                    ),
                )
            } else if b.correct_rate() > a.correct_rate() {
                (
                    Some("two-clusters".to_string()),
                    format!(
                        "two-clusters has the higher exact-correct rate ({:.1}% vs {:.1}%)",
                        b.correct_rate() * 100.0,
                        a.correct_rate() * 100.0
                    ),
                )
            } else {
                (
                    Some("palette-stroke".to_string()),
                    format!(
                        "the exact-correct rates tie at {:.1}%, so the simpler method (palette-stroke) wins",
                        a.correct_rate() * 100.0
                    ),
                )
            }
        }
    };
    Selection {
        method_a: a.clone(),
        method_b: b.clone(),
        chosen,
        reason,
    }
}

fn evaluate_model_boxes(
    images: &[ImageData],
    output: &CandidateOutput,
) -> Result<ModelBoxEvaluation> {
    let mut methods: BTreeMap<&str, ModelMethod> = METHODS
        .iter()
        .map(|method| {
            (
                *method,
                ModelMethod {
                    method: (*method).to_string(),
                    images: Vec::new(),
                    overall: ModelCounts::default(),
                    lines: Vec::new(),
                },
            )
        })
        .collect();

    for image in images {
        let Some(boxes) = model_boxes(image, output)? else {
            continue;
        };
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        let mut image_counts: BTreeMap<&str, ModelCounts> = METHODS
            .iter()
            .map(|method| (*method, ModelCounts::default()))
            .collect();

        for (index, label) in image.labels.iter().enumerate() {
            let (matched, overlap, area) = best_model_match(&boxes, label.area, width, height);
            for method in METHODS {
                let estimate = area.map(|area| {
                    estimate_only(
                        method,
                        &frame,
                        &Label {
                            area,
                            colour: label.colour,
                            recall_fill: label.recall_fill,
                        },
                    )
                });
                let record = estimate.as_ref().map(|estimate| EstimateRecord {
                    colour: estimate.colour.map(hex_colour),
                    confidence: estimate.confidence.label().to_string(),
                    score: estimate.score,
                    runner_up: estimate.runner_up,
                    correct: is_correct(estimate, label.colour),
                    downstream: None,
                });
                let entry = methods.get_mut(method).expect("known method");
                entry.overall.add(matched, estimate.as_ref(), label.colour);
                entry.lines.push(ModelLine {
                    image: image.name.clone(),
                    line: index + 1,
                    method: method.to_string(),
                    truth: hex_colour(label.colour),
                    matched,
                    iou: overlap,
                    area,
                    estimate: record,
                });
                image_counts.get_mut(method).expect("known method").add(
                    matched,
                    estimate.as_ref(),
                    label.colour,
                );
            }
        }

        for method in METHODS {
            methods
                .get_mut(method)
                .expect("known method")
                .images
                .push(ModelImage {
                    image: image.name.clone(),
                    tags: image.tags.clone(),
                    method: method.to_string(),
                    counts: image_counts[method].clone(),
                });
        }
    }

    Ok(ModelBoxEvaluation {
        note: "Model boxes use paddle-tiny with the shipped boxes_from_map post-process \
               (shorter-box line merge). A line is `full` when its best-IoU model box is \
               above 0.5, `partial` when a box overlaps but only part of the line, and \
               `missing` when no box overlaps."
            .to_string(),
        methods: methods.into_values().collect(),
    })
}

/// Run the pre-registered Method B experiment on the model boxes.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read or decoded, or if the model
/// boxes are unavailable.
pub fn run_method_b(
    repo_root: &Path,
    model: Option<&CandidateOutput>,
) -> Result<MethodBEvaluation> {
    let images = load_images(repo_root)?;
    let Some(output) = model else {
        bail!("Method B needs the paddle-tiny model boxes; run with the model available");
    };
    let mut lines = Vec::new();
    let mut method_a_counts = ModelCounts::default();
    let mut method_b_counts = ModelCounts::default();
    let mut method_a_wrong_high = Vec::new();
    let mut method_b_wrong_high = Vec::new();
    let mut lost_correct = Vec::new();

    for image in &images {
        let Some(boxes) = model_boxes(image, output)? else {
            continue;
        };
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        for (index, label) in image.labels.iter().enumerate() {
            let (matched, overlap, area) = best_model_match(&boxes, label.area, width, height);
            let Some(area) = area else {
                method_a_counts.add(matched, None, label.colour);
                method_b_counts.add(matched, None, label.colour);
                lines.push(MethodBLine {
                    image: image.name.clone(),
                    line: index + 1,
                    truth: hex_colour(label.colour),
                    tags: image.tags.clone(),
                    outlined: image.outlined,
                    matched,
                    iou: overlap,
                    area: None,
                    method_a: EstimateRecord {
                        colour: None,
                        confidence: "none".to_string(),
                        score: 0.0,
                        runner_up: 0.0,
                        correct: false,
                        downstream: None,
                    },
                    method_b: MethodBRecord {
                        colour: None,
                        confidence: "none".to_string(),
                        correct: false,
                        variants: Vec::new(),
                    },
                    method_a_correct: false,
                    method_b_correct: false,
                    diagnostic: Vec::new(),
                });
                continue;
            };

            let method_a = colour_estimate::method_a(&frame, area);
            let method_b = colour_method_b::method_b(&frame, area);
            let method_b_estimate = method_b.as_estimate();
            method_a_counts.add(matched, Some(&method_a), label.colour);
            method_b_counts.add(matched, Some(&method_b_estimate), label.colour);

            let a_correct = is_correct(&method_a, label.colour);
            let b_correct = is_correct(&method_b_estimate, label.colour);
            if method_a.confidence == Confidence::High && !a_correct {
                method_a_wrong_high.push(WrongHigh {
                    image: image.name.clone(),
                    line: index + 1,
                    method: "palette-stroke".to_string(),
                    estimate: method_a
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(label.colour),
                    score: method_a.score,
                });
            }
            if method_b.confidence == Confidence::High && !b_correct {
                method_b_wrong_high.push(WrongHigh {
                    image: image.name.clone(),
                    line: index + 1,
                    method: "distance-median".to_string(),
                    estimate: method_b
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(label.colour),
                    score: 0.0,
                });
            }
            if a_correct && !b_correct {
                lost_correct.push(format!("{} line {}", image.name, index + 1));
            }

            let diagnostic = if method_a.confidence == Confidence::High {
                Vec::new()
            } else {
                colour_method_b::method_a_candidates(&frame, area, label.colour)
                    .into_iter()
                    .map(|candidate| CandidateDiagnosticRecord {
                        colour: hex_colour(candidate.colour),
                        inside_share: candidate.inside_share,
                        ring_share: candidate.ring_share,
                        score: candidate.score,
                        stroke_accepted: candidate.stroke_accepted,
                        distance_to_truth: candidate.distance_to_truth,
                        truth_match: candidate.truth_match,
                    })
                    .collect()
            };

            lines.push(MethodBLine {
                image: image.name.clone(),
                line: index + 1,
                truth: hex_colour(label.colour),
                tags: image.tags.clone(),
                outlined: image.outlined,
                matched,
                iou: overlap,
                area: Some(area),
                method_a: EstimateRecord {
                    colour: method_a.colour.map(hex_colour),
                    confidence: method_a.confidence.label().to_string(),
                    score: method_a.score,
                    runner_up: method_a.runner_up,
                    correct: a_correct,
                    downstream: None,
                },
                method_b: MethodBRecord {
                    colour: method_b.colour.map(hex_colour),
                    confidence: method_b.confidence.label().to_string(),
                    correct: b_correct,
                    variants: method_b
                        .variants
                        .iter()
                        .map(|variant| VariantRecord {
                            fraction: variant.fraction,
                            background: hex_colour(variant.background),
                            candidate: variant.candidate.map(hex_colour),
                            accepted: variant.accepted,
                            considered: variant.considered,
                        })
                        .collect(),
                },
                method_a_correct: a_correct,
                method_b_correct: b_correct,
                diagnostic,
            });
        }
    }

    let more_high = method_b_counts.high > method_a_counts.high;
    let no_wrong_high = method_b_wrong_high.is_empty();
    let keeps_method_a_correct = lost_correct.is_empty();
    let passed = more_high && no_wrong_high && keeps_method_a_correct;

    Ok(MethodBEvaluation {
        note: "Method B is the pre-registered distance-median experiment. It is evaluation-only and is not integrated into the app.".to_string(),
        lines,
        method_a: method_a_counts,
        method_b: method_b_counts,
        success: MethodBSuccess {
            more_high,
            no_wrong_high,
            keeps_method_a_correct,
            passed,
            method_a_wrong_high,
            method_b_wrong_high,
            lost_correct,
        },
    })
}

/// Run the pre-registered Method C on the model boxes.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read or decoded, or the model boxes
/// are unavailable.
pub fn run_method_c(
    repo_root: &Path,
    model: Option<&CandidateOutput>,
) -> Result<MethodCEvaluation> {
    let images = load_images(repo_root)?;
    let Some(output) = model else {
        bail!("Method C needs the paddle-tiny model boxes; run with the model available");
    };
    let mut lines = Vec::new();
    let mut method_a_counts = ModelCounts::default();
    let mut method_c_counts = ModelCounts::default();
    let mut method_a_wrong_high = Vec::new();
    let mut method_c_wrong_high = Vec::new();
    let mut lost_high = Vec::new();

    for image in &images {
        let Some(boxes) = model_boxes(image, output)? else {
            continue;
        };
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        for (index, label) in image.labels.iter().enumerate() {
            let (matched, overlap, area) = best_model_match(&boxes, label.area, width, height);
            let Some(area) = area else {
                method_a_counts.add(matched, None, label.colour);
                method_c_counts.add(matched, None, label.colour);
                lines.push(MethodCLine {
                    image: image.name.clone(),
                    line: index + 1,
                    truth: hex_colour(label.colour),
                    tags: image.tags.clone(),
                    outlined: image.outlined,
                    matched,
                    iou: overlap,
                    area: None,
                    method_a: EstimateRecord {
                        colour: None,
                        confidence: "none".to_string(),
                        score: 0.0,
                        runner_up: 0.0,
                        correct: false,
                        downstream: None,
                    },
                    method_c: EstimateRecord {
                        colour: None,
                        confidence: "none".to_string(),
                        score: 0.0,
                        runner_up: 0.0,
                        correct: false,
                        downstream: None,
                    },
                    method_a_correct: false,
                    method_c_correct: false,
                    ring_median: "none".to_string(),
                    candidates: Vec::new(),
                });
                continue;
            };

            let method_a = colour_estimate::method_a(&frame, area);
            let method_c = colour_method_c::method_c(&frame, area);
            let method_c_estimate = method_c.estimate;
            method_a_counts.add(matched, Some(&method_a), label.colour);
            method_c_counts.add(matched, Some(&method_c_estimate), label.colour);

            let a_correct = is_correct(&method_a, label.colour);
            let c_correct = is_correct(&method_c_estimate, label.colour);
            if method_a.confidence == Confidence::High && !a_correct {
                method_a_wrong_high.push(WrongHigh {
                    image: image.name.clone(),
                    line: index + 1,
                    method: "palette-stroke".to_string(),
                    estimate: method_a
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(label.colour),
                    score: method_a.score,
                });
            }
            if method_c_estimate.confidence == Confidence::High && !c_correct {
                method_c_wrong_high.push(WrongHigh {
                    image: image.name.clone(),
                    line: index + 1,
                    method: "ring-median-blend".to_string(),
                    estimate: method_c_estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(label.colour),
                    score: method_c_estimate.score,
                });
            }
            if method_a.confidence == Confidence::High
                && a_correct
                && !(method_c_estimate.confidence == Confidence::High && c_correct)
            {
                lost_high.push(format!("{} line {}", image.name, index + 1));
            }

            lines.push(MethodCLine {
                image: image.name.clone(),
                line: index + 1,
                truth: hex_colour(label.colour),
                tags: image.tags.clone(),
                outlined: image.outlined,
                matched,
                iou: overlap,
                area: Some(area),
                method_a: EstimateRecord {
                    colour: method_a.colour.map(hex_colour),
                    confidence: method_a.confidence.label().to_string(),
                    score: method_a.score,
                    runner_up: method_a.runner_up,
                    correct: a_correct,
                    downstream: None,
                },
                method_c: EstimateRecord {
                    colour: method_c_estimate.colour.map(hex_colour),
                    confidence: method_c_estimate.confidence.label().to_string(),
                    score: method_c_estimate.score,
                    runner_up: method_c_estimate.runner_up,
                    correct: c_correct,
                    downstream: None,
                },
                method_a_correct: a_correct,
                method_c_correct: c_correct,
                ring_median: hex_colour(method_c.ring_median),
                candidates: method_c
                    .candidates
                    .iter()
                    .map(|candidate| CandidateRemovalRecord {
                        colour: hex_colour(candidate.colour),
                        score: candidate.score,
                        background_like: candidate.background_like,
                        blend: candidate.blend,
                    })
                    .collect(),
            });
        }
    }

    let method_a_high_correct = method_a_counts.high_correct;
    let method_c_high_correct = method_c_counts.high_correct;
    let no_wrong_high = method_c_wrong_high.is_empty();
    let keeps_method_a_high = lost_high.is_empty();
    let more_correct_high = method_c_high_correct > method_a_high_correct;
    let passed = no_wrong_high && keeps_method_a_high && more_correct_high;

    Ok(MethodCEvaluation {
        note: "Method C is the pre-registered ring-median and blend-removal experiment. It is evaluation-only and is not integrated into the app.".to_string(),
        lines,
        method_a: method_a_counts,
        method_c: method_c_counts,
        success: MethodCSuccess {
            no_wrong_high,
            keeps_method_a_high,
            more_correct_high,
            passed,
            method_a_high_correct,
            method_c_high_correct,
            method_a_wrong_high,
            method_c_wrong_high,
            lost_high,
        },
    })
}

/// Run the pre-registered Method D on the model boxes.
///
/// # Errors
///
/// Returns an error if the corpus cannot be loaded, the model output is
/// missing, or an image cannot be decoded.
pub fn run_method_d(
    repo_root: &Path,
    model: Option<&CandidateOutput>,
) -> Result<MethodDEvaluation> {
    let images = load_images(repo_root)?;
    let Some(output) = model else {
        bail!("Method D needs the paddle-tiny model boxes; run with the model available");
    };
    let mut lines = Vec::new();
    let mut method_a_counts = ModelCounts::default();
    let mut method_c_counts = ModelCounts::default();
    let mut method_d1_counts = ModelCounts::default();
    let mut method_d2_counts = ModelCounts::default();
    let mut method_d3_counts = ModelCounts::default();
    let mut method_d_counts = ModelCounts::default();
    let mut method_d_wrong_high = Vec::new();
    let mut lost_high = Vec::new();
    let mut d3_high_changes = 0usize;
    let mut d3_high_changed_lines = Vec::new();
    let mut d3_removed_lines = Vec::new();

    for image in &images {
        let Some(boxes) = model_boxes(image, output)? else {
            continue;
        };
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        for (index, label) in image.labels.iter().enumerate() {
            let (matched, overlap, area) = best_model_match(&boxes, label.area, width, height);
            let Some(area) = area else {
                method_a_counts.add(matched, None, label.colour);
                method_c_counts.add(matched, None, label.colour);
                method_d1_counts.add(matched, None, label.colour);
                method_d2_counts.add(matched, None, label.colour);
                method_d3_counts.add(matched, None, label.colour);
                method_d_counts.add(matched, None, label.colour);
                lines.push(MethodDLine {
                    image: image.name.clone(),
                    line: index + 1,
                    truth: hex_colour(label.colour),
                    tags: image.tags.clone(),
                    outlined: image.outlined,
                    matched,
                    iou: overlap,
                    area: None,
                    method_a: none_record(),
                    method_c: none_record(),
                    method_d1: none_record(),
                    method_d2: none_record(),
                    method_d3: none_record(),
                    method_d: none_record(),
                    method_a_correct: false,
                    method_c_correct: false,
                    method_d1_correct: false,
                    method_d2_correct: false,
                    method_d3_correct: false,
                    method_d_correct: false,
                    ring_median: "none".to_string(),
                    candidates: Vec::new(),
                    d2_removed: Vec::new(),
                    d3_removed: Vec::new(),
                    d3_only_removed: Vec::new(),
                });
                continue;
            };

            let other_boxes: Vec<AreaBox> = boxes
                .iter()
                .filter_map(|box_rect| model_area(box_rect, width, height))
                .filter(|other| *other != area)
                .collect();

            let method_a = colour_estimate::method_a(&frame, area);
            let method_c = colour_method_c::method_c(&frame, area);
            let d1 =
                colour_method_d::method_d(&frame, area, &other_boxes, colour_method_d::Variant::D1);
            let d2 =
                colour_method_d::method_d(&frame, area, &other_boxes, colour_method_d::Variant::D2);
            let d3 =
                colour_method_d::method_d(&frame, area, &other_boxes, colour_method_d::Variant::D3);
            let dall = colour_method_d::method_d(
                &frame,
                area,
                &other_boxes,
                colour_method_d::Variant::ALL,
            );

            let a_correct = is_correct(&method_a, label.colour);
            let c_correct = is_correct(&method_c.estimate, label.colour);
            let d1_correct = is_correct(&d1.estimate, label.colour);
            let d2_correct = is_correct(&d2.estimate, label.colour);
            let d3_correct = is_correct(&d3.estimate, label.colour);
            let d_correct = is_correct(&dall.estimate, label.colour);

            method_a_counts.add(matched, Some(&method_a), label.colour);
            method_c_counts.add(matched, Some(&method_c.estimate), label.colour);
            method_d1_counts.add(matched, Some(&d1.estimate), label.colour);
            method_d2_counts.add(matched, Some(&d2.estimate), label.colour);
            method_d3_counts.add(matched, Some(&d3.estimate), label.colour);
            method_d_counts.add(matched, Some(&dall.estimate), label.colour);

            if dall.estimate.confidence == Confidence::High && !d_correct {
                method_d_wrong_high.push(WrongHigh {
                    image: image.name.clone(),
                    line: index + 1,
                    method: "method-d".to_string(),
                    estimate: dall
                        .estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(label.colour),
                    score: dall.estimate.score,
                });
            }
            if method_c.estimate.confidence == Confidence::High
                && c_correct
                && !(dall.estimate.confidence == Confidence::High && d_correct)
            {
                lost_high.push(format!("{} line {}", image.name, index + 1));
            }
            let c_high = method_c.estimate.confidence == Confidence::High;
            let d3_high = d3.estimate.confidence == Confidence::High;
            if c_high != d3_high {
                d3_high_changes += 1;
                d3_high_changed_lines.push(format!(
                    "{} line {}: C {} -> D3 {}",
                    image.name,
                    index + 1,
                    method_c.estimate.confidence.label(),
                    d3.estimate.confidence.label()
                ));
            }
            if !dall.removed_by_d3.is_empty() {
                d3_removed_lines.push(format!(
                    "{} line {}: {}",
                    image.name,
                    index + 1,
                    dall.removed_by_d3
                        .iter()
                        .map(|colour| hex_colour(*colour))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }

            lines.push(MethodDLine {
                image: image.name.clone(),
                line: index + 1,
                truth: hex_colour(label.colour),
                tags: image.tags.clone(),
                outlined: image.outlined,
                matched,
                iou: overlap,
                area: Some(area),
                method_a: estimate_record(&method_a, label.colour),
                method_c: estimate_record(&method_c.estimate, label.colour),
                method_d1: estimate_record(&d1.estimate, label.colour),
                method_d2: estimate_record(&d2.estimate, label.colour),
                method_d3: estimate_record(&d3.estimate, label.colour),
                method_d: estimate_record(&dall.estimate, label.colour),
                method_a_correct: a_correct,
                method_c_correct: c_correct,
                method_d1_correct: d1_correct,
                method_d2_correct: d2_correct,
                method_d3_correct: d3_correct,
                method_d_correct: d_correct,
                ring_median: hex_colour(dall.ring_median),
                candidates: dall
                    .candidates
                    .iter()
                    .map(|candidate| MethodDCandidateRecord {
                        colour: hex_colour(candidate.colour),
                        score: candidate.score,
                        background_like: candidate.background_like,
                        blend: candidate.blend,
                        blurry: candidate.blurry,
                        outline: candidate.outline,
                    })
                    .collect(),
                d2_removed: dall
                    .removed_by_d2
                    .iter()
                    .map(|colour| hex_colour(*colour))
                    .collect(),
                d3_removed: dall
                    .removed_by_d3
                    .iter()
                    .map(|colour| hex_colour(*colour))
                    .collect(),
                d3_only_removed: d3
                    .removed_by_d3
                    .iter()
                    .map(|colour| hex_colour(*colour))
                    .collect(),
            });
        }
    }

    let method_c_high_correct = method_c_counts.high_correct;
    let method_d_high_correct = method_d_counts.high_correct;
    let no_wrong_high = method_d_wrong_high.is_empty();
    let keeps_method_c_high = lost_high.is_empty();
    let more_correct_high = method_d_high_correct > METHOD_C_BASELINE_HIGH;
    let passed = no_wrong_high && keeps_method_c_high && more_correct_high;

    Ok(MethodDEvaluation {
        note: "Method D is the pre-registered ring clean-up, edge crispness and enclosure experiment. It is evaluation-only and is not integrated into the app.".to_string(),
        lines,
        method_a: method_a_counts,
        method_c: method_c_counts,
        method_d1: method_d1_counts,
        method_d2: method_d2_counts,
        method_d3: method_d3_counts,
        method_d: method_d_counts,
        success: MethodDSuccess {
            no_wrong_high,
            keeps_method_c_high,
            more_correct_high,
            passed,
            method_c_high_correct,
            method_d_high_correct,
            baseline_high: METHOD_C_BASELINE_HIGH,
            method_d_wrong_high,
            lost_high,
        },
        d3_high_changes,
        d3_high_changed_lines,
        d3_removed_lines,
    })
}

/// Run the pre-registered Method E on the model boxes.
///
/// # Errors
///
/// Returns an error if the corpus cannot be loaded, the model output is
/// missing, or an image cannot be decoded.
pub fn run_method_e(
    repo_root: &Path,
    model: Option<&CandidateOutput>,
) -> Result<MethodEEvaluation> {
    let images = load_images(repo_root)?;
    let Some(output) = model else {
        bail!("Method E needs the paddle-tiny model boxes; run with the model available");
    };
    let mut lines = Vec::new();
    let mut method_a_counts = ModelCounts::default();
    let mut method_c_counts = ModelCounts::default();
    let mut method_d1_counts = ModelCounts::default();
    let mut method_d3_prime_counts = ModelCounts::default();
    let mut method_e_counts = ModelCounts::default();
    let mut method_e_wrong_high = Vec::new();
    let mut lost_high = Vec::new();
    let mut d3_prime_fired_lines = Vec::new();
    let mut d3_prime_confidence_changes = Vec::new();
    let mut diagnostic = Vec::new();

    for image in &images {
        let Some(boxes) = model_boxes(image, output)? else {
            continue;
        };
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        for (index, label) in image.labels.iter().enumerate() {
            let (matched, overlap, area) = best_model_match(&boxes, label.area, width, height);
            let Some(area) = area else {
                method_a_counts.add(matched, None, label.colour);
                method_c_counts.add(matched, None, label.colour);
                method_d1_counts.add(matched, None, label.colour);
                method_d3_prime_counts.add(matched, None, label.colour);
                method_e_counts.add(matched, None, label.colour);
                lines.push(MethodELine {
                    image: image.name.clone(),
                    line: index + 1,
                    truth: hex_colour(label.colour),
                    tags: image.tags.clone(),
                    outlined: image.outlined,
                    matched,
                    iou: overlap,
                    area: None,
                    method_a: none_record(),
                    method_c: none_record(),
                    method_d1: none_record(),
                    method_d3_prime: none_record(),
                    method_e: none_record(),
                    method_a_correct: false,
                    method_c_correct: false,
                    method_d1_correct: false,
                    method_d3_prime_correct: false,
                    method_e_correct: false,
                    ring_median: "none".to_string(),
                    candidates: Vec::new(),
                    d3_prime_removed: Vec::new(),
                    d3_prime_only_removed: Vec::new(),
                });
                continue;
            };

            let other_boxes: Vec<AreaBox> = boxes
                .iter()
                .filter_map(|box_rect| model_area(box_rect, width, height))
                .filter(|other| *other != area)
                .collect();

            let method_a = colour_estimate::method_a(&frame, area);
            let method_c = colour_method_c::method_c(&frame, area);
            let d1 =
                colour_method_e::method_e(&frame, area, &other_boxes, colour_method_e::Variant::D1);
            let d3_prime = colour_method_e::method_e(
                &frame,
                area,
                &other_boxes,
                colour_method_e::Variant::D3_PRIME,
            );
            let e =
                colour_method_e::method_e(&frame, area, &other_boxes, colour_method_e::Variant::E);

            let a_correct = is_correct(&method_a, label.colour);
            let c_correct = is_correct(&method_c.estimate, label.colour);
            let d1_correct = is_correct(&d1.estimate, label.colour);
            let d3_prime_correct = is_correct(&d3_prime.estimate, label.colour);
            let e_correct = is_correct(&e.estimate, label.colour);

            method_a_counts.add(matched, Some(&method_a), label.colour);
            method_c_counts.add(matched, Some(&method_c.estimate), label.colour);
            method_d1_counts.add(matched, Some(&d1.estimate), label.colour);
            method_d3_prime_counts.add(matched, Some(&d3_prime.estimate), label.colour);
            method_e_counts.add(matched, Some(&e.estimate), label.colour);

            if e.estimate.confidence == Confidence::High && !e_correct {
                method_e_wrong_high.push(WrongHigh {
                    image: image.name.clone(),
                    line: index + 1,
                    method: "method-e".to_string(),
                    estimate: e
                        .estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    truth: hex_colour(label.colour),
                    score: e.estimate.score,
                });
            }
            if method_c.estimate.confidence == Confidence::High
                && c_correct
                && !(e.estimate.confidence == Confidence::High && e_correct)
            {
                lost_high.push(format!("{} line {}", image.name, index + 1));
            }

            if !d3_prime.removed_by_d3_prime.is_empty() {
                d3_prime_fired_lines.push(format!(
                    "{} line {}: D3'-only removed {}",
                    image.name,
                    index + 1,
                    d3_prime
                        .removed_by_d3_prime
                        .iter()
                        .map(|colour| hex_colour(*colour))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                d3_prime_confidence_changes.push(format!(
                    "{} line {}: C {} {} -> D3' {} {}",
                    image.name,
                    index + 1,
                    method_c
                        .estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    method_c.estimate.confidence.label(),
                    d3_prime
                        .estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    d3_prime.estimate.confidence.label()
                ));
            }
            if !e.removed_by_d3_prime.is_empty() {
                d3_prime_fired_lines.push(format!(
                    "{} line {}: E removed {}",
                    image.name,
                    index + 1,
                    e.removed_by_d3_prime
                        .iter()
                        .map(|colour| hex_colour(*colour))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                d3_prime_confidence_changes.push(format!(
                    "{} line {}: D1 {} {} -> E {} {}",
                    image.name,
                    index + 1,
                    d1.estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    d1.estimate.confidence.label(),
                    e.estimate
                        .colour
                        .map_or_else(|| "none".to_string(), hex_colour),
                    e.estimate.confidence.label()
                ));
            }

            if image.outlined || image.name == "photo-contrast-small.jpg" {
                let kept_c: Vec<Rgb8> = method_c
                    .candidates
                    .iter()
                    .filter(|candidate| !candidate.background_like && !candidate.blend)
                    .map(|candidate| candidate.colour)
                    .collect();
                if let Some(row) =
                    colour_method_e::enclosure_diagnostic(&frame, area, &kept_c, label.colour)
                {
                    diagnostic.push(EnclosureDiagnosticRow {
                        image: image.name.clone(),
                        line: index + 1,
                        truth: hex_colour(label.colour),
                        candidate: hex_colour(row.candidate),
                        outline: row.outline.map(hex_colour),
                        enclosure_d3: row.enclosure_d3,
                        enclosure_d3_prime: row.enclosure_d3_prime,
                        neither_d3_prime: row.neither_d3_prime,
                    });
                }
            }

            lines.push(MethodELine {
                image: image.name.clone(),
                line: index + 1,
                truth: hex_colour(label.colour),
                tags: image.tags.clone(),
                outlined: image.outlined,
                matched,
                iou: overlap,
                area: Some(area),
                method_a: estimate_record(&method_a, label.colour),
                method_c: estimate_record(&method_c.estimate, label.colour),
                method_d1: estimate_record(&d1.estimate, label.colour),
                method_d3_prime: estimate_record(&d3_prime.estimate, label.colour),
                method_e: estimate_record(&e.estimate, label.colour),
                method_a_correct: a_correct,
                method_c_correct: c_correct,
                method_d1_correct: d1_correct,
                method_d3_prime_correct: d3_prime_correct,
                method_e_correct: e_correct,
                ring_median: hex_colour(e.ring_median),
                candidates: e
                    .candidates
                    .iter()
                    .map(|candidate| MethodECandidateRecord {
                        colour: hex_colour(candidate.colour),
                        score: candidate.score,
                        background_like: candidate.background_like,
                        blend: candidate.blend,
                        outline: candidate.outline,
                    })
                    .collect(),
                d3_prime_removed: e
                    .removed_by_d3_prime
                    .iter()
                    .map(|colour| hex_colour(*colour))
                    .collect(),
                d3_prime_only_removed: d3_prime
                    .removed_by_d3_prime
                    .iter()
                    .map(|colour| hex_colour(*colour))
                    .collect(),
            });
        }
    }

    let method_c_high_correct = method_c_counts.high_correct;
    let method_e_high_correct = method_e_counts.high_correct;
    let no_wrong_high = method_e_wrong_high.is_empty();
    let keeps_method_c_high = lost_high.is_empty();
    let more_correct_high = method_e_high_correct > METHOD_C_BASELINE_HIGH;
    let passed = no_wrong_high && keeps_method_c_high && more_correct_high;

    Ok(MethodEEvaluation {
        note: "Method E is the pre-registered Method C + D1 + D3' experiment. It is evaluation-only and is not integrated into the app.".to_string(),
        lines,
        method_a: method_a_counts,
        method_c: method_c_counts,
        method_d1: method_d1_counts,
        method_d3_prime: method_d3_prime_counts,
        method_e: method_e_counts,
        success: MethodESuccess {
            no_wrong_high,
            keeps_method_c_high,
            more_correct_high,
            passed,
            method_c_high_correct,
            method_e_high_correct,
            baseline_high: METHOD_C_BASELINE_HIGH,
            method_e_wrong_high,
            lost_high,
        },
        d3_prime_fired_lines,
        d3_prime_confidence_changes,
        diagnostic,
    })
}

fn estimate_record(estimate: &Estimate, truth: Rgb8) -> EstimateRecord {
    EstimateRecord {
        colour: estimate.colour.map(hex_colour),
        confidence: estimate.confidence.label().to_string(),
        score: estimate.score,
        runner_up: estimate.runner_up,
        correct: is_correct(estimate, truth),
        downstream: None,
    }
}

fn none_record() -> EstimateRecord {
    EstimateRecord {
        colour: None,
        confidence: "none".to_string(),
        score: 0.0,
        runner_up: 0.0,
        correct: false,
        downstream: None,
    }
}

/// Load the model's own boxes, using the shipped post-process on the raw
/// probability map when it is available.
pub(crate) fn model_boxes(
    image: &ImageData,
    output: &CandidateOutput,
) -> Result<Option<Vec<BoxRect>>> {
    model_boxes_with_params(image, output, DetectorParams::default())
}

/// The same post-process with an explicit unclip ratio, for the box-tightness
/// experiment. Returns `None` when the raw probability map is unavailable, so
/// the caller cannot silently fall back to the shipped 1.5 boxes.
pub(crate) fn model_boxes_with_unclip(
    image: &ImageData,
    output: &CandidateOutput,
    unclip_ratio: f64,
) -> Result<Option<Vec<BoxRect>>> {
    if !output.raw_prob_maps.contains_key(&image.name) {
        return Ok(None);
    }
    let mut params = DetectorParams::default();
    params.unclip_ratio = unclip_ratio;
    model_boxes_with_params(image, output, params)
}

fn model_boxes_with_params(
    image: &ImageData,
    output: &CandidateOutput,
    params: DetectorParams,
) -> Result<Option<Vec<BoxRect>>> {
    if let Some(raw) = output.raw_prob_maps.get(&image.name) {
        let bytes =
            std::fs::read(&raw.path).with_context(|| format!("reading {}", raw.path.display()))?;
        let expected = raw.width as usize * raw.height as usize * 4;
        if bytes.len() != expected {
            bail!(
                "{}: expected {expected} bytes of float32 probability, got {}",
                raw.path.display(),
                bytes.len()
            );
        }
        let map: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| f32::from_le_bytes(*chunk))
            .collect();
        let boxes = boxes_from_map(
            &map,
            raw.width,
            raw.height,
            image.width,
            image.height,
            params,
        )
        .map_err(|error| anyhow::anyhow!("{}: {error}", image.name))?;
        return Ok(Some(
            boxes
                .into_iter()
                .map(|model| BoxRect {
                    x: model.x,
                    y: model.y,
                    width: model.width,
                    height: model.height,
                    score: model.score,
                })
                .collect(),
        ));
    }
    Ok(output.detections.get(&image.name).cloned())
}

pub(crate) fn best_model_match(
    boxes: &[BoxRect],
    label: AreaBox,
    width: u32,
    height: u32,
) -> (ModelMatch, f64, Option<AreaBox>) {
    let mut best: Option<(f64, AreaBox)> = None;
    for box_rect in boxes {
        let Some(area) = model_area(box_rect, width, height) else {
            continue;
        };
        let overlap = iou(area, label);
        if overlap <= 0.0 {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(best_iou, _)| overlap > *best_iou)
        {
            best = Some((overlap, area));
        }
    }
    match best {
        None => (ModelMatch::Missing, 0.0, None),
        Some((overlap, area)) if overlap > 0.5 => (ModelMatch::Full, overlap, Some(area)),
        Some((overlap, area)) => (ModelMatch::Partial, overlap, Some(area)),
    }
}

pub(crate) fn model_area(box_rect: &BoxRect, width: u32, height: u32) -> Option<AreaBox> {
    let left = box_rect.x.max(0.0).round() as u32;
    let top = box_rect.y.max(0.0).round() as u32;
    let right = box_rect.right().clamp(0.0, f64::from(width)).round() as u32;
    let bottom = box_rect.bottom().clamp(0.0, f64::from(height)).round() as u32;
    if right <= left || bottom <= top || left >= width || top >= height {
        return None;
    }
    Some(AreaBox {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

fn iou(a: AreaBox, b: AreaBox) -> f64 {
    let ax2 = u64::from(a.x) + u64::from(a.width);
    let ay2 = u64::from(a.y) + u64::from(a.height);
    let bx2 = u64::from(b.x) + u64::from(b.width);
    let by2 = u64::from(b.y) + u64::from(b.height);
    let ix1 = u64::from(a.x).max(u64::from(b.x));
    let iy1 = u64::from(a.y).max(u64::from(b.y));
    let ix2 = ax2.min(bx2);
    let iy2 = ay2.min(by2);
    if ix2 <= ix1 || iy2 <= iy1 {
        return 0.0;
    }
    let intersection = (ix2 - ix1) * (iy2 - iy1);
    let area_a = u64::from(a.width) * u64::from(a.height);
    let area_b = u64::from(b.width) * u64::from(b.height);
    intersection as f64 / (area_a + area_b - intersection) as f64
}

pub(crate) fn load_images(repo_root: &Path) -> Result<Vec<ImageData>> {
    let real_dir = repo_root.join("tests/corpus/real");
    let tags = load_tags(repo_root)?;
    let colours = load_colours(repo_root)?;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&real_dir)
        .with_context(|| format!("reading {}", real_dir.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("listing {}", real_dir.display()))?
        .into_iter()
        .filter(|path| path.to_string_lossy().ends_with(".areas.json"))
        .collect();
    entries.sort();

    let mut images = Vec::new();
    for areas_path in entries {
        let text = std::fs::read_to_string(&areas_path)
            .with_context(|| format!("reading {}", areas_path.display()))?;
        let file: AreasFile = serde_json::from_str(&text)
            .with_context(|| format!("parsing {}", areas_path.display()))?;
        if file.schema_version != 1 {
            bail!(
                "{}: unsupported schema_version {}",
                areas_path.display(),
                file.schema_version
            );
        }
        let name = file.image.name.clone();
        let path = real_dir.join(&name);
        let entry = colours.get(&name).with_context(|| {
            format!(
                "{}: no entry in tests/corpus/colours.toml",
                areas_path.display()
            )
        })?;
        let fill = Rgb8::from_hex(&entry.fill)
            .with_context(|| format!("parsing fill colour {} for {name}", entry.fill))?;
        if let Some(outline) = &entry.outline {
            Rgb8::from_hex(outline)
                .with_context(|| format!("parsing outline colour {outline} for {name}"))?;
        }
        let outlined = entry.outline.is_some();
        let line_fills =
            match &entry.line_fills {
                Some(values) => {
                    if values.len() != file.areas.len() {
                        bail!(
                            "{}: line_fills has {} entries but there are {} areas",
                            areas_path.display(),
                            values.len(),
                            file.areas.len()
                        );
                    }
                    let mut parsed = Vec::with_capacity(values.len());
                    for value in values {
                        parsed.push(Rgb8::from_hex(value).with_context(|| {
                            format!("parsing line fill colour {value} for {name}")
                        })?);
                    }
                    Some(parsed)
                }
                None => None,
            };
        let mut labels = Vec::with_capacity(file.areas.len());
        for (index, area) in file.areas.iter().enumerate() {
            let right = u64::from(area.x) + u64::from(area.width);
            let bottom = u64::from(area.y) + u64::from(area.height);
            if area.width == 0
                || area.height == 0
                || right > u64::from(file.image.width)
                || bottom > u64::from(file.image.height)
            {
                bail!("{}: area lies outside the image", areas_path.display());
            }
            labels.push(Label {
                area: AreaBox {
                    x: area.x,
                    y: area.y,
                    width: area.width,
                    height: area.height,
                },
                colour: fill,
                recall_fill: line_fills.as_ref().map_or(fill, |fills| fills[index]),
            });
        }
        let mut image_tags = tags.get(&name).cloned().unwrap_or_default();
        if image_tags.is_empty() {
            image_tags.push("untagged".to_string());
        }
        images.push(ImageData {
            name,
            path,
            width: file.image.width,
            height: file.image.height,
            tags: image_tags,
            outlined,
            labels,
            settings: file.settings.unwrap_or_default(),
        });
    }
    Ok(images)
}

fn load_tags(repo_root: &Path) -> Result<BTreeMap<String, Vec<String>>> {
    let manifest_path = repo_root.join("tests/corpus/corpus.toml");
    let text = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("reading {}", manifest_path.display()))?;
    let manifest: Manifest =
        toml::from_str(&text).with_context(|| format!("parsing {}", manifest_path.display()))?;
    Ok(manifest
        .image
        .into_iter()
        .map(|entry| (entry.file, entry.tags))
        .collect())
}

fn load_colours(repo_root: &Path) -> Result<BTreeMap<String, ColourEntry>> {
    let path = repo_root.join("tests/corpus/colours.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let colours: ColoursFile =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(colours
        .image
        .into_iter()
        .map(|entry| (entry.file.clone(), entry))
        .collect())
}

/// Print the evaluation as plain-text tables.
pub fn print(evaluation: &ColourEvaluation) {
    println!("\n== text colour estimate ==");
    println!("{}", evaluation.note);
    println!(
        "Outlined images are reported only under the 'outline' group so they do not hide the plain-text result."
    );
    for method in METHODS {
        println!("\n{method}");
        println!(
            "  image                              lines ret  cov   high hi-c  hi%   low  lo-c lo%   all-c all%  down agree"
        );
        for image in evaluation
            .images
            .iter()
            .filter(|image| image.method == method)
        {
            print_counts(
                &format!("  {:<34}", image.image),
                &image.counts,
                Some(&image.downstream),
            );
        }
        println!("\n{method} by tag");
        for tag in evaluation.tags.iter().filter(|tag| tag.method == method) {
            print_counts(
                &format!("  {:<34}", format!("{} ({} images)", tag.tag, tag.images)),
                &tag.counts,
                Some(&tag.downstream),
            );
        }
    }

    println!("\nselection: {}", evaluation.selection.reason);
    match &evaluation.selection.chosen {
        Some(method) => println!("chosen: {method}"),
        None => println!("chosen: neither"),
    }
    println!(
        "A: coverage {:.1}%, exact-correct {:.1}% ({} of {}), high {:.1}% ({} of {})",
        evaluation.selection.method_a.coverage() * 100.0,
        evaluation.selection.method_a.correct_rate() * 100.0,
        evaluation.selection.method_a.correct,
        evaluation.selection.method_a.returned,
        evaluation.selection.method_a.high_rate() * 100.0,
        evaluation.selection.method_a.high_correct,
        evaluation.selection.method_a.high,
    );
    println!(
        "B: coverage {:.1}%, exact-correct {:.1}% ({} of {}), high {:.1}% ({} of {})",
        evaluation.selection.method_b.coverage() * 100.0,
        evaluation.selection.method_b.correct_rate() * 100.0,
        evaluation.selection.method_b.correct,
        evaluation.selection.method_b.returned,
        evaluation.selection.method_b.high_rate() * 100.0,
        evaluation.selection.method_b.high_correct,
        evaluation.selection.method_b.high,
    );

    for method in &evaluation.downstream {
        let downstream = &method.downstream;
        println!(
            "\n{} downstream: {} compared, {:.1}% agree, mean signed {:.3}, mean absolute {:.3}, max absolute {:.3}, {} errors",
            method.method,
            downstream.compared,
            downstream.agreement_rate() * 100.0,
            downstream.mean_signed_difference(),
            downstream.mean_absolute_difference(),
            downstream.max_absolute_difference,
            downstream.errors,
        );
        for disagreement in &downstream.disagreements {
            println!("  disagree: {disagreement}");
        }
    }

    if evaluation.wrong_high.is_empty() {
        println!("\nwrong high-confidence answers: none");
    } else {
        println!("\nwrong high-confidence answers:");
        for wrong in &evaluation.wrong_high {
            println!(
                "  {} line {} [{}] estimated {} (truth {}, score {:.3})",
                wrong.image, wrong.line, wrong.method, wrong.estimate, wrong.truth, wrong.score
            );
        }
    }
    println!("\npalette-stroke wrong answers:");
    for line in evaluation
        .lines
        .iter()
        .filter(|line| !line.method_a.correct)
    {
        println!(
            "  {} line {}: estimated {} (truth {}, confidence {}, score {:.3})",
            line.image,
            line.line,
            line.method_a.colour.as_deref().unwrap_or("none"),
            line.truth,
            line.method_a.confidence,
            line.method_a.score,
        );
    }
    println!("\npalette-stroke low-confidence lines:");
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.method_a.confidence == "low")
    {
        println!(
            "  {} line {}: estimated {} (truth {}, correct {}, score {:.3})",
            line.image,
            line.line,
            line.method_a.colour.as_deref().unwrap_or("none"),
            line.truth,
            line.method_a.correct,
            line.method_a.score,
        );
    }

    if let Some(model) = &evaluation.model_boxes {
        println!("\nmodel boxes (the app's case): {}", model.note);
        for method in &model.methods {
            println!("\n{} on model boxes", method.method);
            println!(
                "  image                              lines full part miss ret  cov  corr cor% high hi-c  low lo-c"
            );
            for image in &method.images {
                print_model_counts(&format!("  {:<34}", image.image), &image.counts);
            }
            print_model_counts("  overall", &method.overall);
            println!("  partial or missing lines:");
            for line in &method.lines {
                if line.matched != ModelMatch::Full {
                    let estimate = line.estimate.as_ref().map_or_else(
                        || "none".to_string(),
                        |estimate| {
                            format!(
                                "{} ({})",
                                estimate.colour.as_deref().unwrap_or("none"),
                                estimate.confidence
                            )
                        },
                    );
                    println!(
                        "    {} line {}: {} IoU {:.3} estimate {}",
                        line.image,
                        line.line,
                        line.matched.label(),
                        line.iou,
                        estimate,
                    );
                }
            }
        }
    }
}

fn print_model_counts(prefix: &str, counts: &ModelCounts) {
    println!(
        "{prefix} {:>5} {:>4} {:>4} {:>4} {:>4} {:>5.1} {:>5} {:>5.1} {:>4} {:>4} {:>4} {:>4}",
        counts.lines,
        counts.full,
        counts.partial,
        counts.missing,
        counts.returned,
        counts.coverage() * 100.0,
        counts.correct,
        counts.correct_rate() * 100.0,
        counts.high,
        counts.high_correct,
        counts.low,
        counts.low_correct,
    );
}

fn print_counts(prefix: &str, counts: &Counts, downstream: Option<&Downstream>) {
    print!(
        "{prefix} {:>5} {:>4} {:>5.1} {:>5} {:>4} {:>5.1} {:>4} {:>4} {:>5.1} {:>5} {:>5.1}",
        counts.lines,
        counts.returned,
        counts.coverage() * 100.0,
        counts.high,
        counts.high_correct,
        counts.high_rate() * 100.0,
        counts.low,
        counts.low_correct,
        counts.low_rate() * 100.0,
        counts.correct,
        counts.correct_rate() * 100.0,
    );
    if let Some(downstream) = downstream {
        print!(
            " {:>5} {:>5.1}%",
            downstream.compared,
            downstream.agreement_rate() * 100.0
        );
    }
    println!();
}

/// Write the full evaluation as JSON.
///
/// # Errors
///
/// Returns an error if the file cannot be written or serialised.
pub fn write(path: &Path, evaluation: &ColourEvaluation) -> Result<()> {
    let json = serde_json::to_string_pretty(evaluation)?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

/// Print the Method B experiment.
pub fn print_method_b(evaluation: &MethodBEvaluation) {
    println!("\n== Method B: distance-median (pre-registered) ==");
    println!("{}", evaluation.note);

    println!("\nMethod A top-8 diagnostic for the Low/None model-box lines");
    println!(
        "  image                              ln truth    A est    conf  score  truth candidate / why not chosen"
    );
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.method_a.confidence != "high")
    {
        println!(
            "  {:<34} {:>2} {:<8} {:<8} {:<5} {:>6.3}  {}",
            line.image,
            line.line,
            line.truth,
            line.method_a.colour.as_deref().unwrap_or("none"),
            line.method_a.confidence,
            line.method_a.score,
            truth_candidate_summary(line),
        );
    }

    if let Some(sample) = evaluation
        .lines
        .iter()
        .find(|line| line.method_a.confidence != "high")
    {
        println!(
            "\nSample candidate table: {} line {}",
            sample.image, sample.line
        );
        println!("  #  colour   inside  ring   score  stroke  dist  truth");
        for (index, candidate) in sample.diagnostic.iter().enumerate() {
            println!(
                "  {:>2} {:<8} {:>6.3} {:>5.3} {:>6.3}  {:<6} {:>5.1}  {}",
                index + 1,
                candidate.colour,
                candidate.inside_share,
                candidate.ring_share,
                candidate.score,
                if candidate.stroke_accepted {
                    "yes"
                } else {
                    "no"
                },
                candidate.distance_to_truth,
                if candidate.truth_match { "yes" } else { "no" },
            );
        }
    }

    println!("\nMethod B results: plain images");
    print_method_b_table(evaluation, false);
    println!("\nMethod B results: outline images");
    print_method_b_table(evaluation, true);
    println!(
        "\nNo image in tests/corpus/real is labelled as a shadow image; there is no shadow group to report."
    );

    let a = &evaluation.method_a;
    let b = &evaluation.method_b;
    println!(
        "\nMethod A: {} lines, {} High ({} correct), {} Low ({} correct), {} None",
        a.lines, a.high, a.high_correct, a.low, a.low_correct, a.none
    );
    println!(
        "Method B: {} lines, {} High ({} correct), {} Low ({} correct), {} None",
        b.lines, b.high, b.high_correct, b.low, b.low_correct, b.none
    );
    println!(
        "success: more High {}, no wrong High {}, keeps every Method A-correct line {}",
        evaluation.success.more_high,
        evaluation.success.no_wrong_high,
        evaluation.success.keeps_method_a_correct,
    );
    if evaluation.success.method_b_wrong_high.is_empty() {
        println!("Method B wrong High: none");
    } else {
        println!("Method B wrong High:");
        for wrong in &evaluation.success.method_b_wrong_high {
            println!(
                "  {} line {}: {} (truth {})",
                wrong.image, wrong.line, wrong.estimate, wrong.truth
            );
        }
    }
    if evaluation.success.lost_correct.is_empty() {
        println!("Method A-correct lines lost by Method B: none");
    } else {
        println!("Method A-correct lines lost by Method B:");
        for lost in &evaluation.success.lost_correct {
            println!("  {lost}");
        }
    }
    println!(
        "Method B {}.",
        if evaluation.success.passed {
            "PASSED"
        } else {
            "FAILED"
        }
    );
}

fn print_method_b_table(evaluation: &MethodBEvaluation, outlined: bool) {
    println!(
        "  image                              ln truth    A est    A conf A ok  B est    B conf B ok"
    );
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.outlined == outlined)
    {
        println!(
            "  {:<34} {:>2} {:<8} {:<8} {:<5} {:<4} {:<8} {:<5} {:<4}",
            line.image,
            line.line,
            line.truth,
            line.method_a.colour.as_deref().unwrap_or("none"),
            line.method_a.confidence,
            if line.method_a_correct { "yes" } else { "no" },
            line.method_b.colour.as_deref().unwrap_or("none"),
            line.method_b.confidence,
            if line.method_b_correct { "yes" } else { "no" },
        );
    }
}

fn truth_candidate_summary(line: &MethodBLine) -> String {
    let truth_matches: Vec<(usize, &CandidateDiagnosticRecord)> = line
        .diagnostic
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.truth_match)
        .collect();
    let chosen_index = line
        .diagnostic
        .iter()
        .position(|candidate| Some(candidate.colour.as_str()) == line.method_a.colour.as_deref());
    if line.method_a_correct {
        let index = chosen_index.map_or_else(|| "?".to_string(), |index| (index + 1).to_string());
        let score_ok = line.method_a.score >= 0.05;
        let margin_ok = line.method_a.score >= 2.0 * line.method_a.runner_up;
        let reason = match (score_ok, margin_ok) {
            (false, false) => format!(
                "score {:.3} < 0.05 and < 2x runner-up {:.3}",
                line.method_a.score, line.method_a.runner_up
            ),
            (false, true) => format!("score {:.3} < 0.05", line.method_a.score),
            (true, false) => format!(
                "score {:.3} >= 0.05 but < 2x runner-up {:.3}",
                line.method_a.score, line.method_a.runner_up
            ),
            (true, true) => "score and margin both pass (unexpected)".to_string(),
        };
        return format!("chosen #{index}; Low because {reason}");
    }
    if truth_matches.is_empty() {
        return match line
            .diagnostic
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.distance_to_truth.total_cmp(&b.distance_to_truth))
        {
            Some((index, candidate)) => format!(
                "not in top 8; closest #{} {} distance {:.1}",
                index + 1,
                candidate.colour,
                candidate.distance_to_truth
            ),
            None => "not in top 8; no candidates".to_string(),
        };
    }
    let (index, candidate) = truth_matches
        .iter()
        .max_by(|(_, a), (_, b)| a.score.total_cmp(&b.score))
        .expect("a non-empty truth-match list has a best candidate");
    if !candidate.stroke_accepted {
        return format!(
            "candidate #{} {} but failed the stroke test (score {:.3}, distance {:.1})",
            index + 1,
            candidate.colour,
            candidate.score,
            candidate.distance_to_truth
        );
    }
    match chosen_index {
        Some(chosen) => format!(
            "candidate #{} {} (score {:.3}) lost to chosen #{} {} (score {:.3})",
            index + 1,
            candidate.colour,
            candidate.score,
            chosen + 1,
            line.diagnostic[chosen].colour,
            line.diagnostic[chosen].score
        ),
        None => format!(
            "candidate #{} {} (score {:.3}); chosen colour not in top 8",
            index + 1,
            candidate.colour,
            candidate.score
        ),
    }
}

/// Write the Method B experiment as JSON.
///
/// # Errors
///
/// Returns an error if the file cannot be written or serialised.
pub fn write_method_b(path: &Path, evaluation: &MethodBEvaluation) -> Result<()> {
    let json = serde_json::to_string_pretty(evaluation)?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

/// Write the full top-8 diagnostic to `tools/detector-eval/out/`.
///
/// # Errors
///
/// Returns an error if the directory or file cannot be written.
pub fn write_method_b_diagnostic(
    repo_root: &Path,
    evaluation: &MethodBEvaluation,
) -> Result<PathBuf> {
    let dir = repo_root.join("tools/detector-eval/out");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("colour-method-b-diagnostic.txt");
    let mut text = String::new();
    text.push_str("Method A top-8 candidates for the Low/None model-box lines\n");
    text.push_str("image line truth chosen conf score\n");
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.method_a.confidence != "high")
    {
        text.push_str(&format!(
            "\n{} line {} truth {} chosen {} {} score {:.3}\n",
            line.image,
            line.line,
            line.truth,
            line.method_a.colour.as_deref().unwrap_or("none"),
            line.method_a.confidence,
            line.method_a.score
        ));
        for (index, candidate) in line.diagnostic.iter().enumerate() {
            text.push_str(&format!(
                "  #{} {} inside {:.3} ring {:.3} score {:.3} stroke {} dist {:.1} truth {}\n",
                index + 1,
                candidate.colour,
                candidate.inside_share,
                candidate.ring_share,
                candidate.score,
                if candidate.stroke_accepted {
                    "yes"
                } else {
                    "no"
                },
                candidate.distance_to_truth,
                if candidate.truth_match { "yes" } else { "no" }
            ));
        }
        text.push_str(&format!("  why: {}\n", truth_candidate_summary(line)));
    }
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// Print the Method C experiment.
pub fn print_method_c(evaluation: &MethodCEvaluation) {
    println!("\n== Method C: ring-median and blend removal (pre-registered) ==");
    println!("{}", evaluation.note);

    println!("\nMethod C results: plain images");
    print_method_c_table(evaluation, false);
    println!("\nMethod C results: outline images");
    print_method_c_table(evaluation, true);

    let a = &evaluation.method_a;
    let c = &evaluation.method_c;
    println!(
        "\nMethod A: {} lines, {} High ({} correct), {} Low ({} correct), {} None",
        a.lines, a.high, a.high_correct, a.low, a.low_correct, a.none
    );
    println!(
        "Method C: {} lines, {} High ({} correct), {} Low ({} correct), {} None",
        c.lines, c.high, c.high_correct, c.low, c.low_correct, c.none
    );
    println!(
        "success: no wrong High {}, keeps every Method A-correct High {}, more correct High {} ({} vs {})",
        evaluation.success.no_wrong_high,
        evaluation.success.keeps_method_a_high,
        evaluation.success.more_correct_high,
        evaluation.success.method_c_high_correct,
        evaluation.success.method_a_high_correct,
    );
    if evaluation.success.method_c_wrong_high.is_empty() {
        println!("Method C wrong High: none");
    } else {
        println!("Method C wrong High:");
        for wrong in &evaluation.success.method_c_wrong_high {
            println!(
                "  {} line {}: {} (truth {})",
                wrong.image, wrong.line, wrong.estimate, wrong.truth
            );
        }
    }
    if evaluation.success.lost_high.is_empty() {
        println!("Method A-correct High lines lost by Method C: none");
    } else {
        println!("Method A-correct High lines lost by Method C:");
        for lost in &evaluation.success.lost_high {
            println!("  {lost}");
        }
    }
    println!(
        "Method C {}.",
        if evaluation.success.passed {
            "PASSED"
        } else {
            "FAILED"
        }
    );
}

fn print_method_c_table(evaluation: &MethodCEvaluation, outlined: bool) {
    println!(
        "  image                              ln truth    A est    A conf A ok  C est    C conf C ok"
    );
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.outlined == outlined)
    {
        println!(
            "  {:<34} {:>2} {:<8} {:<8} {:<5} {:<4} {:<8} {:<5} {:<4}",
            line.image,
            line.line,
            line.truth,
            line.method_a.colour.as_deref().unwrap_or("none"),
            line.method_a.confidence,
            if line.method_a_correct { "yes" } else { "no" },
            line.method_c.colour.as_deref().unwrap_or("none"),
            line.method_c.confidence,
            if line.method_c_correct { "yes" } else { "no" },
        );
    }
}

/// Write the Method C experiment as JSON.
///
/// # Errors
///
/// Returns an error if the file cannot be written or serialised.
pub fn write_method_c(path: &Path, evaluation: &MethodCEvaluation) -> Result<()> {
    let json = serde_json::to_string_pretty(evaluation)?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

/// Write the Method C candidate diagnostic to `tools/detector-eval/out/`.
///
/// # Errors
///
/// Returns an error if the directory or file cannot be written.
pub fn write_method_c_diagnostic(
    repo_root: &Path,
    evaluation: &MethodCEvaluation,
) -> Result<PathBuf> {
    let dir = repo_root.join("tools/detector-eval/out");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("colour-method-c-diagnostic.txt");
    let mut text = String::new();
    text.push_str("Method C per-line candidates and removal decisions\n");
    text.push_str("image line truth ring_median chosen conf score\n");
    for line in &evaluation.lines {
        text.push_str(&format!(
            "\n{} line {} truth {} ring_median {} chosen {} {} score {:.3}\n",
            line.image,
            line.line,
            line.truth,
            line.ring_median,
            line.method_c.colour.as_deref().unwrap_or("none"),
            line.method_c.confidence,
            line.method_c.score
        ));
        for (index, candidate) in line.candidates.iter().enumerate() {
            text.push_str(&format!(
                "  #{} {} score {:.3} background_like {} blend {}\n",
                index + 1,
                candidate.colour,
                candidate.score,
                if candidate.background_like {
                    "yes"
                } else {
                    "no"
                },
                if candidate.blend { "yes" } else { "no" },
            ));
        }
    }
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

pub fn print_method_d(evaluation: &MethodDEvaluation) {
    println!("\n== Method D: ring clean-up, edge crispness and enclosure (pre-registered) ==");
    println!("{}", evaluation.note);

    println!("\nMethod D results: plain images");
    print_method_d_table(evaluation, false);
    println!("\nMethod D results: outline images");
    print_method_d_table(evaluation, true);

    println!("\nTotals (37 lines):");
    println!("  method      lines high high-ok low low-ok none exact-ok");
    for (name, counts) in [
        ("A", &evaluation.method_a),
        ("C", &evaluation.method_c),
        ("D1", &evaluation.method_d1),
        ("D2", &evaluation.method_d2),
        ("D3", &evaluation.method_d3),
        ("D1+D2+D3", &evaluation.method_d),
    ] {
        println!(
            "  {:<10} {:>5} {:>4} {:>7} {:>3} {:>6} {:>4} {:>8}",
            name,
            counts.lines,
            counts.high,
            counts.high_correct,
            counts.low,
            counts.low_correct,
            counts.none,
            counts.correct
        );
    }

    let success = &evaluation.success;
    println!(
        "\nsuccess: no wrong High {}, keeps every Method C-correct High {}, more correct High {} ({} vs baseline {})",
        success.no_wrong_high,
        success.keeps_method_c_high,
        success.more_correct_high,
        success.method_d_high_correct,
        success.baseline_high,
    );
    println!(
        "Method C high-correct on this run: {}",
        success.method_c_high_correct
    );
    if success.method_d_wrong_high.is_empty() {
        println!("Method D wrong High: none");
    } else {
        println!("Method D wrong High:");
        for wrong in &success.method_d_wrong_high {
            println!(
                "  {} line {}: {} (truth {})",
                wrong.image, wrong.line, wrong.estimate, wrong.truth
            );
        }
    }
    if success.lost_high.is_empty() {
        println!("Method C-correct High lines lost by Method D: none");
    } else {
        println!("Method C-correct High lines lost by Method D:");
        for lost in &success.lost_high {
            println!("  {lost}");
        }
    }
    println!(
        "D3 changed the High/not-High answer on {} lines:",
        evaluation.d3_high_changes
    );
    for line in &evaluation.d3_high_changed_lines {
        println!("  {line}");
    }
    if evaluation.d3_removed_lines.is_empty() {
        println!("D3 removed no candidate.");
    } else {
        println!("D3 removed a candidate on these lines:");
        for line in &evaluation.d3_removed_lines {
            println!("  {line}");
        }
    }
    println!(
        "Method D {}.",
        if success.passed { "PASSED" } else { "FAILED" }
    );
}

fn print_method_d_table(evaluation: &MethodDEvaluation, outlined: bool) {
    println!(
        "  {:<34} {:>2} {:<8} {:<20} {:<20} {:<20} {:<20} {:<20} {:<20}",
        "image", "ln", "truth", "A", "C", "D1", "D2", "D3", "D1+D2+D3"
    );
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.outlined == outlined)
    {
        println!(
            "  {:<34} {:>2} {:<8} {:<20} {:<20} {:<20} {:<20} {:<20} {:<20}",
            line.image,
            line.line,
            line.truth,
            estimate_cell(&line.method_a),
            estimate_cell(&line.method_c),
            estimate_cell(&line.method_d1),
            estimate_cell(&line.method_d2),
            estimate_cell(&line.method_d3),
            estimate_cell(&line.method_d),
        );
    }
}

fn estimate_cell(record: &EstimateRecord) -> String {
    match &record.colour {
        Some(colour) => format!(
            "{} {} {}",
            colour,
            record.confidence,
            if record.correct { "Y" } else { "N" }
        ),
        None => "none".to_string(),
    }
}

/// Write the Method D experiment as JSON.
///
/// # Errors
///
/// Returns an error if the file cannot be written or serialised.
pub fn write_method_d(path: &Path, evaluation: &MethodDEvaluation) -> Result<()> {
    let json = serde_json::to_string_pretty(evaluation)?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

/// Write the Method D candidate diagnostic to `tools/detector-eval/out/`.
///
/// # Errors
///
/// Returns an error if the directory or file cannot be written.
pub fn write_method_d_diagnostic(
    repo_root: &Path,
    evaluation: &MethodDEvaluation,
) -> Result<PathBuf> {
    let dir = repo_root.join("tools/detector-eval/out");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("colour-method-d-diagnostic.txt");
    let mut text = String::new();
    text.push_str("Method D per-line candidates and removal decisions\n");
    text.push_str("image line truth ring_median chosen conf score\n");
    for line in &evaluation.lines {
        text.push_str(&format!(
            "\n{} line {} truth {} ring_median {} chosen {} {} score {:.3}\n",
            line.image,
            line.line,
            line.truth,
            line.ring_median,
            line.method_d.colour.as_deref().unwrap_or("none"),
            line.method_d.confidence,
            line.method_d.score
        ));
        for (index, candidate) in line.candidates.iter().enumerate() {
            text.push_str(&format!(
                "  #{} {} score {:.3} background_like {} blend {} blurry {} outline {}\n",
                index + 1,
                candidate.colour,
                candidate.score,
                if candidate.background_like {
                    "yes"
                } else {
                    "no"
                },
                if candidate.blend { "yes" } else { "no" },
                if candidate.blurry { "yes" } else { "no" },
                if candidate.outline { "yes" } else { "no" },
            ));
        }
        if !line.d2_removed.is_empty() {
            text.push_str(&format!("  D2 removed: {}\n", line.d2_removed.join(", ")));
        }
        if !line.d3_removed.is_empty() {
            text.push_str(&format!("  D3 removed: {}\n", line.d3_removed.join(", ")));
        }
        if !line.d3_only_removed.is_empty() {
            text.push_str(&format!(
                "  D3-only removed: {}\n",
                line.d3_only_removed.join(", ")
            ));
        }
    }
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// Print the Method E experiment.
pub fn print_method_e(evaluation: &MethodEEvaluation) {
    println!("\n== Method E: Method C + D1 + D3' (pre-registered) ==");
    println!("{}", evaluation.note);

    println!("\nMethod E results: plain images");
    print_method_e_table(evaluation, false);
    println!("\nMethod E results: outline images");
    print_method_e_table(evaluation, true);

    println!("\nTotals (37 lines):");
    println!("  method      lines high high-ok low low-ok none exact-ok");
    for (name, counts) in [
        ("A", &evaluation.method_a),
        ("C", &evaluation.method_c),
        ("D1", &evaluation.method_d1),
        ("D3'", &evaluation.method_d3_prime),
        ("E", &evaluation.method_e),
    ] {
        println!(
            "  {:<10} {:>5} {:>4} {:>7} {:>3} {:>6} {:>4} {:>8}",
            name,
            counts.lines,
            counts.high,
            counts.high_correct,
            counts.low,
            counts.low_correct,
            counts.none,
            counts.correct
        );
    }

    let success = &evaluation.success;
    println!(
        "\nsuccess: no wrong High {}, keeps every Method C-correct High {}, more correct High {} ({} vs baseline {})",
        success.no_wrong_high,
        success.keeps_method_c_high,
        success.more_correct_high,
        success.method_e_high_correct,
        success.baseline_high,
    );
    println!(
        "Method C high-correct on this run: {}",
        success.method_c_high_correct
    );
    if success.method_e_wrong_high.is_empty() {
        println!("Method E wrong High: none");
    } else {
        println!("Method E wrong High:");
        for wrong in &success.method_e_wrong_high {
            println!(
                "  {} line {}: {} (truth {})",
                wrong.image, wrong.line, wrong.estimate, wrong.truth
            );
        }
    }
    if success.lost_high.is_empty() {
        println!("Method C-correct High lines lost by Method E: none");
    } else {
        println!("Method C-correct High lines lost by Method E:");
        for lost in &success.lost_high {
            println!("  {lost}");
        }
    }
    if evaluation.d3_prime_fired_lines.is_empty() {
        println!("D3' fired on no line.");
    } else {
        println!("D3' fired on these lines:");
        for line in &evaluation.d3_prime_fired_lines {
            println!("  {line}");
        }
    }
    if !evaluation.d3_prime_confidence_changes.is_empty() {
        println!("Winning candidate confidence before and after D3':");
        for line in &evaluation.d3_prime_confidence_changes {
            println!("  {line}");
        }
    }
    println!(
        "Method E {}.",
        if success.passed { "PASSED" } else { "FAILED" }
    );

    println!("\nEnclosure diagnostic (explanation only):");
    println!(
        "  {:<34} {:>2} {:<8} {:<8} {:<8} {:>8} {:>8} {:>8}",
        "image", "ln", "truth", "cand", "outline", "D3 enc", "D3' enc", "neither"
    );
    for row in &evaluation.diagnostic {
        println!(
            "  {:<34} {:>2} {:<8} {:<8} {:<8} {:>8.3} {:>8.3} {:>8.3}",
            row.image,
            row.line,
            row.truth,
            row.candidate,
            row.outline.as_deref().unwrap_or("none"),
            row.enclosure_d3,
            row.enclosure_d3_prime,
            row.neither_d3_prime,
        );
    }
}

fn print_method_e_table(evaluation: &MethodEEvaluation, outlined: bool) {
    println!(
        "  {:<34} {:>2} {:<8} {:<20} {:<20} {:<20} {:<20}",
        "image", "ln", "truth", "C", "D1", "D3'", "E"
    );
    for line in evaluation
        .lines
        .iter()
        .filter(|line| line.outlined == outlined)
    {
        println!(
            "  {:<34} {:>2} {:<8} {:<20} {:<20} {:<20} {:<20}",
            line.image,
            line.line,
            line.truth,
            estimate_cell(&line.method_c),
            estimate_cell(&line.method_d1),
            estimate_cell(&line.method_d3_prime),
            estimate_cell(&line.method_e),
        );
    }
}

/// Write the Method E experiment as JSON.
///
/// # Errors
///
/// Returns an error if the file cannot be written or serialised.
pub fn write_method_e(path: &Path, evaluation: &MethodEEvaluation) -> Result<()> {
    let json = serde_json::to_string_pretty(evaluation)?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

/// Write the Method E candidate diagnostic to `tools/detector-eval/out/`.
///
/// # Errors
///
/// Returns an error if the directory or file cannot be written.
pub fn write_method_e_diagnostic(
    repo_root: &Path,
    evaluation: &MethodEEvaluation,
) -> Result<PathBuf> {
    let dir = repo_root.join("tools/detector-eval/out");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("colour-method-e-diagnostic.txt");
    let mut text = String::new();
    text.push_str("Method E per-line candidates and removal decisions\n");
    text.push_str("image line truth ring_median chosen conf score\n");
    for line in &evaluation.lines {
        text.push_str(&format!(
            "\n{} line {} truth {} ring_median {} chosen {} {} score {:.3}\n",
            line.image,
            line.line,
            line.truth,
            line.ring_median,
            line.method_e.colour.as_deref().unwrap_or("none"),
            line.method_e.confidence,
            line.method_e.score
        ));
        for (index, candidate) in line.candidates.iter().enumerate() {
            text.push_str(&format!(
                "  #{} {} score {:.3} background_like {} blend {} outline {}\n",
                index + 1,
                candidate.colour,
                candidate.score,
                if candidate.background_like {
                    "yes"
                } else {
                    "no"
                },
                if candidate.blend { "yes" } else { "no" },
                if candidate.outline { "yes" } else { "no" },
            ));
        }
        if !line.d3_prime_removed.is_empty() {
            text.push_str(&format!(
                "  D3' removed: {}\n",
                line.d3_prime_removed.join(", ")
            ));
        }
        if !line.d3_prime_only_removed.is_empty() {
            text.push_str(&format!(
                "  D3'-only removed: {}\n",
                line.d3_prime_only_removed.join(", ")
            ));
        }
    }
    text.push_str("\nEnclosure diagnostic (explanation only)\n");
    text.push_str("image line truth candidate outline D3_enc D3p_enc neither\n");
    for row in &evaluation.diagnostic {
        text.push_str(&format!(
            "{} line {} truth {} candidate {} outline {} D3 {:.3} D3p {:.3} neither {:.3}\n",
            row.image,
            row.line,
            row.truth,
            row.candidate,
            row.outline.as_deref().unwrap_or("none"),
            row.enclosure_d3,
            row.enclosure_d3_prime,
            row.neither_d3_prime
        ));
    }
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}
