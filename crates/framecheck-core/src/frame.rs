//! The decoded frame handed to analysers.
//!
//! A [`Frame`] borrows its pixel buffer so video decoding can reuse one
//! allocation across frames. It carries a timestamp because flash detection is
//! defined in flashes per second and cannot work from a frame index alone.

use crate::color::Rgba8;

/// A single decoded frame of RGBA8 pixels.
///
/// `rgba` is row-major, top-left origin, four bytes per pixel. The buffer must
/// be exactly `width * height * 4` bytes; [`Frame::new`] enforces this.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    width: u32,
    height: u32,
    rgba: &'a [u8],
    timestamp: f64,
}

/// Why a [`Frame`] could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FrameError {
    /// Width or height is zero.
    #[error("frame width and height must be non-zero")]
    Empty,
    /// `width * height * 4` does not fit in `usize`.
    #[error("frame dimensions overflow the address space")]
    TooLarge,
    /// The pixel buffer is the wrong length.
    #[error("expected {expected} RGBA bytes, got {actual}")]
    BufferSize { expected: usize, actual: usize },
}

impl<'a> Frame<'a> {
    /// Build a frame, validating the buffer length.
    ///
    /// `timestamp` is in seconds; use `0.0` for still images.
    ///
    /// # Errors
    ///
    /// Returns [`FrameError::Empty`] if either dimension is zero,
    /// [`FrameError::TooLarge`] if the dimensions overflow `usize`, or
    /// [`FrameError::BufferSize`] if `rgba` is not exactly `width * height * 4`
    /// bytes.
    pub fn new(
        width: u32,
        height: u32,
        rgba: &'a [u8],
        timestamp: f64,
    ) -> Result<Self, FrameError> {
        if width == 0 || height == 0 {
            return Err(FrameError::Empty);
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(FrameError::TooLarge)?;
        if rgba.len() != expected {
            return Err(FrameError::BufferSize {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba,
            timestamp,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Timestamp in seconds. `0.0` for still images.
    pub fn timestamp(&self) -> f64 {
        self.timestamp
    }

    /// The raw RGBA8 buffer.
    pub fn rgba(&self) -> &'a [u8] {
        self.rgba
    }

    /// The pixel at `(x, y)`, or `None` if it is outside the frame.
    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgba8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let p = &self.rgba[index..index + 4];
        Some(Rgba8::new(p[0], p[1], p[2], p[3]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_and_reads_pixels() {
        // 2x1 frame: red then blue.
        let buffer = [255, 0, 0, 255, 0, 0, 255, 255];
        let frame = Frame::new(2, 1, &buffer, 1.5).expect("valid frame");

        assert_eq!(frame.width(), 2);
        assert_eq!(frame.height(), 1);
        assert_eq!(frame.timestamp(), 1.5);
        assert_eq!(frame.pixel(0, 0), Some(Rgba8::new(255, 0, 0, 255)));
        assert_eq!(frame.pixel(1, 0), Some(Rgba8::new(0, 0, 255, 255)));
    }

    #[test]
    fn pixel_indexes_a_non_square_frame() {
        // 3x2 frame; each pixel has a unique red channel value.
        let mut buffer = Vec::new();
        for value in 1u8..=6 {
            buffer.extend_from_slice(&[value, 0, 0, 255]);
        }
        let frame = Frame::new(3, 2, &buffer, 0.0).expect("valid frame");

        // Row-major: (x, y) -> value = y * 3 + x + 1.
        for y in 0..2 {
            for x in 0..3 {
                let expected = (y * 3 + x + 1) as u8;
                assert_eq!(
                    frame.pixel(x, y),
                    Some(Rgba8::new(expected, 0, 0, 255)),
                    "pixel ({x},{y})"
                );
            }
        }

        // Coordinates with both x and y non-zero, spelled out explicitly.
        assert_eq!(frame.pixel(0, 1), Some(Rgba8::new(4, 0, 0, 255)));
        assert_eq!(frame.pixel(1, 1), Some(Rgba8::new(5, 0, 0, 255)));
        assert_eq!(frame.pixel(2, 1), Some(Rgba8::new(6, 0, 0, 255)));
    }

    #[test]
    fn rejects_wrong_buffer_size() {
        let buffer = [0u8; 7];
        assert_eq!(
            Frame::new(2, 1, &buffer, 0.0).unwrap_err(),
            FrameError::BufferSize {
                expected: 8,
                actual: 7
            }
        );
    }

    #[test]
    fn rejects_zero_dimensions() {
        assert_eq!(Frame::new(0, 1, &[], 0.0).unwrap_err(), FrameError::Empty);
        assert_eq!(Frame::new(1, 0, &[], 0.0).unwrap_err(), FrameError::Empty);
    }

    #[test]
    fn out_of_bounds_pixel_is_none() {
        let buffer = [0u8; 4];
        let frame = Frame::new(1, 1, &buffer, 0.0).expect("valid frame");
        assert_eq!(frame.pixel(1, 0), None);
        assert_eq!(frame.pixel(0, 1), None);
    }
}
