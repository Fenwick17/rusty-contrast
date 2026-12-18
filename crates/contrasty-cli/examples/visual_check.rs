//! Build an HTML contact sheet from the manifest, or from an ad hoc flat-mode
//! run.
//!
//! Run with `cargo visual` (alias for `cargo run -p contrasty-cli --example
//! visual_check`). With no arguments it writes `target/visual-check/index.html`
//! plus per-case inputs, heatmaps and JSON. With `--image` and one or more
//! `--area` flags it writes a single ad hoc page to
//! `target/visual-check/adhoc/index.html`.
//!
//! It does not shell out to the CLI; it uses the same core library code and the
//! same argument definitions.

#[path = "../tests/common/manifest.rs"]
mod manifest;

#[path = "../src/args.rs"]
mod args;

#[path = "../src/area.rs"]
mod area;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Parser;
use contrasty_core::{
    BandCounts, CLASS_BACKGROUND, CLASS_EDGE, CLASS_TEXT, DetectConfig, FlatArea, FlatConfig,
    FlatError, Frame, MODE_TEXT_LAYER, MODEL_WCAG2, Proposal, Reliability, Report, ReportResult,
    ReportSettings, Rgb8, SCHEMA_VERSION, Status, analyse_contrast, analyse_flat,
    build_flat_report, hex_colour, propose_text_areas, render_flat_heatmap, render_heatmap,
};
use image::{Rgba, RgbaImage, imageops::FilterType};

/// Ad hoc visual-check arguments: the CLI's flat-mode flags plus `--sweep`.
#[derive(Parser)]
struct AdhocCli {
    #[command(flatten)]
    contrast: args::ContrastArgs,

    /// Tolerance sweep for flattened mode: a comma-separated list of
    /// per-channel tolerances. With no value, uses 4,8,16,32.
    #[arg(
        long,
        value_name = "LIST",
        num_args = 0..=1,
        default_missing_value = "4,8,16,32"
    )]
    sweep: Option<String>,
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() > 1 {
        if let Err(error) = run_adhoc(&argv) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    run_manifest();
}

fn run_manifest() {
    let manifest = manifest::load_manifest();
    let fixtures = manifest::fixtures_dir();
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/visual-check");
    fs::create_dir_all(&out_dir).expect("create visual-check dir");

    let mut sections = Vec::new();
    match render_tolerance_sweep(&fixtures) {
        Ok(sweep) => sections.push(sweep),
        Err(error) => eprintln!("skip tolerance sweep: {error}"),
    }
    for case in &manifest.case {
        if case.expect.exit_code == 2 {
            continue;
        }
        match render_case(case, &fixtures, &out_dir) {
            Ok(section) => sections.push(section),
            Err(error) => eprintln!("skip {}: {error}", case.name),
        }
    }
    for (name, description, relative) in detection_fixtures() {
        let path = fixtures.join(relative);
        if !path.exists() {
            eprintln!("skip detection {name}: missing {}", path.display());
            continue;
        }
        match render_detection_section(name, description, &path, &out_dir) {
            Ok(section) => sections.push(section),
            Err(error) => eprintln!("skip detection {name}: {error}"),
        }
    }

    let html = page(
        "Contrasty visual check",
        "Generated from <code>tests/cases.toml</code>. Each section shows the background or image, text layer or area boxes, heatmap, result and whether the case met its expectations.",
        &sections,
    );
    let index = out_dir.join("index.html");
    fs::write(&index, html).expect("write index.html");
    println!("{}", index.display());
    let _ = std::process::Command::new("xdg-open").arg(&index).spawn();
}

fn run_adhoc(argv: &[String]) -> Result<(), String> {
    // The ad hoc form is `cargo visual -- --image ...`, without the `contrast`
    // subcommand. `AdhocCli` flattens the CLI's flat-mode arguments and adds
    // `--sweep`, so the parser can be reused unchanged.
    let cli = AdhocCli::parse_from(argv);
    let contrast = cli.contrast;
    let sweep = match cli.sweep {
        Some(list) => Some(parse_sweep(&list)?),
        None => None,
    };
    let image_path = contrast
        .image
        .as_deref()
        .ok_or_else(|| "--image is required for ad hoc mode".to_string())?;
    if contrast.area.is_empty() {
        return Err("--area is required for ad hoc mode".to_string());
    }
    let config = contrast.flat_config();
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/visual-check/adhoc");
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(&out_dir).map_err(|error| error.to_string())?;

    let section = render_flat_section(
        FlatSection {
            name: "adhoc",
            description: "Ad hoc flat-mode check.",
            provenance: "Ad hoc run; no manifest expectations.",
            image_path,
            areas: &contrast.area,
            config: &config,
            max_regions: contrast.max_regions,
            sweep_tolerances: sweep.as_deref(),
            expectations: None,
        },
        &out_dir,
    )?;

    let html = page(
        "Contrasty ad hoc visual check",
        "Ad hoc flat-mode run. No manifest entry was used.",
        &[section],
    );
    let index = out_dir.join("index.html");
    fs::write(&index, html).map_err(|error| error.to_string())?;
    println!("{}", index.display());
    let _ = std::process::Command::new("xdg-open").arg(&index).spawn();
    Ok(())
}

/// Parse a comma-separated tolerance list for `--sweep`.
fn parse_sweep(value: &str) -> Result<Vec<u8>, String> {
    let mut tolerances = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("--sweep has an empty value in {value:?}"));
        }
        let tolerance: u8 = part
            .parse()
            .map_err(|_| format!("--sweep values must be integers 0-255, got {part:?}"))?;
        tolerances.push(tolerance);
    }
    if tolerances.is_empty() {
        return Err("--sweep needs at least one tolerance".to_string());
    }
    Ok(tolerances)
}

fn page(title: &str, intro: &str, sections: &[String]) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>{CSS}</style>\n</head>\n<body>\n<h1>{title}</h1>\n<p>{intro}</p>\n{}\n</body>\n</html>\n",
        sections.join("\n")
    )
}

fn render_case(case: &manifest::Case, fixtures: &Path, out_dir: &Path) -> Result<String, String> {
    if manifest::arg_value(&case.args, "--image").is_some() {
        render_flat_case(case, fixtures, out_dir)
    } else {
        render_text_case(case, fixtures, out_dir)
    }
}

fn render_text_case(
    case: &manifest::Case,
    fixtures: &Path,
    out_dir: &Path,
) -> Result<String, String> {
    let bg_path = manifest::arg_value(&case.args, "--bg")
        .map(|value| manifest::resolve_fixture(fixtures, value))
        .ok_or_else(|| "missing --bg".to_string())?;
    let text_path = manifest::arg_value(&case.args, "--text")
        .map(|value| manifest::resolve_fixture(fixtures, value))
        .ok_or_else(|| "missing --text".to_string())?;

    let (bg_width, bg_height, bg_buffer) = load_rgba(&bg_path)?;
    let (text_width, text_height, text_buffer) = load_rgba(&text_path)?;
    let background = Frame::new(bg_width, bg_height, &bg_buffer).map_err(|e| e.to_string())?;
    let text = Frame::new(text_width, text_height, &text_buffer).map_err(|e| e.to_string())?;

    let config = manifest::build_config(&case.args);
    let result = analyse_contrast(&background, &text, &config).map_err(|e| e.to_string())?;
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
        mode: MODE_TEXT_LAYER,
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
    let omitted = if regions_omitted > 0 {
        format!(" ({regions_omitted} omitted)")
    } else {
        String::new()
    };

    Ok(format!(
        "<section>\n<h2>{name}</h2>\n<p>{description}</p>\n<p><strong>Provenance:</strong> {provenance}</p>\n<p><strong>Mode:</strong> text layer</p>\n<p><strong>Result:</strong> {verdict} — worst {worst:.2}:1, median {median:.2}:1, failing {failing:.2}%, solid opacity {opacity:.2}</p>\n<p><strong>Bands:</strong> pass {pass} ({pass_pct:.2}%), fail {fail} ({fail_pct:.2}%), severe {severe} ({severe_pct:.2}%)</p>\n<p><strong>Regions:</strong> {regions_total} total{omitted}</p>\n<ul>{region_lines}</ul>\n{marker_block}\n<div class=\"images\">\n<figure><img src=\"{name}/bg.png\" alt=\"Background image for {name}\"><figcaption>Background</figcaption></figure>\n<figure><img src=\"{name}/text.png\" alt=\"Text layer for {name}\"><figcaption>Text layer</figcaption></figure>\n<figure><img src=\"{name}/heatmap.png\" alt=\"Heatmap for {name}\"><figcaption>Heatmap</figcaption></figure>\n</div>\n</section>",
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
        marker_block = marker_block(marker, marker_class, &failures),
    ))
}

/// One fixture in the tolerance-sweep table.
struct SweepFixture {
    label: String,
    path: String,
    quality: String,
    area: FlatArea,
    truth: Truth,
    separated: bool,
}

/// How the true text and background pixels are known for a sweep fixture.
enum Truth {
    /// A generated fixture: a known text rectangle on a flat background.
    Rect {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    /// The real image: white text on a known flat background colour.
    Real { background: Rgb8 },
}

const SWEEP_TOLERANCES: [u8; 8] = [2, 4, 6, 8, 10, 12, 16, 32];

fn sweep_fixtures() -> Vec<SweepFixture> {
    let mut fixtures = Vec::new();
    let pairs = [
        ("white_on_black", Rgb8::WHITE, true),
        ("black_on_white", Rgb8::new(0, 0, 0), true),
        ("white_on_navy", Rgb8::WHITE, true),
        ("white_on_b0b7c7", Rgb8::WHITE, false),
        ("white_on_d0d0d0", Rgb8::WHITE, false),
        ("black_on_404040", Rgb8::new(0, 0, 0), false),
    ];
    for quality in [75, 85, 95] {
        for (label, text, separated) in pairs {
            fixtures.push(SweepFixture {
                label: format!("{label} q{quality}"),
                path: format!("generated/flat_jpeg_{label}_q{quality}_240x160.jpg"),
                quality: format!("q{quality}"),
                area: FlatArea::new(0, 0, 240, 160, text),
                truth: Truth::Rect {
                    x: 40,
                    y: 50,
                    width: 160,
                    height: 60,
                },
                separated,
            });
        }
    }
    let real = [
        (
            "testing_left",
            130,
            642,
            410,
            200,
            Rgb8::new(0x1e, 0x3a, 0x5f),
        ),
        (
            "testing_right",
            540,
            642,
            258,
            200,
            Rgb8::new(0xb0, 0xb7, 0xc7),
        ),
        (
            "colour_left",
            133,
            888,
            407,
            150,
            Rgb8::new(0x1e, 0x3a, 0x5f),
        ),
        (
            "colour_right",
            540,
            888,
            212,
            150,
            Rgb8::new(0xb0, 0xb7, 0xc7),
        ),
        (
            "contrast_left",
            133,
            1135,
            407,
            143,
            Rgb8::new(0x1e, 0x3a, 0x5f),
        ),
        (
            "contrast_right",
            540,
            1135,
            408,
            143,
            Rgb8::new(0xb0, 0xb7, 0xc7),
        ),
    ];
    for (label, x, y, width, height, background) in real {
        fixtures.push(SweepFixture {
            label: format!("real {label}"),
            path: "real/colour-contrast-test.jpg".to_string(),
            quality: "real".to_string(),
            area: FlatArea::new(x, y, width, height, Rgb8::WHITE),
            truth: Truth::Real { background },
            separated: false,
        });
    }
    fixtures
}

fn render_tolerance_sweep(fixtures_dir: &Path) -> Result<String, String> {
    let mut rows = String::new();
    for fixture in sweep_fixtures() {
        let path = fixtures_dir.join(&fixture.path);
        let (width, height, buffer) = load_rgba(&path)?;
        let frame = Frame::new(width, height, &buffer).map_err(|e| e.to_string())?;
        for tolerance in SWEEP_TOLERANCES {
            let mut config = FlatConfig::default();
            config.text_tolerance = tolerance;
            let result = analyse_flat(&frame, std::slice::from_ref(&fixture.area), &config)
                .map_err(|e| e.to_string())?;
            let area_result = &result.areas[0];
            let (text_pct, background_pct) = sweep_metrics(
                &frame,
                &fixture.area,
                &fixture.truth,
                &result.classification_map,
                config.edge_radius,
            );
            let status = status_verdict(area_result.finding.status);
            let reliability = area_result.finding.reliability.label();
            let marker = if tolerance == contrasty_core::DEFAULT_TEXT_TOLERANCE {
                " class=\"default\""
            } else {
                ""
            };
            rows.push_str(&format!(
                "<tr{marker}><th scope=\"row\">{label}</th><td>{quality}</td><td>{tolerance}</td><td>{text_pct:.2}%</td><td>{background_pct:.2}%</td><td>{status}</td><td>{reliability}</td><td>{separated}</td></tr>\n",
                label = escape(&fixture.label),
                quality = escape(&fixture.quality),
                tolerance = tolerance,
                text_pct = text_pct,
                background_pct = background_pct,
                status = status,
                reliability = reliability,
                separated = if fixture.separated { "yes" } else { "no" },
            ));
        }
    }
    Ok(format!(
        "<section>\n<h2>Tolerance sweep</h2>\n<p>Each row runs the flat analysis at one per-channel text tolerance. <strong>Text recovered</strong> is the share of true text pixels classified as text; <strong>background measured</strong> is the share of true background pixels beyond the edge radius classified as background. The default tolerance is <strong>{default}</strong>: the smallest candidate where both figures are at least 98% on the well-separated fixtures at quality 75 or better. The real-image rows use the known flat background colours and white text as an approximation of the true sets.</p>\n<table class=\"sweep\">\n<caption>Tolerance sweep (default row highlighted)</caption>\n<thead>\n<tr><th scope=\"col\">Fixture</th><th scope=\"col\">Quality</th><th scope=\"col\">Tolerance</th><th scope=\"col\">Text recovered</th><th scope=\"col\">Background measured</th><th scope=\"col\">Result</th><th scope=\"col\">Reliability</th><th scope=\"col\">Well separated</th></tr>\n</thead>\n<tbody>\n{rows}</tbody>\n</table>\n</section>",
        default = contrasty_core::DEFAULT_TEXT_TOLERANCE,
        rows = rows,
    ))
}

fn sweep_metrics(
    frame: &Frame,
    area: &FlatArea,
    truth: &Truth,
    classification_map: &[u8],
    edge_radius: u32,
) -> (f64, f64) {
    let frame_width = frame.width() as usize;
    let area_width = area.width as usize;
    let mut real_text = vec![false; area_width * area.height as usize];
    if matches!(truth, Truth::Real { .. }) {
        for local_y in 0..area.height {
            for local_x in 0..area.width {
                let pixel = frame
                    .pixel(area.x + local_x, area.y + local_y)
                    .expect("area pixels were validated to be inside the frame");
                if pixel.r >= 200 && pixel.g >= 200 && pixel.b >= 200 {
                    real_text[local_y as usize * area_width + local_x as usize] = true;
                }
            }
        }
    }

    let mut true_text = 0usize;
    let mut recovered_text = 0usize;
    let mut true_background = 0usize;
    let mut measured_background = 0usize;
    for local_y in 0..area.height {
        for local_x in 0..area.width {
            let x = area.x + local_x;
            let y = area.y + local_y;
            let class = classification_map[y as usize * frame_width + x as usize];
            let (is_text, is_background) = match truth {
                Truth::Rect {
                    x: rx,
                    y: ry,
                    width: rw,
                    height: rh,
                } => {
                    let in_text = x >= *rx && x < rx + rw && y >= *ry && y < ry + rh;
                    let near_text = x + edge_radius >= *rx
                        && x <= rx + rw - 1 + edge_radius
                        && y + edge_radius >= *ry
                        && y <= ry + rh - 1 + edge_radius;
                    (in_text, !in_text && !near_text)
                }
                Truth::Real { background } => {
                    let pixel = frame
                        .pixel(x, y)
                        .expect("area pixels were validated to be inside the frame");
                    let is_text = real_text[local_y as usize * area_width + local_x as usize];
                    let is_background =
                        rgb_close(Rgb8::new(pixel.r, pixel.g, pixel.b), *background, 8)
                            && !near_real_text(&real_text, area, local_x, local_y, edge_radius);
                    (is_text, is_background)
                }
            };
            if is_text {
                true_text += 1;
                if class == CLASS_TEXT {
                    recovered_text += 1;
                }
            } else if is_background {
                true_background += 1;
                if class == CLASS_BACKGROUND {
                    measured_background += 1;
                }
            }
        }
    }
    let text_pct = if true_text == 0 {
        100.0
    } else {
        100.0 * recovered_text as f64 / true_text as f64
    };
    let background_pct = if true_background == 0 {
        100.0
    } else {
        100.0 * measured_background as f64 / true_background as f64
    };
    (text_pct, background_pct)
}

fn near_real_text(mask: &[bool], area: &FlatArea, local_x: u32, local_y: u32, radius: u32) -> bool {
    let width = i64::from(area.width);
    let height = i64::from(area.height);
    let radius = i64::from(radius);
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let nx = i64::from(local_x) + dx;
            let ny = i64::from(local_y) + dy;
            if nx >= 0
                && nx < width
                && ny >= 0
                && ny < height
                && mask[ny as usize * area.width as usize + nx as usize]
            {
                return true;
            }
        }
    }
    false
}

fn rgb_close(a: Rgb8, b: Rgb8, tolerance: u8) -> bool {
    a.r.abs_diff(b.r) <= tolerance
        && a.g.abs_diff(b.g) <= tolerance
        && a.b.abs_diff(b.b) <= tolerance
}

/// Everything needed to render one flat-mode section.
struct FlatSection<'a> {
    name: &'a str,
    description: &'a str,
    provenance: &'a str,
    image_path: &'a Path,
    areas: &'a [FlatArea],
    config: &'a FlatConfig,
    max_regions: usize,
    /// Tolerances to compare in a sweep, or `None` for a single analysis.
    sweep_tolerances: Option<&'a [u8]>,
    /// `None` for an ad hoc run, which has no manifest expectations.
    expectations: Option<&'a manifest::Case>,
}

/// The detection fixtures shown on the visual page, with a short description.
fn detection_fixtures() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            "detect_text_rows",
            "Three rows of six solid 12x24 glyphs, 10 px apart: two white and one orange. Expect three high-confidence proposals.",
            "generated/text_rows_400x200.png",
        ),
        (
            "detect_text_rows_q75",
            "The same graphic as JPEG at quality 75.",
            "generated/text_rows_q75_400x200.jpg",
        ),
        (
            "detect_text_rows_q85",
            "The same graphic as JPEG at quality 85.",
            "generated/text_rows_q85_400x200.jpg",
        ),
        (
            "detect_mixed",
            "One six-glyph row (high confidence) and one two-glyph row (low confidence).",
            "generated/detect_mixed_400x200.png",
        ),
        (
            "detect_blind_spot",
            "White text on #F0F0F0: the documented blind spot. Expect no proposals.",
            "generated/detect_blind_spot_400x200.png",
        ),
        (
            "detect_logo",
            "A solid white panel: not text. Expect no proposals.",
            "generated/detect_logo_400x200.png",
        ),
        (
            "detect_underline",
            "A thin white underline: not text. Expect no proposals.",
            "generated/detect_underline_400x200.png",
        ),
        (
            "detect_blob",
            "A single glyph-sized blob: not text. Expect no proposals.",
            "generated/detect_blob_400x200.png",
        ),
        (
            "detect_gradient",
            "A smooth gradient: not a flat graphic. Expect the photographic warning.",
            "generated/palette_gradient_400x200.png",
        ),
        (
            "detect_photo",
            "A photo-like noise image: not a flat graphic. Expect the photographic warning.",
            "generated/palette_photo_400x200.png",
        ),
        (
            "detect_real",
            "The real colour-contrast-test.jpg. Expect three proposals that contain the measured text.",
            "real/colour-contrast-test.jpg",
        ),
    ]
}

/// Render one detection fixture: the image with its proposals and a table of
/// the numbers beside each.
fn render_detection_section(
    name: &str,
    description: &str,
    image_path: &Path,
    out_dir: &Path,
) -> Result<String, String> {
    let (width, height, buffer) = load_rgba(image_path)?;
    let frame = Frame::new(width, height, &buffer).map_err(|e| e.to_string())?;
    let detection = propose_text_areas(&frame, &DetectConfig::default());

    let case_dir = out_dir.join(name);
    fs::create_dir_all(&case_dir).map_err(|e| e.to_string())?;
    let image = image::open(image_path)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    image
        .save(case_dir.join("image.png"))
        .map_err(|e| e.to_string())?;

    let overlay = proposal_overlay_svg(
        name,
        width,
        height,
        &detection.proposals,
        &format!("{name}/image.png"),
    );
    fs::write(case_dir.join("proposals.svg"), &overlay).map_err(|e| e.to_string())?;

    let rows = detection
        .proposals
        .iter()
        .enumerate()
        .map(|(index, proposal)| {
            let hex = hex_colour(proposal.colour);
            format!(
                "<tr><td>S{number}</td><td><span class=\"swatch\" style=\"background:{hex}\"></span> <code>{hex}</code></td><td>{x}, {y}</td><td>{width} x {height}</td><td>{glyphs}</td><td>{confidence}</td><td>{reason}</td></tr>",
                number = index + 1,
                hex = hex,
                x = proposal.x,
                y = proposal.y,
                width = proposal.width,
                height = proposal.height,
                glyphs = proposal.glyph_count,
                confidence = proposal.confidence.label(),
                reason = if proposal.reason.is_empty() {
                    "—".to_string()
                } else {
                    escape(proposal.reason)
                },
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let warnings = render_warnings(&detection.warnings);
    let flat = if detection.flat_graphic { "yes" } else { "no" };
    Ok(format!(
        "<section>\n<h2>{name}</h2>\n<p>{description}</p>\n<p><strong>Flat graphic:</strong> {flat} — {count} proposal(s)</p>\n{warnings}\n<figure><a href=\"{name}/proposals.svg\">{overlay}</a><figcaption>Original image with suggestion boxes (dotted, S labels) and their numbers</figcaption></figure>\n<table class=\"proposals\"><caption>Suggestions for {name}</caption><thead><tr><th scope=\"col\">#</th><th scope=\"col\">Colour</th><th scope=\"col\">x, y</th><th scope=\"col\">Width x height</th><th scope=\"col\">Glyphs</th><th scope=\"col\">Confidence</th><th scope=\"col\">Reason</th></tr></thead><tbody>{rows}</tbody></table>\n</section>",
        name = escape(name),
        description = escape(description),
        flat = flat,
        count = detection.proposals.len(),
        warnings = warnings,
        overlay = overlay,
        rows = rows,
    ))
}

/// Build an inline SVG with the image and a dotted two-tone box and an `S`
/// label for each proposal.
fn proposal_overlay_svg(
    name: &str,
    width: u32,
    height: u32,
    proposals: &[Proposal],
    image_href: &str,
) -> String {
    let title_id = format!("{name}-proposals-title");
    let desc_id = format!("{name}-proposals-desc");
    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" class=\"overlay\" role=\"img\" aria-labelledby=\"{title_id} {desc_id}\">\n"
    ));
    svg.push_str(&format!(
        "<title id=\"{title_id}\">{}</title>\n",
        escape(name)
    ));
    svg.push_str(&format!(
        "<desc id=\"{desc_id}\">Original image with {} suggestion box(es) outlined with a dotted line.</desc>\n",
        proposals.len()
    ));
    svg.push_str(&format!(
        "<image href=\"{}\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" />\n",
        escape(image_href)
    ));
    let font_size = (width.min(height) / 20).clamp(12, 48);
    let label_width = font_size * 2;
    let label_height = font_size * 3 / 2;
    for (index, proposal) in proposals.iter().enumerate() {
        let label = format!("S{}", index + 1);
        let accessible = format!(
            "Suggestion {}: colour {}, box ({}, {}) {}x{}, {} confidence",
            index + 1,
            hex_colour(proposal.colour),
            proposal.x,
            proposal.y,
            proposal.width,
            proposal.height,
            proposal.confidence.label()
        );
        svg.push_str(&format!(
            "<g role=\"group\" aria-label=\"{}\">\n",
            escape(&accessible)
        ));
        svg.push_str(&format!("<title>{}</title>\n", escape(&accessible)));
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#000000\" stroke-width=\"4\" stroke-dasharray=\"4 8\" />\n",
            x = proposal.x,
            y = proposal.y,
            w = proposal.width,
            h = proposal.height
        ));
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#ffffff\" stroke-width=\"2\" stroke-dasharray=\"4 8\" />\n",
            x = proposal.x,
            y = proposal.y,
            w = proposal.width,
            h = proposal.height
        ));
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{label_width}\" height=\"{label_height}\" fill=\"#000000\" fill-opacity=\"0.8\" />\n",
            x = proposal.x,
            y = proposal.y
        ));
        svg.push_str(&format!(
            "<text x=\"{tx}\" y=\"{ty}\" fill=\"#ffffff\" font-family=\"sans-serif\" font-size=\"{font_size}\" font-weight=\"bold\">{label}</text>\n",
            tx = proposal.x + font_size / 2,
            ty = proposal.y + label_height - font_size / 3,
            label = label
        ));
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    svg
}

fn render_flat_case(
    case: &manifest::Case,
    fixtures: &Path,
    out_dir: &Path,
) -> Result<String, String> {
    let image_path = manifest::arg_value(&case.args, "--image")
        .map(|value| manifest::resolve_fixture(fixtures, value))
        .ok_or_else(|| "missing --image".to_string())?;
    let areas = manifest::arg_values(&case.args, "--area")
        .into_iter()
        .map(area::parse_area)
        .collect::<Result<Vec<_>, _>>()?;
    let config = manifest::build_flat_config(&case.args);
    let max_regions = manifest::arg_value(&case.args, "--max-regions")
        .and_then(|value| value.parse().ok())
        .unwrap_or(10usize);

    render_flat_section(
        FlatSection {
            name: &case.name,
            description: &case.description,
            provenance: &case.provenance,
            image_path: &image_path,
            areas: &areas,
            config: &config,
            max_regions,
            sweep_tolerances: case.sweep_tolerances.as_deref(),
            expectations: Some(case),
        },
        out_dir,
    )
}

fn render_flat_section(input: FlatSection, out_dir: &Path) -> Result<String, String> {
    let (width, height, buffer) = load_rgba(input.image_path)?;
    let frame = Frame::new(width, height, &buffer).map_err(|e| e.to_string())?;
    let result = analyse_flat(&frame, input.areas, input.config).map_err(|e| e.to_string())?;
    let heatmap = render_flat_heatmap(&frame, &result.band_map).map_err(|e| e.to_string())?;

    let case_dir = out_dir.join(input.name);
    fs::create_dir_all(&case_dir).map_err(|e| e.to_string())?;
    let image = image::open(input.image_path)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    image
        .save(case_dir.join("image.png"))
        .map_err(|e| e.to_string())?;
    write_area_overlay(&case_dir, input.name, width, height, input.areas)?;
    save_png(&case_dir.join("heatmap.png"), width, height, &heatmap)?;

    let report = build_flat_report(&result, input.config, input.max_regions);
    let report_json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    fs::write(case_dir.join("report.json"), report_json).map_err(|e| e.to_string())?;

    let mut failures = Vec::new();
    if let Some(case) = input.expectations {
        let report_value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
        failures.extend(manifest::check_report(case, &report_value));
        if case.expect.heatmap_probes.is_some() {
            let heatmap_image = RgbaImage::from_raw(width, height, heatmap.clone())
                .ok_or_else(|| "heatmap buffer size mismatch".to_string())?;
            failures.extend(manifest::check_heatmap_probes(case, &heatmap_image, &image));
        }
    }
    let met = failures.is_empty();
    let (marker, marker_class) = match input.expectations {
        Some(_) if met => ("met expectations", "ok"),
        Some(_) => ("did not meet expectations", "bad"),
        None => ("ad hoc run (no manifest expectations)", "ok"),
    };
    let verdict = status_verdict(result.status);
    let warnings = render_warnings(&result.warnings);
    let heatmap_image = RgbaImage::from_raw(width, height, heatmap.clone())
        .ok_or_else(|| "heatmap buffer size mismatch".to_string())?;

    let visuals = AreaVisuals {
        classification_map: &result.classification_map,
        frame_width: width,
        frame,
        image: &image,
        heatmap: &heatmap_image,
        config: input.config,
        case_dir: &case_dir,
        case_name: input.name,
    };
    let mut area_blocks = Vec::new();
    for (index, area_result) in result.areas.iter().enumerate() {
        area_blocks.push(flat_area_block(
            index + 1,
            area_result,
            input.max_regions,
            &visuals,
            input.sweep_tolerances,
        )?);
    }
    let area_blocks = area_blocks.join("\n");

    let overlay_figure = overlay_figure_html(input.name, width, height, input.areas);

    Ok(format!(
        "<section>\n<h2>{name}</h2>\n<p>{description}</p>\n<p><strong>Provenance:</strong> {provenance}</p>\n<p><strong>Mode:</strong> flat (text found by colour {tolerance_txt}; edge radius {edge_radius})</p>\n<p><strong>Result:</strong> {verdict} — {area_count} area(s)</p>\n{warnings}\n<div class=\"pair\">\n{overlay_figure}\n<figure><a href=\"{name}/heatmap.png\"><img class=\"overlay\" src=\"{name}/heatmap.png\" alt=\"Heatmap for {name}, tinting background pixels that fight the text colour\"></a><figcaption>Heatmap (tinted pixels are background pixels that fight the text colour)</figcaption></figure>\n</div>\n{area_blocks}\n{marker_block}\n</section>",
        name = escape(input.name),
        description = escape(input.description),
        provenance = escape(input.provenance),
        tolerance_txt = if input.config.text_tolerance == 0 {
            "exactly".to_string()
        } else {
            format!("within {}", input.config.text_tolerance)
        },
        edge_radius = input.config.edge_radius,
        verdict = verdict,
        area_count = result.areas.len(),
        warnings = warnings,
        overlay_figure = overlay_figure,
        area_blocks = area_blocks,
        marker_block = marker_block(marker, marker_class, &failures),
    ))
}

/// The shared inputs for rendering one area's crops and classification map.
struct AreaVisuals<'a> {
    classification_map: &'a [u8],
    frame_width: u32,
    frame: Frame<'a>,
    image: &'a RgbaImage,
    heatmap: &'a RgbaImage,
    config: &'a FlatConfig,
    case_dir: &'a Path,
    case_name: &'a str,
}

fn flat_area_block(
    index: usize,
    area_result: &contrasty_core::FlatAreaResult,
    max_regions: usize,
    visuals: &AreaVisuals,
    sweep_tolerances: Option<&[u8]>,
) -> Result<String, String> {
    let finding = &area_result.finding;
    let area = finding.area;
    let total = area_result.regions.len();
    let shown = total.min(max_regions);
    let region_lines = area_result.regions[..shown]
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
    let omitted = if total > shown {
        format!(" ({} omitted)", total - shown)
    } else {
        String::new()
    };
    let verdict = status_verdict(finding.status);
    let area_pixels = u64::from(area.width) * u64::from(area.height);
    let text_share = finding.text_share * 100.0;
    let note = if finding.reliability == Reliability::Low {
        "<p class=\"warn\"><strong>Warning:</strong> the text/background separation is unreliable; this area cannot be confirmed if the measured result would otherwise pass.</p>"
    } else {
        ""
    };
    let badges = format!(
        "<p class=\"badges\"><span class=\"badge {reliability_class}\">reliability: {reliability}</span> <span class=\"badge {status_class}\">status: {status}</span></p>",
        reliability_class = if finding.reliability == Reliability::Low {
            "bad"
        } else {
            "ok"
        },
        reliability = finding.reliability.label(),
        status_class = match finding.status {
            Status::Pass => "ok",
            Status::Fail => "bad",
            _ => "warn",
        },
        status = finding.status.label(),
    );
    let edge_pixels = area_pixels
        .saturating_sub(finding.text_pixel_count as u64)
        .saturating_sub(finding.background_pixel_count as u64);

    let original_crop = format!("area-{index}-original.png");
    let heatmap_crop = format!("area-{index}-heatmap.png");
    let classes = format!("area-{index}-classes.png");
    write_crop(&visuals.case_dir.join(&original_crop), visuals.image, &area)?;
    write_crop(
        &visuals.case_dir.join(&heatmap_crop),
        visuals.heatmap,
        &area,
    )?;
    write_classification_map(
        &visuals.case_dir.join(&classes),
        visuals.classification_map,
        visuals.frame_width,
        &area,
        2,
    )?;

    let dominant = render_dominant_colours(&dominant_colours(&visuals.frame, &area, 3));

    let (classification, legend) = if let Some(tolerances) = sweep_tolerances {
        let rows = sweep_rows(
            &visuals.frame,
            &area,
            index,
            visuals.config,
            tolerances,
            visuals.case_dir,
            visuals.case_name,
        )?;
        (
            render_sweep_table(index, &rows),
            "<ul class=\"legend\">\n<li><span class=\"swatch\" style=\"background:#0072B2\"></span> Text pixels</li>\n<li><span class=\"swatch\" style=\"background:#E69F00\"></span> Excluded edge pixels</li>\n<li><span class=\"swatch\" style=\"background:#D9D9D9\"></span> Measured background pixels</li>\n</ul>"
                .to_string(),
        )
    } else {
        (
            format!(
                "<figure><img class=\"zoom\" src=\"{case_name}/{classes}\" alt=\"Classification map of area {index} for {case_name}: text, excluded edge and measured background pixels\"><figcaption>Classification map, area {index} (2x)</figcaption></figure>",
                case_name = escape(visuals.case_name),
                classes = classes,
                index = index,
            ),
            format!(
                "<ul class=\"legend\">\n<li><span class=\"swatch\" style=\"background:#0072B2\"></span> Text pixels: {text}</li>\n<li><span class=\"swatch\" style=\"background:#E69F00\"></span> Excluded edge pixels: {edge}</li>\n<li><span class=\"swatch\" style=\"background:#D9D9D9\"></span> Measured background pixels: {background}</li>\n</ul>",
                text = finding.text_pixel_count,
                edge = edge_pixels,
                background = finding.background_pixel_count,
            ),
        )
    };

    Ok(format!(
        "<h3>Area {index}: box ({x}, {y}) {w}x{h}{turned}, text colour {colour}</h3>\n<p><strong>{verdict}</strong> — text pixels {text} ({text_share:.2}% of the box area), background pixels {background}, worst {worst:.2}:1, median {median:.2}:1, failing {failing:.2}%</p>\n{badges}\n{note}\n<p><strong>Bands:</strong> pass {pass} ({pass_pct:.2}%), fail {fail} ({fail_pct:.2}%), severe {severe} ({severe_pct:.2}%)</p>\n<p><strong>Regions:</strong> {total} total{omitted}</p>\n<ul>{region_lines}</ul>\n{dominant}\n<div class=\"crops\">\n<figure><img class=\"zoom\" src=\"{case_name}/{original_crop}\" alt=\"Zoomed original crop of area {index} for {case_name}\"><figcaption>Original, area {index} (2x)</figcaption></figure>\n<figure><img class=\"zoom\" src=\"{case_name}/{heatmap_crop}\" alt=\"Zoomed heatmap crop of area {index} for {case_name}\"><figcaption>Heatmap, area {index} (2x)</figcaption></figure>\n</div>\n{classification}\n{legend}",
        x = area.x,
        y = area.y,
        w = area.width,
        h = area.height,
        turned = turned_text(&area),
        colour = hex_colour(area.colour),
        verdict = verdict,
        text = finding.text_pixel_count,
        text_share = text_share,
        background = finding.background_pixel_count,
        worst = finding.worst_ratio,
        median = finding.median_ratio,
        failing = finding.failing_pct,
        badges = badges,
        note = note,
        pass = area_result.bands.pass.pixels,
        pass_pct = area_result.bands.pass.percent,
        fail = area_result.bands.fail.pixels,
        fail_pct = area_result.bands.fail.percent,
        severe = area_result.bands.severe.pixels,
        severe_pct = area_result.bands.severe.percent,
        total = total,
        omitted = omitted,
        region_lines = region_lines,
        dominant = dominant,
        case_name = escape(visuals.case_name),
        original_crop = original_crop,
        heatmap_crop = heatmap_crop,
        classification = classification,
        legend = legend,
    ))
}

/// One row of the tolerance sweep for an area.
struct SweepRow {
    tolerance: u8,
    /// Relative path to the classification map, or `None` when the tolerance
    /// found no text pixels.
    map_path: Option<String>,
    /// The error the CLI would print, when there is no map.
    error: Option<String>,
    text_share: f64,
    background_pixels: usize,
    reliability: Reliability,
    status: Status,
    bands: BandCounts,
}

/// Run the existing flat analysis once per tolerance for one area.
///
/// Each call uses [`analyse_flat`] with a single area, so a tolerance that
/// finds no text pixels only affects that area's row. The error is rebuilt with
/// the area's real 1-based index so it matches what the CLI would print.
fn sweep_rows(
    frame: &Frame,
    area: &FlatArea,
    area_index: usize,
    config: &FlatConfig,
    tolerances: &[u8],
    case_dir: &Path,
    case_name: &str,
) -> Result<Vec<SweepRow>, String> {
    let mut rows = Vec::with_capacity(tolerances.len());
    for &tolerance in tolerances {
        let mut sweep_config = *config;
        sweep_config.text_tolerance = tolerance;
        match analyse_flat(frame, std::slice::from_ref(area), &sweep_config) {
            Ok(result) => {
                let area_result = &result.areas[0];
                let finding = &area_result.finding;
                let area_pixels = u64::from(area.width) * u64::from(area.height);
                let text_share = if area_pixels == 0 {
                    0.0
                } else {
                    100.0 * finding.text_pixel_count as f64 / area_pixels as f64
                };
                let map_name = format!("area-{area_index}-tol-{tolerance}-classes.png");
                write_classification_map(
                    &case_dir.join(&map_name),
                    &result.classification_map,
                    result.width,
                    area,
                    map_scale(area),
                )?;
                rows.push(SweepRow {
                    tolerance,
                    map_path: Some(format!("{case_name}/{map_name}")),
                    error: None,
                    text_share,
                    background_pixels: finding.background_pixel_count,
                    reliability: finding.reliability,
                    status: finding.status,
                    bands: area_result.bands,
                });
            }
            Err(FlatError::NoTextPixels {
                colour,
                tolerance: reported_tolerance,
                ..
            }) => {
                let error = FlatError::NoTextPixels {
                    index: area_index,
                    colour,
                    tolerance: reported_tolerance,
                };
                rows.push(SweepRow {
                    tolerance,
                    map_path: None,
                    error: Some(format!("error: {error}")),
                    text_share: 0.0,
                    background_pixels: 0,
                    reliability: Reliability::Ok,
                    status: Status::Fail,
                    bands: BandCounts::from_counts(0, 0, 0, 0),
                });
            }
            Err(FlatError::NoBackgroundPixels { .. }) => {
                let error = FlatError::NoBackgroundPixels { index: area_index };
                rows.push(SweepRow {
                    tolerance,
                    map_path: None,
                    error: Some(format!("error: {error}")),
                    text_share: 0.0,
                    background_pixels: 0,
                    reliability: Reliability::Ok,
                    status: Status::Fail,
                    bands: BandCounts::from_counts(0, 0, 0, 0),
                });
            }
            Err(other) => return Err(other.to_string()),
        }
    }
    Ok(rows)
}

/// Render the compact per-area sweep grid.
fn render_sweep_table(area_index: usize, rows: &[SweepRow]) -> String {
    let mut body = String::new();
    for row in rows {
        if let Some(error) = &row.error {
            body.push_str(&format!(
                "<tr><th scope=\"row\">{tolerance}</th><td colspan=\"7\" class=\"bad\">{error}</td></tr>\n",
                tolerance = row.tolerance,
                error = escape(error),
            ));
            continue;
        }
        let verdict = status_verdict(row.status);
        let note = if row.reliability == Reliability::Low {
            "Separation is unreliable; the result cannot be confirmed if it would otherwise pass."
        } else {
            "—"
        };
        body.push_str(&format!(
            "<tr><th scope=\"row\">{tolerance}</th><td><img class=\"zoom\" src=\"{map}\" alt=\"Classification map of area {area_index} at text tolerance {tolerance}: text, excluded edge and measured background pixels\"></td><td>{text_share:.2}%</td><td>{background}</td><td>{verdict}</td><td>{reliability}</td><td>pass {pass} ({pass_pct:.2}%), fail {fail} ({fail_pct:.2}%), severe {severe} ({severe_pct:.2}%)</td><td>{note}</td></tr>\n",
            tolerance = row.tolerance,
            map = escape(row.map_path.as_deref().unwrap_or("")),
            text_share = row.text_share,
            background = row.background_pixels,
            verdict = verdict,
            reliability = row.reliability.label(),
            pass = row.bands.pass.pixels,
            pass_pct = row.bands.pass.percent,
            fail = row.bands.fail.pixels,
            fail_pct = row.bands.fail.percent,
            severe = row.bands.severe.pixels,
            severe_pct = row.bands.severe.percent,
            note = note,
        ));
    }
    format!(
        "<table class=\"sweep\">\n<caption>Classification by text tolerance for area {area_index}</caption>\n<thead>\n<tr><th scope=\"col\">Tolerance</th><th scope=\"col\">Classification map</th><th scope=\"col\">Text share</th><th scope=\"col\">Background pixels</th><th scope=\"col\">Result</th><th scope=\"col\">Reliability</th><th scope=\"col\">Bands</th><th scope=\"col\">Note</th></tr>\n</thead>\n<tbody>\n{body}</tbody>\n</table>"
    )
}

/// A quantised colour and how much of an area it covers.
struct DominantColour {
    colour: Rgb8,
    pixels: usize,
    share: f64,
}

/// The most common colours in an area, after quantising each channel to steps
/// of 8. Display only: this never feeds the measurement.
fn dominant_colours(frame: &Frame, area: &FlatArea, top_n: usize) -> Vec<DominantColour> {
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let pixel = frame
                .pixel(x, y)
                .expect("area pixels were validated to be inside the frame");
            let quantised = [(pixel.r / 8) * 8, (pixel.g / 8) * 8, (pixel.b / 8) * 8];
            *counts.entry(quantised).or_insert(0) += 1;
        }
    }
    let total = u64::from(area.width) * u64::from(area.height);
    let mut entries: Vec<([u8; 3], usize)> = counts.into_iter().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    entries
        .into_iter()
        .take(top_n)
        .map(|(rgb, pixels)| DominantColour {
            colour: Rgb8::new(rgb[0], rgb[1], rgb[2]),
            pixels,
            share: if total == 0 {
                0.0
            } else {
                100.0 * pixels as f64 / total as f64
            },
        })
        .collect()
}

fn render_dominant_colours(colours: &[DominantColour]) -> String {
    let items = colours
        .iter()
        .map(|colour| {
            format!(
                "<li><span class=\"swatch\" style=\"background:{hex}\"></span> <code>{hex}</code> — {share:.2}% ({pixels} pixels)</li>",
                hex = hex_colour(colour.colour),
                share = colour.share,
                pixels = colour.pixels,
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<div class=\"dominant\">\n<p><strong>most common colours in this area (to help check the text colour):</strong></p>\n<ul class=\"swatches\">\n{items}\n</ul>\n</div>",
        items = items,
    )
}

/// How much to scale a classification map: 2x for small boxes, 1x for large
/// ones, so the sweep grid stays compact.
fn map_scale(area: &FlatArea) -> u32 {
    if area.width.max(area.height) <= 320 {
        2
    } else {
        1
    }
}

fn status_verdict(status: Status) -> &'static str {
    match status {
        Status::Pass => "PASS",
        Status::Fail => "FAIL",
        _ => "CAN'T CONFIRM",
    }
}

fn render_warnings(warnings: &[String]) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let items = warnings
        .iter()
        .map(|warning| format!("<li>{}</li>", escape(warning)))
        .collect::<Vec<_>>()
        .join("\n");
    format!("<div class=\"warn\"><strong>Warnings:</strong><ul>{items}</ul></div>")
}

fn marker_block(marker: &str, marker_class: &str, failures: &[String]) -> String {
    let failure_block = if failures.is_empty() {
        String::new()
    } else {
        let failure_lines = failures
            .iter()
            .map(|failure| format!("<li>{}</li>", escape(failure)))
            .collect::<Vec<_>>()
            .join("\n");
        format!("<ul class=\"bad\">{failure_lines}</ul>")
    };
    format!("<p class=\"{marker_class}\"><strong>{marker}</strong></p>\n{failure_block}")
}

/// Build the inline SVG that embeds the untouched original image and outlines
/// each area. The original PNG is never modified.
///
/// The overlay is inlined into the page rather than loaded through `<img>`:
/// browsers do not load an SVG's external `<image>` when the SVG is referenced
/// by `<img>`, which left the boxes on an empty background.
fn area_overlay_svg(
    name: &str,
    width: u32,
    height: u32,
    areas: &[FlatArea],
    image_href: &str,
) -> String {
    let title_id = format!("{name}-overlay-title");
    let desc_id = format!("{name}-overlay-desc");
    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" class=\"overlay\" role=\"img\" aria-labelledby=\"{title_id} {desc_id}\">\n"
    ));
    svg.push_str(&format!(
        "<title id=\"{title_id}\">{}</title>\n",
        escape(name)
    ));
    svg.push_str(&format!(
        "<desc id=\"{desc_id}\">Original image with {} analysed area box(es) outlined.</desc>\n",
        areas.len()
    ));
    svg.push_str(&format!(
        "<image href=\"{}\" x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" />\n",
        escape(image_href)
    ));
    let font_size = (width.min(height) / 20).clamp(12, 48);
    let label_width = font_size * 2;
    let label_height = font_size * 3 / 2;
    for (index, area) in areas.iter().enumerate() {
        let label = index + 1;
        let accessible = format!(
            "Area {label}: box ({}, {}) {}x{}{}",
            area.x,
            area.y,
            area.width,
            area.height,
            turned_text(area)
        );
        svg.push_str(&format!(
            "<g role=\"group\" aria-label=\"{}\">\n",
            escape(&accessible)
        ));
        svg.push_str(&format!("<title>{}</title>\n", escape(&accessible)));
        // A turned area is drawn as its unrotated box turned about the box
        // centre; SVG's rotate() is clockwise on screen, as the angle is.
        let turned = area.angle != 0.0;
        if turned {
            svg.push_str(&format!(
                "<g transform=\"rotate({} {} {})\">\n",
                area.angle,
                f64::from(area.x) + f64::from(area.width) / 2.0,
                f64::from(area.y) + f64::from(area.height) / 2.0
            ));
        }
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#000000\" stroke-width=\"4\" />\n",
            x = area.x,
            y = area.y,
            w = area.width,
            h = area.height
        ));
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#ffff00\" stroke-width=\"2\" />\n",
            x = area.x,
            y = area.y,
            w = area.width,
            h = area.height
        ));
        svg.push_str(&format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{label_width}\" height=\"{label_height}\" fill=\"#000000\" fill-opacity=\"0.7\" />\n",
            x = area.x,
            y = area.y
        ));
        svg.push_str(&format!(
            "<text x=\"{tx}\" y=\"{ty}\" fill=\"#ffffff\" font-family=\"sans-serif\" font-size=\"{font_size}\" font-weight=\"bold\">{label}</text>\n",
            tx = area.x + font_size / 2,
            ty = area.y + label_height - font_size / 3,
            label = label
        ));
        if turned {
            svg.push_str("</g>\n");
        }
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    svg
}

/// ", turned N degrees" for a turned area, and nothing for an upright one, so
/// upright areas are described exactly as before.
fn turned_text(area: &FlatArea) -> String {
    if area.angle == 0.0 {
        String::new()
    } else {
        format!(", turned {} degrees", area.angle)
    }
}

/// The figure that shows the inline overlay and links to the full-size SVG.
fn overlay_figure_html(name: &str, width: u32, height: u32, areas: &[FlatArea]) -> String {
    let overlay = area_overlay_svg(name, width, height, areas, &format!("{name}/image.png"));
    format!(
        "<figure><a href=\"{name}/areas.svg\">{overlay}</a><figcaption>Original image with area boxes (click to open full size)</figcaption></figure>",
        name = escape(name),
    )
}

/// Write an SVG that embeds the untouched original image and outlines each
/// area. The original PNG is never modified.
fn write_area_overlay(
    case_dir: &Path,
    name: &str,
    width: u32,
    height: u32,
    areas: &[FlatArea],
) -> Result<(), String> {
    let svg = area_overlay_svg(name, width, height, areas, "image.png");
    fs::write(case_dir.join("areas.svg"), svg).map_err(|error| error.to_string())
}

/// Write a nearest-neighbour crop of `image` for one area.
fn write_crop(path: &Path, image: &RgbaImage, area: &FlatArea) -> Result<(), String> {
    let crop = image::imageops::crop_imm(image, area.x, area.y, area.width, area.height).to_image();
    let scaled = image::imageops::resize(
        &crop,
        area.width.saturating_mul(2),
        area.height.saturating_mul(2),
        FilterType::Nearest,
    );
    scaled.save(path).map_err(|error| error.to_string())
}

/// Write a classification map for one area at `scale`.
///
/// The colours are from the Okabe-Ito colour-blind-safe palette, and the page
/// labels each class in text so meaning never relies on colour alone.
fn write_classification_map(
    path: &Path,
    classification_map: &[u8],
    frame_width: u32,
    area: &FlatArea,
    scale: u32,
) -> Result<(), String> {
    let mut image = RgbaImage::new(area.width, area.height);
    for local_y in 0..area.height {
        for local_x in 0..area.width {
            let index =
                (area.y + local_y) as usize * frame_width as usize + (area.x + local_x) as usize;
            let colour = match classification_map.get(index) {
                Some(&CLASS_TEXT) => [0x00, 0x72, 0xB2],
                Some(&CLASS_EDGE) => [0xE6, 0x9F, 0x00],
                Some(&CLASS_BACKGROUND) => [0xD9, 0xD9, 0xD9],
                _ => [0x00, 0x00, 0x00],
            };
            image.put_pixel(
                local_x,
                local_y,
                Rgba([colour[0], colour[1], colour[2], 255]),
            );
        }
    }
    let scaled = image::imageops::resize(
        &image,
        area.width.saturating_mul(scale),
        area.height.saturating_mul(scale),
        FilterType::Nearest,
    );
    scaled.save(path).map_err(|error| error.to_string())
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
.images, .pair, .crops { display: flex; flex-wrap: wrap; gap: 1rem; align-items: flex-start; }
figure { margin: 0; }
img { max-width: 100%; height: auto; border: 1px solid #8884; background: #8881; }
.overlay { max-height: 70vh; width: auto; }
svg.overlay { max-height: 70vh; max-width: 100%; height: auto; width: auto; display: block; }
.zoom { image-rendering: pixelated; }
figcaption { font-size: 0.9rem; opacity: 0.8; }
.legend { list-style: none; padding: 0; }
.swatch { display: inline-block; width: 1em; height: 1em; border: 1px solid #888; vertical-align: middle; margin-right: 0.4em; }
.warn { border: 2px solid #cf222e; background: #cf222e22; padding: 0.5rem; border-radius: 0.25rem; }
.ok { color: #1a7f37; }
.bad { color: #cf222e; }
.badges { display: flex; gap: 0.5rem; flex-wrap: wrap; }
.badge { display: inline-block; padding: 0.1rem 0.5rem; border-radius: 999px; border: 1px solid currentColor; font-size: 0.9rem; }
.badge.ok { color: #1a7f37; }
.badge.bad { color: #cf222e; }
.badge.warn { color: #9a6700; }
code { font-family: ui-monospace, monospace; }
.dominant .swatches { list-style: none; padding: 0; display: flex; flex-wrap: wrap; gap: 0.75rem; }
.dominant .swatches li { display: flex; align-items: center; gap: 0.35rem; }
.sweep { border-collapse: collapse; margin: 1rem 0; width: 100%; }
.sweep caption { text-align: left; font-weight: bold; padding-bottom: 0.5rem; }
.sweep th, .sweep td { border: 1px solid #8884; padding: 0.35rem 0.5rem; vertical-align: top; text-align: left; }
.sweep thead th { background: #8881; }
.sweep img { max-width: 22rem; height: auto; }
.sweep tr.default { background: #1a7f3722; }
.proposals { border-collapse: collapse; margin: 1rem 0; width: 100%; }
.proposals caption { text-align: left; font-weight: bold; padding-bottom: 0.5rem; }
.proposals th, .proposals td { border: 1px solid #8884; padding: 0.35rem 0.5rem; text-align: left; vertical-align: top; }
.proposals thead th { background: #8881; }
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_from_pixels(width: u32, height: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
        let mut buffer = Vec::with_capacity(pixels.len() * 4);
        for pixel in pixels {
            buffer.extend_from_slice(pixel);
        }
        assert_eq!(buffer.len(), width as usize * height as usize * 4);
        buffer
    }

    #[test]
    fn overlay_is_inline_svg_with_an_image_and_no_svg_img() {
        let areas = [
            FlatArea::new(10, 20, 30, 40, Rgb8::WHITE),
            FlatArea::new(50, 60, 70, 80, Rgb8::WHITE),
        ];
        let html = overlay_figure_html("demo", 200, 300, &areas);
        assert!(html.contains("<svg"), "{html}");
        assert!(html.contains("<image"), "{html}");
        assert!(html.contains("href=\"demo/image.png\""), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(html.contains("Area 1: box (10, 20) 30x40"), "{html}");
        assert!(html.contains("Area 2: box (50, 60) 70x80"), "{html}");
        assert!(html.contains("href=\"demo/areas.svg\""), "{html}");
    }

    #[test]
    fn a_turned_area_is_outlined_turned_about_its_centre() {
        // Box (10, 20) 30x40 has its centre at (10 + 15, 20 + 20) = (25, 40).
        // SVG's rotate(a cx cy) turns clockwise on screen, as the angle does.
        let areas = [FlatArea::new(10, 20, 30, 40, Rgb8::WHITE).with_angle(30.0)];
        let svg = area_overlay_svg("demo", 200, 300, &areas, "image.png");
        assert!(
            svg.contains("Area 1: box (10, 20) 30x40, turned 30 degrees"),
            "{svg}"
        );
        assert!(svg.contains("<g transform=\"rotate(30 25 40)\">"), "{svg}");
        assert_eq!(svg.matches("rotate(").count(), 1, "{svg}");
    }

    #[test]
    fn an_upright_area_has_no_turn_and_the_same_outline_as_before() {
        let upright = [FlatArea::new(10, 20, 30, 40, Rgb8::WHITE)];
        let svg = area_overlay_svg("demo", 200, 300, &upright, "image.png");
        assert!(!svg.contains("rotate("), "{svg}");
        assert!(!svg.contains("turned"), "{svg}");
        assert!(
            svg.contains(
                "<g role=\"group\" aria-label=\"Area 1: box (10, 20) 30x40\">\n<title>Area 1: box (10, 20) 30x40</title>\n<rect x=\"10\" y=\"20\" width=\"30\" height=\"40\" fill=\"none\" stroke=\"#000000\" stroke-width=\"4\" />\n"
            ),
            "{svg}"
        );
        // A half-pixel centre is written as it is: box (0, 0) 5x3 at -45
        // turns about (2.5, 1.5).
        let odd = [FlatArea::new(0, 0, 5, 3, Rgb8::WHITE).with_angle(-45.0)];
        let svg = area_overlay_svg("demo", 200, 300, &odd, "image.png");
        assert!(svg.contains("rotate(-45 2.5 1.5)"), "{svg}");
    }

    #[test]
    fn sweep_rows_and_table_show_hand_derived_values() {
        // 8x8 black frame with a 2x2 white block at (3,3) and one near-white
        // pixel at (0,0). With edge_radius 0, only text pixels are excluded.
        let mut pixels = vec![[0u8, 0, 0, 255]; 8 * 8];
        for y in 3..5 {
            for x in 3..5 {
                pixels[y * 8 + x] = [255, 255, 255, 255];
            }
        }
        pixels[0] = [250, 250, 250, 255];
        let buffer = frame_from_pixels(8, 8, &pixels);
        let frame = Frame::new(8, 8, &buffer).expect("frame");
        let area = FlatArea::new(0, 0, 8, 8, Rgb8::WHITE);
        let mut config = FlatConfig::default();
        config.edge_radius = 0;

        let dir = tempfile::tempdir().expect("temp dir");
        let rows =
            sweep_rows(&frame, &area, 1, &config, &[4, 8], dir.path(), "demo").expect("sweep rows");
        assert_eq!(rows.len(), 2);

        // Tolerance 4: 250 is 5 away from 255, so only the 2x2 white block is
        // text. Background = 64 - 4 = 60: 59 black pixels pass at 21:1 and the
        // near-white pixel is severe against white text.
        assert_eq!(rows[0].tolerance, 4);
        assert!((rows[0].text_share - 6.25).abs() < 1e-9);
        assert_eq!(rows[0].background_pixels, 60);
        assert_eq!(rows[0].status, Status::Pass);
        assert_eq!(rows[0].bands.pass.pixels, 59);
        assert_eq!(rows[0].bands.severe.pixels, 1);

        // Tolerance 8: the near-white pixel is now text. Background = 64 - 5 = 59.
        assert_eq!(rows[1].tolerance, 8);
        assert!((rows[1].text_share - 7.8125).abs() < 1e-9);
        assert_eq!(rows[1].background_pixels, 59);
        assert_eq!(rows[1].status, Status::Pass);
        assert_eq!(rows[1].bands.pass.pixels, 59);

        let html = render_sweep_table(1, &rows);
        assert!(html.contains("<table"), "{html}");
        assert!(html.contains(">4<"), "{html}");
        assert!(html.contains(">8<"), "{html}");
        assert!(html.contains("6.25%"), "{html}");
        assert!(html.contains("7.81%"), "{html}");
        assert!(html.contains(">60<"), "{html}");
        assert!(html.contains(">59<"), "{html}");
        assert!(html.contains("PASS"), "{html}");
        assert!(html.contains("area-1-tol-4-classes.png"), "{html}");
        assert!(html.contains("area-1-tol-8-classes.png"), "{html}");
    }

    #[test]
    fn sweep_row_with_no_text_pixels_is_unverified() {
        // A black frame with white text colour finds no text at any tolerance.
        let pixels = vec![[0u8, 0, 0, 255]; 4 * 4];
        let buffer = frame_from_pixels(4, 4, &pixels);
        let frame = Frame::new(4, 4, &buffer).expect("frame");
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);
        let mut config = FlatConfig::default();
        config.edge_radius = 0;

        let dir = tempfile::tempdir().expect("temp dir");
        let rows =
            sweep_rows(&frame, &area, 2, &config, &[4], dir.path(), "demo").expect("sweep rows");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].error.is_none());
        assert_eq!(rows[0].status, Status::Unverified);
        assert_eq!(rows[0].background_pixels, 0);
        assert!(rows[0].text_share.abs() < 1e-12);
        assert!(rows[0].map_path.is_some());

        let html = render_sweep_table(2, &rows);
        assert!(html.contains("CAN'T CONFIRM"), "{html}");
        assert!(!html.contains("UNVERIFIED"), "{html}");
    }

    #[test]
    fn dominant_colours_quantise_and_rank_by_share() {
        // 4x4: 8 pixels of (10,20,30), 4 of (250,250,250), 2 of (255,255,255)
        // and 2 of (100,100,100). Quantising to steps of 8 gives #081018 (8),
        // #f8f8f8 (6) and #606060 (2).
        let mut pixels = vec![[0u8, 0, 0, 255]; 4 * 4];
        for x in 0..4 {
            pixels[x] = [10, 20, 30, 255];
            pixels[4 + x] = [10, 20, 30, 255];
            pixels[8 + x] = [250, 250, 250, 255];
        }
        pixels[12] = [255, 255, 255, 255];
        pixels[13] = [255, 255, 255, 255];
        pixels[14] = [100, 100, 100, 255];
        pixels[15] = [100, 100, 100, 255];
        let buffer = frame_from_pixels(4, 4, &pixels);
        let frame = Frame::new(4, 4, &buffer).expect("frame");
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);

        let colours = dominant_colours(&frame, &area, 3);
        assert_eq!(colours.len(), 3);
        assert_eq!(colours[0].colour, Rgb8::new(8, 16, 24));
        assert_eq!(colours[0].pixels, 8);
        assert!((colours[0].share - 50.0).abs() < 1e-9);
        assert_eq!(colours[1].colour, Rgb8::new(248, 248, 248));
        assert_eq!(colours[1].pixels, 6);
        assert!((colours[1].share - 37.5).abs() < 1e-9);
        assert_eq!(colours[2].colour, Rgb8::new(96, 96, 96));
        assert_eq!(colours[2].pixels, 2);
        assert!((colours[2].share - 12.5).abs() < 1e-9);

        let html = render_dominant_colours(&colours);
        assert!(
            html.contains("most common colours in this area (to help check the text colour)"),
            "{html}"
        );
        assert!(html.contains("#081018"), "{html}");
        assert!(html.contains("#f8f8f8"), "{html}");
        assert!(html.contains("#606060"), "{html}");
        assert!(html.contains("50.00%"), "{html}");
    }
}
