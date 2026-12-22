//! Save a picture as JPEG and read it again, without a file: 8 x 8 blocks lined
//! up with the picture, the standard tables, colour at half size (4:2:0).
//!
//! A stand-in for the round trip planned in `docs/SURE-VERDICT-DESIGN.md`,
//! section 2. It uses floating point, so it is for counting only.

use std::f32::consts::PI;

const LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// One channel of a picture.
struct Plane {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Plane {
    /// A value, or the nearest one inside.
    fn at(&self, x: usize, y: usize) -> f32 {
        self.values[y.min(self.height - 1) * self.width + x.min(self.width - 1)]
    }
}

/// A table at a quality from 1 to 100, as every common encoder scales it.
fn table(base: &[u16; 64], quality: u8) -> [f32; 64] {
    let quality = u32::from(quality.clamp(1, 100));
    let scale = if quality < 50 {
        5000 / quality
    } else {
        200 - 2 * quality
    };
    base.map(|step| ((u32::from(step) * scale + 50) / 100).clamp(1, 255) as f32)
}

/// `cosines[frequency][position]`, scaled so that the transform keeps lengths.
fn cosines() -> [[f32; 8]; 8] {
    std::array::from_fn(|frequency| {
        let scale = if frequency == 0 { 0.125_f32 } else { 0.25 }.sqrt();
        std::array::from_fn(|at| scale * ((2 * at + 1) as f32 * frequency as f32 * PI / 16.0).cos())
    })
}

/// Transform, round to the table and transform back, block by block.
fn through(plane: &mut Plane, table: &[f32; 64], cosines: &[[f32; 8]; 8]) {
    for top in (0..plane.height).step_by(8) {
        for left in (0..plane.width).step_by(8) {
            let block: [[f32; 8]; 8] = std::array::from_fn(|y| {
                std::array::from_fn(|x| plane.at(left + x, top + y) - 128.0)
            });
            let rows: [[f32; 8]; 8] = std::array::from_fn(|y| {
                std::array::from_fn(|u| (0..8).map(|x| block[y][x] * cosines[u][x]).sum())
            });
            let kept: [[f32; 8]; 8] = std::array::from_fn(|v| {
                std::array::from_fn(|u| {
                    let value: f32 = (0..8).map(|y| rows[y][u] * cosines[v][y]).sum();
                    let step = table[v * 8 + u];
                    (value / step).round() * step
                })
            });
            let rows: [[f32; 8]; 8] = std::array::from_fn(|v| {
                std::array::from_fn(|x| (0..8).map(|u| kept[v][u] * cosines[u][x]).sum())
            });
            for y in 0..8.min(plane.height - top) {
                for x in 0..8.min(plane.width - left) {
                    let value: f32 = (0..8).map(|v| rows[v][x] * cosines[v][y]).sum();
                    plane.values[(top + y) * plane.width + left + x] =
                        (value + 128.0).round().clamp(0.0, 255.0);
                }
            }
        }
    }
}

/// Half as wide and high, each value the mean of four.
fn halved(plane: &Plane) -> Plane {
    let (width, height) = (plane.width.div_ceil(2), plane.height.div_ceil(2));
    let mean = |x: usize, y: usize| {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)];
        four.map(|(dx, dy)| plane.at(2 * x + dx, 2 * y + dy))
            .iter()
            .sum::<f32>()
            / 4.0
    };
    Plane {
        width,
        height,
        values: (0..width * height)
            .map(|index| mean(index % width, index / width))
            .collect(),
    }
}

/// A value of a halved plane at full size: three parts of the nearest value
/// and one part of the next, both ways, as common decoders do.
fn full_size(plane: &Plane, x: usize, y: usize) -> f32 {
    let next = |at: usize| {
        if at % 2 == 1 {
            at / 2 + 1
        } else {
            (at / 2).saturating_sub(1)
        }
    };
    let row = |y: usize| 0.75 * plane.at(x / 2, y) + 0.25 * plane.at(next(x), y);
    0.75 * row(y / 2) + 0.25 * row(next(y))
}

/// The picture after it was saved as a JPEG of this quality.
pub(crate) fn jpeg_copy(rgba: &[u8], width: u32, quality: u8) -> Vec<u8> {
    let width = width as usize;
    let height = rgba.len() / 4 / width;
    let plane = |weights: [f32; 3], offset: f32| Plane {
        width,
        height,
        values: (rgba.as_chunks::<4>().0.iter())
            .map(|p| {
                let sum: f32 = (0..3).map(|c| weights[c] * f32::from(p[c])).sum();
                (sum + offset).round().clamp(0.0, 255.0)
            })
            .collect(),
    };
    let cosines = cosines();
    let mut bright = plane([0.299, 0.587, 0.114], 0.0);
    let mut blue = halved(&plane([-0.168_736, -0.331_264, 0.5], 128.0));
    let mut red = halved(&plane([0.5, -0.418_688, -0.081_312], 128.0));
    through(&mut bright, &table(&LUMA, quality), &cosines);
    through(&mut blue, &table(&CHROMA, quality), &cosines);
    through(&mut red, &table(&CHROMA, quality), &cosines);
    let mut copy = Vec::with_capacity(rgba.len());
    for y in 0..height {
        for x in 0..width {
            let light = bright.at(x, y);
            let b = full_size(&blue, x, y) - 128.0;
            let r = full_size(&red, x, y) - 128.0;
            let channels = [
                light + 1.402 * r,
                light - 0.344_136 * b - 0.714_136 * r,
                light + 1.772 * b,
            ];
            copy.extend(channels.map(|value| value.round().clamp(0.0, 255.0) as u8));
            copy.push(255);
        }
    }
    copy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_scaled_by_quality() {
        // By hand: 16 at 50 stays, at 75 is (16 * 50 + 50) / 100, at 90 (16 * 20 + 50) / 100.
        assert_eq!(table(&LUMA, 50)[0], 16.0);
        assert_eq!(table(&LUMA, 75)[0], 8.0);
        assert_eq!(table(&LUMA, 90)[0], 3.0);
        assert_eq!(table(&CHROMA, 90)[63], 20.0);
    }

    #[test]
    fn a_grey_picture_moves_to_the_nearest_step() {
        // Grey 100 is 28 below the middle, and 8 times that is -224. The first step at
        // quality 75 is 8, so -224 is kept, and so is -216 for grey 101. At quality 10
        // the step is 80: -224 is 2.8 steps, becomes -240, and that is grey 98.
        for (grey, quality, expected) in [(100, 75, 100), (101, 75, 101), (100, 10, 98)] {
            let rgba = [grey, grey, grey, 255].repeat(10 * 9);
            let copy = jpeg_copy(&rgba, 10, quality);
            assert_eq!(copy, [expected, expected, expected, 255].repeat(10 * 9));
        }
    }
}
