//! `framecheck-core`: pure, WASM-safe accessibility analysis.
//!
//! This crate performs no IO and depends on nothing that cannot run on
//! `wasm32-unknown-unknown`. Decoding, file access, and process spawning live
//! in the CLI (and, later, the web frontend).
//!
//! The public surface is deliberately small: callers hand in decoded frames
//! and get findings back. See [`Frame`], [`analyser`], and [`contrast`].

pub mod analyser;
pub mod bands;
pub mod color;
pub mod contrast;
pub mod flat;
pub mod frame;
pub mod heatmap;
pub mod palette;
pub mod regions;
pub mod report;

pub use analyser::{Analyser, Finding};
pub use bands::{BAND_FAIL, BAND_NON_TEXT, BAND_PASS, BAND_SEVERE, Severity, classify};
pub use color::{HexColourError, Rgb8, Rgba8, composite_over, contrast_ratio, relative_luminance};
pub use contrast::{
    ContrastAnalyser, ContrastConfig, ContrastError, ContrastFinding, ContrastResult,
    analyse_contrast,
};
pub use flat::{
    CLASS_BACKGROUND, CLASS_EDGE, CLASS_OUTSIDE, CLASS_TEXT, DEFAULT_MAX_TEXT_SHARE,
    DEFAULT_TEXT_TOLERANCE, FlatArea, FlatAreaFinding, FlatAreaResult, FlatConfig, FlatConfigError,
    FlatError, FlatResult, NEAR_TEXT_TOLERANCE, Reliability, Status, analyse_flat, area_status,
    hex_colour, overall_status, reliability, text_share,
};
pub use frame::{Frame, FrameError};
pub use heatmap::{HEATMAP_STRENGTH, HeatmapError, render_flat_heatmap, render_heatmap};
pub use palette::{
    BUCKET_BITS, BUCKET_COUNT, BUCKETS_PER_CHANNEL, DominantColour, FLAT_COVERAGE_THRESHOLD,
    FLAT_TOP_COLOURS, MIN_SHARE, Palette, dominant_colours,
};
pub use regions::{FailingPixel, Region, group_regions};
pub use report::{
    AreaBox, BandCount, BandCounts, FlatAreaReport, FlatReport, FlatReportSettings, MODE_FLAT,
    MODE_TEXT_LAYER, MODEL_WCAG2, Report, ReportResult, ReportSettings, SCHEMA_VERSION,
    build_flat_report,
};
