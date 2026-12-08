//! Candidate `ocrs`: detection only, native Rust.
//!
//! The engine is built with only the detection model. `detect_words` returns
//! word boxes; `find_text_lines` groups them into lines, and each line's union
//! box is reported so the output matches the labelled "one box per line"
//! ground truth. No recognition model is loaded.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use detector_eval_corpus::{BoxRect, CorpusImage, decode_rgb, resize_long_side, scale_box};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::Model;

use super::CandidateOutput;

/// The longer side is capped at this many pixels before detection.
const LONG_SIDE_CAP: u32 = 960;

pub fn run(images: &[CorpusImage], model_path: &Path) -> Result<CandidateOutput> {
    if !model_path.exists() {
        bail!(
            "ocrs detection model not found at {}; run tools/detector-eval/download-models.sh",
            model_path.display()
        );
    }

    let load_start = Instant::now();
    let model = Model::load_file(model_path)
        .with_context(|| format!("loading {}", model_path.display()))?;
    let params = OcrEngineParams {
        detection_model: Some(model),
        ..Default::default()
    };
    let engine = OcrEngine::new(params).context("building the ocrs engine")?;
    let load_ms = load_start.elapsed().as_secs_f64() * 1000.0;

    let mut detections = BTreeMap::new();
    let mut times_ms = BTreeMap::new();

    for image in images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let resized = resize_long_side(&rgb, LONG_SIDE_CAP);
        let (resized_width, resized_height) = resized.dimensions();

        let start = Instant::now();
        let source = ImageSource::from_bytes(resized.as_raw(), (resized_width, resized_height))
            .with_context(|| format!("preparing {}", image.name))?;
        let input = engine
            .prepare_input(source)
            .with_context(|| format!("preprocessing {}", image.name))?;
        let words = engine
            .detect_words(&input)
            .with_context(|| format!("detecting words in {}", image.name))?;
        let lines = engine.find_text_lines(&input, &words);
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;

        let boxes = lines
            .iter()
            .filter_map(|line| union_box(line))
            .map(|box_rect| {
                scale_box(
                    &box_rect,
                    (resized_width, resized_height),
                    (image.width, image.height),
                )
            })
            .collect();
        detections.insert(image.name.clone(), boxes);
        times_ms.insert(image.name.clone(), elapsed);
    }

    Ok(CandidateOutput {
        detections,
        times_ms,
        prob_maps: BTreeMap::new(),
        raw_prob_maps: BTreeMap::new(),
        load_ms: Some(load_ms),
    })
}

fn union_box(line: &[rten_imageproc::RotatedRect]) -> Option<BoxRect> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for rect in line {
        for corner in rect.corners() {
            min_x = min_x.min(corner.x);
            min_y = min_y.min(corner.y);
            max_x = max_x.max(corner.x);
            max_y = max_y.max(corner.y);
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    Some(BoxRect::new(
        f64::from(min_x),
        f64::from(min_y),
        f64::from(max_x - min_x),
        f64::from(max_y - min_y),
        1.0,
    ))
}
