//! Reads HEIC photos into raw RGBA8 pixels for the page.
//!
//! Only Safari can open a HEIC file by itself. This is a module of its own, so
//! that only a visitor who chooses a HEIC photo downloads it.

use heic_rs::{DecodeOptions, Error, PixelLayout};
use wasm_bindgen::prelude::*;

/// The largest photo that is read. A 48 megapixel phone photo fits well within
/// it, and the browser needs several times this many bytes to hold the result.
const MAX_PIXELS: u64 = 100_000_000;

/// A decoded photo, turned the way it is meant to be seen.
#[wasm_bindgen]
#[derive(Debug)]
pub struct HeicImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

#[wasm_bindgen]
impl HeicImage {
    /// Width in pixels.
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Move the RGBA8 pixels out. A second call returns no pixels.
    pub fn take_rgba(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rgba)
    }
}

/// Decode the main photo of a HEIC file.
///
/// The colours are the ones stored in the file. A colour profile is not
/// applied, as for the other formats.
#[wasm_bindgen]
pub fn decode_heic(bytes: &[u8]) -> Result<HeicImage, JsError> {
    decode(bytes, MAX_PIXELS).map_err(|message| JsError::new(&message))
}

fn decode(bytes: &[u8], max_pixels: u64) -> Result<HeicImage, String> {
    let options = DecodeOptions::default()
        .with_layout(PixelLayout::Rgba8)
        .with_max_pixels(Some(max_pixels));
    let image = heic_rs::decode(bytes, &options).map_err(|error| match error {
        Error::PixelLimit { .. } => format!(
            "the photo is larger than {} megapixels",
            max_pixels / 1_000_000
        ),
        other => other.to_string(),
    })?;
    Ok(HeicImage {
        width: image.width,
        height: image.height,
        rgba: image.data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Both files were made by libheif from `flat_parity_split_400x200.png`, whose
    // left half is #1e3a5f and right half #b0b7c7. See the README beside them.
    const LOSSLESS: &[u8] =
        include_bytes!("../../../tests/fixtures/formats/flat_parity_split_lossless.heic");
    const TURNED: &[u8] =
        include_bytes!("../../../tests/fixtures/formats/flat_parity_split_turned.heic");
    const NAVY: [u8; 4] = [0x1e, 0x3a, 0x5f, 0xff];
    const PALE: [u8; 4] = [0xb0, 0xb7, 0xc7, 0xff];

    fn pixel(image: &HeicImage, x: usize, y: usize) -> &[u8] {
        let start = (y * image.width as usize + x) * 4;
        &image.rgba[start..start + 4]
    }

    #[test]
    fn a_lossless_photo_keeps_its_exact_colours() {
        let mut image = decode(LOSSLESS, MAX_PIXELS).unwrap();
        assert_eq!((image.width(), image.height()), (400, 200));
        assert_eq!(pixel(&image, 5, 5), NAVY);
        assert_eq!(pixel(&image, 394, 5), PALE);
        assert_eq!(image.take_rgba().len(), 400 * 200 * 4);
        assert!(image.take_rgba().is_empty());
    }

    #[test]
    fn a_turned_photo_comes_out_the_right_way_up() {
        // A quarter turn clockwise puts the left half at the top.
        let image = decode(TURNED, MAX_PIXELS).unwrap();
        assert_eq!((image.width(), image.height()), (200, 400));
        assert_eq!(pixel(&image, 194, 5), NAVY);
        assert_eq!(pixel(&image, 194, 394), PALE);
    }

    #[test]
    fn a_photo_over_the_limit_is_refused_with_the_limit() {
        // The photo has 80,000 pixels.
        assert!(decode(LOSSLESS, 80_000).is_ok());
        assert_eq!(
            decode(LOSSLESS, 79_999).unwrap_err(),
            "the photo is larger than 0 megapixels"
        );
    }

    #[test]
    fn a_broken_file_is_an_error() {
        assert!(decode(&LOSSLESS[..LOSSLESS.len() / 2], MAX_PIXELS).is_err());
        assert!(decode(b"not a photo", MAX_PIXELS).is_err());
    }
}
