//! Dev-only evaluation of the shipped colour method (Method C) on the model's
//! own boxes.
//!
//! It reads every `*.areas.json` under `tests/corpus/real/` for the boxes and
//! `tests/corpus/colours.toml` for the truth fill colour. The other diagnostics
//! load the corpus through this module.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use detector_eval_corpus::{BoxRect, decode_rgb};
use framecheck_core::report::AreaBox;
use framecheck_core::{DetectorParams, Frame, Rgb8, boxes_from_map, hex_colour};
use serde::{Deserialize, Serialize};

use crate::candidates::CandidateOutput;
use crate::colour_estimate::{self, Confidence, Estimate, is_correct};
use crate::colour_method_c;

/// A labelled area with its truth colour.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Label {
    pub(crate) area: AreaBox,
    /// The image `fill`, or this line's `line_fills` entry in `colours.toml`.
    pub(crate) colour: Rgb8,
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
}

#[derive(Debug, Deserialize)]
struct AreasFile {
    schema_version: u32,
    image: AreasImage,
    areas: Vec<Area>,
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

/// One estimate, compared with the truth.
#[derive(Debug, Clone, Serialize)]
pub struct EstimateRecord {
    pub colour: Option<String>,
    pub confidence: String,
    pub score: f64,
    pub runner_up: f64,
    pub correct: bool,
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
                    },
                    method_c: EstimateRecord {
                        colour: None,
                        confidence: "none".to_string(),
                        score: 0.0,
                        runner_up: 0.0,
                        correct: false,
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
                },
                method_c: EstimateRecord {
                    colour: method_c_estimate.colour.map(hex_colour),
                    confidence: method_c_estimate.confidence.label().to_string(),
                    score: method_c_estimate.score,
                    runner_up: method_c_estimate.runner_up,
                    correct: c_correct,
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
        note: "Method C is the shipped colour method, compared with Method A, which it replaced."
            .to_string(),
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

/// Load the model's own boxes, using the shipped post-process on the raw
/// probability map when it is available.
pub(crate) fn model_boxes(
    image: &ImageData,
    output: &CandidateOutput,
) -> Result<Option<Vec<BoxRect>>> {
    model_boxes_with_params(image, output, DetectorParams::default())
}

fn model_boxes_with_params(
    image: &ImageData,
    output: &CandidateOutput,
    params: DetectorParams,
) -> Result<Option<Vec<BoxRect>>> {
    boxes_for(&image.name, image.width, image.height, output, params)
}

/// The shipped post-process on one image's saved map, or its saved boxes.
pub(crate) fn boxes_for(
    name: &str,
    width: u32,
    height: u32,
    output: &CandidateOutput,
    params: DetectorParams,
) -> Result<Option<Vec<BoxRect>>> {
    if let Some(raw) = output.raw_prob_maps.get(name) {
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
        let boxes = boxes_from_map(&map, raw.width, raw.height, width, height, params)
            .map_err(|error| anyhow::anyhow!("{name}: {error}"))?;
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
    Ok(output.detections.get(name).cloned())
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
                colour: line_fills.as_ref().map_or(fill, |fills| fills[index]),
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
