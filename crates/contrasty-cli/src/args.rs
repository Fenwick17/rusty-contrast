//! Command-line argument definitions.

use std::path::PathBuf;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use contrasty_core::{DEFAULT_MAX_TEXT_SHARE, DEFAULT_TEXT_TOLERANCE, FlatArea, FlatConfig};

#[derive(Parser)]
#[command(name = "contrasty", version, about = "Accessibility checks for images")]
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
    /// Background image (PNG or JPEG). Required unless --image is used.
    #[arg(long, value_name = "FILE", required_unless_present = "image")]
    pub bg: Option<PathBuf>,

    /// Text layer (transparent PNG; alpha marks text pixels). Required unless
    /// --image is used.
    #[arg(long, value_name = "FILE", required_unless_present = "image")]
    pub text: Option<PathBuf>,

    /// Flattened image (PNG or JPEG) plus one or more --area boxes and text
    /// colours.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["bg", "text"])]
    pub image: Option<PathBuf>,

    /// Area and solid text colour for flattened mode: x,y,w,h,colour where
    /// colour is 3 or 6 hex digits with or without '#', or a gradient such as
    /// #ffffff:#ffcc00:down (or up, right, left). An optional sixth
    /// field turns the box clockwise about its centre by that many degrees,
    /// from -180 to 180. Repeatable.
    #[arg(
        long = "area",
        value_name = "x,y,w,h,COLOUR[,ANGLE]",
        value_parser = parse_area,
        action = ArgAction::Append
    )]
    pub area: Vec<FlatArea>,

    /// Maximum per-channel difference (0-255) for a pixel to count as text
    /// colour in flattened mode. `--tolerance` is accepted as an alias.
    #[arg(
        long,
        visible_alias = "tolerance",
        default_value_t = DEFAULT_TEXT_TOLERANCE,
        value_name = "N"
    )]
    pub text_tolerance: u8,

    /// Chebyshev radius around text pixels where non-text pixels are treated as
    /// blended edges and excluded in flattened mode.
    #[arg(long, default_value_t = 2, value_name = "N")]
    pub edge_radius: u32,

    /// Maximum share of an area's box that may match the text colour before
    /// the separation is considered unreliable (0.0-1.0).
    #[arg(long, default_value_t = DEFAULT_MAX_TEXT_SHARE, value_name = "SHARE")]
    pub max_text_share: f64,

    /// Use the large-text threshold (3:1) instead of 4.5:1.
    #[arg(long)]
    pub large_text: bool,

    /// Alpha at or above which a text-layer pixel counts as text.
    #[arg(long, default_value_t = 0.5, value_name = "ALPHA")]
    pub alpha_cutoff: f64,

    /// Fail if more than this percentage of measured pixels are below threshold.
    #[arg(long, default_value_t = 5.0, value_name = "PERCENT")]
    pub max_failing_pct: f64,

    /// Override the contrast threshold (1.0 to 21.0). Conflicts with --large-text.
    #[arg(long, value_name = "RATIO", conflicts_with = "large_text")]
    pub threshold: Option<f64>,

    /// Write a heatmap PNG highlighting failing pixels.
    #[arg(long, value_name = "FILE")]
    pub heatmap: Option<PathBuf>,

    /// Grid cell size in pixels used to group failing pixels into regions.
    #[arg(long, default_value_t = 12, value_name = "PX")]
    pub region_gap: u32,

    /// Maximum number of regions to show per check in text output and JSON.
    #[arg(long, default_value_t = 10, value_name = "N")]
    pub max_regions: usize,

    /// Output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

impl ContrastArgs {
    /// Build the flat config for the flattened-image mode.
    #[must_use]
    pub fn flat_config(&self) -> FlatConfig {
        let mut config = if self.large_text {
            FlatConfig::large_text()
        } else {
            FlatConfig::default()
        };
        config.max_failing_pct = self.max_failing_pct;
        config.region_gap = self.region_gap;
        config.text_tolerance = self.text_tolerance;
        config.edge_radius = self.edge_radius;
        config.max_text_share = self.max_text_share;
        if let Some(threshold) = self.threshold {
            config.threshold = threshold;
        }
        config
    }
}

/// Parse `x,y,w,h,colour[,angle]` into a flattened-mode area.
///
/// The colour is 3 or 6 hex digits, with or without a leading '#'.
pub use crate::area::parse_area;

/// How the report is rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// Human-readable summary.
    Text,
    /// Versioned JSON document.
    Json,
}
