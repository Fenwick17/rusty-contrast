//! Command-line argument definitions.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "framecheck",
    version,
    about = "Accessibility checks for images and video"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Check text contrast against a background image.
    Contrast(ContrastArgs),
}

#[derive(Args)]
pub struct ContrastArgs {
    /// Background image (PNG).
    #[arg(long, value_name = "FILE")]
    pub bg: PathBuf,

    /// Text layer (transparent PNG; alpha marks text pixels).
    #[arg(long, value_name = "FILE")]
    pub text: PathBuf,

    /// Use the large-text threshold (3:1) instead of 4.5:1.
    #[arg(long)]
    pub large_text: bool,

    /// Alpha at or above which a text-layer pixel counts as text.
    #[arg(long, default_value_t = 0.5, value_name = "ALPHA")]
    pub alpha_cutoff: f64,

    /// Fail if more than this percentage of text pixels are below threshold.
    #[arg(long, default_value_t = 5.0, value_name = "PERCENT")]
    pub max_failing_pct: f64,

    /// Override the contrast threshold (1.0 to 21.0). Conflicts with --large-text.
    #[arg(long, value_name = "RATIO", conflicts_with = "large_text")]
    pub threshold: Option<f64>,

    /// Write a heatmap PNG highlighting failing text pixels.
    #[arg(long, value_name = "FILE")]
    pub heatmap: Option<PathBuf>,
}
