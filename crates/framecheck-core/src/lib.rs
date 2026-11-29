//! `framecheck-core`: pure, WASM-safe accessibility analysis.
//!
//! This crate performs no IO and depends on nothing that cannot run on
//! `wasm32-unknown-unknown`. Decoding, file access, and process spawning live
//! in the CLI (and, later, the web frontend).
//!
//! The public surface is deliberately small: callers hand in decoded frames
//! and get findings back. See [`Frame`], [`analyser`], and [`contrast`].

pub mod analyser;
pub mod color;
pub mod contrast;
pub mod frame;
pub mod heatmap;

pub use analyser::{Analyser, Finding};
pub use color::{Rgb8, Rgba8, composite_over, contrast_ratio, relative_luminance};
pub use contrast::{
    ContrastAnalyser, ContrastConfig, ContrastError, ContrastFinding, ContrastResult,
    analyse_contrast,
};
pub use frame::{Frame, FrameError};
pub use heatmap::{HEATMAP_STRENGTH, HeatmapError, render_heatmap};
