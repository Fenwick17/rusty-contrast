//! Candidate `classical-5c1`: the shipped flat-graphic proposer with its
//! flatness gate bypassed.
//!
//! This is the existing `framecheck_core::detect::propose_text_areas` algorithm
//! run through the dev-only `propose_text_areas_ignoring_flatness` entry point.
//! It is the free classical baseline the models have to beat.

use std::collections::BTreeMap;
use std::time::Instant;

use anyhow::{Context, Result};
use detector_eval_corpus::{BoxRect, CorpusImage, decode_rgb};
use framecheck_core::detect::{DetectConfig, propose_text_areas_ignoring_flatness};
use framecheck_core::frame::Frame;

use super::CandidateOutput;

pub fn run(images: &[CorpusImage]) -> Result<CandidateOutput> {
    let mut detections = BTreeMap::new();
    let mut times_ms = BTreeMap::new();
    let config = DetectConfig::default();

    for image in images {
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0)
            .with_context(|| format!("building a frame for {}", image.name))?;

        let start = Instant::now();
        let detection = propose_text_areas_ignoring_flatness(&frame, &config);
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;

        let boxes = detection
            .proposals
            .iter()
            .map(|proposal| {
                BoxRect::new(
                    f64::from(proposal.x),
                    f64::from(proposal.y),
                    f64::from(proposal.width),
                    f64::from(proposal.height),
                    1.0,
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
        load_ms: None,
    })
}
