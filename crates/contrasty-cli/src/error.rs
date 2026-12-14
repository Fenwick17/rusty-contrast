//! CLI error type and exit-code mapping.

use std::process::ExitCode;

use framecheck_core::{ContrastError, FlatError, FrameError, HeatmapError};

/// Exit codes used by every `framecheck` command.
pub mod exit {
    pub const PASS: u8 = 0;
    pub const FINDINGS: u8 = 1;
    pub const ERROR: u8 = 2;
}

/// Map a command's pass/fail outcome to its process exit code.
pub fn exit_code(failed: bool) -> ExitCode {
    if failed {
        ExitCode::from(exit::FINDINGS)
    } else {
        ExitCode::from(exit::PASS)
    }
}

/// Turn a command result into a process exit code, printing any error to stderr.
pub fn exit_with(result: Result<ExitCode, CliError>) -> ExitCode {
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(exit::ERROR)
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CliError {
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
    Flat(#[from] FlatError),
    #[error("{0}")]
    Heatmap(#[from] HeatmapError),
    #[error("could not serialise JSON report: {0}")]
    Json(serde_json::Error),
    #[error("{0}")]
    InvalidArgument(String),
}
