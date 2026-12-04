//! WASM bindings for `framecheck-core`.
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

use framecheck_core::{
    FlatArea, FlatConfig, Frame, Rgb8, analyse_flat as core_analyse_flat, build_flat_report,
    dominant_colours as core_dominant_colours, hex_colour,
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
    colour: String,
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
    let result = core_analyse_flat(&frame, &request.areas, &request.config)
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
    Frame::new(width, height, rgba, 0.0).map_err(|error| error.to_string())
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
            Ok(FlatArea::new(
                area.x,
                area.y,
                area.width,
                area.height,
                Rgb8::from_hex(&area.colour).map_err(|error| error.to_string())?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;

    Ok(ParsedRequest {
        areas,
        config,
        max_regions,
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
    fn no_text_pixels_is_reported() {
        let rgba = image(10, 10, [0, 0, 0], (4, 4, 2, 2), [255, 255, 255]);
        let json = r##"{"areas":[{"x":0,"y":0,"width":10,"height":10,"colour":"#ff0000"}]}"##;
        let error = analyse_flat_impl(&rgba, 10, 10, json).unwrap_err();
        assert!(error.contains("no pixels in area 1"), "{error}");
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
}
