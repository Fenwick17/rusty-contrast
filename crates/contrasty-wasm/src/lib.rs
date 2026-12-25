//! WASM bindings for `contrasty-core`.
//!
//! This crate is a thin wrapper: it parses a JSON request, runs the core
//! flattened-image analysis, and returns the same report JSON and heatmap bytes
//! the CLI produces. No analysis logic lives here.
//!
//! The exported functions take raw RGBA8 pixels from the browser canvas. The
//! request JSON uses the same option names and defaults as the CLI and the JSON
//! report settings:
//!
//! ```json
//! {
//!   "areas": [{ "x": 0, "y": 0, "width": 200, "height": 200, "colour": "#ffffff" }],
//!   "text_tolerance": 12,
//!   "edge_radius": 2,
//!   "threshold": 4.5,
//!   "max_failing_pct": 5.0,
//!   "max_text_share": 0.4,
//!   "region_gap": 12,
//!   "max_regions": 10
//! }
//! ```
//!
//! Every field except `areas` is optional and defaults to the CLI value.
//!
//! In place of `colour`, an area may have the gradient of its text:
//! `"gradient": {"from": "#ffffff", "to": "#ffcc00", "direction": "top_to_bottom"}`.
//! The other directions are `left_to_right`, `bottom_to_top` and `right_to_left`.

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hasher};

use contrasty_core::{
    AreaBox, AreaMemory, DetectConfig, DetectorParams, EstimateReason, FlatArea, FlatConfig, Frame,
    Gradient, GradientDirection, ModelBox, Rgb8, TextColoursReport,
    boxes_from_map as core_boxes_from_map, build_flat_report, check_flat_again,
    detector_input_size as core_detector_input_size, dominant_colours as core_dominant_colours,
    estimate_area_colour as core_estimate_area_colour, hex_colour,
    prepare_input as core_prepare_input, propose_text_areas as core_propose_text_areas,
    render_flat_heatmap as core_render_flat_heatmap,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

/// Default maximum number of regions per area, matching the CLI.
const DEFAULT_MAX_REGIONS: usize = 10;

/// A parsed request: areas, the core config, and the CLI's region truncation.
#[derive(Debug)]
struct ParsedRequest {
    areas: Vec<FlatArea>,
    config: FlatConfig,
    max_regions: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FlatRequest {
    areas: Vec<AreaRequest>,
    text_tolerance: Option<u8>,
    edge_radius: Option<u32>,
    threshold: Option<f64>,
    max_failing_pct: Option<f64>,
    max_text_share: Option<f64>,
    region_gap: Option<u32>,
    max_regions: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AreaRequest {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    /// The colour of the text. An area has this or `gradient`.
    colour: Option<String>,
    /// Two colours and a direction, given by the user.
    gradient: Option<GradientRequest>,
    /// The text has an outline, shadow or glow, so it never fails, and passes only
    /// when it does not need that effect.
    #[serde(default)]
    outlined: bool,
    /// The colour was estimated from the image, not given by the user.
    #[serde(default)]
    estimated: bool,
    /// The colour is a guess that the user picked and has not confirmed.
    #[serde(default)]
    suggested: bool,
    /// Degrees the box is turned about its centre, clockwise on screen. A
    /// missing angle is 0.
    #[serde(default)]
    angle: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GradientRequest {
    from: String,
    to: String,
    direction: String,
}

/// The area of [`estimate_area_colour`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EstimateRequest {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    /// Degrees the box is turned about its centre, clockwise on screen. A
    /// missing angle is 0.
    #[serde(default)]
    angle: f64,
}

/// The report and heatmap for one flattened-image analysis.
#[derive(Debug)]
#[wasm_bindgen]
pub struct FlatOutput {
    report_json: String,
    heatmap_rgba: Vec<u8>,
    width: u32,
    height: u32,
}

#[wasm_bindgen]
impl FlatOutput {
    /// The report JSON, identical to the CLI's `--format json` output.
    #[wasm_bindgen(getter)]
    pub fn report_json(&self) -> String {
        self.report_json.clone()
    }

    /// Take the RGBA8 heatmap pixels, row-major, top-left origin.
    ///
    /// The buffer is moved out of the object, so this can be called once; a
    /// second call returns an empty array. Taking avoids copying the buffer on
    /// every access.
    #[must_use]
    pub fn take_heatmap_rgba(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.heatmap_rgba)
    }

    /// Image width in pixels.
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Image height in pixels.
    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }
}

/// Analyse a flattened image once and return the report and heatmap.
///
/// `rgba` must be exactly `width * height * 4` bytes. Errors are returned as a
/// [`JsError`] with a readable message; this function never panics on bad input.
///
/// # Errors
///
/// Returns an error if the request JSON is invalid, the pixel buffer length does
/// not match the dimensions, or the core analysis rejects the areas.
#[wasm_bindgen]
pub fn analyse_flat(
    rgba: &[u8],
    width: u32,
    height: u32,
    request_json: &str,
) -> Result<FlatOutput, JsError> {
    analyse_flat_impl(rgba, width, height, request_json).map_err(|message| JsError::new(&message))
}

fn analyse_flat_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    request_json: &str,
) -> Result<FlatOutput, String> {
    let request = parse_request(request_json)?;
    let frame = make_frame(rgba, width, height)?;
    let result = with_memory(&frame, |memory| {
        check_flat_again(&frame, &request.areas, &request.config, memory)
    })
    .map_err(|error| error.to_string())?;
    let report = build_flat_report(&result, &request.config, request.max_regions);
    let report_json = serde_json::to_string(&report)
        .map_err(|error| format!("could not serialise report: {error}"))?;
    let heatmap_rgba =
        core_render_flat_heatmap(&frame, &result.band_map).map_err(|error| error.to_string())?;
    Ok(FlatOutput {
        report_json,
        heatmap_rgba,
        width,
        height,
    })
}

thread_local! {
    /// What was worked out for the image in use, and which image that is.
    static MEMORY: RefCell<(u64, AreaMemory)> = RefCell::default();
}

/// Use what is remembered about this image, and forget any other image.
fn with_memory<T>(frame: &Frame<'_>, work: impl FnOnce(&mut AreaMemory) -> T) -> T {
    let mut hasher = DefaultHasher::new();
    hasher.write_u32(frame.width());
    hasher.write(frame.rgba());
    let image = hasher.finish();
    MEMORY.with_borrow_mut(|(remembered, memory)| {
        if *remembered != image {
            *remembered = image;
            *memory = AreaMemory::default();
        }
        work(memory)
    })
}

fn make_frame(rgba: &[u8], width: u32, height: u32) -> Result<Frame<'_>, String> {
    if width == 0 || height == 0 {
        return Err("image width and height must be non-zero".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "image dimensions overflow the address space".to_string())?;
    if rgba.len() != expected {
        return Err(format!(
            "rgba length {} does not match width*height*4 = {expected} for {width}x{height}",
            rgba.len()
        ));
    }
    Frame::new(width, height, rgba).map_err(|error| error.to_string())
}

/// One colour in the palette JSON.
#[derive(Debug, Serialize)]
struct PaletteColourJson {
    colour: String,
    pixel_count: u64,
    share: f64,
}

/// The palette JSON returned by [`dominant_colours`].
#[derive(Debug, Serialize)]
struct PaletteJson {
    colours: Vec<PaletteColourJson>,
    top_share: f64,
    flat_graphic: bool,
}

/// Find the dominant colours of an image and return them as JSON.
///
/// `rgba` must be exactly `width * height * 4` bytes. Alpha is ignored and every
/// pixel is treated as opaque RGB. The JSON shape is
/// `{ colours: [{ colour: "#rrggbb", pixel_count, share }], top_share,
/// flat_graphic }`. Errors are returned as a [`JsError`] with a readable
/// message; this function never panics on bad input.
///
/// # Errors
///
/// Returns an error if the pixel buffer length does not match the dimensions.
#[wasm_bindgen]
pub fn dominant_colours(
    rgba: &[u8],
    width: u32,
    height: u32,
    max_colours: usize,
) -> Result<String, JsError> {
    dominant_colours_impl(rgba, width, height, max_colours)
        .map_err(|message| JsError::new(&message))
}

fn dominant_colours_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    max_colours: usize,
) -> Result<String, String> {
    let frame = make_frame(rgba, width, height)?;
    let palette = core_dominant_colours(&frame, max_colours);
    let json = PaletteJson {
        colours: palette
            .colours
            .iter()
            .map(|colour| PaletteColourJson {
                colour: hex_colour(colour.colour),
                pixel_count: colour.pixel_count,
                share: colour.share,
            })
            .collect(),
        top_share: palette.top_share,
        flat_graphic: palette.flat_graphic,
    };
    serde_json::to_string(&json).map_err(|error| format!("could not serialise palette: {error}"))
}

/// Options for [`propose_areas`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetectRequest {
    max_proposals: Option<usize>,
    text_tolerance: Option<u8>,
}

/// One proposal in the JSON returned by [`propose_areas`].
#[derive(Debug, Serialize)]
struct ProposalJson {
    colour: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    glyph_count: usize,
    confidence: &'static str,
    reason: &'static str,
}

/// The JSON returned by [`propose_areas`].
#[derive(Debug, Serialize)]
struct DetectionJson {
    proposals: Vec<ProposalJson>,
    flat_graphic: bool,
    warnings: Vec<String>,
}

/// Propose likely text areas in a flat graphic and return them as JSON.
///
/// `rgba` must be exactly `width * height * 4` bytes. `options_json` is an
/// optional object with `max_proposals` and `text_tolerance`; an empty string
/// means the defaults. The JSON shape is
/// `{ proposals: [{ colour: "#rrggbb", x, y, width, height, glyph_count,
/// confidence, reason }], flat_graphic, warnings }`. Errors are returned as a
/// [`JsError`] with a readable message; this function never panics on bad
/// input.
///
/// # Errors
///
/// Returns an error if the options JSON is invalid, `max_proposals` is zero,
/// or the pixel buffer length does not match the dimensions.
#[wasm_bindgen]
pub fn propose_areas(
    rgba: &[u8],
    width: u32,
    height: u32,
    options_json: &str,
) -> Result<String, JsError> {
    propose_areas_impl(rgba, width, height, options_json).map_err(|message| JsError::new(&message))
}

fn propose_areas_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    options_json: &str,
) -> Result<String, String> {
    let request: DetectRequest = if options_json.trim().is_empty() {
        DetectRequest {
            max_proposals: None,
            text_tolerance: None,
        }
    } else {
        serde_json::from_str(options_json)
            .map_err(|error| format!("invalid options JSON: {error}"))?
    };

    let mut config = DetectConfig::default();
    if let Some(max_proposals) = request.max_proposals {
        if max_proposals == 0 {
            return Err("max_proposals must be a positive integer".to_string());
        }
        config.max_proposals = max_proposals;
    }
    if let Some(text_tolerance) = request.text_tolerance {
        config.text_tolerance = text_tolerance;
    }

    let frame = make_frame(rgba, width, height)?;
    let detection = core_propose_text_areas(&frame, &config);
    let json = DetectionJson {
        proposals: detection
            .proposals
            .iter()
            .map(|proposal| ProposalJson {
                colour: hex_colour(proposal.colour),
                x: proposal.x,
                y: proposal.y,
                width: proposal.width,
                height: proposal.height,
                glyph_count: proposal.glyph_count,
                confidence: proposal.confidence.label(),
                reason: proposal.reason,
            })
            .collect(),
        flat_graphic: detection.flat_graphic,
        warnings: detection.warnings,
    };
    serde_json::to_string(&json)
        .map_err(|error| format!("could not serialise suggestions: {error}"))
}

/// Compute the detector input size as `[width, height]`.
///
/// The longer side is capped at `cap` (use 960 for PP-OCRv6), the image is
/// never upscaled, and both sides are rounded to the nearest multiple of 32
/// (minimum 32). A zero width or height returns `[0, 0]`. This is a thin
/// wrapper over `contrasty_core::detector_input_size`.
#[wasm_bindgen]
#[must_use]
pub fn detector_input_size(width: u32, height: u32, cap: u32) -> Vec<u32> {
    let (width, height) = core_detector_input_size(width, height, cap);
    vec![width, height]
}

/// Prepare RGBA8 pixels for the detector as an NCHW float32 tensor.
///
/// `rgba` must be exactly `width * height * 4` bytes and already resized to
/// [`detector_input_size`]. Alpha is ignored. The returned array is planar
/// BGR, scaled to `1/255` and normalised with the ImageNet mean and standard
/// deviation. Errors are returned as a [`JsError`] with a readable message;
/// this function never panics on bad input.
///
/// # Errors
///
/// Returns an error if either dimension is zero or the buffer length does not
/// match the dimensions.
#[wasm_bindgen]
pub fn prepare_detector_input(rgba: &[u8], width: u32, height: u32) -> Result<Vec<f32>, JsError> {
    prepare_detector_input_impl(rgba, width, height).map_err(|message| JsError::new(&message))
}

fn prepare_detector_input_impl(rgba: &[u8], width: u32, height: u32) -> Result<Vec<f32>, String> {
    core_prepare_input(rgba, width, height).map_err(|error| error.to_string())
}

/// The boxes returned by [`detector_boxes`].
#[derive(Debug, Serialize)]
struct DetectorBoxesJson {
    boxes: Vec<ModelBox>,
}

/// Turn a detector probability map into line boxes and return them as JSON.
///
/// `map` is row-major and must be exactly `map_width * map_height` values.
/// The post-process uses the PaddleOCR defaults chosen in
/// `docs/DETECTOR-EVAL.md` (`pixel_threshold` 0.3, `box_threshold` 0.6,
/// `unclip_ratio` 1.2). The JSON shape is
/// `{ "boxes": [{ "x", "y", "width", "height", "score" }] }`, with boxes in
/// original-image pixels, clamped to the image and sorted by `y` then `x`.
/// Overlapping suggestions are resolved by `contrasty_core::boxes_from_map`
/// before they are returned, so the boxes may touch but not share pixels.
/// Every box is upright: the core can turn boxes with slanted text, and this
/// export leaves that off.
/// Errors are returned as a [`JsError`] with a readable message; this function
/// never panics on bad input.
///
/// # Errors
///
/// Returns an error if a dimension is zero, the map length does not match, or
/// the map contains NaN or an infinity.
#[wasm_bindgen]
pub fn detector_boxes(
    map: &[f32],
    map_width: u32,
    map_height: u32,
    original_width: u32,
    original_height: u32,
) -> Result<String, JsError> {
    detector_boxes_impl(map, map_width, map_height, original_width, original_height)
        .map_err(|message| JsError::new(&message))
}

fn detector_boxes_impl(
    map: &[f32],
    map_width: u32,
    map_height: u32,
    original_width: u32,
    original_height: u32,
) -> Result<String, String> {
    let boxes = core_boxes_from_map(
        map,
        map_width,
        map_height,
        original_width,
        original_height,
        DetectorParams::default(),
    )
    .map_err(|error| error.to_string())?;
    serde_json::to_string(&DetectorBoxesJson { boxes })
        .map_err(|error| format!("could not serialise boxes: {error}"))
}

/// One candidate in the text colour estimate.
#[derive(Debug, Serialize)]
struct TextColourCandidateJson {
    colour: String,
    score: f64,
}

/// The text colour estimate returned by [`estimate_text_colour`].
#[derive(Debug, Serialize)]
struct TextColourJson {
    colour: Option<String>,
    confidence: &'static str,
    score: f64,
    runner_up: f64,
    candidates: Vec<TextColourCandidateJson>,
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_colours: Option<TextColoursReport>,
}

/// Estimate the text colour inside one area and return it as JSON.
///
/// `rgba` must be exactly `width * height * 4` bytes. The area is given in
/// image pixels and must be fully inside the image. The JSON shape is
/// `{ "colour": "#rrggbb" | null, "confidence": "high" | "low" | "none",
/// "score", "runner_up", "candidates": [{ "colour", "score" }],
/// "reason": "very_thin_text" | null, "text_colours": { "from", "to",
/// "change" } }`. `text_colours` is there only for text that was found and is
/// not one colour, as in the report of [`analyse_flat`]. A `reason` says why clear text still
/// has only a low-confidence estimate, whose candidates are not scored. The
/// `candidates` array holds up to two of the highest-scoring candidates that
/// survived Method C's removals, in descending score order, so a caller can
/// offer them as suggestions when the estimate is uncertain. The estimate is
/// `contrasty_core::estimate_area_colour`: the commonest colour of text that
/// clearly stands out, which can be a gradient, and otherwise Method C
/// (ring-median and blend removal) from `docs/DECISIONS.md`. It never guesses a
/// colour when no candidate remains. Errors are returned as a
/// [`JsError`] with a readable message; this function never panics on bad
/// input.
///
/// # Errors
///
/// Returns an error if the pixel buffer length does not match the dimensions,
/// the area has zero width or height, or the area is not fully inside the
/// image.
#[wasm_bindgen]
pub fn estimate_text_colour(
    rgba: &[u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    area_width: u32,
    area_height: u32,
) -> Result<String, JsError> {
    estimate_text_colour_impl(rgba, width, height, x, y, area_width, area_height)
        .map_err(|message| JsError::new(&message))
}

fn estimate_text_colour_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    area_width: u32,
    area_height: u32,
) -> Result<String, String> {
    let area = AreaBox {
        x,
        y,
        width: area_width,
        height: area_height,
        angle: 0.0,
    };
    estimate_in_area(rgba, width, height, area)
}

/// [`estimate_text_colour`] for an area given as JSON, which may be turned:
/// `{"x": 10, "y": 20, "width": 100, "height": 40, "angle": 30}`. A missing
/// `angle` is 0; any other field is an error. The result is the same JSON.
///
/// # Errors
///
/// Returns an error if the area JSON is invalid, the pixel buffer length does
/// not match the dimensions, the area has zero width or height, its angle is
/// not from -180 to 180, or the area before it is turned is not fully inside
/// the image.
#[wasm_bindgen]
pub fn estimate_area_colour(
    rgba: &[u8],
    width: u32,
    height: u32,
    area_json: &str,
) -> Result<String, JsError> {
    estimate_area_colour_impl(rgba, width, height, area_json)
        .map_err(|message| JsError::new(&message))
}

fn estimate_area_colour_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    area_json: &str,
) -> Result<String, String> {
    let request: EstimateRequest =
        serde_json::from_str(area_json).map_err(|error| format!("invalid area JSON: {error}"))?;
    let area = AreaBox {
        x: request.x,
        y: request.y,
        width: request.width,
        height: request.height,
        angle: request.angle,
    };
    estimate_in_area(rgba, width, height, area)
}

/// The estimate for one area as JSON.
fn estimate_in_area(rgba: &[u8], width: u32, height: u32, area: AreaBox) -> Result<String, String> {
    let frame = make_frame(rgba, width, height)?;
    let estimate = with_memory(&frame, |memory| {
        core_estimate_area_colour(&frame, area, memory)
    })
    .map_err(|error| error.to_string())?;
    let json = TextColourJson {
        colour: estimate.colour.map(hex_colour),
        confidence: estimate.confidence.label(),
        score: estimate.score,
        runner_up: estimate.runner_up,
        candidates: estimate
            .candidates
            .into_iter()
            .map(|candidate| TextColourCandidateJson {
                colour: hex_colour(candidate.colour),
                score: candidate.score,
            })
            .collect(),
        reason: estimate.reason.map(EstimateReason::label),
        text_colours: estimate.text_colours.map(TextColoursReport::from),
    };
    serde_json::to_string(&json)
        .map_err(|error| format!("could not serialise text colour: {error}"))
}

/// Parse a hex colour with the core parser and return it as `#rrggbb`.
///
/// Accepts 3 or 6 hex digits, with or without a leading `#`, exactly like the
/// CLI and [`analyse_flat`]. Errors are returned as a [`JsError`] with the core
/// message; this function never panics on bad input.
///
/// # Errors
///
/// Returns an error if the value is not 3 or 6 hex digits after an optional
/// leading `#`.
#[wasm_bindgen]
pub fn parse_colour(value: &str) -> Result<String, JsError> {
    parse_colour_impl(value).map_err(|message| JsError::new(&message))
}

fn parse_colour_impl(value: &str) -> Result<String, String> {
    Rgb8::from_hex(value)
        .map(hex_colour)
        .map_err(|error| error.to_string())
}

fn parse_request(json: &str) -> Result<ParsedRequest, String> {
    let request: FlatRequest =
        serde_json::from_str(json).map_err(|error| format!("invalid request JSON: {error}"))?;
    if request.areas.is_empty() {
        return Err("request must contain at least one area".to_string());
    }

    let mut config = FlatConfig::default();
    if let Some(threshold) = request.threshold {
        config.threshold = threshold;
    }
    if let Some(max_failing_pct) = request.max_failing_pct {
        config.max_failing_pct = max_failing_pct;
    }
    if let Some(max_text_share) = request.max_text_share {
        config.max_text_share = max_text_share;
    }
    if let Some(region_gap) = request.region_gap {
        config.region_gap = region_gap;
    }
    if let Some(text_tolerance) = request.text_tolerance {
        config.text_tolerance = text_tolerance;
    }
    if let Some(edge_radius) = request.edge_radius {
        config.edge_radius = edge_radius;
    }
    config.validate().map_err(|error| error.to_string())?;

    let max_regions = request.max_regions.unwrap_or(DEFAULT_MAX_REGIONS);
    if max_regions == 0 {
        return Err("max_regions must be a positive integer".to_string());
    }

    let areas = request
        .areas
        .iter()
        .map(|area| {
            let at = |colour| FlatArea::new(area.x, area.y, area.width, area.height, colour);
            let mut flat = match (&area.colour, &area.gradient) {
                (Some(colour), None) => at(parse_hex(colour)?),
                (None, Some(gradient)) => {
                    if area.estimated {
                        return Err("an area with a gradient cannot be estimated".to_string());
                    }
                    let gradient = parse_gradient(gradient)?;
                    at(gradient.from).with_gradient(gradient)
                }
                _ => return Err("an area needs either a colour or a gradient".to_string()),
            };
            flat.outlined = area.outlined;
            flat.estimated = area.estimated;
            flat.suggested = area.suggested;
            Ok(flat.with_angle(area.angle))
        })
        .collect::<Result<Vec<_>, String>>()?;

    Ok(ParsedRequest {
        areas,
        config,
        max_regions,
    })
}

fn parse_hex(value: &str) -> Result<Rgb8, String> {
    Rgb8::from_hex(value).map_err(|error| error.to_string())
}

fn parse_gradient(gradient: &GradientRequest) -> Result<Gradient, String> {
    let direction = GradientDirection::from_name(&gradient.direction).ok_or_else(|| {
        let names = GradientDirection::ALL.map(|(_, name)| name).join(", ");
        format!(
            "unknown gradient direction {:?}; use one of {names}",
            gradient.direction
        )
    })?;
    Ok(Gradient {
        from: parse_hex(&gradient.from)?,
        to: parse_hex(&gradient.to)?,
        direction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(
        width: u32,
        height: u32,
        background: [u8; 3],
        text_rect: (u32, u32, u32, u32),
        text: [u8; 3],
    ) -> Vec<u8> {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let inside = x >= text_rect.0
                    && x < text_rect.0 + text_rect.2
                    && y >= text_rect.1
                    && y < text_rect.1 + text_rect.3;
                let colour = if inside { text } else { background };
                rgba.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
            }
        }
        rgba
    }

    fn one_area_request(extra: &str) -> String {
        format!(
            r##"{{"areas":[{{"x":0,"y":0,"width":10,"height":10,"colour":"#ffffff"}}]{extra}}}"##
        )
    }

    #[test]
    fn defaults_match_the_cli() {
        let parsed = parse_request(&one_area_request("")).expect("valid request");
        assert_eq!(parsed.config, FlatConfig::default());
        assert_eq!(parsed.max_regions, DEFAULT_MAX_REGIONS);
        assert_eq!(parsed.areas, vec![FlatArea::new(0, 0, 10, 10, Rgb8::WHITE)]);
    }

    #[test]
    fn explicit_options_override_defaults() {
        let json = one_area_request(
            r#","text_tolerance":20,"edge_radius":3,"threshold":3.0,"max_failing_pct":10.0,"max_text_share":0.5,"region_gap":8,"max_regions":4"#,
        );
        let parsed = parse_request(&json).expect("valid request");
        assert_eq!(parsed.config.text_tolerance, 20);
        assert_eq!(parsed.config.edge_radius, 3);
        assert!((parsed.config.threshold - 3.0).abs() < 1e-12);
        assert!((parsed.config.max_failing_pct - 10.0).abs() < 1e-12);
        assert!((parsed.config.max_text_share - 0.5).abs() < 1e-12);
        assert_eq!(parsed.config.region_gap, 8);
        assert_eq!(parsed.max_regions, 4);
    }

    #[test]
    fn three_digit_hex_is_expanded() {
        let json = r##"{"areas":[{"x":0,"y":0,"width":1,"height":1,"colour":"#f0a"}]}"##;
        let parsed = parse_request(json).expect("valid request");
        assert_eq!(parsed.areas[0].colour, Rgb8::new(0xff, 0x00, 0xaa));
    }

    #[test]
    fn hex_without_hash_is_accepted() {
        let json = r#"{"areas":[{"x":0,"y":0,"width":1,"height":1,"colour":"ffffff"}]}"#;
        let parsed = parse_request(json).expect("valid request");
        assert_eq!(parsed.areas[0].colour, Rgb8::WHITE);
    }

    fn glyph_row_image() -> Vec<u8> {
        let mut rgba = Vec::with_capacity(40 * 40 * 4);
        for y in 0..40 {
            for x in 0..40 {
                let black =
                    ((10..14).contains(&x) || (22..26).contains(&x)) && (10..22).contains(&y);
                let value = if black { 0 } else { 255 };
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        rgba
    }

    #[test]
    fn text_colour_returns_hand_computed_json() {
        let rgba = glyph_row_image();
        let json =
            estimate_text_colour_impl(&rgba, 40, 40, 10, 10, 16, 12).expect("valid estimate");
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(value["colour"], "#000000");
        assert_eq!(value["confidence"], "high");
        assert_eq!(value["score"], 0.5);
        assert_eq!(value["runner_up"], 0.0);
        assert_eq!(value["candidates"].as_array().map(Vec::len), Some(1));
        assert_eq!(value["candidates"][0]["colour"], "#000000");
        assert_eq!(value["candidates"][0]["score"], 0.5);
    }

    #[test]
    fn text_colour_gives_the_two_colours_of_a_gradient() {
        // Ten strokes, 4 px wide and 40 px high, black at the top to grey 78, on white.
        let estimate = |step: usize| -> serde_json::Value {
            let rgba: Vec<u8> = (0..60)
                .flat_map(|y| (0..120).map(move |x: usize| (x, y)))
                .flat_map(|(x, y): (usize, usize)| {
                    let stroke = (10..110).contains(&x) && x % 10 < 4 && (10..50).contains(&y);
                    let v = if stroke { (step * (y - 10)) as u8 } else { 255 };
                    [v, v, v, 255]
                })
                .collect();
            let json =
                estimate_text_colour_impl(&rgba, 120, 60, 4, 4, 112, 52).expect("valid estimate");
            serde_json::from_str(&json).expect("valid JSON")
        };
        let gradient = estimate(2);
        assert_eq!(gradient["confidence"], "high");
        assert_eq!(gradient["text_colours"]["change"], "top_to_bottom");
        // Each end is read from an eighth of the rows, so it is at most 8 off.
        let level = |end: &str| {
            let hex = gradient["text_colours"][end].as_str().expect("a colour");
            Rgb8::from_hex(hex).expect("a hex colour").r
        };
        assert!(level("from") <= 8 && (70..=78).contains(&level("to")));
        assert_eq!(estimate(0).get("text_colours"), None);
    }

    #[test]
    fn text_colour_says_when_the_text_is_too_thin() {
        // The first two hand cases of fix 1 in `docs/THIN-FIX-DESIGN.md`: ten
        // strokes, 1 px wide and 40 px high, on grey 200.
        let estimate = |greys: [u8; 10]| -> serde_json::Value {
            let rgba: Vec<u8> = (0..60)
                .flat_map(|y| (0..120).map(move |x: usize| (x, y)))
                .flat_map(|(x, y)| {
                    let stroke = (10..110).contains(&x) && x % 10 == 0 && (10..50).contains(&y);
                    let v = if stroke { greys[x / 10 - 1] } else { 200 };
                    [v, v, v, 255]
                })
                .collect();
            let json =
                estimate_text_colour_impl(&rgba, 120, 60, 4, 4, 112, 52).expect("valid estimate");
            serde_json::from_str(&json).expect("valid JSON")
        };
        let thin = estimate([100, 100, 40, 100, 100, 40, 100, 100, 40, 100]);
        assert_eq!(thin["reason"], "very_thin_text");
        assert_eq!(thin["confidence"], "low");
        assert_eq!(thin["colour"], "#282828");
        assert_eq!(thin["candidates"][0]["colour"], "#282828");
        assert_eq!(thin["candidates"][1]["colour"], "#646464");
        let clear = estimate([0, 0, 100, 0, 100, 0, 100, 0, 100, 0]);
        assert_eq!(clear.get("reason"), Some(&serde_json::Value::Null));
        assert_eq!(clear["confidence"], "high");
        assert_eq!(clear["colour"], "#000000");
    }

    #[test]
    fn text_colour_without_a_valid_candidate_returns_null() {
        let rgba = image(40, 40, [255, 255, 255], (10, 10, 20, 20), [255, 255, 255]);
        let json =
            estimate_text_colour_impl(&rgba, 40, 40, 10, 10, 20, 20).expect("valid estimate");
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(value["colour"], serde_json::Value::Null);
        assert_eq!(value["confidence"], "none");
        assert_eq!(value["candidates"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn text_colour_rejects_an_area_outside_the_image() {
        let rgba = glyph_row_image();
        let error = estimate_text_colour_impl(&rgba, 40, 40, 35, 10, 10, 12).unwrap_err();
        assert!(error.contains("outside"), "{error}");
    }

    #[test]
    fn text_colour_rejects_a_zero_sized_area() {
        let rgba = glyph_row_image();
        let error = estimate_text_colour_impl(&rgba, 40, 40, 10, 10, 0, 12).unwrap_err();
        assert!(error.contains("zero width or height"), "{error}");
    }

    #[test]
    fn text_colour_rejects_a_length_mismatch() {
        let error = estimate_text_colour_impl(&[0; 3], 10, 10, 0, 0, 1, 1).unwrap_err();
        assert!(error.contains("rgba length 3"), "{error}");
    }

    #[test]
    fn parse_colour_returns_normalised_hex() {
        assert_eq!(parse_colour_impl("#FFF").expect("valid"), "#ffffff");
        assert_eq!(parse_colour_impl("abc").expect("valid"), "#aabbcc");
        assert_eq!(parse_colour_impl("#12AB00").expect("valid"), "#12ab00");
    }

    #[test]
    fn parse_colour_rejects_bad_values() {
        for value in ["#ggg", "#ffff", "", "#"] {
            let error = parse_colour_impl(value).unwrap_err();
            assert!(error.contains("hex"), "{value:?}: {error}");
        }
    }

    #[test]
    fn unknown_field_is_rejected() {
        let error = parse_request(&one_area_request(r#","nope":1"#)).unwrap_err();
        assert!(error.contains("unknown field"), "{error}");
    }

    #[test]
    fn missing_areas_is_rejected() {
        let error = parse_request("{}").unwrap_err();
        assert!(error.contains("areas"), "{error}");
    }

    #[test]
    fn empty_areas_is_rejected() {
        let error = parse_request(r#"{"areas":[]}"#).unwrap_err();
        assert!(error.contains("at least one area"), "{error}");
    }

    #[test]
    fn bad_colour_is_rejected() {
        let json = r##"{"areas":[{"x":0,"y":0,"width":1,"height":1,"colour":"#ggg"}]}"##;
        let error = parse_request(json).unwrap_err();
        assert!(error.contains("hex"), "{error}");
    }

    #[test]
    fn zero_max_regions_is_rejected() {
        let error = parse_request(&one_area_request(r#","max_regions":0"#)).unwrap_err();
        assert!(
            error.contains("max_regions must be a positive integer"),
            "{error}"
        );
    }

    #[test]
    fn rgba_length_mismatch_is_rejected() {
        let error = analyse_flat_impl(&[0; 3], 1, 1, &one_area_request("")).unwrap_err();
        assert!(error.contains("rgba length 3"), "{error}");
        assert!(error.contains("width*height*4 = 4"), "{error}");
    }

    #[test]
    fn zero_dimensions_are_rejected() {
        let error = analyse_flat_impl(&[], 0, 1, &one_area_request("")).unwrap_err();
        assert!(error.contains("non-zero"), "{error}");
    }

    #[test]
    fn out_of_bounds_area_is_reported() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = r##"{"areas":[{"x":5,"y":5,"width":10,"height":10,"colour":"#ffffff"}]}"##;
        let error = analyse_flat_impl(&rgba, 10, 10, json).unwrap_err();
        assert!(error.contains("outside"), "{error}");
    }

    #[test]
    fn a_small_fail_of_thin_text_has_a_note_in_the_report() {
        // The letters L and I, 4 thick, three levels darker on each row from
        // grey 213, on grey 60. Text needs grey 165 or lighter, so only the last
        // rows fail.
        let letter = |x: usize, y: usize| {
            (5..25).contains(&y)
                && ((5..9).contains(&x) || (5..18).contains(&x) && y >= 21 || (23..27).contains(&x))
        };
        let rgba: Vec<u8> = (0..30)
            .flat_map(|y| (0..34).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let v = if letter(x, y) { 213 - 3 * (y - 5) } else { 60 };
                [v as u8, v as u8, v as u8, 255]
            })
            .collect();
        let area = |limit: &str| {
            let json = format!(
                r##"{{"areas":[{{"x":2,"y":2,"width":30,"height":26,"colour":"#d5d5d5"}}]{limit}}}"##
            );
            let output = analyse_flat_impl(&rgba, 34, 30, &json).expect("analysis succeeds");
            let report: serde_json::Value =
                serde_json::from_str(&output.report_json).expect("valid JSON");
            report["areas"][0].clone()
        };
        let noted = area("");
        assert_eq!(noted["status"], "fail", "{noted}");
        assert_eq!(noted["note"], "thin_text_fail", "{noted}");
        assert_eq!(noted.get("reason"), None);
        let clear = area(r##","max_failing_pct":0.1"##);
        assert_eq!(clear["status"], "fail");
        assert_eq!(clear.get("note"), None);
    }

    #[test]
    fn small_outlined_text_is_unverified_in_the_report() {
        // White text on black passes when it is not outlined.
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        for (outlined, status) in [("true", "unverified"), ("false", "pass")] {
            let json = format!(
                r##"{{"areas":[{{"x":0,"y":0,"width":10,"height":10,"colour":"#ffffff","outlined":{outlined}}}]}}"##
            );
            let output = analyse_flat_impl(&rgba, 10, 10, &json).expect("analysis succeeds");
            let report: serde_json::Value =
                serde_json::from_str(&output.report_json).expect("valid JSON");
            assert_eq!(report["status"], status);
            assert_eq!(report["areas"][0]["status"], status);
            if outlined == "true" {
                assert_eq!(report["areas"][0]["reason"], "outlined_fill_passes");
            }
        }
    }

    #[test]
    fn text_with_an_effect_says_in_the_report_whether_it_needs_it() {
        // A white bar 8 wide and 40 high. The first 5 px round it are black
        // (21:1) and the rest is #e0e0e0 (1.32:1) or #404040 (10.36:1).
        // A suggested colour does not pass. The box is 40 x 60, so the pale part is
        // over half of it and the fill fails there.
        for (background, suggested, passes) in [
            (0xe0, false, false),
            (0x40, false, true),
            (0x40, true, false),
        ] {
            let mut rgba = Vec::new();
            for y in 0..80_i32 {
                for x in 0..60_i32 {
                    let across = (24 - x).max(x - 31).max(0);
                    let down = (20 - y).max(y - 59).max(0);
                    let grey = match across.max(down) {
                        0 => 0xff,
                        1..=5 => 0,
                        _ => background,
                    };
                    rgba.extend([grey, grey, grey, 0xff]);
                }
            }
            let json = format!(
                r##"{{"areas":[{{"x":10,"y":10,"width":40,"height":60,"colour":"#ffffff","outlined":true,"suggested":{suggested}}}]}}"##
            );
            let output = analyse_flat_impl(&rgba, 60, 80, &json).expect("analysis succeeds");
            let report: serde_json::Value =
                serde_json::from_str(&output.report_json).expect("valid JSON");
            let area = &report["areas"][0];
            if passes {
                assert_eq!(area["status"], "pass");
                assert_eq!(area["note"], "effect_not_needed");
                assert_eq!(area.get("reason"), None);
                assert_eq!(area.get("message"), None);
            } else {
                assert_eq!(area["status"], "unverified");
                assert_eq!(area.get("note"), None);
                // The report keeps its own message, and leaves the field out.
                let message = area["message"].as_str().expect("message");
                assert!(message.starts_with("On its own, the text colour #ffffff"));
            }
            assert_eq!(
                area.get("depends_on_effect")
                    .and_then(serde_json::Value::as_bool),
                (background == 0xe0).then_some(true)
            );
        }
    }

    #[test]
    fn no_text_pixels_is_unverified_in_the_report() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = r##"{"areas":[{"x":0,"y":0,"width":10,"height":10,"colour":"#ff0000"}]}"##;
        let output = analyse_flat_impl(&rgba, 10, 10, json).expect("analysis succeeds");
        let report: serde_json::Value =
            serde_json::from_str(&output.report_json).expect("valid JSON");
        assert_eq!(report["status"], "unverified");
        assert_eq!(report["failed"], false);
        assert_eq!(report["areas"][0]["status"], "unverified");
        assert_eq!(report["areas"][0]["reason"], "no_text_pixels");
        assert_eq!(report["areas"][0]["text_pixel_count"], 0);
        assert_eq!(report["areas"][0]["background_pixel_count"], 0);
        let message = report["areas"][0]["message"]
            .as_str()
            .expect("message is a string");
        assert!(message.contains("#ff0000"), "{message}");
        assert!(message.contains("tolerance 12"), "{message}");
    }

    #[test]
    fn overlapping_areas_are_reported() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = r##"{"areas":[{"x":0,"y":0,"width":6,"height":6,"colour":"#ffffff"},{"x":3,"y":3,"width":6,"height":6,"colour":"#ffffff"}]}"##;
        let error = analyse_flat_impl(&rgba, 10, 10, json).unwrap_err();
        assert!(error.contains("overlap"), "{error}");
    }

    #[test]
    fn report_matches_the_cli_schema() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = one_area_request(r#","edge_radius":1"#);
        let output = analyse_flat_impl(&rgba, 10, 10, &json).expect("analysis succeeds");
        let report: serde_json::Value =
            serde_json::from_str(&output.report_json).expect("valid JSON");

        assert_eq!(report["schema_version"], 1);
        assert_eq!(report["model"], "wcag2");
        assert_eq!(report["mode"], "flat");
        assert_eq!(report["width"], 10);
        assert_eq!(report["height"], 10);
        assert_eq!(report["failed"], false);
        assert_eq!(report["status"], "pass");
        assert_eq!(report["settings"]["max_regions"], 10);
        assert_eq!(report["settings"]["text_tolerance"], 12);
        assert_eq!(report["settings"]["edge_radius"], 1);
        assert_eq!(report["areas"][0]["area"]["x"], 0);
        assert_eq!(report["areas"][0]["area"]["width"], 10);
        assert_eq!(report["areas"][0]["colour"], "#ffffff");
        assert_eq!(report["areas"][0]["text_pixel_count"], 4);
        assert_eq!(report["areas"][0]["background_pixel_count"], 84);
        assert_eq!(report["areas"][0]["status"], "pass");
        assert_eq!(report["areas"][0]["reliability"], "ok");
        assert_eq!(report["areas"][0]["bands"]["pass"]["pixels"], 84);
        assert_eq!(report["areas"][0]["regions_total"], 0);
        let median = report["areas"][0]["median_ratio"]
            .as_f64()
            .expect("median is a number");
        assert!((median - 21.0).abs() < 1e-12, "median {median}");
    }

    #[test]
    fn failing_report_has_fail_status() {
        let rgba = image(10, 10, [0x77, 0x77, 0x77], (4, 4, 2, 2), [255, 255, 255]);
        let json = one_area_request(r#","edge_radius":1"#);
        let output = analyse_flat_impl(&rgba, 10, 10, &json).expect("analysis succeeds");
        let report: serde_json::Value =
            serde_json::from_str(&output.report_json).expect("valid JSON");

        assert_eq!(report["failed"], true);
        assert_eq!(report["status"], "fail");
        assert_eq!(report["areas"][0]["status"], "fail");
        assert_eq!(report["areas"][0]["failed"], true);
        assert_eq!(report["areas"][0]["failing_pct"], 100.0);
        assert_eq!(report["areas"][0]["bands"]["fail"]["pixels"], 84);
        assert_eq!(report["areas"][0]["bands"]["severe"]["pixels"], 0);
    }

    #[test]
    fn heatmap_matches_the_original_when_everything_passes() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = one_area_request(r#","edge_radius":1"#);
        let output = analyse_flat_impl(&rgba, 10, 10, &json).expect("analysis succeeds");

        assert_eq!(output.width, 10);
        assert_eq!(output.height, 10);
        assert_eq!(output.heatmap_rgba, rgba);
    }

    #[test]
    fn heatmap_tints_failing_background_pixels() {
        let rgba = image(10, 10, [0x77, 0x77, 0x77], (4, 4, 2, 2), [255, 255, 255]);
        let json = one_area_request(r#","edge_radius":1"#);
        let output = analyse_flat_impl(&rgba, 10, 10, &json).expect("analysis succeeds");

        assert_eq!(output.heatmap_rgba.len(), 10 * 10 * 4);
        // #777777 tinted toward red at 0.65: r = 207, g = b = 42.
        assert_eq!(&output.heatmap_rgba[0..4], &[207, 42, 42, 255]);
    }

    #[test]
    fn heatmap_buffer_is_taken_once() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = one_area_request(r#","edge_radius":1"#);
        let mut output = analyse_flat_impl(&rgba, 10, 10, &json).expect("analysis succeeds");

        assert_eq!(output.take_heatmap_rgba().len(), 10 * 10 * 4);
        assert!(output.take_heatmap_rgba().is_empty());
    }

    #[test]
    fn palette_json_reports_hand_computed_shares() {
        // 10x10: a 7x10 white block and a 3x10 black block.
        let rgba = image(10, 10, [0, 0, 0], (0, 0, 7, 10), [255, 255, 255]);
        let json = dominant_colours_impl(&rgba, 10, 10, 8).expect("palette succeeds");
        let palette: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");

        assert_eq!(
            palette["colours"].as_array().expect("colours array").len(),
            2
        );
        assert_eq!(palette["colours"][0]["colour"], "#ffffff");
        assert_eq!(palette["colours"][0]["pixel_count"], 70);
        assert!((palette["colours"][0]["share"].as_f64().expect("share") - 0.7).abs() < 1e-12);
        assert_eq!(palette["colours"][1]["colour"], "#000000");
        assert_eq!(palette["colours"][1]["pixel_count"], 30);
        assert!((palette["colours"][1]["share"].as_f64().expect("share") - 0.3).abs() < 1e-12);
        assert!((palette["top_share"].as_f64().expect("top_share") - 1.0).abs() < 1e-12);
        assert_eq!(palette["flat_graphic"], true);
    }

    #[test]
    fn palette_respects_max_colours() {
        let rgba = image(10, 10, [0, 0, 0], (0, 0, 7, 10), [255, 255, 255]);
        let json = dominant_colours_impl(&rgba, 10, 10, 1).expect("palette succeeds");
        let palette: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(
            palette["colours"].as_array().expect("colours array").len(),
            1
        );
    }

    #[test]
    fn palette_rejects_a_length_mismatch() {
        let error = dominant_colours_impl(&[0; 3], 1, 1, 8).unwrap_err();
        assert!(error.contains("rgba length 3"), "{error}");
        assert!(error.contains("width*height*4 = 4"), "{error}");
    }

    #[test]
    fn palette_rejects_zero_dimensions() {
        let error = dominant_colours_impl(&[], 0, 1, 8).unwrap_err();
        assert!(error.contains("non-zero"), "{error}");
    }

    /// 400x200 navy with a row of six 12x24 white glyphs, 10 px apart, at y 30.
    fn glyph_image() -> Vec<u8> {
        let mut rgba = Vec::with_capacity(400 * 200 * 4);
        for y in 0..200u32 {
            for x in 0..400u32 {
                let glyph = (0..6u32).any(|index| {
                    let left = 40 + index * 22;
                    x >= left && x < left + 12 && (30..54).contains(&y)
                });
                let colour = if glyph {
                    [255, 255, 255]
                } else {
                    [0x1e, 0x3a, 0x5f]
                };
                rgba.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
            }
        }
        rgba
    }

    #[test]
    fn propose_areas_reports_hand_computed_proposals() {
        let rgba = glyph_image();
        let json = propose_areas_impl(&rgba, 400, 200, "").expect("detection succeeds");
        let detection: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");

        assert_eq!(detection["flat_graphic"], true);
        assert_eq!(detection["warnings"], serde_json::json!([]));
        let proposals = detection["proposals"].as_array().expect("proposals array");
        assert_eq!(proposals.len(), 1);
        let proposal = &proposals[0];
        assert_eq!(proposal["colour"], "#ffffff");
        assert_eq!(proposal["x"], 33);
        assert_eq!(proposal["y"], 23);
        assert_eq!(proposal["width"], 136);
        assert_eq!(proposal["height"], 38);
        assert_eq!(proposal["glyph_count"], 6);
        assert_eq!(proposal["confidence"], "high");
        assert_eq!(proposal["reason"], "");
    }

    #[test]
    fn propose_areas_accepts_explicit_options() {
        let rgba = glyph_image();
        let json = propose_areas_impl(
            &rgba,
            400,
            200,
            r#"{"max_proposals":1,"text_tolerance":12}"#,
        )
        .expect("detection succeeds");
        let detection: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(
            detection["proposals"].as_array().expect("proposals").len(),
            1
        );
    }

    #[test]
    fn propose_areas_rejects_zero_max_proposals() {
        let rgba = glyph_image();
        let error = propose_areas_impl(&rgba, 400, 200, r#"{"max_proposals":0}"#).unwrap_err();
        assert!(error.contains("max_proposals"), "{error}");
    }

    #[test]
    fn propose_areas_rejects_unknown_fields() {
        let rgba = glyph_image();
        let error = propose_areas_impl(&rgba, 400, 200, r#"{"nope":1}"#).unwrap_err();
        assert!(error.contains("unknown field"), "{error}");
    }

    #[test]
    fn propose_areas_rejects_a_length_mismatch() {
        let error = propose_areas_impl(&[0; 3], 1, 1, "").unwrap_err();
        assert!(error.contains("rgba length 3"), "{error}");
    }

    #[test]
    fn detector_input_size_matches_the_eval_rule() {
        assert_eq!(detector_input_size(1280, 720, 960), vec![960, 544]);
        assert_eq!(detector_input_size(720, 1280, 960), vec![544, 960]);
        assert_eq!(detector_input_size(1, 1, 960), vec![32, 32]);
        assert_eq!(detector_input_size(0, 5, 960), vec![0, 0]);
    }

    #[test]
    fn prepare_detector_input_returns_nchw() {
        // 1x1 red pixel: B=0, G=0, R=1.
        let data = prepare_detector_input_impl(&[255, 0, 0, 255], 1, 1).expect("valid input");
        assert_eq!(data.len(), 3);
        assert_eq!(data[0], ((0.0 - 0.406) / 0.225) as f32);
        assert_eq!(data[1], ((0.0 - 0.456) / 0.224) as f32);
        assert_eq!(data[2], ((1.0 - 0.485) / 0.229) as f32);
    }

    #[test]
    fn prepare_detector_input_rejects_a_length_mismatch() {
        let error = prepare_detector_input_impl(&[0; 3], 1, 1).unwrap_err();
        assert!(error.contains("expected 4 RGBA bytes"), "{error}");
    }

    #[test]
    fn detector_boxes_returns_hand_computed_json() {
        // 8x4 map with a 3x2 blob at (2, 1), original size 8x4. The unclip
        // distance is (3 * 2 * 1.2) / (2 * (3 + 2)) = 0.72, so the box is
        // (1.28, 0.28) with size 4.44 x 3.44 and score 0.75.
        let mut map = vec![0.0f32; 8 * 4];
        for y in 1..3 {
            for x in 2..5 {
                map[(y * 8 + x) as usize] = 0.75;
            }
        }
        let json = detector_boxes_impl(&map, 8, 4, 8, 4).expect("valid map");
        let boxes: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        let boxes = boxes["boxes"].as_array().expect("boxes array");
        assert_eq!(boxes.len(), 1);
        assert!((boxes[0]["x"].as_f64().expect("x") - 1.28).abs() < 1e-12);
        assert!((boxes[0]["y"].as_f64().expect("y") - 0.28).abs() < 1e-12);
        assert!((boxes[0]["width"].as_f64().expect("width") - 4.44).abs() < 1e-12);
        assert!((boxes[0]["height"].as_f64().expect("height") - 3.44).abs() < 1e-12);
        assert!((boxes[0]["score"].as_f64().expect("score") - 0.75).abs() < 1e-12);
    }

    #[test]
    fn detector_boxes_resolves_overlapping_suggestions() {
        // 8x8 map with two 3x3 blobs at (1, 0) and (1, 4). Their unclipped
        // boxes are (0.1, 0, 4.8, 3.9) and (0.1, 3.1, 4.8, 4.8), which
        // overlap by 0.8 px on y. The midpoint is 3.5, so the export returns
        // (0.1, 0, 4.8, 3.5) and (0.1, 3.5, 4.8, 4.4); they touch at y 3.5.
        let mut map = vec![0.0f32; 8 * 8];
        for y in 0..3 {
            for x in 1..4 {
                map[(y * 8 + x) as usize] = 0.75;
            }
        }
        for y in 4..7 {
            for x in 1..4 {
                map[(y * 8 + x) as usize] = 0.75;
            }
        }
        let json = detector_boxes_impl(&map, 8, 8, 8, 8).expect("valid map");
        let boxes: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        let boxes = boxes["boxes"].as_array().expect("boxes array");
        assert_eq!(boxes.len(), 2);
        assert!((boxes[0]["x"].as_f64().expect("x") - 0.1).abs() < 1e-12);
        assert!((boxes[0]["y"].as_f64().expect("y") - 0.0).abs() < 1e-12);
        assert!((boxes[0]["width"].as_f64().expect("width") - 4.8).abs() < 1e-12);
        assert!((boxes[0]["height"].as_f64().expect("height") - 3.5).abs() < 1e-12);
        assert!((boxes[1]["x"].as_f64().expect("x") - 0.1).abs() < 1e-12);
        assert!((boxes[1]["y"].as_f64().expect("y") - 3.5).abs() < 1e-12);
        assert!((boxes[1]["width"].as_f64().expect("width") - 4.8).abs() < 1e-12);
        assert!((boxes[1]["height"].as_f64().expect("height") - 4.4).abs() < 1e-12);
    }

    #[test]
    fn detector_boxes_stay_upright_for_slanted_text() {
        // Ten blocks of 4 x 3, corner to corner, cover 40 x 30 from (10, 10). The
        // unclip distance is (40 * 30 * 1.2) / (2 * 70) = 10.2857, so the upright
        // box is cut at the left and the top of the image.
        let mut map = vec![0.0f32; 80 * 60];
        for block in 0..10 {
            for y in 0..3 {
                for x in 0..4 {
                    map[(10 + 3 * block + y) * 80 + 10 + 4 * block + x] = 0.75;
                }
            }
        }
        let json = detector_boxes_impl(&map, 80, 60, 80, 60).expect("valid map");
        let boxes: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        let boxes = boxes["boxes"].as_array().expect("boxes array");
        assert_eq!(boxes.len(), 1);
        let grown = |key: &str| boxes[0][key].as_f64().expect("a number");
        assert_eq!((grown("x"), grown("y")), (0.0, 0.0));
        assert!((grown("width") - (50.0 + 1440.0 / 140.0)).abs() < 1e-9);
        assert!((grown("height") - (40.0 + 1440.0 / 140.0)).abs() < 1e-9);
        assert!(boxes[0].get("angle").is_none());
    }

    #[test]
    fn detector_boxes_uses_the_default_thresholds() {
        // A 0.5 blob is below the default box threshold of 0.6.
        let mut map = vec![0.0f32; 8 * 4];
        for y in 1..3 {
            for x in 2..5 {
                map[(y * 8 + x) as usize] = 0.5;
            }
        }
        let json = detector_boxes_impl(&map, 8, 4, 8, 4).expect("valid map");
        let boxes: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(boxes["boxes"].as_array().expect("boxes array").len(), 0);
    }

    #[test]
    fn detector_boxes_rejects_a_length_mismatch() {
        let error = detector_boxes_impl(&[0.0; 31], 8, 4, 8, 4).unwrap_err();
        assert!(error.contains("expected 32 probability values"), "{error}");
    }

    #[test]
    fn propose_areas_returns_the_photographic_warning() {
        // A smooth gradient is not a flat graphic.
        let mut rgba = Vec::with_capacity(400 * 200 * 4);
        for y in 0..200u32 {
            for x in 0..400u32 {
                let r = (x * 255 / 399) as u8;
                let g = (y * 255 / 199) as u8;
                let b = ((x + y) * 255 / 599) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let json = propose_areas_impl(&rgba, 400, 200, "").expect("detection succeeds");
        let detection: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(detection["flat_graphic"], false);
        assert_eq!(
            detection["proposals"].as_array().expect("proposals").len(),
            0
        );
        let warnings = detection["warnings"].as_array().expect("warnings");
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0]
                .as_str()
                .expect("warning string")
                .contains("looks photographic")
        );
    }

    fn one_area(report: &str) -> serde_json::Value {
        let report: serde_json::Value = serde_json::from_str(report).expect("valid JSON");
        report["areas"][0].clone()
    }

    #[test]
    fn two_lines_in_one_area_are_named_and_never_confirmed() {
        // Two lines of five bars, 8 wide and 40 high, on black: white is 21:1
        // and #5a5a5a is 3.0:1.
        let rgba: Vec<u8> = (0..110)
            .flat_map(|y| (0..150).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let v = match y {
                    _ if !(10..140).contains(&x) || (x - 10) % 30 >= 8 => 0,
                    10..50 => 255,
                    60..100 => 0x5a,
                    _ => 0,
                };
                [v, v, v, 255]
            })
            .collect();
        for extra in ["", r#","estimated":true"#] {
            let request = format!(
                r##"{{"areas":[{{"x":4,"y":4,"width":142,"height":102,"colour":"#ffffff"{extra}}}]}}"##
            );
            let output = analyse_flat_impl(&rgba, 150, 110, &request).expect("analysis");
            let area = one_area(&output.report_json);
            assert_eq!(area["status"], "unverified");
            assert_eq!(area["reason"], "other_text_in_area");
            assert_eq!(
                area["message"],
                "This box seems to hold two lines in different colours. Draw one area for each line."
            );
        }
    }

    #[test]
    fn an_estimated_colour_is_not_trusted_for_a_pass() {
        // A 60x60 white block is too thick to be letters, so only a colour the
        // user gives can pass.
        let rgba = image(100, 100, [0, 0, 0], (20, 20, 60, 60), [255, 255, 255]);
        let check = |extra: &str| {
            let request = format!(
                r##"{{"areas":[{{"x":5,"y":5,"width":90,"height":90,"colour":"#ffffff"{extra}}}],"max_text_share":1}}"##
            );
            let output = analyse_flat_impl(&rgba, 100, 100, &request).expect("analysis");
            one_area(&output.report_json)
        };
        assert_eq!(check("")["status"], "pass");
        let estimated = check(r#","estimated":true"#);
        assert_eq!(estimated["status"], "unverified");
        assert_eq!(estimated["reason"], "text_not_separated");
    }

    #[test]
    fn answers_are_forgotten_when_the_image_changes() {
        let request = r##"{"areas":[{"x":0,"y":0,"width":40,"height":40,"colour":"#ffffff"}]}"##;
        let status = |background: u8| {
            let rgba = image(40, 40, [background; 3], (10, 10, 4, 20), [255, 255, 255]);
            let output = analyse_flat_impl(&rgba, 40, 40, request).expect("analysis");
            one_area(&output.report_json)["status"].clone()
        };
        // White on black is 21:1 and on #c8c8c8 1.67:1.
        assert_eq!(status(0), "pass");
        assert_eq!(status(200), "fail");
        assert_eq!(status(0), "pass");
    }

    /// Ten bars 4 px wide and 100 high on white, 8 px apart from (20, 20). Row i
    /// of the bars is grey 2i + 1, which is black to #c8c8c8.
    fn gradient_bars() -> Vec<u8> {
        (0..140usize)
            .flat_map(|y| (0..152usize).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let ink = (20..132).contains(&x) && (x - 20) % 12 < 4 && (20..120).contains(&y);
                let v = if ink { 2 * (y - 20) + 1 } else { 255 };
                [v as u8, v as u8, v as u8, 255]
            })
            .collect()
    }

    fn check_gradient(fields: &str) -> Result<serde_json::Value, String> {
        let request =
            format!(r#"{{"areas":[{{"x":20,"y":20,"width":112,"height":100,{fields}}}]}}"#);
        analyse_flat_impl(&gradient_bars(), 152, 140, &request)
            .map(|output| one_area(&output.report_json))
    }

    #[test]
    fn a_typed_gradient_is_measured_and_reported() {
        // Rows 59 (grey 119, 4.48:1) to 99 of 100 fail: 41%.
        let area = check_gradient(
            r##""gradient":{"from":"#000","to":"#c8c8c8","direction":"top_to_bottom"}"##,
        )
        .expect("analysis");
        assert_eq!(area["status"], "fail");
        assert!((area["failing_pct"].as_f64().expect("a number") - 41.0).abs() < 1e-9);
        assert_eq!(area["colour"], "#000000");
        assert_eq!(
            area["gradient"],
            serde_json::json!({
                "from": "#000000",
                "to": "#c8c8c8",
                "direction": "top_to_bottom",
                "seen_from": "#010101",
                "seen_to": "#c7c7c7",
                "tallest_letter_px": 100,
            })
        );
        assert!(area.get("text_colours").is_none());
    }

    #[test]
    fn a_typed_gradient_in_a_box_under_64_px_is_too_small() {
        let request = r##"{"areas":[{"x":20,"y":20,"width":112,"height":63,"gradient":{"from":"#000","to":"#c8c8c8","direction":"top_to_bottom"}}]}"##;
        let output = analyse_flat_impl(&gradient_bars(), 152, 140, request).expect("analysis");
        let area = one_area(&output.report_json);
        assert_eq!(area["status"], "unverified");
        assert_eq!(area["reason"], "gradient_text_too_small");
        assert_eq!(
            area["message"],
            "This text is too small to check against a gradient: letters must be at least 64 px tall in the image. Make it larger, or use one colour."
        );
        assert_eq!(area["background_pixel_count"], 0);
        assert_eq!(
            area["gradient"],
            serde_json::json!({"from": "#000000", "to": "#c8c8c8", "direction": "top_to_bottom"})
        );
    }

    #[test]
    fn a_gradient_the_wrong_way_round_has_a_reason_and_no_ends() {
        let area = check_gradient(
            r##""gradient":{"from":"#000","to":"#c8c8c8","direction":"bottom_to_top"}"##,
        )
        .expect("analysis");
        assert_eq!(area["status"], "unverified");
        assert_eq!(area["reason"], "gradient_reversed");
        assert_eq!(
            area["message"],
            "The gradient seems to run the other way. Swap the two colours, or change the direction."
        );
        assert_eq!(
            area["gradient"],
            serde_json::json!({"from": "#000000", "to": "#c8c8c8", "direction": "bottom_to_top"})
        );
        let flat = check_gradient(
            r##""gradient":{"from":"#00f","to":"#0cf","direction":"left_to_right"}"##,
        )
        .expect("analysis");
        assert_eq!(flat["reason"], "gradient_not_matched");
    }

    #[test]
    fn an_area_of_one_colour_reports_no_gradient() {
        let area = check_gradient(r##""colour":"#000000""##).expect("analysis");
        assert!(area.get("gradient").is_none());
    }

    #[test]
    fn an_area_has_one_colour_or_one_gradient() {
        let gradient = r##""gradient":{"from":"#000","to":"#c8c8c8","direction":"top_to_bottom"}"##;
        for (fields, message) in [
            (
                format!(r##"{gradient},"colour":"#000""##),
                "either a colour or a gradient",
            ),
            (
                r#""outlined":true"#.to_string(),
                "either a colour or a gradient",
            ),
            (
                format!(r#"{gradient},"estimated":true"#),
                "cannot be estimated",
            ),
            (
                gradient.replace("top_to_bottom", "down"),
                "unknown gradient direction \"down\"; use one of top_to_bottom, left_to_right, bottom_to_top, right_to_left",
            ),
            (gradient.replace("#000", "#00"), "hex"),
            (gradient.replace("#c8c8c8", "red"), "hex"),
            (
                gradient.replace(r##""to":"#c8c8c8","##, ""),
                "missing field `to`",
            ),
        ] {
            let error = check_gradient(&fields).expect_err(&fields);
            assert!(error.contains(message), "{fields}: {error}");
        }
    }

    /// A 20x20 black image with a white bar 4 wide and 12 tall at (8, 4).
    fn upright_bar_image() -> Vec<u8> {
        image(20, 20, [0, 0, 0], (8, 4, 4, 12), [255, 255, 255])
    }

    #[test]
    fn a_missing_angle_and_angle_zero_give_the_same_bytes() {
        let rgba = upright_bar_image();
        let area = r##""x":2,"y":7,"width":16,"height":6,"colour":"#ffffff""##;
        let without = analyse_flat_impl(&rgba, 20, 20, &format!(r#"{{"areas":[{{{area}}}]}}"#))
            .expect("analysis succeeds");
        let with = analyse_flat_impl(
            &rgba,
            20,
            20,
            &format!(r#"{{"areas":[{{{area},"angle":0}}]}}"#),
        )
        .expect("analysis succeeds");
        assert_eq!(without.report_json, with.report_json);
        assert_eq!(without.heatmap_rgba, with.heatmap_rgba);
        assert!(!with.report_json.contains("angle"), "{}", with.report_json);
    }

    #[test]
    fn a_quarter_turned_area_is_measured_where_it_lies() {
        // The 16x10 box centred on (10, 10) turned 90 degrees covers columns
        // 5..=14 and rows 2..=17: 160 pixels. The white bar (columns 8..=11,
        // rows 4..=15) is the 48 text pixels, a share of 0.3. With edge radius 1
        // the black pixels in columns 7..=12, rows 3..=16 are edges
        // (84 - 48 = 36), which leaves 160 - 48 - 36 = 76 as background. White
        // on black is 21:1.
        let rgba = upright_bar_image();
        let json = r##"{"areas":[{"x":2,"y":5,"width":16,"height":10,"colour":"#ffffff","angle":90}],"edge_radius":1}"##;
        let output = analyse_flat_impl(&rgba, 20, 20, json).expect("analysis succeeds");
        let report: serde_json::Value =
            serde_json::from_str(&output.report_json).expect("valid JSON");
        let area = &report["areas"][0];
        assert_eq!(area["area"]["x"], 2);
        assert_eq!(area["area"]["y"], 5);
        assert_eq!(area["area"]["width"], 16);
        assert_eq!(area["area"]["height"], 10);
        assert_eq!(area["area"]["angle"], 90.0);
        assert_eq!(area["text_pixel_count"], 48);
        assert_eq!(area["background_pixel_count"], 76);
        assert_eq!(area["status"], "pass");
        assert_eq!(area["worst_ratio"], 21.0);
    }

    #[test]
    fn an_angle_must_be_a_number_of_degrees() {
        for angle in ["null", r#""30""#] {
            let error = parse_request(
                &one_area_request("")
                    .replace(r#""colour""#, &format!(r#""angle":{angle},"colour""#)),
            )
            .unwrap_err();
            assert!(error.contains("invalid type"), "{angle}: {error}");
        }
        let rgba = upright_bar_image();
        let json =
            r##"{"areas":[{"x":2,"y":7,"width":16,"height":6,"colour":"#ffffff","angle":200}]}"##;
        let error = analyse_flat_impl(&rgba, 20, 20, json).unwrap_err();
        assert!(error.contains("an angle of 200"), "{error}");
        assert!(error.contains("from -180 to 180"), "{error}");
    }

    #[test]
    fn estimate_area_colour_matches_the_positional_export_at_angle_zero() {
        let rgba = glyph_row_image();
        let positional =
            estimate_text_colour_impl(&rgba, 40, 40, 10, 10, 16, 12).expect("valid estimate");
        for json in [
            r#"{"x":10,"y":10,"width":16,"height":12}"#,
            r#"{"x":10,"y":10,"width":16,"height":12,"angle":0}"#,
        ] {
            let by_area = estimate_area_colour_impl(&rgba, 40, 40, json).expect("valid estimate");
            assert_eq!(by_area, positional, "{json}");
        }
    }

    #[test]
    fn estimate_area_colour_rejects_bad_requests() {
        let rgba = glyph_row_image();
        let error = estimate_area_colour_impl(
            &rgba,
            40,
            40,
            r#"{"x":10,"y":10,"width":16,"height":12,"nope":1}"#,
        )
        .unwrap_err();
        assert!(error.contains("unknown field"), "{error}");
        let error = estimate_area_colour_impl(
            &rgba,
            40,
            40,
            r#"{"x":10,"y":10,"width":16,"height":12,"angle":-181}"#,
        )
        .unwrap_err();
        assert!(error.contains("from -180 to 180"), "{error}");
    }

    #[test]
    fn area_box_names_an_angle_only_when_turned() {
        let mut area = AreaBox {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
            angle: 0.0,
        };
        let upright = r#"{"x":1,"y":2,"width":3,"height":4}"#;
        assert_eq!(serde_json::to_string(&area).expect("serialises"), upright);
        area.angle = -0.0;
        assert_eq!(serde_json::to_string(&area).expect("serialises"), upright);
        area.angle = 30.0;
        assert_eq!(
            serde_json::to_string(&area).expect("serialises"),
            r#"{"x":1,"y":2,"width":3,"height":4,"angle":30.0}"#
        );
        area.angle = -90.0;
        assert_eq!(
            serde_json::to_string(&area).expect("serialises"),
            r#"{"x":1,"y":2,"width":3,"height":4,"angle":-90.0}"#
        );
    }
}
