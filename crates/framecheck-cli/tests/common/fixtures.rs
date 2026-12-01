//! Deterministic fixture definitions shared by the generator example and the
//! drift test.
//!
//! There is no randomness and no clock input. The same [`generate`] function is
//! used to write the committed PNGs and to check that they have not drifted.

use image::{
    DynamicImage, GrayAlphaImage, GrayImage, ImageBuffer, Luma, LumaA, Rgb, RgbImage, Rgba,
    RgbaImage,
};

/// One generated fixture: either a decoded image or raw bytes (for the corrupt
/// PNG case).
pub enum FixtureContent {
    Image(DynamicImage),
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
