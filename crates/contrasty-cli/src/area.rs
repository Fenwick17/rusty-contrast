//! Parsing of flattened-mode `--area x,y,w,h,colour` arguments.
//!
//! Kept in its own module with no clap dependency so the visual-check example
//! can share it via a path import.

use framecheck_core::{FlatArea, Rgb8};

/// Parse `x,y,w,h,colour` into a flattened-mode area.
///
/// The colour is 3 or 6 hex digits, with or without a leading '#'.
///
/// # Errors
///
/// Returns a human-readable message if a coordinate is not a `u32`, the width
/// or height is zero, or the colour is not valid hex.
pub fn parse_area(value: &str) -> Result<FlatArea, String> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 5 {
        return Err(format!(
            "expected x,y,w,h,colour with 5 comma-separated parts, got {value:?}"
        ));
    }
    let x = parse_u32(parts[0], "x")?;
    let y = parse_u32(parts[1], "y")?;
    let width = parse_u32(parts[2], "w")?;
    let height = parse_u32(parts[3], "h")?;
    if width == 0 || height == 0 {
        return Err(format!(
            "w and h must be positive, got {width}x{height} in {value:?}"
        ));
    }
    let colour = Rgb8::from_hex(parts[4]).map_err(|error| error.to_string())?;
    Ok(FlatArea::new(x, y, width, height, colour))
}

fn parse_u32(value: &str, name: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("{name} must be a non-negative integer, got {value:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_six_digit_hex_with_hash() {
        let area = parse_area("10,20,30,40,#12ab00").expect("valid area");
        assert_eq!(
            area,
            FlatArea::new(10, 20, 30, 40, Rgb8::new(0x12, 0xab, 0x00))
        );
    }

    #[test]
    fn rejects_wrong_part_count() {
        let error = parse_area("1,2,3,#fff").unwrap_err();
        assert!(error.contains("5 comma-separated parts"), "{error}");
    }

    #[test]
    fn rejects_zero_size() {
        let error = parse_area("0,0,0,5,#fff").unwrap_err();
        assert!(error.contains("must be positive"), "{error}");
    }

    #[test]
    fn propagates_a_bad_hex_colour() {
        let error = parse_area("0,0,1,1,#ggg").unwrap_err();
        assert!(error.contains("hex"), "{error}");
    }

    #[test]
    fn rejects_non_numeric_coordinates() {
        let error = parse_area("a,0,1,1,#fff").unwrap_err();
        assert!(error.contains("x must be"), "{error}");
    }
}
