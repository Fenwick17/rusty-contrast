//! Parsing of flattened-mode `--area x,y,w,h,colour[,angle]` arguments, where
//! the colour may be a gradient.
//!
//! Kept in its own module with no clap dependency so the visual-check example
//! can share it via a path import.

use contrasty_core::{FlatArea, Gradient, GradientDirection, Rgb8};

/// Parse `x,y,w,h,colour` or `x,y,w,h,colour,angle` into a flattened-mode
/// area.
///
/// The colour is 3 or 6 hex digits, with or without a leading '#'. In its place
/// a gradient may be given as `from:to:down`, or `up`, `right` or `left`. The
/// optional angle is in degrees, clockwise about the box centre, from -180 to
/// 180; -180 is the same turn as 180 and is read as 180. A missing angle is 0.
///
/// # Errors
///
/// Returns a human-readable message if a coordinate is not a `u32`, the width
/// or height is zero, the colour is not valid hex, or the angle is not a
/// number of degrees from -180 to 180.
pub fn parse_area(value: &str) -> Result<FlatArea, String> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if !(5..=6).contains(&parts.len()) {
        return Err(format!(
            "expected x,y,w,h,colour with 5 comma-separated parts, \
             or x,y,w,h,colour,angle with 6, got {value:?}"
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
    let angle = parts.get(5).map_or(Ok(0.0), |text| parse_angle(text))?;
    let at = |colour| FlatArea::new(x, y, width, height, colour).with_angle(angle);
    if parts[4].contains(':') {
        let gradient = parse_gradient(parts[4])?;
        return Ok(at(gradient.from).with_gradient(gradient));
    }
    Ok(at(parse_colour(parts[4])?))
}

fn parse_colour(value: &str) -> Result<Rgb8, String> {
    Rgb8::from_hex(value).map_err(|error| error.to_string())
}

fn parse_gradient(value: &str) -> Result<Gradient, String> {
    let wrong = || format!("a gradient must be from:to:down, or up, right or left, got {value:?}");
    let parts: Vec<&str> = value.split(':').map(str::trim).collect();
    let &[from, to, direction] = parts.as_slice() else {
        return Err(wrong());
    };
    let direction = match direction {
        "down" => GradientDirection::TopToBottom,
        "up" => GradientDirection::BottomToTop,
        "right" => GradientDirection::LeftToRight,
        "left" => GradientDirection::RightToLeft,
        _ => return Err(wrong()),
    };
    Ok(Gradient {
        from: parse_colour(from)?,
        to: parse_colour(to)?,
        direction,
    })
}

fn parse_angle(value: &str) -> Result<f64, String> {
    match value.parse::<f64>() {
        Ok(degrees) if (-180.0..=180.0).contains(&degrees) => {
            Ok(if degrees == -180.0 { 180.0 } else { degrees })
        }
        _ => Err(format!(
            "angle must be a number of degrees from -180 to 180, got {value:?}"
        )),
    }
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
    fn parses_a_gradient_in_place_of_a_colour() {
        for (name, direction) in [
            ("down", GradientDirection::TopToBottom),
            ("up", GradientDirection::BottomToTop),
            ("right", GradientDirection::LeftToRight),
            ("left", GradientDirection::RightToLeft),
        ] {
            let area = parse_area(&format!("10,20,30,40,#fff:ffcc00:{name},30")).expect("valid");
            let white = Rgb8::new(255, 255, 255);
            let gradient = Gradient {
                from: white,
                to: Rgb8::new(255, 204, 0),
                direction,
            };
            let expected = FlatArea::new(10, 20, 30, 40, white)
                .with_gradient(gradient)
                .with_angle(30.0);
            assert_eq!(area, expected);
        }
    }

    #[test]
    fn rejects_a_gradient_without_two_colours_and_a_direction() {
        for gradient in ["#fff:#000", "#fff:#000:across", "#fff:#000:down:up", ":"] {
            let error = parse_area(&format!("0,0,1,1,{gradient}")).unwrap_err();
            assert!(error.contains("from:to:down"), "{gradient}: {error}");
        }
        let error = parse_area("0,0,1,1,#fff:#ggg:down").unwrap_err();
        assert!(error.contains("hex"), "{error}");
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
    fn a_missing_angle_is_upright() {
        let area = parse_area("10,20,30,40,#fff").expect("valid area");
        assert_eq!(area.angle, 0.0);
    }

    #[test]
    fn an_angle_of_zero_is_the_same_area_as_none() {
        let with = parse_area("10,20,30,40,#fff,0").expect("valid area");
        assert_eq!(with, parse_area("10,20,30,40,#fff").expect("valid area"));
    }

    #[test]
    fn reads_the_sixth_field_as_degrees() {
        for (text, degrees) in [("30", 30.0), (" -45.5 ", -45.5), ("180", 180.0)] {
            let area = parse_area(&format!("10,20,30,40,#12ab00,{text}")).expect("valid area");
            assert_eq!(
                area,
                FlatArea::new(10, 20, 30, 40, Rgb8::new(0x12, 0xab, 0x00)).with_angle(degrees),
                "{text}"
            );
        }
    }

    #[test]
    fn minus_180_is_read_as_180() {
        let area = parse_area("10,20,30,40,#fff,-180").expect("valid area");
        assert_eq!(area.angle, 180.0);
    }

    #[test]
    fn rejects_an_angle_that_is_not_a_number() {
        for text in ["abc", "", "30deg"] {
            let error = parse_area(&format!("0,0,1,1,#fff,{text}")).unwrap_err();
            assert_eq!(
                error,
                format!("angle must be a number of degrees from -180 to 180, got {text:?}")
            );
        }
    }

    #[test]
    fn rejects_an_angle_out_of_range() {
        for text in ["-180.5", "181", "inf", "NaN"] {
            let error = parse_area(&format!("0,0,1,1,#fff,{text}")).unwrap_err();
            assert_eq!(
                error,
                format!("angle must be a number of degrees from -180 to 180, got {text:?}")
            );
        }
    }

    #[test]
    fn rejects_seven_parts() {
        let error = parse_area("0,0,1,1,#fff,30,1").unwrap_err();
        assert!(error.contains("5 comma-separated parts"), "{error}");
    }

    #[test]
    fn rejects_non_numeric_coordinates() {
        let error = parse_area("a,0,1,1,#fff").unwrap_err();
        assert!(error.contains("x must be"), "{error}");
    }
}
