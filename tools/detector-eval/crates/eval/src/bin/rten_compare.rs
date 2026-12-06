//! Compare RTen's probability map with onnxruntime's on every corpus image.
//!
//! This is development tooling for the Slice 5c.2-1c runtime spike. It loads
//! the `.rten` model with the `rten` crate, runs the same preprocessing as
//! `node/paddle_detect.mjs`, and compares the raw float32 probability map with
//! the one onnxruntime wrote to `--onnx-prob-dir`.
//!
//! Usage (from the repository root, after `cargo eval-detect` and the Node raw
//! probability dump):
//!
//! ```sh
//! cargo run --manifest-path tools/detector-eval/Cargo.toml --release \
//!   -p detector-eval --bin rten-compare -- \
//!   --model tools/detector-eval/models/paddle-tiny-det.rten \
//!   --manifest target/detector-eval/paddle-input/paddle-tiny/manifest.json \
//!   --onnx-prob-dir target/detector-eval/experiments/prob-raw \
//!   --out target/detector-eval/rten-compare.json
//! ```

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use rten::{Model, Value};
use serde::{Deserialize, Serialize};

/// ImageNet channel means, in BGR order, matching `paddle_detect.mjs`.
const MEAN_BGR: [f32; 3] = [0.406, 0.456, 0.485];
/// ImageNet channel standard deviations, in BGR order.
const STD_BGR: [f32; 3] = [0.225, 0.224, 0.229];

#[derive(Debug, Deserialize)]
struct Manifest {
    images: Vec<ManifestImage>,
}

#[derive(Debug, Deserialize)]
struct ManifestImage {
    name: String,
    rgb: PathBuf,
    width: u32,
    height: u32,
}

#[derive(Debug, Serialize)]
struct ImageDiff {
    image: String,
    width: u32,
    height: u32,
    max_abs_diff: f64,
    mean_abs_diff: f64,
    /// Pixels whose absolute difference exceeds 1e-4.
    pixels_over_1e4: usize,
    pixels: usize,
    rten_ms: f64,
}

#[derive(Debug, Serialize)]
struct Report {
    model: String,
    images: Vec<ImageDiff>,
    max_abs_diff: f64,
    mean_abs_diff: f64,
    pixels_over_1e4: usize,
    pixels: usize,
    median_rten_ms: f64,
    note: String,
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut model_path = PathBuf::from("tools/detector-eval/models/paddle-tiny-det.rten");
    let mut manifest_path =
        PathBuf::from("target/detector-eval/paddle-input/paddle-tiny/manifest.json");
    let mut onnx_prob_dir = PathBuf::from("target/detector-eval/experiments/prob-raw");
    let mut out_path = PathBuf::from("target/detector-eval/rten-compare.json");

    while let Some(flag) = args.next() {
        let value = args
            .next()
            .with_context(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--model" => model_path = PathBuf::from(value),
            "--manifest" => manifest_path = PathBuf::from(value),
            "--onnx-prob-dir" => onnx_prob_dir = PathBuf::from(value),
            "--out" => out_path = PathBuf::from(value),
            other => bail!("unknown argument {other}"),
        }
    }

    let model = Model::load_file(&model_path)
        .with_context(|| format!("loading {}", model_path.display()))?;
    let text = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("reading {}", manifest_path.display()))?;
    let manifest: Manifest = serde_json::from_str(&text)
        .with_context(|| format!("parsing {}", manifest_path.display()))?;

    let mut images = Vec::with_capacity(manifest.images.len());
    let mut times = Vec::with_capacity(manifest.images.len());
    let mut worst = 0.0f64;
    let mut sum = 0.0f64;
    let mut count = 0usize;
    let mut pixels_over_1e4 = 0usize;

    for image in &manifest.images {
        let rgb = std::fs::read(&image.rgb)
            .with_context(|| format!("reading {}", image.rgb.display()))?;
        let expected = image.width as usize * image.height as usize * 3;
        ensure!(
            rgb.len() == expected,
            "{} is {} bytes, expected {} for {}x{}",
            image.rgb.display(),
            rgb.len(),
            expected,
            image.width,
            image.height
        );

        let input = to_tensor(&rgb, image.width, image.height)?;
        let start = Instant::now();
        let output = model
            .run_one(input.into(), None)
            .with_context(|| format!("running RTen on {}", image.name))?;
        let rten_ms = start.elapsed().as_secs_f64() * 1000.0;

        let view = output
            .as_tensor_view::<f32>()
            .context("RTen output is not an f32 tensor")?;
        let data = view
            .data()
            .context("RTen output tensor is not contiguous")?;
        ensure!(
            data.len() == image.width as usize * image.height as usize,
            "RTen output has {} values for a {}x{} input",
            data.len(),
            image.width,
            image.height
        );

        let onnx_path = onnx_prob_dir.join(format!("{}.f32", safe_name(&image.name)));
        let onnx_bytes = std::fs::read(&onnx_path)
            .with_context(|| format!("reading {}", onnx_path.display()))?;
        ensure!(
            onnx_bytes.len() == data.len() * 4,
            "{} is {} bytes, expected {}",
            onnx_path.display(),
            onnx_bytes.len(),
            data.len() * 4
        );

        let mut max_abs = 0.0f64;
        let mut image_sum = 0.0f64;
        let mut image_over_1e4 = 0usize;
        for (index, &rten_value) in data.iter().enumerate() {
            let offset = index * 4;
            let onnx_value = f32::from_le_bytes([
                onnx_bytes[offset],
                onnx_bytes[offset + 1],
                onnx_bytes[offset + 2],
                onnx_bytes[offset + 3],
            ]);
            let diff = f64::from((rten_value - onnx_value).abs());
            max_abs = max_abs.max(diff);
            image_sum += diff;
            if diff > 1e-4 {
                image_over_1e4 += 1;
            }
        }
        let mean_abs = image_sum / data.len() as f64;
        worst = worst.max(max_abs);
        sum += image_sum;
        count += data.len();
        pixels_over_1e4 += image_over_1e4;
        times.push(rten_ms);

        images.push(ImageDiff {
            image: image.name.clone(),
            width: image.width,
            height: image.height,
            max_abs_diff: max_abs,
            mean_abs_diff: mean_abs,
            pixels_over_1e4: image_over_1e4,
            pixels: data.len(),
            rten_ms,
        });
    }

    times.sort_by(f64::total_cmp);
    let median_rten_ms = if times.is_empty() {
        0.0
    } else {
        times[times.len() / 2]
    };
    let report = Report {
        model: model_path.display().to_string(),
        images,
        max_abs_diff: worst,
        mean_abs_diff: if count == 0 { 0.0 } else { sum / count as f64 },
        pixels_over_1e4,
        pixels: count,
        median_rten_ms,
        note: "RTen runs the same BGR/ImageNet preprocessing as paddle_detect.mjs. The ONNX \
               reference is the raw float32 probability map from onnxruntime-node, not the \
               8-bit picture."
            .to_string(),
    };

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(&out_path, serde_json::to_string_pretty(&report)?)
        .with_context(|| format!("writing {}", out_path.display()))?;

    println!(
        "RTen vs onnxruntime over {} images: max |diff| {:.3e}, mean |diff| {:.3e}, \
         {} / {} pixels over 1e-4, median RTen {:.1} ms",
        report.images.len(),
        report.max_abs_diff,
        report.mean_abs_diff,
        report.pixels_over_1e4,
        report.pixels,
        report.median_rten_ms
    );
    for image in &report.images {
        println!(
            "  {:<28} max {:.3e} mean {:.3e} over1e4 {} rten {:.1} ms",
            image.image,
            image.max_abs_diff,
            image.mean_abs_diff,
            image.pixels_over_1e4,
            image.rten_ms
        );
    }
    println!("wrote {}", out_path.display());
    Ok(())
}

/// Build the `[1, 3, height, width]` NCHW tensor exactly as the Node detector.
fn to_tensor(rgb: &[u8], width: u32, height: u32) -> Result<Value> {
    let plane = width as usize * height as usize;
    let mut data = vec![0.0f32; 3 * plane];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let source = (y * width as usize + x) * 3;
            let target = y * width as usize + x;
            let r = f32::from(rgb[source]) / 255.0;
            let g = f32::from(rgb[source + 1]) / 255.0;
            let b = f32::from(rgb[source + 2]) / 255.0;
            data[target] = (b - MEAN_BGR[0]) / STD_BGR[0];
            data[plane + target] = (g - MEAN_BGR[1]) / STD_BGR[1];
            data[2 * plane + target] = (r - MEAN_BGR[2]) / STD_BGR[2];
        }
    }
    Value::from_shape(&[1, 3, height as usize, width as usize], data)
        .map_err(|error| anyhow::anyhow!("building the input tensor: {error}"))
}

/// The same filename sanitisation as `paddle_detect.mjs`.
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
