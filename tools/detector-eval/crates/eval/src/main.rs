//! Detector evaluation spike (Slice 5c.2-1).
//!
//! Run from the repository root with `cargo eval-detect`. The command
//! regenerates the synthetic corpus, runs every available candidate, scores
//! the results and writes `target/detector-eval/index.html` and
//! `target/detector-eval/results.json`.
//!
//! This is development tooling. It is not part of the shipped app and no
//! candidate is integrated here.

mod background_audit;
mod candidates;
mod colour_box_robustness;
mod colour_box_robustness_jk;
mod colour_estimate;
mod colour_eval;
mod colour_failures;
mod colour_method_c;
mod colour_regions;
mod confirm_limit;
mod edge_band;
mod effect_check;
mod gradient;
mod gradient_baseline;
mod gradient_typed;
mod jpeg_copy;
mod local_box_diagnostic;
mod ratio_audit;
mod report;
mod rule_limits;
mod score;
mod sure_count;
mod tally;
mod thin_truth;
mod turned_boxes;
mod two_lines;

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
const CANDIDATES: [&str; 2] = ["classical-5c1", "paddle-tiny"];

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

    // `--gradient` checks drawn gradient text with the shipped code. Add
    // `--steep` for strong gradients, `--held-out` for the second set of either,
    // `--neighbour` for two lines close together, `--sky` for text on clouds, or `--real` for the corpus.
    // A run checks a sample with a time limit; `--full` is for GitHub.
    if std::env::args().any(|arg| arg == "--gradient") {
        return gradient::run(&repo_root, &paths).context("evaluating gradient text");
    }

    // `--turned-boxes <list> <output>` gives today's and the turned model boxes, with
    // the list that `slant-score.py --list` writes.
    if let Some(index) = std::env::args().position(|arg| arg == "--turned-boxes") {
        let file = |at| {
            std::env::args()
                .nth(index + at)
                .context("--turned-boxes needs two files")
        };
        return turned_boxes::run(Path::new(&file(1)?), Path::new(&file(2)?))
            .context("turned boxes");
    }

    // `--local-image` runs the colour diagnostic on explicit boxes on a local
    // image that is not in the corpus.
    if std::env::args().any(|arg| arg == "--local-image") {
        return local_box_diagnostic_report(&repo_root);
    }

    // `--ratio-audit` measures every corpus line with its truth colour and
    // checks edge pixels, one-pixel sensitivity and 1 to 2 px box moves.
    if std::env::args().any(|arg| arg == "--ratio-audit") {
        return ratio_audit::run(&repo_root).context("ratio audit");
    }

    // `--confirm-limit <folder>` runs rule S for the typed-colour text-share
    // limit over the corpus and the photos in the folder.
    if let Some(index) = std::env::args().position(|arg| arg == "--confirm-limit") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--confirm-limit needs a folder")?;
        return confirm_limit::run(&repo_root, std::path::Path::new(&dir))
            .context("confirm-limit experiment");
    }

    // `--background-audit <folder>` checks the corpus lines and the photos in the
    // folder at seven box sizes; `--background-audit-sets` checks drawn pictures.
    if let Some(index) = std::env::args().position(|arg| arg == "--background-audit") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--background-audit needs a folder")?;
        return background_audit::run(&repo_root, std::path::Path::new(&dir))
            .context("background audit");
    }
    if std::env::args().any(|arg| arg == "--background-audit-sets") {
        return background_audit::run_sets(&repo_root).context("background audit of drawn sets");
    }

    // `--edge-band <folder>` checks the same lines, and `--edge-band-sets` the
    // drawn pictures, with wider edge bands.
    if let Some(index) = std::env::args().position(|arg| arg == "--edge-band") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--edge-band needs a folder")?;
        return edge_band::run(&repo_root, std::path::Path::new(&dir)).context("edge band");
    }
    if std::env::args().any(|arg| arg == "--edge-band-sets") {
        return edge_band::run_sets(&repo_root).context("edge band on drawn sets");
    }

    // `--gradient-baseline <folder>` scores gradient text on photos, after gradient-truth.py,
    // and with `--held-out` the pictures of gradient-truth.py `held-out`.
    if let Some(index) = std::env::args().position(|arg| arg == "--gradient-baseline") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--gradient-baseline needs a folder")?;
        let held_out = std::env::args().any(|arg| arg == "--held-out");
        return gradient_baseline::run(&repo_root, std::path::Path::new(&dir), held_out)
            .context("gradient baseline");
    }

    // `--gradient-typed <folder>` scores typed gradients on the 11 gradient photos,
    // after gradient-truth.py with and without `held-out`, each also with `copies`;
    // `--gradient-typed-sets` the drawn design sets, and with `--held-out` the set
    // gradient-large-held-out.
    if let Some(index) = std::env::args().position(|arg| arg == "--gradient-typed") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--gradient-typed needs a folder")?;
        return gradient_typed::run(&repo_root, std::path::Path::new(&dir))
            .context("typed gradients");
    }
    if std::env::args().any(|arg| arg == "--gradient-typed-sets") {
        let held_out = std::env::args().any(|arg| arg == "--held-out");
        return gradient_typed::run_sets(&repo_root, held_out)
            .context("typed gradients on drawn sets");
    }

    // `--thin-truth <folder>` compares the app with the true background of thin text.
    if let Some(index) = std::env::args().position(|arg| arg == "--thin-truth") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--thin-truth needs a folder")?;
        return thin_truth::run(&repo_root, std::path::Path::new(&dir)).context("thin truth");
    }

    // `--thin-sweep <folder>` does the same for one word at several sizes. `--sweep B`
    // takes another sweep than A, and `--copies` checks copies saved again as JPEG.
    if let Some(index) = std::env::args().position(|arg| arg == "--thin-sweep") {
        let dir = std::env::args()
            .nth(index + 1)
            .context("--thin-sweep needs a folder")?;
        let name = match std::env::args().position(|arg| arg == "--sweep") {
            Some(index) => (std::env::args().nth(index + 1)).context("--sweep needs a name")?,
            None => "A".to_string(),
        };
        let copies = std::env::args().any(|arg| arg == "--copies");
        return thin_truth::sweep(&repo_root, std::path::Path::new(&dir), &name, copies)
            .context("thin sweep");
    }

    // `--sure-count <sets>` records the conditions of docs/SURE-VERDICT-DESIGN.md on
    // opened sets, for sure-verdict-count.py; `--sure-time` times one full check.
    if std::env::args().any(|arg| arg == "--sure-time") {
        return sure_count::time(&repo_root).context("timing a check");
    }
    if let Some(index) = std::env::args().position(|arg| arg == "--sure-count") {
        let names: Vec<String> = std::env::args().skip(index + 1).collect();
        return sure_count::run(&repo_root, &names).context("counting sure verdicts");
    }

    // `--two-lines <run> <sets>` writes every verdict of whole sets, for two-lines.py.
    if let Some(index) = std::env::args().position(|arg| arg == "--two-lines") {
        let mut names = std::env::args().skip(index + 1);
        let run = names
            .next()
            .context("--two-lines needs a name for the run")?;
        return two_lines::run(&repo_root, &run, &names.collect::<Vec<_>>())
            .context("checking whole sets");
    }

    // `--effect-check` scores the experimental verdicts for text with an outline,
    // shadow or glow, on the development set of effect-cases.py. With `--held-out`
    // it scores the held-out set.
    if std::env::args().any(|arg| arg == "--effect-check") {
        let held_out = std::env::args().any(|arg| arg == "--held-out");
        return effect_check::run(&repo_root, held_out).context("checking text with an effect");
    }

    if std::env::args().any(|arg| arg == "--colour-method-c") {
        return colour_method_c(&repo_root, &paths);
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
    };

    report::write(&results, &images, &paths.output_dir)?;
    print_summary(&results);
    println!(
        "\nwrote {} and {}",
        paths.output_dir.join("index.html").display(),
        paths.output_dir.join("results.json").display()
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

fn parse_box(text: &str) -> Result<contrasty_core::report::AreaBox> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != 4 {
        anyhow::bail!("--box must be x,y,w,h");
    }
    let parse = |part: &str| -> Result<u32> {
        part.trim()
            .parse::<u32>()
            .with_context(|| format!("parsing box value {part:?}"))
    };
    Ok(contrasty_core::report::AreaBox {
        x: parse(parts[0])?,
        y: parse(parts[1])?,
        width: parse(parts[2])?,
        height: parse(parts[3])?,
        angle: 0.0,
    })
}

fn parse_truth(text: &str) -> Result<contrasty_core::Rgb8> {
    let text = text.strip_prefix('#').unwrap_or(text);
    if text.len() != 6 {
        anyhow::bail!("--truth must be #rrggbb");
    }
    let parse = |range: std::ops::Range<usize>| -> Result<u8> {
        u8::from_str_radix(&text[range], 16).with_context(|| format!("parsing truth {text:?}"))
    };
    Ok(contrasty_core::Rgb8::new(
        parse(0..2)?,
        parse(2..4)?,
        parse(4..6)?,
    ))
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
            source: "crates/contrasty-core/src/detect.rs (dev-only entry point)",
            notes: "The shipped flat-graphic proposer with the flatness gate bypassed.",
            model_path: None,
        },
        "paddle-tiny" => CandidateMeta {
            licence: "model Apache-2.0; onnxruntime-node MIT",
            source: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx",
            notes: "PP-OCRv6 tiny DBNet detector; boxes on the same line are merged.",
            model_path: Some(paths.models_dir.join("paddle-tiny-det.onnx")),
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
