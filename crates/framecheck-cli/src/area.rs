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
    let colour = parse_hex(parts[4])?;
    Ok(FlatArea::new(x, y, width, height, colour))
}

fn parse_u32(value: &str, name: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("{name} must be a non-negative integer, got {value:?}"))
}

fn parse_hex(value: &str) -> Result<Rgb8, String> {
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

    #[test]
    fn parses_six_digit_hex_with_hash() {
        let area = parse_area("10,20,30,40,#12ab00").expect("valid area");
        assert_eq!(
            area,
            FlatArea::new(10, 20, 30, 40, Rgb8::new(0x12, 0xab, 0x00))
        );
    }

    #[test]
    fn parses_six_digit_hex_without_hash() {
        let area = parse_area("0,0,1,1,ffffff").expect("valid area");
        assert_eq!(area.colour, Rgb8::WHITE);
    }

    #[test]
    fn parses_three_digit_hex_by_doubling_digits() {
        // #f0a expands to #ff00aa.
        let area = parse_area("0,0,1,1,#f0a").expect("valid area");
        assert_eq!(area.colour, Rgb8::new(0xff, 0x00, 0xaa));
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
    fn rejects_bad_hex() {
        for value in ["0,0,1,1,#ggg", "0,0,1,1,#ffff", "0,0,1,1,#", "0,0,1,1,"] {
            let error = parse_area(value).unwrap_err();
            assert!(error.contains("hex"), "{value}: {error}");
        }
    }

    #[test]
    fn rejects_non_numeric_coordinates() {
        let error = parse_area("a,0,1,1,#fff").unwrap_err();
        assert!(error.contains("x must be"), "{error}");
    }
}
