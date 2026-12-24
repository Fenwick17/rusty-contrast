//! `contrasty-core`: pure, WASM-safe accessibility analysis.
//!
//! This crate performs no IO and depends on nothing that cannot run on
//! `wasm32-unknown-unknown`. Decoding, file access, and process spawning live
//! in the CLI and the web page.
//!
//! The public surface is deliberately small: callers hand in decoded images
//! and get findings back. See [`Frame`], [`contrast`] and [`flat`].

pub mod bands;
pub mod color;
pub mod contrast;
pub mod detect;
mod effect;
pub mod flat;
pub mod frame;
pub mod heatmap;
pub mod memory;
pub mod palette;
mod pixel_grid;
pub mod regions;
pub mod report;
mod rotated;
#[cfg(test)]
mod test_letters;
pub mod text_colour;
pub mod text_finder;
pub mod text_model;
pub mod typed_gradient;

pub use bands::{BAND_FAIL, BAND_NON_TEXT, BAND_PASS, BAND_SEVERE, Severity, classify};
pub use color::{HexColourError, Rgb8, Rgba8, composite_over, contrast_ratio, relative_luminance};
pub use contrast::{
    ContrastConfig, ContrastError, ContrastFinding, ContrastResult, analyse_contrast,
};
pub use detect::{
    Confidence, DEFAULT_MAX_PROPOSALS, DetectConfig, Detection, HIGH_MAX_FILL_RATIO,
    HIGH_MIN_COMPONENTS, HIGH_MIN_FILL_RATIO, HORIZONTAL_EXPAND_FRACTION, HORIZONTAL_EXPAND_MIN,
    MAX_CANDIDATE_COLOURS, MAX_CANDIDATE_SHARE, MAX_COMPONENT_HEIGHT_PERCENT,
    MAX_COMPONENTS_PER_COLOUR, MAX_FILL_RATIO, MIN_CANDIDATE_SHARE, MIN_COMPONENT_AREA,
    MIN_COMPONENT_HEIGHT, MIN_FILL_RATIO, MIN_LINE_COMPONENTS, MIN_LINE_HEIGHT, PADDING_FRACTION,
    PADDING_MIN, PHOTOGRAPHIC_WARNING, Proposal, VERTICAL_EXPAND_FRACTION, propose_text_areas,
};
pub use effect::{EffectCheck, EffectReason, check_effect};
pub use flat::{
    AreaNote, AreaReason, CLASS_BACKGROUND, CLASS_EDGE, CLASS_OUTSIDE, CLASS_TEXT,
    DEFAULT_MAX_TEXT_SHARE, DEFAULT_TEXT_TOLERANCE, FlatArea, FlatAreaFinding, FlatAreaResult,
    FlatConfig, FlatConfigError, FlatError, FlatResult, GradientPart, NEAR_TEXT_TOLERANCE,
    Reliability, Status, analyse_flat, area_status, check_flat_again, hex_colour, overall_status,
    reliability, text_share,
};
pub use frame::{Frame, FrameError};
pub use heatmap::{HEATMAP_STRENGTH, HeatmapError, render_flat_heatmap, render_heatmap};
pub use memory::AreaMemory;
pub use palette::{
    BUCKET_BITS, BUCKET_COUNT, BUCKETS_PER_CHANNEL, DominantColour, FLAT_COVERAGE_THRESHOLD,
    FLAT_TOP_COLOURS, MIN_SHARE, Palette, dominant_colours, dominant_colours_with_min_share,
};
pub use regions::{FailingPixel, Region, group_regions};
pub use report::{
    AreaBox, BandCount, BandCounts, FlatAreaReport, FlatReport, FlatReportSettings, GradientReport,
    MODE_FLAT, MODE_TEXT_LAYER, MODEL_WCAG2, Report, ReportResult, ReportSettings, SCHEMA_VERSION,
    TextColoursReport, build_flat_report,
};
pub use text_colour::{
    EstimateReason, TEXT_COLOUR_BLEND_DISTANCE, TEXT_COLOUR_BUCKET_BITS, TEXT_COLOUR_HIGH_MARGIN,
    TEXT_COLOUR_HIGH_SCORE, TEXT_COLOUR_MAX_CANDIDATES, TEXT_COLOUR_RING_FRACTION,
    TEXT_COLOUR_RING_MEDIAN_TOLERANCE, TEXT_COLOUR_RING_MIN, TEXT_COLOUR_TOLERANCE,
    TextColourCandidate, TextColourConfidence, TextColourError, TextColourEstimate,
    estimate_text_colour,
};
pub use text_finder::{ColourChange, GradientPlace, TextColours, estimate_area_colour};
pub use text_model::{
    DEFAULT_BOX_THRESHOLD, DEFAULT_INPUT_CAP, DEFAULT_PIXEL_THRESHOLD, DEFAULT_UNCLIP_RATIO,
    DetectorParams, IMAGENET_MEAN_RGB, IMAGENET_STD_RGB, INPUT_MULTIPLE, MAX_BOX_AREA_SHARE,
    MAX_BOX_ASPECT, MERGE_HORIZONTAL_GAP_FACTOR, MERGE_VERTICAL_CENTRE_FRACTION, MIN_BOX_SIDE,
    MIN_COMPONENT_SIDE, ModelBox, TextModelError, boxes_from_map, detector_input_size,
    prepare_input,
};
pub use typed_gradient::{Gradient, GradientDirection, SeenGradient, TALLEST_LETTER_PX};
