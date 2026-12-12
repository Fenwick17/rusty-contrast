//! Detector evaluation spike (Slice 5c.2-1).
//!
//! Run from the repository root with `cargo eval-detect`. The command
//! regenerates the synthetic corpus, runs every available candidate, scores
//! the results and writes `target/detector-eval/index.html` and
//! `target/detector-eval/results.json`.
//!
//! This is development tooling. It is not part of the shipped app and no
//! candidate is integrated here.

mod candidates;
mod colour_box_robustness;
mod colour_box_robustness_jk;
mod colour_estimate;
mod colour_eval;
mod colour_failures;
mod colour_method_b;
mod colour_method_c;
mod colour_method_d;
mod colour_method_e;
mod experiments;
mod local_box_diagnostic;
mod refine;
mod report;
mod score;
mod unclip;
mod unclip_recall;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use detector_eval_corpus::{
    CorpusImage, Kind, generate_synthetic, load_real_corpus, load_synthetic_corpus,
};

use candidates::{CandidateMeta, EvalPaths};
use report::{CandidateReport, CorpusSummary, ImageCandidateReport, ImageReport, Results};
use score::{Aggregate, ImageScore, TaggedImage};

/// The candidates, in report order.
const CANDIDATES: [&str; 5] = [
    "classical-5c1",
    "classical-edge",
    "ocrs",
    "paddle-tiny",
    "paddle-small",
];

/// The longer side cap used by the model candidates.
const LONG_SIDE_CAP: u32 = 960;

struct ImageResult {
    kind: Kind,
    tags: Vec<String>,
    score: ImageScore,
    time_ms: Option<f64>,
}

fn main() -> Result<()> {
    let repo_root = repo_root()?;
    let paths = EvalPaths::new(repo_root.clone());

    // `--local-image` runs the colour diagnostic on explicit boxes on a local
    // image that is not in the corpus.
    if std::env::args().any(|arg| arg == "--local-image") {
        return local_box_diagnostic_report(&repo_root);
    }

    // `--colour-only` regenerates only the text-colour evaluation and its
    // paddle-tiny probability maps. The full run still does everything.
    if std::env::args().any(|arg| arg == "--colour-only") {
        return colour_only(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--colour-method-b") {
        return colour_method_b(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--colour-method-c") {
        return colour_method_c(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--colour-method-d") {
        return colour_method_d(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--colour-method-e") {
        return colour_method_e(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--colour-failures") {
        return colour_failures_report(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--box-robustness") {
        return box_robustness(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--box-robustness-jk") {
        return box_robustness_jk(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--unclip-ratio") {
        return unclip_ratio(&repo_root, &paths);
    }

    if std::env::args().any(|arg| arg == "--unclip-recall") {
        return unclip_recall(&repo_root, &paths);
    }

    generate_synthetic(&repo_root).context("generating the synthetic corpus")?;
    let mut images = load_real_corpus(&repo_root).context("loading the real corpus")?;
    let real_count = images.len();
    let synthetic = load_synthetic_corpus(&repo_root).context("loading the synthetic corpus")?;
    let synthetic_count = synthetic.len();
    images.extend(synthetic);

    println!("corpus: {real_count} real images, {synthetic_count} synthetic fixtures");

    let mut image_reports: Vec<ImageReport> = images
        .iter()
        .map(|image| ImageReport {
            name: image.name.clone(),
            kind: image.kind.label().to_string(),
            tags: image.tags.clone(),
            scene_text: image.scene_text,
            width: image.width,
            height: image.height,
            labels: image.labels.clone(),
            candidates: BTreeMap::new(),
        })
        .collect();

    let mut candidate_reports = Vec::with_capacity(CANDIDATES.len());
    let mut outputs: BTreeMap<String, candidates::CandidateOutput> = BTreeMap::new();
    for name in CANDIDATES {
        let meta = metadata(name, &paths);
        let model_size_bytes = meta.model_path.map_or(0, |path| file_size(&path));
        let output = candidates::run(name, &images, &paths);
        let (available, error, output) = match output {
            Ok(output) => (true, None, Some(output)),
            Err(error) => (false, Some(format!("{error:#}")), None),
        };
        if let Some(error) = &error {
            println!("{name}: not run: {error}");
        } else if let Some(output) = &output {
            write_detections(&paths.output_dir, name, &images, output)?;
            outputs.insert(name.to_string(), output.clone());
        }

        let mut results = Vec::new();
        for (index, image) in images.iter().enumerate() {
            let boxes = output
                .as_ref()
                .and_then(|output| output.detections.get(&image.name))
                .cloned()
                .unwrap_or_default();
            let time_ms = output
                .as_ref()
                .and_then(|output| output.times_ms.get(&image.name))
                .copied();
            let image_score =
                available.then(|| score::score_image(&image.labels, &boxes, image.scene_text));
            if let Some(image_score) = image_score {
                results.push(ImageResult {
                    kind: image.kind,
                    tags: image.tags.clone(),
                    score: image_score,
                    time_ms,
                });
            }
            image_reports[index].candidates.insert(
                name.to_string(),
                ImageCandidateReport {
                    boxes,
                    score: image_score,
                    time_ms,
                    error: error.clone(),
                },
            );
        }

        let overall = aggregate(&results, |_| true);
        let real = aggregate(&results, |result| result.kind == Kind::Real);
        let synthetic = aggregate(&results, |result| result.kind == Kind::Synthetic);
        // Per-tag aggregates are split by kind. Mixing synthetic fixtures into
        // the real tag columns made the figures impossible to reproduce from
        // the real corpus (for example, `small` had three images, only one of
        // them real).
        let real_tagged: Vec<TaggedImage> = results
            .iter()
            .filter(|result| result.kind == Kind::Real)
            .map(|result| TaggedImage {
                tags: result.tags.clone(),
                score: result.score,
                time_ms: result.time_ms,
            })
            .collect();
        let synthetic_tagged: Vec<TaggedImage> = results
            .iter()
            .filter(|result| result.kind == Kind::Synthetic)
            .map(|result| TaggedImage {
                tags: result.tags.clone(),
                score: result.score,
                time_ms: result.time_ms,
            })
            .collect();
        let by_tag_real = score::aggregate_by_tag(&real_tagged);
        let by_tag_synthetic = score::aggregate_by_tag(&synthetic_tagged);

        candidate_reports.push(CandidateReport {
            name: name.to_string(),
            licence: meta.licence.to_string(),
            source: meta.source.to_string(),
            notes: meta.notes.to_string(),
            model_size_bytes,
            available,
            error,
            load_ms: output.as_ref().and_then(|output| output.load_ms),
            overall,
            real,
            synthetic,
            by_tag_real,
            by_tag_synthetic,
        });
    }

    let thresholds = experiments::threshold_comparison(&images, &paths);
    let diagnosis = experiments::diagnosis(&images, &paths);
    let padding = experiments::padding(&outputs, &images);
    let unlabelled = experiments::unlabelled(&outputs, &images);
    let refinement = experiments::refinement(&outputs, &images);

    // Slice 5c.2-3a: text colour estimation. This reads the labelled real
    // images directly. Model boxes are used when the model candidates ran.
    let colour = colour_eval::run(&repo_root, outputs.get("paddle-tiny"))
        .context("evaluating text colour estimates")?;
    colour_eval::print(&colour);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    colour_eval::write(&paths.output_dir.join("colour-estimate.json"), &colour)?;

    let results = Results {
        corpus: CorpusSummary {
            real_images: real_count,
            synthetic_images: synthetic_count,
            long_side_cap: LONG_SIDE_CAP,
            note: "The real corpus is small (8 images, three of them the same photo \
                   with different text treatments), so conclusions are indicative."
                .to_string(),
        },
        candidates: candidate_reports,
        images: image_reports,
        thresholds,
        diagnosis,
        padding,
        unlabelled,
        refinement,
    };

    report::write(&results, &images, &paths.output_dir)?;
    print_summary(&results);
    println!(
        "\nwrote {}, {} and {}",
        paths.output_dir.join("index.html").display(),
        paths.output_dir.join("results.json").display(),
        paths.output_dir.join("colour-estimate.json").display()
    );
    Ok(())
}

fn local_box_diagnostic_report(repo_root: &Path) -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut images: Vec<local_box_diagnostic::LocalImage> = Vec::new();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--local-image" => {
                index += 1;
                images.push(local_box_diagnostic::LocalImage {
                    path: PathBuf::from(args.get(index).context("--local-image needs a path")?),
                    boxes: Vec::new(),
                    truths: Vec::new(),
                });
            }
            "--box" => {
                index += 1;
                let area = parse_box(args.get(index).context("--box needs x,y,w,h")?)?;
                images
                    .last_mut()
                    .context("--box must follow --local-image")?
                    .boxes
                    .push(area);
            }
            "--truth" => {
                index += 1;
                let truth = parse_truth(args.get(index).context("--truth needs #rrggbb")?)?;
                images
                    .last_mut()
                    .context("--truth must follow --local-image")?
                    .truths
                    .push(truth);
            }
            _ => {}
        }
        index += 1;
    }
    if images.is_empty() {
        anyhow::bail!("--local-image is required");
    }
    let path = local_box_diagnostic::run(repo_root, &images)
        .context("writing the local box diagnostic")?;
    println!("wrote {}", path.display());
    Ok(())
}

fn parse_box(text: &str) -> Result<framecheck_core::report::AreaBox> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 4 {
        anyhow::bail!("--box must be x,y,w,h");
    }
    let parse = |part: &str| -> Result<u32> {
        part.trim()
            .parse::<u32>()
            .with_context(|| format!("parsing box value {part:?}"))
    };
    Ok(framecheck_core::report::AreaBox {
        x: parse(parts[0])?,
        y: parse(parts[1])?,
        width: parse(parts[2])?,
        height: parse(parts[3])?,
    })
}

fn parse_truth(text: &str) -> Result<framecheck_core::Rgb8> {
    let text = text.strip_prefix('#').unwrap_or(text);
    if text.len() != 6 {
        anyhow::bail!("--truth must be #rrggbb");
    }
    let parse = |range: std::ops::Range<usize>| -> Result<u8> {
        u8::from_str_radix(&text[range], 16).with_context(|| format!("parsing truth {text:?}"))
    };
    Ok(framecheck_core::Rgb8::new(
        parse(0..2)?,
        parse(2..4)?,
        parse(4..6)?,
    ))
}

fn colour_method_b(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("method-b: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the Method B experiment")?;
    let evaluation =
        colour_eval::run_method_b(repo_root, Some(&output)).context("evaluating Method B")?;
    colour_eval::print_method_b(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    colour_eval::write_method_b(&paths.output_dir.join("colour-method-b.json"), &evaluation)?;
    let diagnostic = colour_eval::write_method_b_diagnostic(repo_root, &evaluation)?;
    println!(
        "\nwrote {} and {}",
        paths.output_dir.join("colour-method-b.json").display(),
        diagnostic.display()
    );
    Ok(())
}

fn colour_method_c(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("method-c: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the Method C experiment")?;
    let evaluation =
        colour_eval::run_method_c(repo_root, Some(&output)).context("evaluating Method C")?;
    colour_eval::print_method_c(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    colour_eval::write_method_c(&paths.output_dir.join("colour-method-c.json"), &evaluation)?;
    let diagnostic = colour_eval::write_method_c_diagnostic(repo_root, &evaluation)?;
    println!(
        "\nwrote {} and {}",
        paths.output_dir.join("colour-method-c.json").display(),
        diagnostic.display()
    );
    Ok(())
}

fn colour_method_d(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("method-d: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the Method D experiment")?;
    let evaluation =
        colour_eval::run_method_d(repo_root, Some(&output)).context("evaluating Method D")?;
    colour_eval::print_method_d(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    colour_eval::write_method_d(&paths.output_dir.join("colour-method-d.json"), &evaluation)?;
    let diagnostic = colour_eval::write_method_d_diagnostic(repo_root, &evaluation)?;
    println!(
        "\nwrote {} and {}",
        paths.output_dir.join("colour-method-d.json").display(),
        diagnostic.display()
    );
    Ok(())
}

fn colour_method_e(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("method-e: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the Method E experiment")?;
    let evaluation =
        colour_eval::run_method_e(repo_root, Some(&output)).context("evaluating Method E")?;
    colour_eval::print_method_e(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    colour_eval::write_method_e(&paths.output_dir.join("colour-method-e.json"), &evaluation)?;
    let diagnostic = colour_eval::write_method_e_diagnostic(repo_root, &evaluation)?;
    println!(
        "\nwrote {} and {}",
        paths.output_dir.join("colour-method-e.json").display(),
        diagnostic.display()
    );
    Ok(())
}

fn unclip_ratio(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("unclip-ratio: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the unclip-ratio experiment")?;
    let evaluation =
        unclip::run(repo_root, Some(&output)).context("evaluating the unclip ratios")?;
    unclip::print(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    let json_path = paths.output_dir.join("unclip-ratio.json");
    std::fs::write(&json_path, serde_json::to_string_pretty(&evaluation)?)
        .with_context(|| format!("writing {}", json_path.display()))?;
    let markdown_path = paths.output_dir.join("unclip-ratio.md");
    std::fs::write(&markdown_path, unclip::markdown(&evaluation))
        .with_context(|| format!("writing {}", markdown_path.display()))?;
    println!(
        "\nwrote {} and {}",
        json_path.display(),
        markdown_path.display()
    );
    Ok(())
}

fn unclip_recall(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("unclip-recall: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the unclip-recall experiment")?;
    let evaluation = unclip_recall::run(repo_root, Some(&output))
        .context("evaluating the unclip ratios with text-pixel recall")?;
    unclip_recall::print(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    let json_path = paths.output_dir.join("unclip-recall.json");
    std::fs::write(&json_path, serde_json::to_string_pretty(&evaluation)?)
        .with_context(|| format!("writing {}", json_path.display()))?;
    let markdown_path = paths.output_dir.join("unclip-recall.md");
    std::fs::write(&markdown_path, unclip_recall::markdown(&evaluation))
        .with_context(|| format!("writing {}", markdown_path.display()))?;
    println!(
        "\nwrote {} and {}",
        json_path.display(),
        markdown_path.display()
    );
    Ok(())
}

fn colour_failures_report(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("colour-failures: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the colour-failure diagnostic")?;
    let path = colour_failures::run(repo_root, Some(&output))
        .context("writing the colour-failure diagnostic")?;
    println!("\nwrote {}", path.display());
    Ok(())
}

fn box_robustness(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let evaluation = colour_box_robustness::run(repo_root).context("evaluating box robustness")?;
    colour_box_robustness::print(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    let json_path = paths.output_dir.join("box-robustness.json");
    std::fs::write(&json_path, serde_json::to_string_pretty(&evaluation)?)
        .with_context(|| format!("writing {}", json_path.display()))?;
    println!("\nwrote {}", json_path.display());
    Ok(())
}

fn box_robustness_jk(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let evaluation =
        colour_box_robustness_jk::run(repo_root).context("evaluating Method J, K and K+J")?;
    colour_box_robustness_jk::print(&evaluation);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    let json_path = paths.output_dir.join("box-robustness-jk.json");
    std::fs::write(&json_path, serde_json::to_string_pretty(&evaluation)?)
        .with_context(|| format!("writing {}", json_path.display()))?;
    println!("\nwrote {}", json_path.display());
    Ok(())
}

fn colour_only(repo_root: &Path, paths: &EvalPaths) -> Result<()> {
    let images = load_real_corpus(repo_root).context("loading the real corpus")?;
    println!("colour-only: {} real images", images.len());
    let output = candidates::run("paddle-tiny", &images, paths)
        .context("running paddle-tiny for the colour evaluation")?;
    let colour =
        colour_eval::run(repo_root, Some(&output)).context("evaluating text colour estimates")?;
    colour_eval::print(&colour);
    std::fs::create_dir_all(&paths.output_dir)
        .with_context(|| format!("creating {}", paths.output_dir.display()))?;
    colour_eval::write(&paths.output_dir.join("colour-estimate.json"), &colour)?;
    println!(
        "\nwrote {}",
        paths.output_dir.join("colour-estimate.json").display()
    );
    Ok(())
}

fn repo_root() -> Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .ancestors()
        .nth(4)
        .map(Path::to_path_buf)
        .context("finding the repository root from the eval crate")
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |metadata| metadata.len())
}

/// Write one candidate's boxes in the common JSON format.
fn write_detections(
    output_dir: &Path,
    name: &str,
    images: &[CorpusImage],
    output: &candidates::CandidateOutput,
) -> Result<()> {
    let dir = output_dir.join("detections");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let entries: Vec<serde_json::Value> = images
        .iter()
        .map(|image| {
            let boxes = output
                .detections
                .get(&image.name)
                .cloned()
                .unwrap_or_default();
            serde_json::json!({ "image": image.name, "boxes": boxes })
        })
        .collect();
    let path = dir.join(format!("{name}.json"));
    std::fs::write(&path, serde_json::to_string_pretty(&entries)?)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn aggregate(
    results: &[ImageResult],
    predicate: impl Fn(&ImageResult) -> bool,
) -> Option<Aggregate> {
    let selected: Vec<&ImageResult> = results.iter().filter(|result| predicate(result)).collect();
    if selected.is_empty() {
        return None;
    }
    let scores: Vec<ImageScore> = selected.iter().map(|result| result.score).collect();
    let times: Vec<f64> = selected
        .iter()
        .filter_map(|result| result.time_ms)
        .collect();
    Some(score::aggregate(&scores, &times))
}

fn metadata(name: &str, paths: &EvalPaths) -> CandidateMeta {
    match name {
        "classical-5c1" => CandidateMeta {
            licence: "MIT OR Apache-2.0",
            source: "crates/framecheck-core/src/detect.rs (dev-only entry point)",
            notes: "The shipped flat-graphic proposer with the flatness gate bypassed.",
            model_path: None,
        },
        "classical-edge" => CandidateMeta {
            licence: "MIT OR Apache-2.0",
            source: "tools/detector-eval/crates/eval/src/candidates/classical_edge.rs",
            notes: "Sobel gradient, Otsu threshold, horizontal closing, components, line grouping.",
            model_path: None,
        },
        "ocrs" => CandidateMeta {
            licence: "crate MIT OR Apache-2.0; model CC-BY-SA-4.0",
            source: "https://huggingface.co/robertknight/ocrs",
            notes: "Detection only. Word boxes are grouped by ocrs's line finder.",
            model_path: Some(paths.models_dir.join("ocrs-text-detection.onnx")),
        },
        "paddle-tiny" => CandidateMeta {
            licence: "model Apache-2.0; onnxruntime-node MIT",
            source: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx",
            notes: "PP-OCRv6 tiny DBNet detector; boxes on the same line are merged.",
            model_path: Some(paths.models_dir.join("paddle-tiny-det.onnx")),
        },
        "paddle-small" => CandidateMeta {
            licence: "model Apache-2.0; onnxruntime-node MIT",
            source: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx",
            notes: "PP-OCRv6 small DBNet detector; boxes on the same line are merged.",
            model_path: Some(paths.models_dir.join("paddle-small-det.onnx")),
        },
        _other => CandidateMeta {
            licence: "unknown",
            source: "unknown",
            notes: "unknown candidate",
            model_path: None,
        },
    }
}

fn print_summary(results: &Results) {
    println!(
        "\nreal images (recall@0.5 / recall@0.3 / coverage / precision@0.3 / false boxes / median ms)"
    );
    for candidate in &results.candidates {
        match candidate.real {
            Some(aggregate) => println!(
                "  {:<16} {:.2} / {:.2} / {:.2} / {:.2} / {:.2} / {:.1}",
                candidate.name,
                aggregate.recall_50,
                aggregate.recall_30,
                aggregate.coverage_recall,
                aggregate.precision_30,
                aggregate.false_boxes,
                aggregate.median_ms
            ),
            None => println!(
                "  {:<16} not run: {}",
                candidate.name,
                candidate.error.as_deref().unwrap_or("unavailable")
            ),
        }
    }
    println!("\nsynthetic fixtures (same columns)");
    for candidate in &results.candidates {
        match candidate.synthetic {
            Some(aggregate) => println!(
                "  {:<16} {:.2} / {:.2} / {:.2} / {:.2} / {:.2} / {:.1}",
                candidate.name,
                aggregate.recall_50,
                aggregate.recall_30,
                aggregate.coverage_recall,
                aggregate.precision_30,
                aggregate.false_boxes,
                aggregate.median_ms
            ),
            None => println!(
                "  {:<16} not run: {}",
                candidate.name,
                candidate.error.as_deref().unwrap_or("unavailable")
            ),
        }
    }
}
