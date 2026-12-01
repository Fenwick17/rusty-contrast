//! Build an HTML contact sheet from the manifest.
//!
//! Run with `cargo visual` (alias for `cargo run -p framecheck-cli --example
//! visual_check`). Writes `target/visual-check/index.html` plus per-case inputs,
//! heatmaps and JSON. It does not shell out to the CLI; it uses the same core
//! library code.

#[path = "../tests/common/manifest.rs"]
mod manifest;

use std::fs;
use std::path::{Path, PathBuf};

use framecheck_core::{
    BandCounts, ContrastAnalyser, Frame, MODEL_WCAG2, Report, ReportResult, ReportSettings,
    SCHEMA_VERSION, render_heatmap,
};
use image::RgbaImage;

fn main() {
    let manifest = manifest::load_manifest();
    let fixtures = manifest::fixtures_dir();
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/visual-check");
    fs::create_dir_all(&out_dir).expect("create visual-check dir");

    let mut sections = Vec::new();
    for case in &manifest.case {
        if case.expect.exit_code == 2 {
            continue;
        }
        match render_case(case, &fixtures, &out_dir) {
            Ok(section) => sections.push(section),
            Err(error) => eprintln!("skip {}: {error}", case.name),
        }
    }

    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Frame Check visual check</title>\n<style>{CSS}</style>\n</head>\n<body>\n<h1>Frame Check visual check</h1>\n<p>Generated from <code>tests/cases.toml</code>. Each section shows the background, text layer, heatmap, result and whether the case met its expectations.</p>\n{}\n</body>\n</html>\n",
        sections.join("\n")
    );
    let index = out_dir.join("index.html");
    fs::write(&index, html).expect("write index.html");
    println!("{}", index.display());
    let _ = std::process::Command::new("xdg-open").arg(&index).spawn();
}

fn render_case(case: &manifest::Case, fixtures: &Path, out_dir: &Path) -> Result<String, String> {
    let bg_path = manifest::arg_value(&case.args, "--bg")
        .map(|value| manifest::resolve_fixture(fixtures, value))
        .ok_or_else(|| "missing --bg".to_string())?;
    let text_path = manifest::arg_value(&case.args, "--text")
        .map(|value| manifest::resolve_fixture(fixtures, value))
        .ok_or_else(|| "missing --text".to_string())?;

    let (bg_width, bg_height, bg_buffer) = load_rgba(&bg_path)?;
    let (text_width, text_height, text_buffer) = load_rgba(&text_path)?;
    let background = Frame::new(bg_width, bg_height, &bg_buffer, 0.0).map_err(|e| e.to_string())?;
    let text = Frame::new(text_width, text_height, &text_buffer, 0.0).map_err(|e| e.to_string())?;

    let config = manifest::build_config(&case.args);
    let mut analyser = ContrastAnalyser::new(&text, config);
    let result = analyser.analyse(&background).map_err(|e| e.to_string())?;
    let heatmap =
        render_heatmap(&background, &text, &result.band_map).map_err(|e| e.to_string())?;

    let case_dir = out_dir.join(&case.name);
    fs::create_dir_all(&case_dir).map_err(|e| e.to_string())?;
    fs::copy(&bg_path, case_dir.join("bg.png")).map_err(|e| e.to_string())?;
    fs::copy(&text_path, case_dir.join("text.png")).map_err(|e| e.to_string())?;
    save_png(&case_dir.join("heatmap.png"), bg_width, bg_height, &heatmap)?;

    let band_counts = BandCounts::from_band_map(&result.band_map, result.finding.text_pixel_count);
    let regions_total = result.regions.len();
    let shown = regions_total.min(10);
    let regions = &result.regions[..shown];
    let regions_omitted = regions_total - shown;
    let report = Report {
        schema_version: SCHEMA_VERSION,
        model: MODEL_WCAG2,
        settings: ReportSettings {
            threshold: config.threshold,
            alpha_cutoff: config.alpha_cutoff,
            max_failing_pct: config.max_failing_pct,
            region_gap: config.region_gap,
            max_regions: 10,
        },
        result: ReportResult {
            failed: result.finding.failed,
            worst_ratio: result.finding.worst_ratio,
            p05_ratio: result.finding.p05_ratio,
            median_ratio: result.finding.median_ratio,
            failing_pct: result.finding.failing_pct,
            text_pixel_count: result.finding.text_pixel_count,
            width: result.width,
            height: result.height,
        },
        solid_opacity: result.finding.solid_opacity,
        bands: band_counts,
        regions: regions.to_vec(),
        regions_total,
        regions_omitted,
    };
    let report_json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    fs::write(case_dir.join("report.json"), report_json).map_err(|e| e.to_string())?;

    let report_value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
    let mut failures = manifest::check_report(case, &report_value);
    if case.expect.heatmap_probes.is_some() {
        let heatmap_image = RgbaImage::from_raw(bg_width, bg_height, heatmap.clone())
            .ok_or_else(|| "heatmap buffer size mismatch".to_string())?;
        let bg_image = image::open(&bg_path).map_err(|e| e.to_string())?.to_rgba8();
        let text_image = image::open(&text_path)
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let composited = manifest::composite_frame(&bg_image, &text_image);
        failures.extend(manifest::check_heatmap_probes(
            case,
            &heatmap_image,
            &composited,
        ));
    }
    let met = failures.is_empty();

    let verdict = if result.finding.failed {
        "FAIL"
    } else {
        "PASS"
    };
    let marker = if met {
        "met expectations"
    } else {
        "did not meet expectations"
    };
    let marker_class = if met { "ok" } else { "bad" };
    let region_lines = regions
        .iter()
        .map(|region| {
            format!(
                "<li>bbox ({}, {}) {}x{}, worst {:.2}:1, {}, {} pixels</li>",
                region.x,
                region.y,
                region.width,
                region.height,
                region.worst_ratio,
                region.severity.label(),
                region.failing_pixels
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let failure_lines = failures
        .iter()
        .map(|failure| format!("<li>{}</li>", escape(failure)))
        .collect::<Vec<_>>()
        .join("\n");
    let omitted = if regions_omitted > 0 {
        format!(" ({regions_omitted} omitted)")
    } else {
        String::new()
    };
    let failure_block = if failures.is_empty() {
        String::new()
    } else {
        format!("<ul class=\"bad\">{failure_lines}</ul>")
    };

    Ok(format!(
        "<section>\n<h2>{name}</h2>\n<p>{description}</p>\n<p><strong>Provenance:</strong> {provenance}</p>\n<p><strong>Result:</strong> {verdict} — worst {worst:.2}:1, median {median:.2}:1, failing {failing:.2}%, solid opacity {opacity:.2}</p>\n<p><strong>Bands:</strong> pass {pass} ({pass_pct:.2}%), fail {fail} ({fail_pct:.2}%), severe {severe} ({severe_pct:.2}%)</p>\n<p><strong>Regions:</strong> {regions_total} total{omitted}</p>\n<ul>{region_lines}</ul>\n<p class=\"{marker_class}\"><strong>{marker}</strong></p>\n{failure_block}\n<div class=\"images\">\n<figure><img src=\"{name}/bg.png\" alt=\"Background image for {name}\"><figcaption>Background</figcaption></figure>\n<figure><img src=\"{name}/text.png\" alt=\"Text layer for {name}\"><figcaption>Text layer</figcaption></figure>\n<figure><img src=\"{name}/heatmap.png\" alt=\"Heatmap for {name}\"><figcaption>Heatmap</figcaption></figure>\n</div>\n</section>",
        name = escape(&case.name),
        description = escape(&case.description),
        provenance = escape(&case.provenance),
        verdict = verdict,
        worst = result.finding.worst_ratio,
        median = result.finding.median_ratio,
        failing = result.finding.failing_pct,
        opacity = result.finding.solid_opacity,
        pass = band_counts.pass.pixels,
        pass_pct = band_counts.pass.percent,
        fail = band_counts.fail.pixels,
        fail_pct = band_counts.fail.percent,
        severe = band_counts.severe.pixels,
        severe_pct = band_counts.severe.percent,
        regions_total = regions_total,
        omitted = omitted,
        region_lines = region_lines,
        marker_class = marker_class,
        marker = marker,
        failure_block = failure_block,
    ))
}

fn load_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let image = image::open(path).map_err(|e| e.to_string())?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok((width, height, rgba.into_raw()))
}

fn save_png(path: &Path, width: u32, height: u32, buffer: &[u8]) -> Result<(), String> {
    let image = RgbaImage::from_raw(width, height, buffer.to_vec())
        .ok_or_else(|| "heatmap buffer size mismatch".to_string())?;
    image.save(path).map_err(|e| e.to_string())
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const CSS: &str = r#"
:root { color-scheme: light dark; }
body { font-family: system-ui, sans-serif; margin: 2rem auto; max-width: 70rem; padding: 0 1rem; line-height: 1.5; }
section { border: 1px solid #8884; border-radius: 0.5rem; padding: 1rem; margin: 1.5rem 0; }
h1, h2 { line-height: 1.2; }
.images { display: flex; flex-wrap: wrap; gap: 1rem; }
figure { margin: 0; }
img { max-width: 100%; height: auto; border: 1px solid #8884; background: #8881; }
figcaption { font-size: 0.9rem; opacity: 0.8; }
.ok { color: #1a7f37; }
.bad { color: #cf222e; }
code { font-family: ui-monospace, monospace; }
"#;
