//! Candidate `paddle-tiny` / `paddle-small`: PP-OCRv6 ONNX detection.
//!
//! The Rust side only prepares inputs and invokes the Node script; the model
//! runs in `onnxruntime-node`. The Node script thresholds the probability map,
//! labels connected components, unclips the boxes and merges boxes on the same
//! line. Boxes come back in original image pixels.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use detector_eval_corpus::{BoxRect, CorpusImage, decode_rgb, resize_long_side_multiple};
use serde::Deserialize;

use super::CandidateOutput;
use super::EvalPaths;

/// The longer side is capped at this many pixels before detection.
const LONG_SIDE_CAP: u32 = 960;
/// PP-OCRv6 needs input dimensions that are multiples of 32.
const SIZE_MULTIPLE: u32 = 32;

#[derive(Debug, Deserialize)]
struct PaddleResult {
    image: String,
    boxes: Vec<BoxRect>,
    time_ms: f64,
}

pub fn run(
    images: &[CorpusImage],
    model_path: &Path,
    candidate: &str,
    paths: &EvalPaths,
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

    let input_dir = paths.output_dir.join("paddle-input").join(candidate);
    std::fs::create_dir_all(&input_dir)
        .with_context(|| format!("creating {}", input_dir.display()))?;

    let mut manifest_images = Vec::with_capacity(images.len());
    for image in images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let resized = resize_long_side_multiple(&rgb, LONG_SIDE_CAP, SIZE_MULTIPLE);
        let (width, height) = resized.dimensions();
        let rgb_path = input_dir.join(format!("{}.rgb", safe_name(&image.name)));
        std::fs::write(&rgb_path, resized.as_raw())
            .with_context(|| format!("writing {}", rgb_path.display()))?;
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

    let out_path = paths
        .output_dir
        .join("detections")
        .join(format!("{candidate}.json"));
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }

    let process_start = std::time::Instant::now();
    let status = Command::new("node")
        .arg(&paths.node_script)
        .arg("--model")
        .arg(model_path)
        .arg("--manifest")
        .arg(&manifest_path)
        .arg("--out")
        .arg(&out_path)
        .status()
        .with_context(|| {
            format!(
                "running node; install the Node dependencies with `npm install` in {}",
                paths.repo_root.join("tools/detector-eval").display()
            )
        })?;
    let process_ms = process_start.elapsed().as_secs_f64() * 1000.0;
    if !status.success() {
        bail!("the Node paddle detector exited with {status}");
    }

    let text = std::fs::read_to_string(&out_path)
        .with_context(|| format!("reading {}", out_path.display()))?;
    let results: Vec<PaddleResult> =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", out_path.display()))?;

    let mut detections = BTreeMap::new();
    let mut times_ms = BTreeMap::new();
    let mut inference_ms = 0.0;
    for result in results {
        inference_ms += result.time_ms;
        detections.insert(result.image.clone(), result.boxes);
        times_ms.insert(result.image, result.time_ms);
    }

    Ok(CandidateOutput {
        detections,
        times_ms,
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
