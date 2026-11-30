//! Frame Check command-line interface.

mod args;
mod error;
mod image_io;
mod output;

use std::process::ExitCode;

use clap::Parser;
use framecheck_core::{ContrastAnalyser, ContrastConfig, Frame, render_heatmap};

use crate::args::{Cli, Command, ContrastArgs};
use crate::error::{CliError, exit_code, exit_with};
use crate::image_io::{load_rgba, validate_heatmap_path, write_png};
use crate::output::print_summary;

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
    if let Some(threshold) = args.threshold {
        config.threshold = threshold;
    }

    let mut analyser = ContrastAnalyser::new(&text, config);
    let finding = analyser.analyse(&background)?;

    if let Some(heatmap_path) = &args.heatmap {
        let mask = analyser
            .last_mask()
            .ok_or_else(|| CliError::InvalidArgument("no failure mask available".into()))?;
        let buffer = render_heatmap(&background, &text, mask)?;
        write_png(heatmap_path, bg_width, bg_height, buffer)?;
    }

    print_summary(&finding, &config, args.heatmap.as_deref());

    Ok(exit_code(finding.failed))
}
