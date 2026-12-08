//! The candidate detectors.
//!
//! Every candidate returns the same shape: a map from image name to boxes and
//! a map from image name to per-image detection time in milliseconds. The
//! orchestrator writes each candidate's output as the common JSON format.

pub mod classical_5c1;
pub mod classical_edge;
pub mod ocrs;
pub mod paddle;

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::Result;
use detector_eval_corpus::{BoxRect, CorpusImage};

/// One candidate's output over the whole corpus.
#[derive(Debug, Clone, Default)]
pub struct CandidateOutput {
    pub detections: BTreeMap<String, Vec<BoxRect>>,
    pub times_ms: BTreeMap<String, f64>,
    /// Raw probability maps, when a candidate was asked to keep them.
    pub prob_maps: BTreeMap<String, ProbMap>,
    /// Raw float32 probability maps, when a candidate was asked to keep them.
    pub raw_prob_maps: BTreeMap<String, RawProbMap>,
    /// Model load time, when the candidate has a model.
    pub load_ms: Option<f64>,
}

/// A raw float32 probability map written by the Node detector.
#[derive(Debug, Clone)]
pub struct RawProbMap {
    pub width: u32,
    pub height: u32,
    pub path: PathBuf,
}

/// A raw 8-bit grayscale probability map written by the Node detector.
#[derive(Debug, Clone)]
pub struct ProbMap {
    pub width: u32,
    pub height: u32,
    pub path: PathBuf,
}

/// Where the evaluation finds its inputs.
#[derive(Debug, Clone)]
pub struct EvalPaths {
    pub repo_root: std::path::PathBuf,
    pub models_dir: std::path::PathBuf,
    pub node_script: std::path::PathBuf,
    pub output_dir: std::path::PathBuf,
}

impl EvalPaths {
    #[must_use]
    pub fn new(repo_root: std::path::PathBuf) -> Self {
        let tools = repo_root.join("tools/detector-eval");
        let output_dir = repo_root.join("target/detector-eval");
        Self {
            models_dir: tools.join("models"),
            node_script: tools.join("node/paddle_detect.mjs"),
            output_dir,
            repo_root,
        }
    }
}

/// Metadata shown in the report.
#[derive(Debug, Clone)]
pub struct CandidateMeta {
    pub licence: &'static str,
    pub source: &'static str,
    pub notes: &'static str,
    pub model_path: Option<std::path::PathBuf>,
}

/// Run one candidate over the corpus.
pub fn run(candidate: &str, images: &[CorpusImage], paths: &EvalPaths) -> Result<CandidateOutput> {
    match candidate {
        "classical-5c1" => classical_5c1::run(images),
        "classical-edge" => classical_edge::run(images),
        "ocrs" => ocrs::run(images, &paths.models_dir.join("ocrs-text-detection.onnx")),
        "paddle-tiny" => paddle::run(
            images,
            &paths.models_dir.join("paddle-tiny-det.onnx"),
            "paddle-tiny",
            paths,
        ),
        "paddle-small" => paddle::run(
            images,
            &paths.models_dir.join("paddle-small-det.onnx"),
            "paddle-small",
            paths,
        ),
        other => anyhow::bail!("unknown candidate {other}"),
    }
}
