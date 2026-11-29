//! Frame Check command-line interface.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use framecheck_core::{
    ContrastAnalyser, ContrastConfig, ContrastError, ContrastFinding, Frame, FrameError,
    HeatmapError, render_heatmap,
};

/// Exit codes used by every `framecheck` command.
mod exit {
    pub const PASS: u8 = 0;
    pub const FINDINGS: u8 = 1;
    pub const ERROR: u8 = 2;
}

#[derive(Parser)]
#[command(
    name = "framecheck",
    version,
    about = "Accessibility checks for images and video"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check text contrast against a background image.
    Contrast(ContrastArgs),
}

#[derive(Args)]
struct ContrastArgs {
    /// Background image (PNG).
    #[arg(long, value_name = "FILE")]
    bg: PathBuf,

    /// Text layer (transparent PNG; alpha marks text pixels).
    #[arg(long, value_name = "FILE")]
    text: PathBuf,

    /// Use the large-text threshold (3:1) instead of 4.5:1.
    #[arg(long)]
    large_text: bool,

    /// Alpha at or above which a text-layer pixel counts as text.
    #[arg(long, default_value_t = 0.5, value_name = "ALPHA")]
    alpha_cutoff: f64,

    /// Fail if more than this percentage of text pixels are below threshold.
    #[arg(long, default_value_t = 5.0, value_name = "PERCENT")]
    max_failing_pct: f64,

    /// Override the contrast threshold (1.0 to 21.0). Conflicts with --large-text.
    #[arg(long, value_name = "RATIO", conflicts_with = "large_text")]
    threshold: Option<f64>,

    /// Write a heatmap PNG highlighting failing text pixels.
    #[arg(long, value_name = "FILE")]
    heatmap: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(exit::ERROR)
        }
    }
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

    Ok(if finding.failed {
        ExitCode::from(exit::FINDINGS)
    } else {
        ExitCode::from(exit::PASS)
    })
}

fn print_summary(finding: &ContrastFinding, config: &ContrastConfig, heatmap: Option<&Path>) {
    let verdict = if finding.failed { "FAIL" } else { "PASS" };
    let count = finding.text_pixel_count;
    let worst = finding.worst_ratio;
    let p05 = finding.p05_ratio;
    let median = finding.median_ratio;
    let failing = finding.failing_pct;
    let threshold = config.threshold;
    let max = config.max_failing_pct;

    println!("Contrast check: {verdict}");
    println!("  text pixels:  {count}");
    println!("  solid opacity: {:.2}", finding.solid_opacity);
    println!("  worst ratio:  {worst:.2}:1");
    println!("  p05 ratio:    {p05:.2}:1");
    println!("  median:       {median:.2}:1");
    println!("  failing:      {failing:.2}% (threshold {threshold:.2}:1, max {max:.2}%)");
    if let Some(path) = heatmap {
        println!("  heatmap:      {}", path.display());
    }
}

fn load_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), CliError> {
    let image = image::open(path)?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok((width, height, rgba.into_raw()))
}

fn validate_heatmap_path(heatmap: &Path, bg: &Path, text: &Path) -> Result<(), CliError> {
    if !is_png_path(heatmap) {
        return Err(CliError::InvalidArgument(format!(
            "heatmap output must be a .png file, got {}",
            heatmap.display()
        )));
    }
    if paths_refer_to_same_file(heatmap, bg) {
        return Err(CliError::InvalidArgument(
            "heatmap path must not be the same file as --bg".into(),
        ));
    }
    if paths_refer_to_same_file(heatmap, text) {
        return Err(CliError::InvalidArgument(
            "heatmap path must not be the same file as --text".into(),
        ));
    }
    Ok(())
}

fn is_png_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
}

fn paths_refer_to_same_file(a: &Path, b: &Path) -> bool {
    match (canonical_or_parent(a), canonical_or_parent(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

fn canonical_or_parent(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    let parent = path.parent()?;
    let file_name = path.file_name()?;
    let parent = parent.canonicalize().ok()?;
    Some(parent.join(file_name))
}

fn write_png(path: &Path, width: u32, height: u32, buffer: Vec<u8>) -> Result<(), CliError> {
    let image = image::RgbaImage::from_raw(width, height, buffer)
        .ok_or_else(|| CliError::InvalidArgument("heatmap buffer size mismatch".into()))?;
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(CliError::WriteImage)?;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp_path = parent.join(format!(".framecheck-heatmap-{timestamp}.png"));
    if let Err(error) = std::fs::write(&temp_path, &bytes) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(CliError::Io(error));
    }
    if let Err(error) = std::fs::rename(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(CliError::Io(error));
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error("could not read image: {0}")]
    ReadImage(#[from] image::ImageError),
    #[error("could not write heatmap: {0}")]
    WriteImage(image::ImageError),
    #[error("could not write heatmap: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid image data: {0}")]
    Frame(#[from] FrameError),
    #[error("{0}")]
    Contrast(#[from] ContrastError),
    #[error("{0}")]
    Heatmap(#[from] HeatmapError),
    #[error("{0}")]
    InvalidArgument(String),
}
