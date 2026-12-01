//! Frame Check command-line interface.

mod args;
mod error;
mod image_io;
mod output;

use std::process::ExitCode;

use clap::Parser;
use framecheck_core::{
    BandCounts, ContrastAnalyser, ContrastConfig, Frame, MODEL_WCAG2, Report, ReportResult,
    ReportSettings, SCHEMA_VERSION, render_heatmap,
};

use crate::args::{Cli, Command, ContrastArgs, OutputFormat};
use crate::error::{CliError, exit_code, exit_with};
use crate::image_io::{load_rgba, validate_heatmap_path, write_png};
use crate::output::{print_json, print_summary};

fn main() -> ExitCode {
    exit_with(run(Cli::parse()))
}

fn run(cli: Cli) -> Result<ExitCode, CliError> {
    match cli.command {
        Command::Contrast(args) => run_contrast(args),
    }
}

fn run_contrast(args: ContrastArgs) -> Result<ExitCode, CliError> {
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
    if let Some(heatmap) = &args.heatmap {
        validate_heatmap_path(heatmap, &args.bg, &args.text)?;
    }

    let (bg_width, bg_height, bg_buffer) = load_rgba(&args.bg)?;
    let (text_width, text_height, text_buffer) = load_rgba(&args.text)?;

    let background = Frame::new(bg_width, bg_height, &bg_buffer, 0.0)?;
    let text = Frame::new(text_width, text_height, &text_buffer, 0.0)?;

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
