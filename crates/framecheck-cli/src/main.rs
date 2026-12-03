//! Frame Check command-line interface.

mod area;
mod args;
mod error;
mod image_io;
mod output;

use std::process::ExitCode;

use clap::Parser;
use framecheck_core::{
    AreaBox, BandCounts, ContrastAnalyser, ContrastConfig, FlatAreaReport, FlatReport,
    FlatReportSettings, Frame, MODE_FLAT, MODE_TEXT_LAYER, MODEL_WCAG2, Report, ReportResult,
    ReportSettings, SCHEMA_VERSION, Status, analyse_flat, hex_colour, render_flat_heatmap,
    render_heatmap,
};

use crate::args::{Cli, Command, ContrastArgs, OutputFormat};
use crate::error::{CliError, exit_code, exit_with};
use crate::image_io::{load_rgba, validate_heatmap_path, write_png};
use crate::output::{print_flat_summary, print_json, print_summary};

fn main() -> ExitCode {
    exit_with(run(Cli::parse()))
}

fn run(cli: Cli) -> Result<ExitCode, CliError> {
    match cli.command {
        Command::Contrast(args) => run_contrast(args),
    }
}

fn run_contrast(args: ContrastArgs) -> Result<ExitCode, CliError> {
    validate_common(&args)?;
    if args.image.is_some() {
        run_flat(args)
    } else {
        run_text_layer(args)
    }
}

/// Validate the flags shared by both modes.
fn validate_common(args: &ContrastArgs) -> Result<(), CliError> {
    if !(0.0..=1.0).contains(&args.alpha_cutoff) {
        let cutoff = args.alpha_cutoff;
        return Err(CliError::InvalidArgument(format!(
            "--alpha-cutoff must be between 0 and 1, got {cutoff}"
        )));
    }
    if !(0.0..=100.0).contains(&args.max_failing_pct) {
        let max = args.max_failing_pct;
        return Err(CliError::InvalidArgument(format!(
            "--max-failing-pct must be between 0 and 100, got {max}"
        )));
    }
    if !(0.0..=1.0).contains(&args.max_text_share) {
        let share = args.max_text_share;
        return Err(CliError::InvalidArgument(format!(
            "--max-text-share must be between 0 and 1, got {share}"
        )));
    }
    if let Some(threshold) = args.threshold
        && !(1.0..=21.0).contains(&threshold)
    {
        return Err(CliError::InvalidArgument(format!(
            "--threshold must be between 1 and 21, got {threshold}"
        )));
    }
    if args.region_gap == 0 {
        return Err(CliError::InvalidArgument(
            "--region-gap must be a positive integer".into(),
        ));
    }
    if args.max_regions == 0 {
        return Err(CliError::InvalidArgument(
            "--max-regions must be a positive integer".into(),
        ));
    }
    if args.image.is_none() && !args.area.is_empty() {
        return Err(CliError::InvalidArgument(
            "--area can only be used with --image".into(),
        ));
    }
    Ok(())
}

fn build_contrast_config(args: &ContrastArgs) -> ContrastConfig {
    let mut config = if args.large_text {
        ContrastConfig::large_text()
    } else {
        ContrastConfig::default()
    };
    config.alpha_cutoff = args.alpha_cutoff;
    config.max_failing_pct = args.max_failing_pct;
    config.region_gap = args.region_gap;
    if let Some(threshold) = args.threshold {
        config.threshold = threshold;
    }
    config
}

fn run_text_layer(args: ContrastArgs) -> Result<ExitCode, CliError> {
    let bg = args
        .bg
        .as_deref()
        .expect("clap requires --bg unless --image is used");
    let text_path = args
        .text
        .as_deref()
        .expect("clap requires --text unless --image is used");
    if let Some(heatmap) = &args.heatmap {
        validate_heatmap_path(heatmap, &[("--bg", bg), ("--text", text_path)])?;
    }

    let (bg_width, bg_height, bg_buffer) = load_rgba(bg)?;
    let (text_width, text_height, text_buffer) = load_rgba(text_path)?;

    let background = Frame::new(bg_width, bg_height, &bg_buffer, 0.0)?;
    let text = Frame::new(text_width, text_height, &text_buffer, 0.0)?;

    let config = build_contrast_config(&args);
    let mut analyser = ContrastAnalyser::new(&text, config);
    let result = analyser.analyse(&background)?;

    if let Some(heatmap_path) = &args.heatmap {
        let buffer = render_heatmap(&background, &text, &result.band_map)?;
        write_png(heatmap_path, bg_width, bg_height, buffer)?;
    }

    let band_counts = BandCounts::from_band_map(&result.band_map, result.finding.text_pixel_count);
    let regions_total = result.regions.len();
    let shown = regions_total.min(args.max_regions);
    let regions = &result.regions[..shown];
    let regions_omitted = regions_total - shown;

    match args.format {
        OutputFormat::Text => print_summary(
            &result.finding,
            &config,
            &band_counts,
            regions,
            regions_total,
            regions_omitted,
            args.heatmap.as_deref(),
        ),
        OutputFormat::Json => {
            let report = Report {
                schema_version: SCHEMA_VERSION,
                model: MODEL_WCAG2,
                mode: MODE_TEXT_LAYER,
                settings: ReportSettings {
                    threshold: config.threshold,
                    alpha_cutoff: config.alpha_cutoff,
                    max_failing_pct: config.max_failing_pct,
                    region_gap: config.region_gap,
                    max_regions: args.max_regions,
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
            print_json(&report)?;
        }
    }

    Ok(exit_code(result.finding.failed))
}

fn run_flat(args: ContrastArgs) -> Result<ExitCode, CliError> {
    let image_path = args
        .image
        .as_deref()
        .expect("run_flat is only called when --image is present");
    if args.area.is_empty() {
        return Err(CliError::InvalidArgument(
            "--image requires at least one --area x,y,w,h,colour".into(),
        ));
    }
    if let Some(heatmap) = &args.heatmap {
        validate_heatmap_path(heatmap, &[("--image", image_path)])?;
    }

    let (width, height, buffer) = load_rgba(image_path)?;
    let image = Frame::new(width, height, &buffer, 0.0)?;

    let config = args.flat_config();
    let result = analyse_flat(&image, &args.area, &config)?;

    if let Some(heatmap_path) = &args.heatmap {
        let buffer = render_flat_heatmap(&image, &result.band_map)?;
        write_png(heatmap_path, width, height, buffer)?;
    }

    match args.format {
        OutputFormat::Text => {
            print_flat_summary(&result, &config, args.max_regions, args.heatmap.as_deref());
        }
        OutputFormat::Json => {
            let areas = result
                .areas
                .iter()
                .map(|area_result| {
                    let finding = &area_result.finding;
                    let total = area_result.regions.len();
                    let shown = total.min(args.max_regions);
                    FlatAreaReport {
                        area: AreaBox {
                            x: finding.area.x,
                            y: finding.area.y,
                            width: finding.area.width,
                            height: finding.area.height,
                        },
                        colour: hex_colour(finding.area.colour),
                        text_pixel_count: finding.text_pixel_count,
                        background_pixel_count: finding.background_pixel_count,
                        worst_ratio: finding.worst_ratio,
                        p05_ratio: finding.p05_ratio,
                        median_ratio: finding.median_ratio,
                        failing_pct: finding.failing_pct,
                        failed: finding.failed,
                        text_share: finding.text_share,
                        reliability: finding.reliability,
                        status: finding.status,
                        bands: area_result.bands,
                        regions: area_result.regions[..shown].to_vec(),
                        regions_total: total,
                        regions_omitted: total - shown,
                    }
                })
                .collect();
            let report = FlatReport {
                schema_version: SCHEMA_VERSION,
                model: MODEL_WCAG2,
                mode: MODE_FLAT,
                settings: FlatReportSettings {
                    threshold: config.threshold,
                    max_failing_pct: config.max_failing_pct,
                    region_gap: config.region_gap,
                    max_regions: args.max_regions,
                    text_tolerance: config.text_tolerance,
                    edge_radius: config.edge_radius,
                },
                width: result.width,
                height: result.height,
                failed: result.failed,
                status: result.status,
                warnings: result.warnings.clone(),
                areas,
            };
            print_json(&report)?;
        }
    }

    Ok(exit_code(matches!(
        result.status,
        Status::Fail | Status::Unverified
    )))
}
