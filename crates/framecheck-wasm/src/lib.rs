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
    render_flat_heatmap as core_render_flat_heatmap,
};
use serde::Deserialize;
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

/// The RGBA heatmap buffer and its dimensions.
struct HeatmapData {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

/// Analyse a flattened image and return the report JSON.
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
) -> Result<String, JsError> {
    analyse_flat_impl(rgba, width, height, request_json).map_err(|message| JsError::new(&message))
}

/// Render the heatmap for a flattened image.
///
/// The returned [`Heatmap`] carries the RGBA bytes and the image dimensions.
/// The bytes are identical to the PNG pixels the CLI writes for the same image
/// and options.
///
/// # Errors
///
/// Returns an error if the request JSON is invalid, the pixel buffer length does
/// not match the dimensions, or the core analysis rejects the areas.
#[wasm_bindgen]
pub fn render_flat_heatmap(
    rgba: &[u8],
    width: u32,
    height: u32,
    request_json: &str,
) -> Result<Heatmap, JsError> {
    heatmap_impl(rgba, width, height, request_json)
        .map(|data| Heatmap {
            rgba: data.rgba,
            width: data.width,
            height: data.height,
        })
        .map_err(|message| JsError::new(&message))
}

/// An RGBA heatmap buffer with its dimensions.
#[wasm_bindgen]
pub struct Heatmap {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

#[wasm_bindgen]
impl Heatmap {
    /// The RGBA8 pixels, row-major, top-left origin.
    #[wasm_bindgen(getter)]
    pub fn rgba(&self) -> Vec<u8> {
        self.rgba.clone()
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

fn analyse_flat_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    request_json: &str,
) -> Result<String, String> {
    let request = parse_request(request_json)?;
    let frame = make_frame(rgba, width, height)?;
    let result = core_analyse_flat(&frame, &request.areas, &request.config)
        .map_err(|error| error.to_string())?;
    let report = build_flat_report(&result, &request.config, request.max_regions);
    serde_json::to_string(&report).map_err(|error| format!("could not serialise report: {error}"))
}

fn heatmap_impl(
    rgba: &[u8],
    width: u32,
    height: u32,
    request_json: &str,
) -> Result<HeatmapData, String> {
    let request = parse_request(request_json)?;
    let frame = make_frame(rgba, width, height)?;
    let result = core_analyse_flat(&frame, &request.areas, &request.config)
        .map_err(|error| error.to_string())?;
    let rgba =
        core_render_flat_heatmap(&frame, &result.band_map).map_err(|error| error.to_string())?;
    Ok(HeatmapData {
        rgba,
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

fn parse_request(json: &str) -> Result<ParsedRequest, String> {
    let request: FlatRequest =
        serde_json::from_str(json).map_err(|error| format!("invalid request JSON: {error}"))?;
    if request.areas.is_empty() {
        return Err("request must contain at least one area".to_string());
    }

    let mut config = FlatConfig::default();
    if let Some(threshold) = request.threshold {
        if !(1.0..=21.0).contains(&threshold) {
            return Err(format!(
                "threshold must be between 1 and 21, got {threshold}"
            ));
        }
        config.threshold = threshold;
    }
    if let Some(max_failing_pct) = request.max_failing_pct {
        if !(0.0..=100.0).contains(&max_failing_pct) {
            return Err(format!(
                "max_failing_pct must be between 0 and 100, got {max_failing_pct}"
            ));
        }
        config.max_failing_pct = max_failing_pct;
    }
    if let Some(max_text_share) = request.max_text_share {
        if !(0.0..=1.0).contains(&max_text_share) {
            return Err(format!(
                "max_text_share must be between 0 and 1, got {max_text_share}"
            ));
        }
        config.max_text_share = max_text_share;
    }
    if let Some(region_gap) = request.region_gap {
        if region_gap == 0 {
            return Err("region_gap must be a positive integer".to_string());
        }
        config.region_gap = region_gap;
    }
    if let Some(text_tolerance) = request.text_tolerance {
        config.text_tolerance = text_tolerance;
    }
    if let Some(edge_radius) = request.edge_radius {
        config.edge_radius = edge_radius;
    }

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
                parse_hex_colour(&area.colour)?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;

    Ok(ParsedRequest {
        areas,
        config,
        max_regions,
    })
}

fn parse_hex_colour(value: &str) -> Result<Rgb8, String> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    let digit = |index: usize| -> Result<u8, String> {
        hex.as_bytes()
            .get(index)
            .and_then(|byte| (*byte as char).to_digit(16))
            .map(|digit| digit as u8)
            .ok_or_else(|| format!("colour must be 3 or 6 hex digits, got {value:?}"))
    };
    match hex.len() {
        3 => {
            let r = digit(0)?;
            let g = digit(1)?;
            let b = digit(2)?;
            Ok(Rgb8::new(r * 17, g * 17, b * 17))
        }
        6 => {
            let mut channels = [0u8; 3];
            for (channel, slot) in channels.iter_mut().enumerate() {
                let high = digit(channel * 2)?;
                let low = digit(channel * 2 + 1)?;
                *slot = high * 16 + low;
            }
            Ok(Rgb8::new(channels[0], channels[1], channels[2]))
        }
        _ => Err(format!("colour must be 3 or 6 hex digits, got {value:?}")),
    }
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
    fn threshold_out_of_range_is_rejected() {
        for value in ["0.5", "21.5"] {
            let json = one_area_request(&format!(r#","threshold":{value}"#));
            let error = parse_request(&json).unwrap_err();
            assert!(
                error.contains("threshold must be between 1 and 21"),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn max_failing_pct_out_of_range_is_rejected() {
        for value in ["-1.0", "101.0"] {
            let json = one_area_request(&format!(r#","max_failing_pct":{value}"#));
            let error = parse_request(&json).unwrap_err();
            assert!(
                error.contains("max_failing_pct must be between 0 and 100"),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn max_text_share_out_of_range_is_rejected() {
        for value in ["-0.1", "1.1"] {
            let json = one_area_request(&format!(r#","max_text_share":{value}"#));
            let error = parse_request(&json).unwrap_err();
            assert!(
                error.contains("max_text_share must be between 0 and 1"),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn zero_region_gap_is_rejected() {
        let error = parse_request(&one_area_request(r#","region_gap":0"#)).unwrap_err();
        assert!(
            error.contains("region_gap must be a positive integer"),
            "{error}"
        );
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
        let report: serde_json::Value = serde_json::from_str(&output).expect("valid JSON");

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
        let report: serde_json::Value = serde_json::from_str(&output).expect("valid JSON");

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
        let heatmap = heatmap_impl(&rgba, 10, 10, &json).expect("heatmap succeeds");

        assert_eq!(heatmap.width, 10);
        assert_eq!(heatmap.height, 10);
        assert_eq!(heatmap.rgba, rgba);
    }

    #[test]
    fn heatmap_tints_failing_background_pixels() {
        let rgba = image(10, 10, [0x77, 0x77, 0x77], (4, 4, 2, 2), [255, 255, 255]);
        let json = one_area_request(r#","edge_radius":1"#);
        let heatmap = heatmap_impl(&rgba, 10, 10, &json).expect("heatmap succeeds");

        assert_eq!(heatmap.rgba.len(), 10 * 10 * 4);
        // #777777 tinted toward red at 0.65: r = 207, g = b = 42.
        assert_eq!(&heatmap.rgba[0..4], &[207, 42, 42, 255]);
    }
}
