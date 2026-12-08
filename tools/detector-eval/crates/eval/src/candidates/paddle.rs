//! Candidate `paddle-tiny` / `paddle-small`: PP-OCRv6 ONNX detection.
//!
//! The Rust side only prepares inputs and invokes the Node script; the model
//! runs in `onnxruntime-node`. The Node script thresholds the probability map,
//! labels connected components, unclips the boxes and merges boxes on the same
//! line. Boxes come back in original image pixels.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use detector_eval_corpus::{BoxRect, CorpusImage, decode_rgb, resize_long_side_multiple};
use serde::Deserialize;

use super::CandidateOutput;
use super::EvalPaths;
use super::ProbMap;
use super::RawProbMap;

/// The longer side is capped at this many pixels before detection.
pub const LONG_SIDE_CAP: u32 = 960;
/// PP-OCRv6 needs input dimensions that are multiples of 32.
const SIZE_MULTIPLE: u32 = 32;

/// DBNet post-process settings passed to the Node script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    /// Pixel probability threshold for the binary map.
    pub thresh: f64,
    /// Minimum mean probability of a connected component.
    pub box_thresh: f64,
    /// DBNet unclip ratio.
    pub unclip_ratio: f64,
}

/// The settings used by Slice 5c.2-1 before this follow-up.
pub const SLICE_5C2_1_THRESHOLDS: Thresholds = Thresholds {
    thresh: 0.2,
    box_thresh: 0.4,
    unclip_ratio: 1.4,
};

/// The PaddleOCR reference defaults for DBNet detection.
pub const PADDLEOCR_DEFAULT_THRESHOLDS: Thresholds = Thresholds {
    thresh: 0.3,
    box_thresh: 0.6,
    unclip_ratio: 1.5,
};

/// The chosen settings. The follow-up evaluation found that the PaddleOCR
/// defaults match the old recall and precision and improve real coverage, so
/// the main candidate run uses them.
pub const CHOSEN_THRESHOLDS: Thresholds = PADDLEOCR_DEFAULT_THRESHOLDS;

/// Options for one run of a paddle candidate.
#[derive(Debug, Clone)]
pub struct Options {
    pub cap: u32,
    pub thresholds: Thresholds,
    /// When set, the Node script writes each raw probability map as an 8-bit
    /// grayscale file into this directory and returns its dimensions.
    pub prob_dir: Option<PathBuf>,
    /// When set, the Node script writes each raw float32 probability map into
    /// this directory. The shipped post-process reads these to reproduce the
    /// exact boxes the app uses.
    pub prob_raw_dir: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            cap: LONG_SIDE_CAP,
            thresholds: CHOSEN_THRESHOLDS,
            prob_dir: None,
            prob_raw_dir: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct PaddleResult {
    image: String,
    boxes: Vec<BoxRect>,
    time_ms: f64,
    #[serde(default)]
    prob: Option<ProbInfo>,
}

#[derive(Debug, Deserialize)]
struct ProbInfo {
    width: u32,
    height: u32,
    file: String,
}

pub fn run(
    images: &[CorpusImage],
    model_path: &Path,
    candidate: &str,
    paths: &EvalPaths,
) -> Result<CandidateOutput> {
    let input_dir = paths.output_dir.join("paddle-input").join(candidate);
    let out_path = paths
        .output_dir
        .join("detections")
        .join(format!("{candidate}.json"));
    // The colour evaluation reads the raw float32 maps with the shipped
    // post-process. Keep them for paddle-tiny, the selected model, in the
    // documented `experiments/prob-raw` directory. The 8-bit maps are useful
    // for pictures and are kept per candidate so they do not overwrite.
    let options = Options {
        prob_dir: Some(paths.output_dir.join("experiments/prob").join(candidate)),
        prob_raw_dir: (candidate == "paddle-tiny")
            .then(|| paths.output_dir.join("experiments/prob-raw")),
        ..Options::default()
    };
    run_with(
        images, model_path, candidate, paths, &options, &input_dir, &out_path,
    )
}

/// Run a paddle candidate with explicit post-process settings and paths.
pub fn run_with(
    images: &[CorpusImage],
    model_path: &Path,
    candidate: &str,
    paths: &EvalPaths,
    options: &Options,
    input_dir: &Path,
    out_path: &Path,
) -> Result<CandidateOutput> {
    if !model_path.exists() {
        bail!(
            "{candidate} model not found at {}; run tools/detector-eval/download-models.sh",
            model_path.display()
        );
    }

    let node_modules = paths.repo_root.join("tools/detector-eval/node_modules");
    if !node_modules.join("onnxruntime-node").exists() {
        bail!(
            "onnxruntime-node is not installed; run `npm install` in {}",
            paths.repo_root.join("tools/detector-eval").display()
        );
    }

    std::fs::create_dir_all(input_dir)
        .with_context(|| format!("creating {}", input_dir.display()))?;

    let mut manifest_images = Vec::with_capacity(images.len());
    let mut raw_prob_maps = BTreeMap::new();
    for image in images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let resized = resize_long_side_multiple(&rgb, options.cap, SIZE_MULTIPLE);
        let (width, height) = resized.dimensions();
        let rgb_path = input_dir.join(format!("{}.rgb", safe_name(&image.name)));
        std::fs::write(&rgb_path, resized.as_raw())
            .with_context(|| format!("writing {}", rgb_path.display()))?;
        if let Some(raw_dir) = &options.prob_raw_dir {
            raw_prob_maps.insert(
                image.name.clone(),
                RawProbMap {
                    width,
                    height,
                    path: raw_dir.join(format!("{}.f32", safe_name(&image.name))),
                },
            );
        }
        manifest_images.push(serde_json::json!({
            "name": image.name,
            "rgb": rgb_path,
            "width": width,
            "height": height,
            "orig_width": image.width,
            "orig_height": image.height,
        }));
    }

    let manifest_path = input_dir.join("manifest.json");
    let manifest = serde_json::json!({ "images": manifest_images });
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)
        .with_context(|| format!("writing {}", manifest_path.display()))?;

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }

    let mut command = Command::new("node");
    command
        .arg(&paths.node_script)
        .arg("--model")
        .arg(model_path)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--out")
        .arg(out_path)
        .arg("--thresh")
        .arg(options.thresholds.thresh.to_string())
        .arg("--box-thresh")
        .arg(options.thresholds.box_thresh.to_string())
        .arg("--unclip-ratio")
        .arg(options.thresholds.unclip_ratio.to_string());
    if let Some(prob_dir) = &options.prob_dir {
        command.arg("--prob-dir").arg(prob_dir);
    }
    if let Some(prob_raw_dir) = &options.prob_raw_dir {
        command.arg("--prob-raw-dir").arg(prob_raw_dir);
    }

    let process_start = std::time::Instant::now();
    let status = command.status().with_context(|| {
        format!(
            "running node; install the Node dependencies with `npm install` in {}",
            paths.repo_root.join("tools/detector-eval").display()
        )
    })?;
    let process_ms = process_start.elapsed().as_secs_f64() * 1000.0;
    if !status.success() {
        bail!("the Node paddle detector exited with {status}");
    }

    let text = std::fs::read_to_string(out_path)
        .with_context(|| format!("reading {}", out_path.display()))?;
    let results: Vec<PaddleResult> =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", out_path.display()))?;

    let mut detections = BTreeMap::new();
    let mut times_ms = BTreeMap::new();
    let mut prob_maps = BTreeMap::new();
    let mut inference_ms = 0.0;
    for result in results {
        inference_ms += result.time_ms;
        if let Some(prob) = result.prob {
            prob_maps.insert(
                result.image.clone(),
                ProbMap {
                    width: prob.width,
                    height: prob.height,
                    path: PathBuf::from(prob.file),
                },
            );
        }
        detections.insert(result.image.clone(), result.boxes);
        times_ms.insert(result.image, result.time_ms);
    }

    Ok(CandidateOutput {
        detections,
        times_ms,
        prob_maps,
        raw_prob_maps,
        // The Node process includes model load and startup; subtract the
        // per-image inference time to report the load cost.
        load_ms: Some((process_ms - inference_ms).max(0.0)),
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
