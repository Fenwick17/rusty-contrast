//! Deterministic fixture definitions shared by the generator example and the
//! drift test.
//!
//! There is no randomness and no clock input. The same [`generate`] function is
//! used to write the committed PNGs and to check that they have not drifted.

use image::{
    DynamicImage, GrayAlphaImage, GrayImage, ImageBuffer, Luma, LumaA, Rgb, RgbImage, Rgba,
    RgbaImage,
};

/// One generated fixture: a decoded image, an RGB image encoded as JPEG at a
/// fixed quality, or raw bytes (for the corrupt PNG case).
pub enum FixtureContent {
    Image(DynamicImage),
    Jpeg { image: RgbImage, quality: u8 },
    Raw(Vec<u8>),
}

/// A named fixture produced by the generator.
pub struct Fixture {
    pub name: &'static str,
    pub content: FixtureContent,
}

/// Generate every fixture in memory.
#[must_use]
pub fn generate() -> Vec<Fixture> {
    vec![
        image_fixture(
            "solid_white_400x200.png",
            solid_rgba(400, 200, [255, 255, 255, 255]),
        ),
        image_fixture(
            "solid_black_400x200.png",
            solid_rgba(400, 200, [0, 0, 0, 255]),
        ),
        image_fixture(
            "rect_black_400x200.png",
            rect_rgba(400, 200, (50, 75, 100, 50), [0, 0, 0], 255),
        ),
        image_fixture(
            "rect_767676_400x200.png",
            rect_rgba(400, 200, (50, 75, 100, 50), [0x76, 0x76, 0x76], 255),
        ),
        image_fixture(
            "rect_777777_400x200.png",
            rect_rgba(400, 200, (50, 75, 100, 50), [0x77, 0x77, 0x77], 255),
        ),
        image_fixture(
            "rect_999999_400x200.png",
            rect_rgba(400, 200, (50, 75, 100, 50), [0x99, 0x99, 0x99], 255),
        ),
        image_fixture(
            "rect_050505_400x200.png",
            rect_rgba(400, 200, (50, 75, 100, 50), [0x05, 0x05, 0x05], 255),
        ),
        image_fixture("bands_400x200.png", bands_text()),
        image_fixture("glyph_400x200.png", glyph(400, 200, (180, 80, 40, 40))),
        image_fixture("small_glyph_400x200.png", glyph(400, 200, (198, 98, 4, 4))),
        image_fixture(
            "translucent_50_400x200.png",
            solid_rgba(400, 200, [0, 0, 0, 128]),
        ),
        image_fixture(
            "translucent_80_400x200.png",
            solid_rgba(400, 200, [0, 0, 0, 204]),
        ),
        image_fixture("gradient_800x300.png", gradient16(800, 300)),
        image_fixture("gradient_text_800x300.png", gradient_text()),
        image_fixture(
            "two_blocks_400x200.png",
            two_blocks(&[
                (50, 50, 100, 50, [0x77, 0x77, 0x77]),
                (250, 50, 100, 50, [0, 0, 0]),
            ]),
        ),
        image_fixture(
            "two_failing_separate_400x200.png",
            two_blocks(&[
                (50, 50, 100, 50, [0x77, 0x77, 0x77]),
                (250, 50, 100, 50, [0x99, 0x99, 0x99]),
            ]),
        ),
        image_fixture(
            "two_failing_close_400x200.png",
            two_blocks(&[
                (50, 50, 100, 50, [0x77, 0x77, 0x77]),
                (155, 50, 100, 50, [0x99, 0x99, 0x99]),
            ]),
        ),
        image_fixture(
            "non_square_400x250.png",
            solid_rgba(400, 250, [255, 255, 255, 255]),
        ),
        image_fixture(
            "non_square_text_400x250.png",
            rect_rgba(400, 250, (300, 180, 60, 40), [0x77, 0x77, 0x77], 255),
        ),
        image_fixture(
            "gray8_400x200.png",
            GrayImage::from_pixel(400, 200, Luma([255])),
        ),
        image_fixture(
            "rgb_400x200.png",
            RgbImage::from_pixel(400, 200, Rgb([255, 255, 255])),
        ),
        image_fixture(
            "gray16_400x200.png",
            ImageBuffer::<Luma<u16>, Vec<u16>>::from_pixel(400, 200, Luma([65535])),
        ),
        image_fixture(
            "gray_alpha_text_400x200.png",
            gray_alpha_text(400, 200, (50, 75, 100, 50), 0x77),
        ),
        image_fixture(
            "dimension_mismatch_text_200x100.png",
            rect_rgba(200, 100, (50, 25, 50, 25), [0, 0, 0], 255),
        ),
        image_fixture(
            "transparent_400x200.png",
            solid_rgba(400, 200, [0, 0, 0, 0]),
        ),
        // Flattened-mode fixtures: a finished image plus a known text colour.
        image_fixture(
            "flat_white_text_on_777_400x200.png",
            flat_with_text(
                400,
                200,
                [0x77, 0x77, 0x77],
                &[(50, 75, 100, 50, [255, 255, 255])],
            ),
        ),
        image_fixture(
            "flat_white_text_on_black_400x200.png",
            flat_with_text(400, 200, [0, 0, 0], &[(50, 75, 100, 50, [255, 255, 255])]),
        ),
        image_fixture("flat_split_bg_400x250.png", flat_split_background()),
        image_fixture("flat_antialiased_text_80x80.png", flat_anti_aliased_text()),
        image_fixture("flat_noisy_white_on_555_400x200.png", flat_noisy_text()),
        image_fixture("flat_two_areas_400x200.png", flat_two_areas()),
        image_fixture("flat_parity_split_400x200.png", flat_parity_split()),
        // Palette fixtures: a flat graphic as PNG and JPEG at three qualities, a
        // smooth gradient and a photo-like image. The flat graphic is the same
        // navy/pale/white content as the parity fixture.
        image_fixture("palette_flat_400x200.png", flat_parity_split()),
        jpeg_fixture("palette_flat_q75_400x200.jpg", palette_flat_rgb(), 75),
        jpeg_fixture("palette_flat_q85_400x200.jpg", palette_flat_rgb(), 85),
        jpeg_fixture("palette_flat_q95_400x200.jpg", palette_flat_rgb(), 95),
        image_fixture("palette_gradient_400x200.png", palette_gradient()),
        image_fixture("palette_photo_400x200.png", palette_photo()),
        // Two lines of drawn letters whose colour changes from top to bottom.
        image_fixture("gradient_lines_400x300.png", gradient_lines()),
        // The first of those lines twice as large, for a typed gradient.
        image_fixture("gradient_large_400x200.png", gradient_large()),
        // Two lines of drawn letters, the last letter of the second one hidden.
        image_fixture("hidden_letter_400x200.png", hidden_letter()),
        // Automatic-detection fixtures. `text_rows` is a flat navy graphic with
        // three rows of solid 12x24 glyphs, 10 px apart: two white rows and one
        // orange row. The 10 px gap keeps the fill ratio at 0.590, inside the
        // 0.05..0.65 accept bound and the 0.10..0.60 high-confidence bound.
        image_fixture("text_rows_400x200.png", text_rows()),
        jpeg_fixture("text_rows_q75_400x200.jpg", text_rows_rgb(), 75),
        jpeg_fixture("text_rows_q85_400x200.jpg", text_rows_rgb(), 85),
        // Negative fixtures: a solid panel, an underline, a single blob and the
        // documented blind spot (white text on #F0F0F0).
        image_fixture(
            "detect_logo_400x200.png",
            flat_with_text(
                400,
                200,
                [0x1e, 0x3a, 0x5f],
                &[(100, 40, 200, 120, [255, 255, 255])],
            ),
        ),
        image_fixture(
            "detect_underline_400x200.png",
            flat_with_text(
                400,
                200,
                [0x1e, 0x3a, 0x5f],
                &[(40, 100, 300, 2, [255, 255, 255])],
            ),
        ),
        image_fixture(
            "detect_blob_400x200.png",
            flat_with_text(
                400,
                200,
                [0x1e, 0x3a, 0x5f],
                &[(40, 30, 12, 24, [255, 255, 255])],
            ),
        ),
        image_fixture(
            "detect_blind_spot_400x200.png",
            flat_with_text(400, 200, [0xf0, 0xf0, 0xf0], &white_rows_rects()),
        ),
        // One high-confidence row and one low-confidence two-glyph row, for the
        // accessibility states that need both.
        image_fixture("detect_mixed_400x200.png", detect_mixed()),
        // One text colour at two sizes: a 48 px headline with wide gaps and a
        // 12 px caption. Scale-free grouping must keep them as two lines.
        image_fixture("mixed_sizes_400x300.png", mixed_sizes()),
        // A 1080x1920 graphic with a small caption in its own colour. The
        // colour covers 0.0486 percent, below the palette's 0.1 percent
        // cut-off, so detection must use the lower minimum share.
        image_fixture("small_caption_1080x1920.png", small_caption_1080x1920()),
        image_fixture(
            "flat_near_white_text_400x200.png",
            flat_with_text(
                400,
                200,
                [0, 0, 0],
                &[(50, 75, 100, 50, [0xfe, 0xfe, 0xfe])],
            ),
        ),
        image_fixture(
            "flat_all_white_10x10.png",
            solid_rgba(10, 10, [255, 255, 255, 255]),
        ),
        // A JPEG fixture: white text on a dark background. JPEG is lossy, so
        // the manifest case uses ranges rather than exact counts.
        jpeg_fixture(
            "flat_white_text_on_dark_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x1a, 0x1a, 0x1a],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            90,
        ),
        // Tolerance-sweep fixtures: flat text on flat backgrounds at three JPEG
        // qualities. The text rectangle is (40, 50) 160x60 in a 240x160 image,
        // so the true text set is 9600 pixels and the true background set is
        // 28800 pixels. The first three pairs are well separated; the last
        // three are deliberately close.
        jpeg_fixture(
            "flat_jpeg_white_on_black_q75_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x00, 0x00, 0x00],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            75,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_black_q85_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x00, 0x00, 0x00],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            85,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_black_q95_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x00, 0x00, 0x00],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            95,
        ),
        jpeg_fixture(
            "flat_jpeg_black_on_white_q75_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [255, 255, 255],
                &[(40, 50, 160, 60, [0x00, 0x00, 0x00])],
            ),
            75,
        ),
        jpeg_fixture(
            "flat_jpeg_black_on_white_q85_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [255, 255, 255],
                &[(40, 50, 160, 60, [0x00, 0x00, 0x00])],
            ),
            85,
        ),
        jpeg_fixture(
            "flat_jpeg_black_on_white_q95_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [255, 255, 255],
                &[(40, 50, 160, 60, [0x00, 0x00, 0x00])],
            ),
            95,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_navy_q75_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x1e, 0x3a, 0x5f],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            75,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_navy_q85_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x1e, 0x3a, 0x5f],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            85,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_navy_q95_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x1e, 0x3a, 0x5f],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            95,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_b0b7c7_q75_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0xb0, 0xb7, 0xc7],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            75,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_b0b7c7_q85_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0xb0, 0xb7, 0xc7],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            85,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_b0b7c7_q95_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0xb0, 0xb7, 0xc7],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            95,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_d0d0d0_q75_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0xd0, 0xd0, 0xd0],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            75,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_d0d0d0_q85_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0xd0, 0xd0, 0xd0],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            85,
        ),
        jpeg_fixture(
            "flat_jpeg_white_on_d0d0d0_q95_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0xd0, 0xd0, 0xd0],
                &[(40, 50, 160, 60, [255, 255, 255])],
            ),
            95,
        ),
        jpeg_fixture(
            "flat_jpeg_black_on_404040_q75_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x40, 0x40, 0x40],
                &[(40, 50, 160, 60, [0x00, 0x00, 0x00])],
            ),
            75,
        ),
        jpeg_fixture(
            "flat_jpeg_black_on_404040_q85_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x40, 0x40, 0x40],
                &[(40, 50, 160, 60, [0x00, 0x00, 0x00])],
            ),
            85,
        ),
        jpeg_fixture(
            "flat_jpeg_black_on_404040_q95_240x160.jpg",
            flat_with_text_rgb(
                240,
                160,
                [0x40, 0x40, 0x40],
                &[(40, 50, 160, 60, [0x00, 0x00, 0x00])],
            ),
            95,
        ),
        // Reliability fixtures. (a) is a large white text block on a thin
        // #E8E8E8 panel over black: the text share is high, so the separation
        // is unreliable, while the measured black background still passes.
        image_fixture(
            "flat_white_text_on_e8e8e8_400x200.png",
            flat_with_text(
                400,
                200,
                [0x00, 0x00, 0x00],
                &[
                    (47, 22, 305, 155, [0xe8, 0xe8, 0xe8]),
                    (50, 25, 300, 150, [255, 255, 255]),
                ],
            ),
        ),
        // (b) is white text on a mid-grey background: the separation is fine
        // and the measured background fails.
        image_fixture(
            "flat_white_text_on_808080_400x200.png",
            flat_with_text(
                400,
                200,
                [0x80, 0x80, 0x80],
                &[(50, 75, 100, 50, [255, 255, 255])],
            ),
        ),
        Fixture {
            name: "corrupt.png",
            content: FixtureContent::Raw(b"this is not a png".to_vec()),
        },
    ]
}

fn image_fixture(name: &'static str, image: impl Into<DynamicImage>) -> Fixture {
    Fixture {
        name,
        content: FixtureContent::Image(image.into()),
    }
}

fn jpeg_fixture(name: &'static str, image: RgbImage, quality: u8) -> Fixture {
    Fixture {
        name,
        content: FixtureContent::Jpeg { image, quality },
    }
}

/// Encode an RGB image as a JPEG at a fixed quality.
///
/// The `image` crate's JPEG encoder is deterministic, so the committed bytes
/// can be regenerated and compared exactly by the drift test.
#[must_use]
pub fn encode_jpeg(image: &RgbImage, quality: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, quality);
    encoder.encode_image(image).expect("encode jpeg fixture");
    bytes
}

fn solid_rgba(width: u32, height: u32, rgba: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba(rgba))
}

fn rect_rgba(
    width: u32,
    height: u32,
    rect: (u32, u32, u32, u32),
    rgb: [u8; 3],
    alpha: u8,
) -> RgbaImage {
    let mut image = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    fill_rect(&mut image, rect, Rgba([rgb[0], rgb[1], rgb[2], alpha]));
    image
}

fn fill_rect(image: &mut RgbaImage, rect: (u32, u32, u32, u32), pixel: Rgba<u8>) {
    let (rx, ry, rw, rh) = rect;
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            image.put_pixel(x, y, pixel);
        }
    }
}

fn bands_text() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 200, Rgba([0, 0, 0, 0]));
    fill_rect(&mut image, (20, 20, 100, 50), Rgba([0, 0, 0, 255]));
    fill_rect(
        &mut image,
        (150, 20, 100, 50),
        Rgba([0x77, 0x77, 0x77, 255]),
    );
    fill_rect(
        &mut image,
        (280, 20, 100, 50),
        Rgba([0x99, 0x99, 0x99, 255]),
    );
    image
}

fn glyph(width: u32, height: u32, interior: (u32, u32, u32, u32)) -> RgbaImage {
    let (ix, iy, iw, ih) = interior;
    let mut image = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    for y in 0..height {
        for x in 0..width {
            let inside = x >= ix && x < ix + iw && y >= iy && y < iy + ih;
            let alpha = if inside {
                255
            } else {
                let dx = if x < ix {
                    ix - x
                } else if x >= ix + iw {
                    x - (ix + iw - 1)
                } else {
                    0
                };
                let dy = if y < iy {
                    iy - y
                } else if y >= iy + ih {
                    y - (iy + ih - 1)
                } else {
                    0
                };
                match dx.max(dy) {
                    1 => 128,
                    2 => 64,
                    _ => 0,
                }
            };
            image.put_pixel(x, y, Rgba([0, 0, 0, alpha]));
        }
    }
    image
}

fn gradient16(width: u32, height: u32) -> ImageBuffer<Luma<u16>, Vec<u16>> {
    let mut image = ImageBuffer::new(width, height);
    for x in 0..width {
        let value = ((width - 1 - x) * 65535 / (width - 1)) as u16;
        for y in 0..height {
            image.put_pixel(x, y, Luma([value]));
        }
    }
    image
}

fn gradient_text() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(800, 300, Rgba([0, 0, 0, 0]));
    fill_rect(&mut image, (100, 130, 100, 40), Rgba([0, 0, 0, 255]));
    fill_rect(&mut image, (350, 130, 100, 40), Rgba([0, 0, 0, 255]));
    fill_rect(&mut image, (600, 130, 100, 40), Rgba([0, 0, 0, 255]));
    image
}

fn two_blocks(blocks: &[(u32, u32, u32, u32, [u8; 3])]) -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 200, Rgba([0, 0, 0, 0]));
    for &(x, y, w, h, rgb) in blocks {
        fill_rect(
            &mut image,
            (x, y, w, h),
            Rgba([rgb[0], rgb[1], rgb[2], 255]),
        );
    }
    image
}

fn gray_alpha_text(
    width: u32,
    height: u32,
    rect: (u32, u32, u32, u32),
    grey: u8,
) -> GrayAlphaImage {
    let mut image = GrayAlphaImage::from_pixel(width, height, LumaA([0, 0]));
    let (rx, ry, rw, rh) = rect;
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            image.put_pixel(x, y, LumaA([grey, 255]));
        }
    }
    image
}

/// A solid RGB background with solid text rectangles, for JPEG fixtures.
fn flat_with_text_rgb(
    width: u32,
    height: u32,
    background: [u8; 3],
    rects: &[(u32, u32, u32, u32, [u8; 3])],
) -> RgbImage {
    let mut image = RgbImage::from_pixel(width, height, Rgb(background));
    for &(x, y, w, h, rgb) in rects {
        for py in y..y + h {
            for px in x..x + w {
                image.put_pixel(px, py, Rgb(rgb));
            }
        }
    }
    image
}

/// A solid background with solid text rectangles, as a flattened image.
fn flat_with_text(
    width: u32,
    height: u32,
    background: [u8; 3],
    rects: &[(u32, u32, u32, u32, [u8; 3])],
) -> RgbaImage {
    let mut image = solid_rgba(
        width,
        height,
        [background[0], background[1], background[2], 255],
    );
    for &(x, y, w, h, rgb) in rects {
        fill_rect(
            &mut image,
            (x, y, w, h),
            Rgba([rgb[0], rgb[1], rgb[2], 255]),
        );
    }
    image
}

/// 400x250 with a #777777 left half, a black right half, and white text in the
/// right half.
fn flat_split_background() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 250, Rgba([0, 0, 0, 255]));
    for y in 0..250 {
        for x in 0..200 {
            image.put_pixel(x, y, Rgba([0x77, 0x77, 0x77, 255]));
        }
    }
    fill_rect(&mut image, (250, 100, 50, 50), Rgba([255, 255, 255, 255]));
    image
}

/// 80x80 with white text, a two-pixel #777777 anti-aliased ring, and black
/// elsewhere.
fn flat_anti_aliased_text() -> RgbaImage {
    let (rx, ry, rw, rh) = (15, 15, 50, 50);
    let mut image = RgbaImage::from_pixel(80, 80, Rgba([0, 0, 0, 255]));
    for y in 0..80 {
        for x in 0..80 {
            let dx = if x < rx {
                rx - x
            } else if x >= rx + rw {
                x - (rx + rw - 1)
            } else {
                0
            };
            let dy = if y < ry {
                ry - y
            } else if y >= ry + rh {
                y - (ry + rh - 1)
            } else {
                0
            };
            let pixel = match dx.max(dy) {
                0 => Rgba([255, 255, 255, 255]),
                1 | 2 => Rgba([0x77, 0x77, 0x77, 255]),
                _ => Rgba([0, 0, 0, 255]),
            };
            image.put_pixel(x, y, pixel);
        }
    }
    image
}

/// 400x200 #555555 with white text, both perturbed by a deterministic +/-3
/// per-pixel noise pattern.
fn flat_noisy_text() -> RgbaImage {
    let mut image = RgbaImage::new(400, 200);
    for y in 0..200u32 {
        for x in 0..400u32 {
            let inside = (50..150).contains(&x) && (75..125).contains(&y);
            let base = if inside { 255i32 } else { 0x55i32 };
            let delta = ((x * 37 + y * 17) % 7) as i32 - 3;
            let value = u8::try_from((base + delta).clamp(0, 255)).expect("channel in range");
            image.put_pixel(x, y, Rgba([value, value, value, 255]));
        }
    }
    image
}

/// 400x200: navy #1E3A5F left half, pale #B0B7C7 right half, with three solid
/// white rectangles crossing the split standing in for text.
fn flat_parity_split() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 200, Rgba([0x1e, 0x3a, 0x5f, 255]));
    fill_rect(
        &mut image,
        (200, 0, 200, 200),
        Rgba([0xb0, 0xb7, 0xc7, 255]),
    );
    for y in [40, 90, 140] {
        fill_rect(&mut image, (170, y, 60, 20), Rgba([255, 255, 255, 255]));
    }
    image
}

/// The same flat graphic as [`flat_parity_split`], without an alpha channel, for
/// JPEG encoding.
fn palette_flat_rgb() -> RgbImage {
    let mut image = RgbImage::from_pixel(400, 200, Rgb([0x1e, 0x3a, 0x5f]));
    for y in 0..200 {
        for x in 200..400 {
            image.put_pixel(x, y, Rgb([0xb0, 0xb7, 0xc7]));
        }
    }
    for y in [40, 90, 140] {
        for py in y..y + 20 {
            for px in 170..230 {
                image.put_pixel(px, py, Rgb([255, 255, 255]));
            }
        }
    }
    image
}

/// 400x200 smooth two-dimensional RGB gradient: red across, green down and
/// blue along the diagonal.
fn palette_gradient() -> RgbaImage {
    let mut image = RgbaImage::new(400, 200);
    for y in 0..200u32 {
        for x in 0..400u32 {
            let r = (x * 255 / 399) as u8;
            let g = (y * 255 / 199) as u8;
            let b = ((x + y) * 255 / 599) as u8;
            image.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    image
}

/// Left, top, width and height.
type Stroke = (u32, u32, u32, u32);

/// The letters L, I, F and T, 60 high: where each starts, and its strokes.
const LETTERS: [(u32, &[Stroke]); 4] = [
    (0, &[(0, 0, 8, 60), (8, 52, 28, 8)]),
    (48, &[(0, 0, 8, 60)]),
    (68, &[(0, 0, 8, 60), (8, 0, 28, 8), (8, 26, 22, 8)]),
    (116, &[(0, 0, 40, 8), (16, 8, 8, 52)]),
];

/// "LIFT" once on #12343f, each pixel of the letters of [`gradient_lines`]
/// drawn as 2 x 2: strokes 16 px wide and letters 120 px high, from (40, 20).
/// It goes from #ffdd00 to #ff9e00 from top to bottom, over rows 0 to 119.
fn gradient_large() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 200, Rgba([0x12, 0x34, 0x3f, 255]));
    let (from, to) = ([0xff, 0xdd, 0x00], [0xff, 0x9e, 0x00]);
    for (left, strokes) in LETTERS {
        for &(x, y, width, height) in strokes {
            for row in 2 * y..2 * (y + height) {
                let channel = |index: usize| {
                    let (from, to): (i32, i32) = (from[index], to[index]);
                    (from + (to - from) * row as i32 / 119) as u8
                };
                let colour = Rgba([channel(0), channel(1), channel(2), 255]);
                fill_rect(
                    &mut image,
                    (40 + 2 * (left + x), 20 + row, 2 * width, 1),
                    colour,
                );
            }
        }
    }
    image
}

/// 400x200 photo-like image: layered gradients plus deterministic per-pixel
/// noise. There is no RNG and no clock input, so the fixture is reproducible.
/// "LIFT" three times on #12343f, as rectangles with 8 px strokes, 60 px high.
///
/// The first line starts at (100, 20) and goes from #ffdd00 to #ff9e00, which
/// is readable from top to bottom. The second starts at (100, 120) and goes
/// from #e0e8ec to #406070, which is too close to the background at the bottom.
/// The third starts at (100, 220) and goes from white to #c8a000, more than 4
/// levels of blue per pixel.
fn gradient_lines() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 300, Rgba([0x12, 0x34, 0x3f, 255]));
    for (top, from, to) in [
        (20, [0xff, 0xdd, 0x00], [0xff, 0x9e, 0x00]),
        (120, [0xe0, 0xe8, 0xec], [0x40, 0x60, 0x70]),
        (220, [0xff, 0xff, 0xff], [0xc8, 0xa0, 0x00]),
    ] {
        for (left, strokes) in LETTERS {
            for &(x, y, width, height) in strokes {
                for row in y..y + height {
                    let channel = |index: usize| {
                        let (from, to): (i32, i32) = (from[index], to[index]);
                        (from + (to - from) * row as i32 / 59) as u8
                    };
                    let colour = Rgba([channel(0), channel(1), channel(2), 255]);
                    fill_rect(&mut image, (100 + left + x, top + row, width, 1), colour);
                }
            }
        }
    }
    image
}

/// White letters on #183540 at (100, 20) and again at (100, 120), where a block
/// of #faf5f8 hides the T.
fn hidden_letter() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 200, Rgba([0x18, 0x35, 0x40, 255]));
    for top in [20, 120] {
        for (left, strokes) in LETTERS {
            for &(x, y, width, height) in strokes {
                let white = Rgba([255, 255, 255, 255]);
                fill_rect(&mut image, (100 + left + x, top + y, width, height), white);
            }
        }
    }
    let nearly_white = Rgba([0xfa, 0xf5, 0xf8, 255]);
    fill_rect(&mut image, (214, 118, 44, 64), nearly_white);
    image
}

fn palette_photo() -> RgbaImage {
    let mut image = RgbaImage::new(400, 200);
    for y in 0..200u32 {
        for x in 0..400u32 {
            let base_r = (x * 255 / 399) as i32;
            let base_g = (y * 255 / 199) as i32;
            let base_b = ((x * 7 + y * 13) % 256) as i32;
            let r = (base_r + palette_noise(x, y, 1)).clamp(0, 255) as u8;
            let g = (base_g + palette_noise(x, y, 2)).clamp(0, 255) as u8;
            let b = (base_b + palette_noise(x, y, 3)).clamp(0, 255) as u8;
            image.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    image
}

/// Deterministic noise in `-32..=31`, derived from the pixel coordinates.
fn palette_noise(x: u32, y: u32, salt: u32) -> i32 {
    let mut hash =
        x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ salt.wrapping_mul(0xc2b2_ae3d);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x2c1b_3c6d);
    hash ^= hash >> 12;
    ((hash >> 24) & 0x3f) as i32 - 32
}

/// The rectangles of the three `text_rows` lines: six 12x24 glyphs, 10 px
/// apart, at y 30, 90 and 150. The first two are white and the third is
/// orange `#F2C400`.
fn text_rows_rects(white: [u8; 3]) -> Vec<(u32, u32, u32, u32, [u8; 3])> {
    let mut rects = Vec::new();
    for (row, colour) in [white, white, [0xf2, 0xc4, 0x00]].into_iter().enumerate() {
        let y = 30 + row as u32 * 60;
        for glyph in 0..6u32 {
            rects.push((40 + glyph * 22, y, 12, 24, colour));
        }
    }
    rects
}

/// Three rows of six white 12x24 glyphs, 10 px apart, at y 30, 90 and 150.
fn white_rows_rects() -> Vec<(u32, u32, u32, u32, [u8; 3])> {
    let mut rects = Vec::new();
    for row in 0..3u32 {
        let y = 30 + row * 60;
        for glyph in 0..6u32 {
            rects.push((40 + glyph * 22, y, 12, 24, [255, 255, 255]));
        }
    }
    rects
}

/// 400x200 navy with the three `text_rows` lines.
fn text_rows() -> RgbaImage {
    flat_with_text(
        400,
        200,
        [0x1e, 0x3a, 0x5f],
        &text_rows_rects([255, 255, 255]),
    )
}

/// The same content as [`text_rows`], without an alpha channel, for JPEG.
fn text_rows_rgb() -> RgbImage {
    flat_with_text_rgb(
        400,
        200,
        [0x1e, 0x3a, 0x5f],
        &text_rows_rects([255, 255, 255]),
    )
}

/// 400x300 navy with one white text colour at two sizes: a headline of eight
/// 20x48 glyphs with 30 px gaps at y 40, and a caption of twelve 6x12 glyphs
/// with 6 px gaps at y 200.
fn mixed_sizes() -> RgbaImage {
    let mut rects = Vec::new();
    for glyph in 0..8u32 {
        rects.push((15 + glyph * 50, 40, 20, 48, [255, 255, 255]));
    }
    for glyph in 0..12u32 {
        rects.push((40 + glyph * 12, 200, 6, 12, [255, 255, 255]));
    }
    flat_with_text(400, 300, [0x1e, 0x3a, 0x5f], &rects)
}

/// 1080x1920 navy with one short white line of fourteen 6x12 glyphs with 6 px
/// gaps at y 900. The white share is 1008 / 2,073,600 = 0.000486, below the
/// palette's 0.1 percent cut-off.
fn small_caption_1080x1920() -> RgbaImage {
    let mut rects = Vec::new();
    for glyph in 0..14u32 {
        rects.push((40 + glyph * 12, 900, 6, 12, [255, 255, 255]));
    }
    flat_with_text(1080, 1920, [0x1e, 0x3a, 0x5f], &rects)
}

/// 400x200 navy with one six-glyph white row (high confidence) and one
/// two-glyph white row with an 18 px gap (low confidence).
fn detect_mixed() -> RgbaImage {
    let mut rects = Vec::new();
    for glyph in 0..6u32 {
        rects.push((40 + glyph * 22, 30, 12, 24, [255, 255, 255]));
    }
    for glyph in 0..2u32 {
        rects.push((40 + glyph * 30, 120, 12, 24, [255, 255, 255]));
    }
    flat_with_text(400, 200, [0x1e, 0x3a, 0x5f], &rects)
}

/// 400x200: black left half with white text, #777777 right half with white
/// text.
fn flat_two_areas() -> RgbaImage {
    let mut image = RgbaImage::from_pixel(400, 200, Rgba([0, 0, 0, 255]));
    fill_rect(
        &mut image,
        (200, 0, 200, 200),
        Rgba([0x77, 0x77, 0x77, 255]),
    );
    fill_rect(&mut image, (20, 75, 60, 50), Rgba([255, 255, 255, 255]));
    fill_rect(&mut image, (270, 75, 60, 50), Rgba([255, 255, 255, 255]));
    image
}
