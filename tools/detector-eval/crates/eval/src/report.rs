//! Build `results.json` and the visual `index.html` report.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use detector_eval_corpus::{BoxRect, CorpusImage, Kind};
use serde::Serialize;

use crate::experiments::{
    Diagnosis, PaddingComparison, Refinement, ThresholdComparison, UnlabelledImage,
};
use crate::score::{self, Aggregate, ImageScore};

/// One candidate's metadata and results.
#[derive(Debug, Clone, Serialize)]
pub struct CandidateReport {
    pub name: String,
    pub licence: String,
    pub source: String,
    pub notes: String,
    pub model_size_bytes: u64,
    pub available: bool,
    pub error: Option<String>,
    pub load_ms: Option<f64>,
    pub overall: Option<Aggregate>,
    pub real: Option<Aggregate>,
    pub synthetic: Option<Aggregate>,
    pub by_tag_real: BTreeMap<String, Aggregate>,
    pub by_tag_synthetic: BTreeMap<String, Aggregate>,
}

/// One candidate's result on one image.
#[derive(Debug, Clone, Serialize)]
pub struct ImageCandidateReport {
    pub boxes: Vec<BoxRect>,
    pub score: Option<ImageScore>,
    pub time_ms: Option<f64>,
    pub error: Option<String>,
}

/// One image's labels and every candidate's result.
#[derive(Debug, Clone, Serialize)]
pub struct ImageReport {
    pub name: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub scene_text: bool,
    pub width: u32,
    pub height: u32,
    pub labels: Vec<BoxRect>,
    pub candidates: BTreeMap<String, ImageCandidateReport>,
}

/// The whole evaluation result.
#[derive(Debug, Clone, Serialize)]
pub struct Results {
    pub corpus: CorpusSummary,
    pub candidates: Vec<CandidateReport>,
    pub images: Vec<ImageReport>,
    pub thresholds: ThresholdComparison,
    pub diagnosis: Diagnosis,
    pub padding: PaddingComparison,
    pub unlabelled: Vec<UnlabelledImage>,
    pub refinement: Refinement,
}

#[derive(Debug, Clone, Serialize)]
pub struct CorpusSummary {
    pub real_images: usize,
    pub synthetic_images: usize,
    pub long_side_cap: u32,
    pub note: String,
}

struct Style {
    name: &'static str,
    colour: &'static str,
    dash: &'static str,
}

const STYLES: [Style; 5] = [
    Style {
        name: "classical-5c1",
        colour: "#d62728",
        dash: "10 4",
    },
    Style {
        name: "classical-edge",
        colour: "#2ca02c",
        dash: "2 3",
    },
    Style {
        name: "ocrs",
        colour: "#1f77b4",
        dash: "14 4 2 4",
    },
    Style {
        name: "paddle-tiny",
        colour: "#ff7f0e",
        dash: "6 2",
    },
    Style {
        name: "paddle-small",
        colour: "#9467bd",
        dash: "1 4",
    },
];

fn style_for(name: &str) -> &'static Style {
    STYLES
        .iter()
        .find(|style| style.name == name)
        .unwrap_or(&STYLES[0])
}

/// Write `results.json` and `index.html` into `output_dir`.
pub fn write(results: &Results, images: &[CorpusImage], output_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(output_dir)
        .with_context(|| format!("creating {}", output_dir.display()))?;
    let json = serde_json::to_string_pretty(results)?;
    std::fs::write(output_dir.join("results.json"), format!("{json}\n"))
        .context("writing results.json")?;

    let image_dir = output_dir.join("images");
    std::fs::create_dir_all(&image_dir)
        .with_context(|| format!("creating {}", image_dir.display()))?;
    for image in images {
        let destination = image_dir.join(&image.name);
        std::fs::copy(&image.path, &destination)
            .with_context(|| format!("copying {}", image.path.display()))?;
    }

    let html = render_html(results, output_dir);
    std::fs::write(output_dir.join("index.html"), html).context("writing index.html")?;
    Ok(())
}

fn render_html(results: &Results, output_dir: &Path) -> String {
    let mut html = String::new();
    html.push_str(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Frame Check detector evaluation</title>\n",
    );
    html.push_str(
        "<style>\n\
         body { font-family: system-ui, sans-serif; line-height: 1.5; margin: 0 auto; max-width: 1100px; padding: 1rem; color: #111; background: #fff; }\n\
         h1, h2, h3 { line-height: 1.2; }\n\
         table { border-collapse: collapse; margin: 1rem 0; width: 100%; }\n\
         caption { text-align: left; font-weight: 600; padding-bottom: 0.25rem; }\n\
         th, td { border: 1px solid #767676; padding: 0.3rem 0.45rem; text-align: left; vertical-align: top; }\n\
         thead th { background: #f0f0f0; }\n\
         tbody th { font-weight: 600; }\n\
         .figure { margin: 1.5rem 0; }\n\
         .canvas { position: relative; display: inline-block; max-width: 100%; border: 1px solid #767676; }\n\
         .canvas img { display: block; width: 100%; height: auto; }\n\
         .canvas svg { position: absolute; inset: 0; width: 100%; height: 100%; }\n\
         .legend { list-style: none; padding: 0; display: flex; flex-wrap: wrap; gap: 0.75rem 1.5rem; }\n\
         .legend li { display: flex; align-items: center; gap: 0.4rem; }\n\
         .note { background: #fff8e1; border-left: 4px solid #b26a00; padding: 0.5rem 0.75rem; }\n\
         .muted { color: #555; }\n\
         .unavailable { color: #8a1c1c; font-weight: 600; }\n\
         </style>\n</head>\n<body>\n",
    );

    html.push_str("<h1>Frame Check detector evaluation</h1>\n");
    html.push_str(
        "<p>This is a development report for Slice 5c.2-1. No detector is integrated \
         into the app. The numbers compare candidate text detectors on a labelled \
         corpus of the author's own images plus six generated fixtures.</p>\n",
    );
    html.push_str(&format!(
        "<p class=\"note\"><strong>Small corpus.</strong> The real corpus has {} images, \
         and three of them are the same photo with different text treatments. The \
         conclusions are indicative, not statistically strong. Synthetic fixtures are \
         reported separately and are not evidence about photos.</p>\n",
        results.corpus.real_images
    ));
    html.push_str(&format!(
        "<p class=\"muted\">Model candidates cap the longer image side at {} px and map \
         boxes back to original pixels. Times are native Rust/Node timings on this \
         machine; browser WASM timing is not measured here.</p>\n",
        results.corpus.long_side_cap
    ));

    html.push_str("<h2>Legend</h2>\n<ul class=\"legend\">\n");
    html.push_str(
        "<li><svg width=\"48\" height=\"12\" aria-hidden=\"true\"><line x1=\"0\" y1=\"6\" x2=\"48\" y2=\"6\" stroke=\"#000\" stroke-width=\"3\"/></svg>Labelled box (solid black)</li>\n",
    );
    for style in &STYLES {
        html.push_str(&format!(
            "<li><svg width=\"48\" height=\"12\" aria-hidden=\"true\"><line x1=\"0\" y1=\"6\" x2=\"48\" y2=\"6\" stroke=\"{}\" stroke-width=\"3\" stroke-dasharray=\"{}\"/></svg>{}</li>\n",
            style.colour, style.dash, style.name
        ));
    }
    html.push_str(
        "<li><svg width=\"48\" height=\"12\" aria-hidden=\"true\"><line x1=\"0\" y1=\"6\" x2=\"48\" y2=\"6\" stroke=\"#000\" stroke-width=\"3\" stroke-dasharray=\"1 6\"/></svg>Unlabelled detection on a <code>scene_text</code> image (fine dots, drawn in the candidate colour)</li>\n",
    );
    html.push_str("</ul>\n");

    html.push_str("<h2>Summary</h2>\n");
    html.push_str(&summary_table(results, Kind::Real, "Real images"));
    html.push_str(&summary_table(
        results,
        Kind::Synthetic,
        "Synthetic fixtures",
    ));
    html.push_str(&tag_table(
        results,
        |candidate| &candidate.by_tag_real,
        "Recall@0.5 by tag (real images only; an image can carry several tags)",
    ));
    html.push_str(&tag_table(
        results,
        |candidate| &candidate.by_tag_synthetic,
        "Recall@0.5 by tag (synthetic fixtures only)",
    ));
    html.push_str(&tag_membership_table(results));
    html.push_str(&threshold_section(results));
    html.push_str(&diagnosis_section(results));
    html.push_str(&padding_section(results));
    html.push_str(&unlabelled_section(results));
    html.push_str(&refinement_section(results));
    html.push_str(&browser_section(output_dir));
    html.push_str(&rten_section(output_dir));

    html.push_str("<h2>Per-image contact sheets</h2>\n");
    for image in &results.images {
        html.push_str(&image_section(image));
    }

    html.push_str(
        "<h2>Method notes</h2>\n\
         <ul>\n\
         <li>Recall@0.5 and recall@0.3 count a labelled box as found when a detection \
         reaches that IoU with it.</li>\n\
         <li>Coverage recall counts a labelled box as found when the union of all \
         detections covers at least 90 percent of its area; detections may be larger \
         than the label.</li>\n\
         <li>Precision@0.3 is the share of detections that reach IoU 0.3 with some \
         labelled box. On a <code>scene_text</code> image the photo itself contains \
         real text that was not labelled, so unmatched detections there are reported \
         as unlabelled detections and are not counted as false boxes. Precision on \
         those images is a lower bound, because legitimate scene text is in the \
         denominator but not in the labels.</li>\
         <li>Model candidates output line-level boxes: ocrs word boxes are grouped by \
         its line finder, and PP-OCRv6 boxes are merged when they sit on the same line.</li>\n\
         </ul>\n",
    );

    html.push_str("</body>\n</html>\n");
    html
}

fn summary_table(results: &Results, kind: Kind, caption: &str) -> String {
    let mut html = String::new();
    html.push_str("<table>\n");
    html.push_str(&format!("<caption>{caption}</caption>\n"));
    html.push_str(
        "<thead><tr>\
         <th scope=\"col\">Candidate</th>\
         <th scope=\"col\">Licence</th>\
         <th scope=\"col\">Model size</th>\
         <th scope=\"col\">Recall@0.5</th>\
         <th scope=\"col\">Recall@0.3</th>\
         <th scope=\"col\">Coverage recall</th>\
         <th scope=\"col\">Precision@0.3</th>\
         <th scope=\"col\">False boxes / image</th>\
         <th scope=\"col\">Median ms</th>\
         <th scope=\"col\">p95 ms</th>\
         </tr></thead>\n<tbody>\n",
    );
    for candidate in &results.candidates {
        let aggregate = match kind {
            Kind::Real => candidate.real,
            Kind::Synthetic => candidate.synthetic,
        };
        html.push_str("<tr>");
        html.push_str(&format!("<th scope=\"row\">{}</th>", candidate.name));
        html.push_str(&format!("<td>{}</td>", candidate.licence));
        html.push_str(&format!(
            "<td>{}</td>",
            format_size(candidate.model_size_bytes)
        ));
        match aggregate {
            Some(aggregate) => {
                html.push_str(&format!("<td>{:.2}</td>", aggregate.recall_50));
                html.push_str(&format!("<td>{:.2}</td>", aggregate.recall_30));
                html.push_str(&format!("<td>{:.2}</td>", aggregate.coverage_recall));
                html.push_str(&format!("<td>{:.2}</td>", aggregate.precision_30));
                html.push_str(&format!("<td>{:.2}</td>", aggregate.false_boxes));
                html.push_str(&format!("<td>{:.1}</td>", aggregate.median_ms));
                html.push_str(&format!("<td>{:.1}</td>", aggregate.p95_ms));
            }
            None => {
                html.push_str(&format!(
                    "<td colspan=\"7\" class=\"unavailable\">not run: {}</td>",
                    candidate.error.as_deref().unwrap_or("unavailable")
                ));
            }
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn tag_table(
    results: &Results,
    by_tag: impl Fn(&CandidateReport) -> &BTreeMap<String, Aggregate>,
    caption: &str,
) -> String {
    let mut tags: Vec<String> = results
        .candidates
        .iter()
        .flat_map(|candidate| by_tag(candidate).keys().cloned())
        .collect();
    tags.sort();
    tags.dedup();
    let mut html = String::new();
    html.push_str(&format!("<table>\n<caption>{caption}</caption>\n"));
    html.push_str("<thead><tr><th scope=\"col\">Candidate</th>");
    for tag in &tags {
        html.push_str(&format!("<th scope=\"col\">{tag}</th>"));
    }
    html.push_str("</tr></thead>\n<tbody>\n");
    for candidate in &results.candidates {
        html.push_str("<tr>");
        html.push_str(&format!("<th scope=\"row\">{}</th>", candidate.name));
        for tag in &tags {
            match by_tag(candidate).get(tag) {
                Some(aggregate) => {
                    html.push_str(&format!("<td>{:.2}</td>", aggregate.recall_50));
                }
                None => html.push_str("<td>—</td>"),
            }
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

/// List each tag's images with every candidate's per-image recall@0.5 and
/// recall@0.3, so the per-tag figures above can be checked by hand.
fn tag_membership_table(results: &Results) -> String {
    let mut html = String::new();
    html.push_str("<h3>Tag membership and per-image scores</h3>\n");
    html.push_str(
        "<p class=\"muted\">Each row is one image that carries the tag. The scores are \
         recall@0.5 / recall@0.3 for that image; the per-tag figure is their mean \
         within the same kind (real or synthetic).</p>\n",
    );
    let mut tags: Vec<String> = results
        .images
        .iter()
        .flat_map(|image| image.tags.iter().cloned())
        .collect();
    tags.sort();
    tags.dedup();
    for tag in tags {
        html.push_str(&format!("<table>\n<caption>Tag: {tag}</caption>\n"));
        html.push_str("<thead><tr><th scope=\"col\">Image</th><th scope=\"col\">Kind</th>");
        for candidate in &results.candidates {
            html.push_str(&format!(
                "<th scope=\"col\">{}<br><span class=\"muted\">r@0.5 / r@0.3</span></th>",
                candidate.name
            ));
        }
        html.push_str("</tr></thead>\n<tbody>\n");
        for image in &results.images {
            if !image.tags.iter().any(|candidate| candidate == &tag) {
                continue;
            }
            html.push_str("<tr>");
            html.push_str(&format!(
                "<th scope=\"row\">{}</th><td>{}</td>",
                escape_html(&image.name),
                image.kind
            ));
            for candidate in &results.candidates {
                match image
                    .candidates
                    .get(&candidate.name)
                    .and_then(|report| report.score)
                {
                    Some(score) => html.push_str(&format!(
                        "<td>{:.2} / {:.2}</td>",
                        score.recall_50, score.recall_30
                    )),
                    None => html.push_str("<td>—</td>"),
                }
            }
            html.push_str("</tr>\n");
        }
        html.push_str("</tbody>\n</table>\n");
    }
    html
}

fn threshold_section(results: &Results) -> String {
    let comparison = &results.thresholds;
    let mut html = String::new();
    html.push_str("<h2>Threshold comparison</h2>\n");
    if !comparison.available {
        html.push_str(&format!(
            "<p class=\"unavailable\">Threshold comparison not run: {}</p>\n",
            escape_html(comparison.error.as_deref().unwrap_or("unavailable"))
        ));
        return html;
    }
    html.push_str(&format!(
        "<p><strong>Chosen:</strong> {}. {}</p>\n",
        escape_html(&comparison.chosen),
        escape_html(&comparison.reason)
    ));

    html.push_str("<h3>Aggregate by setting</h3>\n<table>\n");
    html.push_str(
        "<caption>Real and synthetic images are shown separately</caption>\n\
         <thead><tr>\
         <th scope=\"col\">Candidate</th><th scope=\"col\">Setting</th>\
         <th scope=\"col\">Real r@0.5</th><th scope=\"col\">Real r@0.3</th>\
         <th scope=\"col\">Real coverage</th><th scope=\"col\">Real precision</th>\
         <th scope=\"col\">Synthetic r@0.5</th><th scope=\"col\">Synthetic r@0.3</th>\
         <th scope=\"col\">Synthetic coverage</th><th scope=\"col\">Synthetic precision</th>\
         </tr></thead>\n<tbody>\n",
    );
    for summary in &comparison.summaries {
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td></tr>\n",
            escape_html(&summary.candidate),
            escape_html(&summary.setting),
            summary.real.recall_50,
            summary.real.recall_30,
            summary.real.coverage_recall,
            summary.real.precision_30,
            summary.synthetic.recall_50,
            summary.synthetic.recall_30,
            summary.synthetic.coverage_recall,
            summary.synthetic.precision_30
        ));
    }
    html.push_str("</tbody>\n</table>\n");

    html.push_str("<h3>Per-image figures for both settings</h3>\n<table>\n");
    html.push_str(
        "<caption>Every candidate image under both settings</caption>\n\
         <thead><tr>\
         <th scope=\"col\">Candidate</th><th scope=\"col\">Setting</th>\
         <th scope=\"col\">Image</th><th scope=\"col\">Kind</th>\
         <th scope=\"col\">Recall@0.5</th><th scope=\"col\">Recall@0.3</th>\
         <th scope=\"col\">Coverage</th><th scope=\"col\">Precision@0.3</th>\
         <th scope=\"col\">Detections</th><th scope=\"col\">False</th>\
         <th scope=\"col\">Unlabelled</th>\
         </tr></thead>\n<tbody>\n",
    );
    for row in &comparison.rows {
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td><td>{}</td><td>{}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{}</td><td>{}</td><td>{}</td></tr>\n",
            escape_html(&row.candidate),
            escape_html(&row.setting),
            escape_html(&row.image),
            row.kind,
            row.score.recall_50,
            row.score.recall_30,
            row.score.coverage_recall,
            row.score.precision_30,
            row.score.detections,
            row.score.false_boxes,
            row.score.unlabelled_detections
        ));
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn diagnosis_section(results: &Results) -> String {
    let diagnosis = &results.diagnosis;
    let mut html = String::new();
    html.push_str(&format!(
        "<h2>Diagnosis: {}</h2>\n",
        escape_html(&diagnosis.image)
    ));
    if !diagnosis.available {
        html.push_str(&format!(
            "<p class=\"unavailable\">Diagnosis not run: {}</p>\n",
            escape_html(diagnosis.error.as_deref().unwrap_or("unavailable"))
        ));
        return html;
    }
    html.push_str(&format!(
        "<p class=\"note\">{}</p>\n",
        escape_html(&diagnosis.conclusion)
    ));
    html.push_str("<table>\n<caption>Cap, multi-scale merge and pixel-threshold tests</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Candidate</th><th scope=\"col\">Condition</th>\
         <th scope=\"col\">Recall@0.5</th><th scope=\"col\">Recall@0.3</th>\
         <th scope=\"col\">Coverage</th><th scope=\"col\">Precision@0.3</th>\
         <th scope=\"col\">Matched / labels</th><th scope=\"col\">Detections</th>\
         </tr></thead>\n<tbody>\n",
    );
    for row in &diagnosis.rows {
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{}/{}</td><td>{}</td></tr>\n",
            escape_html(&row.candidate),
            escape_html(&row.condition),
            row.score.recall_50,
            row.score.recall_30,
            row.score.coverage_recall,
            row.score.precision_30,
            row.score.matched_labels,
            row.score.labels,
            row.score.detections
        ));
    }
    html.push_str("</tbody>\n</table>\n");

    if !diagnosis.prob_images.is_empty() {
        html.push_str("<h3>Raw probability maps</h3>\n");
        html.push_str(
            "<p class=\"muted\">The model output before thresholding, at the 960 px cap. \
             Bright pixels are more text-like. These sit beside the contact sheet for the \
             same image.</p>\n",
        );
        for prob in &diagnosis.prob_images {
            html.push_str(&format!(
                "<figure class=\"figure\"><img src=\"{}\" alt=\"Raw probability map for {} at {}x{}\" \
                 style=\"max-width:100%;border:1px solid #767676\">\
                 <figcaption>{} raw probability map, {}x{}</figcaption></figure>\n",
                escape_html(&prob.png),
                escape_html(&prob.candidate),
                prob.width,
                prob.height,
                escape_html(&prob.candidate),
                prob.width,
                prob.height
            ));
        }
    }
    html
}

fn padding_section(results: &Results) -> String {
    let padding = &results.padding;
    let mut html = String::new();
    html.push_str("<h2>Box padding</h2>\n");
    html.push_str(&format!(
        "<p class=\"muted\">{}</p>\n",
        escape_html(&padding.note)
    ));
    if padding.rows.is_empty() {
        html.push_str("<p class=\"unavailable\">No candidate produced detections.</p>\n");
        return html;
    }
    html.push_str("<table>\n<caption>Real and synthetic aggregates after padding</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Candidate</th><th scope=\"col\">Padding</th>\
         <th scope=\"col\">Real coverage</th><th scope=\"col\">Real recall@0.5</th>\
         <th scope=\"col\">Real precision@0.3</th>\
         <th scope=\"col\">Synthetic coverage</th><th scope=\"col\">Synthetic recall@0.5</th>\
         <th scope=\"col\">Synthetic precision@0.3</th>\
         </tr></thead>\n<tbody>\n",
    );
    for row in &padding.rows {
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}%</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td></tr>\n",
            escape_html(&row.candidate),
            row.padding_percent,
            row.real.coverage_recall,
            row.real.recall_50,
            row.real.precision_30,
            row.synthetic.coverage_recall,
            row.synthetic.recall_50,
            row.synthetic.precision_30
        ));
    }
    html.push_str("</tbody>\n</table>\n");
    html.push_str("<table>\n<caption>Smallest padding with real coverage >= 0.90 and no precision loss</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Candidate</th><th scope=\"col\">Smallest padding</th></tr></thead>\n<tbody>\n",
    );
    for (candidate, value) in &padding.smallest {
        let label = value.map_or_else(
            || "none of 0/10/20/30%".to_string(),
            |pct| format!("{pct}%"),
        );
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td></tr>\n",
            escape_html(candidate),
            label
        ));
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn unlabelled_section(results: &Results) -> String {
    let mut html = String::new();
    html.push_str("<h2>Unlabelled detections on scene_text images</h2>\n");
    if results.unlabelled.is_empty() {
        html.push_str("<p class=\"muted\">No scene_text images in the corpus.</p>\n");
        return html;
    }
    html.push_str(
        "<p class=\"muted\">Precision with unlabelled detections in the denominator is the honest \
         figure. Precision without them removes the scene text from the denominator and is \
         flattering; both are shown.</p>\n",
    );
    html.push_str("<table>\n<caption>Detections that reach no labelled box</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Image</th><th scope=\"col\">Candidate</th>\
         <th scope=\"col\">Unlabelled</th><th scope=\"col\">Precision (with)</th>\
         <th scope=\"col\">Precision (without)</th><th scope=\"col\">Boxes (x, y, w x h)</th>\
         </tr></thead>\n<tbody>\n",
    );
    for item in &results.unlabelled {
        let boxes = item
            .boxes
            .iter()
            .map(|box_rect| {
                format!(
                    "{:.0}, {:.0}, {:.0} x {:.0}",
                    box_rect.x, box_rect.y, box_rect.width, box_rect.height
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td><td>{}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{}</td></tr>\n",
            escape_html(&item.image),
            escape_html(&item.candidate),
            item.boxes.len(),
            item.precision_with,
            item.precision_without,
            escape_html(&boxes)
        ));
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn refinement_section(results: &Results) -> String {
    let refinement = &results.refinement;
    let mut html = String::new();
    html.push_str("<h2>Large-text refinement</h2>\n");
    html.push_str(&format!(
        "<p class=\"muted\">{}</p>\n",
        escape_html(&refinement.note)
    ));
    if !refinement.available {
        match &refinement.error {
            Some(error) => html.push_str(&format!(
                "<p class=\"unavailable\">{}</p>\n",
                escape_html(error)
            )),
            None => html.push_str("<p class=\"unavailable\">Not measured.</p>\n"),
        }
        return html;
    }
    html.push_str("<table>\n<caption>Before and after refinement, by split</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Split</th><th scope=\"col\">Images</th>\
         <th scope=\"col\">Mean IoU before</th><th scope=\"col\">Mean IoU after</th>\
         <th scope=\"col\">Recall@0.5 before</th><th scope=\"col\">Recall@0.5 after</th>\
         <th scope=\"col\">Recall@0.3 before</th><th scope=\"col\">Recall@0.3 after</th>\
         <th scope=\"col\">Precision@0.3 before</th><th scope=\"col\">Precision@0.3 after</th>\
         </tr></thead>\n<tbody>\n",
    );
    for summary in &refinement.summaries {
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td></tr>\n",
            escape_html(&summary.split),
            summary.images,
            summary.before_iou,
            summary.after_iou,
            summary.before.recall_50,
            summary.after.recall_50,
            summary.before.recall_30,
            summary.after.recall_30,
            summary.before.precision_30,
            summary.after.precision_30
        ));
    }
    html.push_str("</tbody>\n</table>\n");

    html.push_str("<table>\n<caption>Per-image refinement</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Image</th><th scope=\"col\">Kind</th>\
         <th scope=\"col\">Split</th>\
         <th scope=\"col\">Mean IoU before</th><th scope=\"col\">Mean IoU after</th>\
         <th scope=\"col\">Recall@0.5 before</th><th scope=\"col\">Recall@0.5 after</th>\
         <th scope=\"col\">Recall@0.3 before</th><th scope=\"col\">Recall@0.3 after</th>\
         <th scope=\"col\">Precision@0.3 before</th><th scope=\"col\">Precision@0.3 after</th>\
         <th scope=\"col\">Boxes before</th><th scope=\"col\">Boxes after</th>\
         </tr></thead>\n<tbody>\n",
    );
    for row in &refinement.rows {
        html.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td><td>{}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td>\
             <td>{}</td><td>{}</td></tr>\n",
            escape_html(&row.image),
            escape_html(&row.kind),
            escape_html(&row.split),
            row.before_iou,
            row.after_iou,
            row.before.recall_50,
            row.after.recall_50,
            row.before.recall_30,
            row.after.recall_30,
            row.before.precision_30,
            row.after.precision_30,
            row.boxes_before.len(),
            row.boxes_after.len()
        ));
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn rten_section(output_dir: &Path) -> String {
    let mut html = String::new();
    html.push_str("<h2>RTen spike</h2>\n");
    let wasm = std::fs::read_to_string(output_dir.join("rten-wasm-runtime.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let compare = std::fs::read_to_string(output_dir.join("rten-compare.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    if wasm.is_none() && compare.is_none() {
        html.push_str(
            "<p class=\"muted\">Not measured in this run. Build the wasm, run \
             <code>node browser/rten.mjs</code> and the <code>rten_compare</code> binary, \
             then re-run the evaluation.</p>\n",
        );
        return html;
    }
    if let Some(wasm) = &wasm {
        let number = |key: &str| {
            wasm.get("runtime")
                .and_then(|runtime| runtime.get(key))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
        };
        let milliseconds = |key: &str| {
            wasm.get(key)
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0)
        };
        html.push_str(&format!(
            "<p>Minimal wasm32 binary with the model embedded: raw {:.2} MB, gzip {:.2} MB, \
             brotli {:.2} MB. Headless Chromium, one thread: cold {:.1} ms, warm median \
             {:.1} ms.</p>\n",
            number("wasm_bytes") as f64 / 1_000_000.0,
            number("gzip_bytes") as f64 / 1_000_000.0,
            number("brotli_bytes") as f64 / 1_000_000.0,
            milliseconds("cold_ms"),
            milliseconds("warm_median_ms")
        ));
    }
    if let Some(compare) = &compare {
        let max = compare
            .get("max_abs_diff")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        let mean = compare
            .get("mean_abs_diff")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        html.push_str(&format!(
            "<p>Native RTen vs onnxruntime probability maps: max |diff| {max:.3e}, \
             mean |diff| {mean:.3e}.</p>\n"
        ));
    }
    html
}

fn browser_section(output_dir: &Path) -> String {
    let mut html = String::new();
    html.push_str("<h2>Browser runtime</h2>\n");
    let path = output_dir.join("browser-runtime.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        html.push_str(
            "<p class=\"muted\">Not measured in this run. Run \
             <code>node browser/run.mjs</code> in <code>tools/detector-eval</code>, then \
             re-run the evaluation, to fill this section.</p>\n",
        );
        return html;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        html.push_str("<p class=\"unavailable\">browser-runtime.json could not be parsed.</p>\n");
        return html;
    };
    let number = |value: &serde_json::Value, key: &str| -> f64 {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0)
    };
    let runtime = value.get("runtime");
    if let Some(runtime) = runtime {
        html.push_str(&format!(
            "<p>onnxruntime-web {} ({}), one WASM thread, headless Chromium. \
             Runtime JS {:.0} KB, runtime WASM {:.2} MB.</p>\n",
            runtime
                .get("version")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown"),
            runtime
                .get("licence")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown"),
            number(runtime, "js_bytes") / 1000.0,
            number(runtime, "wasm_bytes") / 1_000_000.0
        ));
    }
    html.push_str("<table>\n<caption>Model download and inference timing</caption>\n");
    html.push_str(
        "<thead><tr><th scope=\"col\">Candidate</th><th scope=\"col\">Model</th>\
         <th scope=\"col\">Total download</th><th scope=\"col\">Session create ms</th>\
         <th scope=\"col\">Cold ms</th><th scope=\"col\">Warm median ms</th>\
         </tr></thead>\n<tbody>\n",
    );
    if let Some(models) = value.get("models").and_then(serde_json::Value::as_array) {
        for model in models {
            let name = model
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown");
            html.push_str(&format!(
                "<tr><th scope=\"row\">{}</th><td>{:.2} MB</td><td>{:.2} MB</td>\
                 <td>{:.1}</td><td>{:.1}</td><td>{:.1}</td></tr>\n",
                escape_html(name),
                number(model, "model_bytes") / 1_000_000.0,
                number(model, "total_download_bytes") / 1_000_000.0,
                number(model, "session_create_ms"),
                number(model, "cold_ms"),
                number(model, "warm_median_ms")
            ));
        }
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn image_section(image: &ImageReport) -> String {
    let mut html = String::new();
    html.push_str(&format!(
        "<section class=\"figure\">\n<h3>{}</h3>\n",
        escape_html(&image.name)
    ));
    html.push_str(&format!(
        "<p class=\"muted\">{} image, {}x{}, tags: {}{}</p>\n",
        image.kind,
        image.width,
        image.height,
        escape_html(&image.tags.join(", ")),
        if image.scene_text {
            "; the photo contains unlabelled scene text"
        } else {
            ""
        }
    ));

    html.push_str("<div class=\"canvas\">\n");
    html.push_str(&format!(
        "<img src=\"images/{}\" alt=\"{} with labelled and detected text boxes overlaid\">\n",
        escape_html(&image.name),
        escape_html(&image.name)
    ));
    html.push_str(&format!(
        "<svg viewBox=\"0 0 {} {}\" preserveAspectRatio=\"none\" role=\"img\" aria-labelledby=\"title-{id} desc-{id}\">\n",
        image.width,
        image.height,
        id = svg_id(&image.name)
    ));
    html.push_str(&format!(
        "<title id=\"title-{id}\">{}</title>\n",
        escape_html(&image.name),
        id = svg_id(&image.name)
    ));
    html.push_str(&format!(
        "<desc id=\"desc-{id}\">Solid black rectangles are the labelled text lines. Dashed rectangles are candidate detections; the legend above names each line style. Fine dotted rectangles are detections on a scene_text image that reach no label.</desc>\n",
        id = svg_id(&image.name)
    ));
    for label in &image.labels {
        html.push_str(&format!(
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#000\" stroke-width=\"3\" vector-effect=\"non-scaling-stroke\"/>\n",
            label.x, label.y, label.width, label.height
        ));
    }
    for (candidate, report) in &image.candidates {
        let style = style_for(candidate);
        for box_rect in &report.boxes {
            // On a scene_text image, a detection that reaches no label is
            // scene text, not a false box. Draw it with fine dots in the
            // candidate's colour so it is visibly different from a matched box.
            let unlabelled = image.scene_text
                && image
                    .labels
                    .iter()
                    .all(|label| score::iou(box_rect, label) < 0.3);
            let dash = if unlabelled { "1 6" } else { style.dash };
            html.push_str(&format!(
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-dasharray=\"{}\" vector-effect=\"non-scaling-stroke\"/>\n",
                box_rect.x, box_rect.y, box_rect.width, box_rect.height, style.colour, dash
            ));
        }
    }
    html.push_str("</svg>\n</div>\n");

    html.push_str(
        "<table>\n<caption>Numbers for this image</caption>\n\
         <thead><tr>\
         <th scope=\"col\">Candidate</th>\
         <th scope=\"col\">Recall@0.5</th>\
         <th scope=\"col\">Recall@0.3</th>\
         <th scope=\"col\">Coverage</th>\
         <th scope=\"col\">Precision@0.3</th>\
         <th scope=\"col\">Precision (labelled only)</th>\
         <th scope=\"col\">False boxes</th>\
         <th scope=\"col\">Unlabelled</th>\
         <th scope=\"col\">Detections</th>\
         <th scope=\"col\">Time ms</th>\
         </tr></thead>\n<tbody>\n",
    );
    for (candidate, report) in &image.candidates {
        html.push_str("<tr>");
        html.push_str(&format!("<th scope=\"row\">{}</th>", candidate));
        match report.score {
            Some(score) => {
                html.push_str(&format!("<td>{:.2}</td>", score.recall_50));
                html.push_str(&format!("<td>{:.2}</td>", score.recall_30));
                html.push_str(&format!("<td>{:.2}</td>", score.coverage_recall));
                html.push_str(&format!("<td>{:.2}</td>", score.precision_30));
                html.push_str(&format!("<td>{:.2}</td>", score.precision_30_labelled));
                html.push_str(&format!("<td>{}</td>", score.false_boxes));
                html.push_str(&format!("<td>{}</td>", score.unlabelled_detections));
                html.push_str(&format!("<td>{}</td>", score.detections));
                html.push_str(&format!(
                    "<td>{}</td>",
                    report
                        .time_ms
                        .map_or_else(|| "—".to_string(), |time| format!("{time:.1}"))
                ));
            }
            None => {
                html.push_str(&format!(
                    "<td colspan=\"9\" class=\"unavailable\">not run: {}</td>",
                    report.error.as_deref().unwrap_or("unavailable")
                ));
            }
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</tbody>\n</table>\n</section>\n");
    html
}

fn svg_id(name: &str) -> String {
    name.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect()
}

fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        "0 (no model)".to_string()
    } else if bytes >= 1_000_000 {
        format!("{:.2} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{:.0} KB", bytes as f64 / 1000.0)
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
