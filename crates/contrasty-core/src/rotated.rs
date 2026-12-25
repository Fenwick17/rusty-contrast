//! Areas turned about their centre (`docs/ROTATION-DESIGN.md`).
//!
//! An area keeps its unturned box, `x`, `y`, `width` and `height`, and an angle
//! in degrees, clockwise on screen, about the box centre. At angle 0 the area is
//! exactly the box.

use crate::frame::Frame;
use crate::report::AreaBox;

/// The sine and cosine of an angle in degrees.
///
/// Whole quarter turns are exact, so a box turned by 90 or 180 degrees keeps the
/// pixel centres that lie on its edges, on both sides alike.
pub(crate) fn sin_cos(angle: f64) -> (f64, f64) {
    let quarters = angle / 90.0;
    if quarters.fract() == 0.0 {
        return match (quarters as i64).rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        };
    }
    angle.to_radians().sin_cos()
}

/// A box turned about its centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Turned {
    centre_x: f64,
    centre_y: f64,
    half_width: f64,
    half_height: f64,
    sin: f64,
    cos: f64,
}

impl Turned {
    pub(crate) fn new(area: AreaBox) -> Self {
        let (sin, cos) = sin_cos(area.angle);
        Self {
            centre_x: f64::from(area.x) + f64::from(area.width) / 2.0,
            centre_y: f64::from(area.y) + f64::from(area.height) / 2.0,
            half_width: f64::from(area.width) / 2.0,
            half_height: f64::from(area.height) / 2.0,
            sin,
            cos,
        }
    }

    /// A point of the image in the box's own frame: `(u, v)` from the centre,
    /// with `u` along the box's width.
    pub(crate) fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let dx = x - self.centre_x;
        let dy = y - self.centre_y;
        (self.cos * dx + self.sin * dy, self.cos * dy - self.sin * dx)
    }

    /// Whether the centre of pixel `(x, y)` is inside the box. Edges count as
    /// inside.
    pub(crate) fn holds_pixel(&self, x: u32, y: u32) -> bool {
        let (u, v) = self.local(f64::from(x) + 0.5, f64::from(y) + 0.5);
        u.abs() <= self.half_width && v.abs() <= self.half_height
    }

    /// The point of the image at `(u, v)` in the box's own frame.
    pub(crate) fn image(&self, u: f64, v: f64) -> (f64, f64) {
        (
            self.centre_x + self.cos * u - self.sin * v,
            self.centre_y + self.sin * u + self.cos * v,
        )
    }

    /// The four corners in the image, in order round the box.
    pub(crate) fn corners(&self) -> [(f64, f64); 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(across, down)| self.image(across * self.half_width, down * self.half_height))
    }
}

/// How far two boxes may reach into each other, in pixels, and still only
/// touch. It only absorbs rounding.
const TOUCHING: f64 = 1e-9;

/// Whether two turned boxes share any area, by the separating-axis test on
/// their corners. Boxes that only touch, along an edge or at a corner, do not.
pub(crate) fn boxes_overlap(a: AreaBox, b: AreaBox) -> bool {
    let a = Turned::new(a);
    let b = Turned::new(b);
    let (a_corners, b_corners) = (a.corners(), b.corners());
    // The axes of two rectangles are their sides' directions.
    let axes = [
        (a.cos, a.sin),
        (-a.sin, a.cos),
        (b.cos, b.sin),
        (-b.sin, b.cos),
    ];
    axes.iter().all(|&(across, down)| {
        let extent = |corners: &[(f64, f64); 4]| {
            let along = corners.map(|(x, y)| x * across + y * down);
            let least = along.iter().copied().fold(f64::INFINITY, f64::min);
            let most = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (least, most)
        };
        let (a_least, a_most) = extent(&a_corners);
        let (b_least, b_most) = extent(&b_corners);
        // A gap along any axis keeps the boxes apart.
        !(a_most - b_least <= TOUCHING || b_most - a_least <= TOUCHING)
    })
}

/// The pixels of a turned area.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AreaMask {
    /// The pixels that the turned box touches, clipped to the image.
    pub(crate) bounds: AreaBox,
    /// Whether each pixel of `bounds`, row by row, has its centre in the box.
    pub(crate) inside: Vec<bool>,
    turned: Turned,
    width: usize,
    height: usize,
}

impl AreaMask {
    /// The mask of a turned area in an image of this size.
    pub(crate) fn new(image_width: u32, image_height: u32, area: AreaBox) -> Self {
        let turned = Turned::new(area);
        let corners = turned.corners();
        let low = |pick: fn(&(f64, f64)) -> f64, size: u32| {
            let least = corners.iter().map(pick).fold(f64::INFINITY, f64::min);
            (least.floor().max(0.0) as u32).min(size)
        };
        let high = |pick: fn(&(f64, f64)) -> f64, size: u32| {
            let most = corners.iter().map(pick).fold(f64::NEG_INFINITY, f64::max);
            (most.ceil().max(0.0) as u32).min(size)
        };
        let left = low(|corner| corner.0, image_width);
        let top = low(|corner| corner.1, image_height);
        let right = high(|corner| corner.0, image_width);
        let bottom = high(|corner| corner.1, image_height);
        let bounds = AreaBox {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
            angle: 0.0,
        };
        let inside = (top..bottom)
            .flat_map(|y| (left..right).map(move |x| (x, y)))
            .map(|(x, y)| turned.holds_pixel(x, y))
            .collect();
        Self {
            bounds,
            inside,
            turned,
            width: area.width as usize,
            height: area.height as usize,
        }
    }

    /// For every pixel inside, row by row, the pixel of the box's upright copy
    /// that its centre falls in, as an index into the box row by row.
    ///
    /// A centre on the box's far edge falls just past the copy's last column
    /// or row, and takes that column or row (Adam, 2026-12-15). At angle 0 every
    /// pixel is its own copy pixel.
    pub(crate) fn copy_pixels(&self) -> impl Iterator<Item = usize> + '_ {
        self.pixels().map(|(x, y)| {
            let (u, v) = self.turned.local(f64::from(x) + 0.5, f64::from(y) + 0.5);
            // A centre a rounding error short of the near edge stays in the box.
            let column = ((u + self.turned.half_width).floor() as usize).min(self.width - 1);
            let row = ((v + self.turned.half_height).floor() as usize).min(self.height - 1);
            row * self.width + column
        })
    }

    /// The image position of every pixel inside the box, row by row.
    pub(crate) fn pixels(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let AreaBox {
            x,
            y,
            width,
            height,
            ..
        } = self.bounds;
        (y..y + height)
            .flat_map(move |row| (x..x + width).map(move |column| (column, row)))
            .zip(&self.inside)
            .filter_map(|(position, &inside)| inside.then_some(position))
    }
}

/// Pixels read one at a time: a frame, or the upright copy of a turned area.
pub(crate) trait Picture {
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    /// The colour at `(x, y)`, which lies within the picture, or `None` when it
    /// comes from outside the image. Outside pixels are treated as pixels beyond
    /// the side of a frame are: they are not there.
    fn at(&self, x: u32, y: u32) -> Option<[u8; 3]>;
}

impl Picture for Frame<'_> {
    fn width(&self) -> u32 {
        Frame::width(self)
    }

    fn height(&self) -> u32 {
        Frame::height(self)
    }

    fn at(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        self.pixel(x, y).map(|pixel| [pixel.r, pixel.g, pixel.b])
    }
}

/// Where the box sits in an upright copy, across and down. Everything read
/// round a box, its margin, surroundings and ring, is far closer than this.
pub(crate) const ROOM: u32 = 1_048_576;

/// The upright copy of a turned area and everything round it.
///
/// Each pixel of the copy is the image pixel its centre falls in, the nearest
/// one, so the copy has no new colours. The box sits at `(ROOM, ROOM)`, and the
/// copy reaches as far as anyone reads: pixels are worked out when they are
/// read, so its size costs nothing.
pub(crate) struct Upright<'a> {
    frame: &'a Frame<'a>,
    turned: Turned,
    /// The box in the copy, upright.
    pub(crate) area: AreaBox,
}

impl<'a> Upright<'a> {
    pub(crate) fn new(frame: &'a Frame<'a>, area: AreaBox) -> Self {
        Self {
            frame,
            turned: Turned::new(area),
            area: AreaBox {
                x: ROOM,
                y: ROOM,
                width: area.width,
                height: area.height,
                angle: 0.0,
            },
        }
    }
}

impl Picture for Upright<'_> {
    fn width(&self) -> u32 {
        u32::MAX
    }

    fn height(&self) -> u32 {
        u32::MAX
    }

    fn at(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        let room = f64::from(ROOM);
        let u = f64::from(x) + 0.5 - room - self.turned.half_width;
        let v = f64::from(y) + 0.5 - room - self.turned.half_height;
        let (x, y) = self.turned.image(u, v);
        let (x, y) = (x.floor(), y.floor());
        if x < 0.0 || y < 0.0 {
            return None;
        }
        // Beyond the far sides, `pixel` gives `None`.
        self.frame.at(x as u32, y as u32)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn area(x: u32, y: u32, width: u32, height: u32) -> AreaBox {
        turned(x, y, width, height, 0.0)
    }

    fn turned(x: u32, y: u32, width: u32, height: u32, angle: f64) -> AreaBox {
        AreaBox {
            x,
            y,
            width,
            height,
            angle,
        }
    }

    #[test]
    fn a_square_turned_45_degrees_holds_the_12_pixels_of_the_diamond() {
        // Design section 5: in an 8 x 8 image the box x=2 y=2 w=4 h=4 has its
        // centre at (4, 4). At 45 degrees a pixel is inside when
        // |dx| + |dy| <= 2 * sqrt(2) = 2.83, which holds for the offsets
        // (+-0.5, +-0.5), (+-0.5, +-1.5) and (+-1.5, +-0.5): pixel centres at
        // 4 +- 0.5 are pixels 3 and 4, and at 4 +- 1.5 pixels 2 and 5.
        let mask = AreaMask::new(8, 8, turned(2, 2, 4, 4, 45.0));
        let expected = [
            (3, 2),
            (4, 2),
            (2, 3),
            (3, 3),
            (4, 3),
            (5, 3),
            (2, 4),
            (3, 4),
            (4, 4),
            (5, 4),
            (3, 5),
            (4, 5),
        ];
        assert_eq!(mask.pixels().collect::<Vec<_>>(), expected);
        // The corners are 2 * sqrt(2) = 2.83 from the centre along the axes, so
        // the box touches pixels 1 to 6 across and down.
        assert_eq!(mask.bounds, area(1, 1, 6, 6));
    }

    /// The bar fixture's box (design section 5): 20 x 4 at (10, 13) in a 40 x 30
    /// image, centre (20, 15), turned 30 degrees.
    pub(crate) const BAR_BOX: AreaBox = AreaBox {
        x: 10,
        y: 13,
        width: 20,
        height: 4,
        angle: 30.0,
    };

    /// The pixels inside the bar fixture's box, as `(row, first, last)`.
    ///
    /// Worked out by hand: a pixel centre at offset `(dx, dy)` from (20, 15)
    /// has `u = (sqrt(3) dx + dy) / 2` and `v = (sqrt(3) dy - dx) / 2`, and is
    /// inside when `|u| <= 10` and `|v| <= 2`. Every row is one run. The
    /// closest centres are 0.013 px from an edge, for example offset
    /// (-5.5, -5.5) with `v = -2.013`; the design's 0.05 px rule cannot be met
    /// by a 20 x 4 box with a whole-pixel position at 30 degrees (Adam,
    /// 2026-12-15, `docs/RUN-LOG.md`).
    pub(crate) const BAR_ROWS: [(u32, u32, u32); 14] = [
        (8, 12, 12),
        (9, 12, 13),
        (10, 11, 15),
        (11, 10, 17),
        (12, 12, 19),
        (13, 13, 20),
        (14, 15, 22),
        (15, 17, 24),
        (16, 19, 26),
        (17, 20, 27),
        (18, 22, 29),
        (19, 24, 28),
        (20, 26, 27),
        (21, 27, 27),
    ];

    #[test]
    fn the_bar_box_turned_30_degrees_holds_the_80_pixels_worked_out_by_hand() {
        let mask = AreaMask::new(40, 30, BAR_BOX);
        let expected: Vec<(u32, u32)> = (BAR_ROWS.iter())
            .flat_map(|&(row, first, last)| (first..=last).map(move |x| (x, row)))
            .collect();
        assert_eq!(expected.len(), 80);
        assert_eq!(mask.pixels().collect::<Vec<_>>(), expected);
        // The corners are (12.34, 8.27), (29.66, 18.27), (27.66, 21.73) and
        // (10.34, 11.73), so the box touches columns 10 to 29 and rows 8 to 21.
        assert_eq!(mask.bounds, area(10, 8, 20, 14));
    }

    /// The bar fixture's colours: a black bar on `#777777`.
    pub(crate) const BAR: [u8; 3] = [0, 0, 0];
    pub(crate) const BAR_BACKGROUND: [u8; 3] = [0x77, 0x77, 0x77];

    /// The bar fixture image, 40 x 30, as RGBA bytes. A pixel is bar when its
    /// centre is at `|u| <= 6` and `|v| <= 1` in the frame of [`BAR_BOX`].
    pub(crate) fn bar_image() -> Vec<u8> {
        let turned = Turned::new(BAR_BOX);
        let mut bytes = Vec::new();
        for y in 0..30 {
            for x in 0..40 {
                let (u, v) = turned.local(f64::from(x) + 0.5, f64::from(y) + 0.5);
                let colour = if u.abs() <= 6.0 && v.abs() <= 1.0 {
                    BAR
                } else {
                    BAR_BACKGROUND
                };
                bytes.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
            }
        }
        bytes
    }

    #[test]
    fn the_upright_copy_of_the_bar_box_holds_the_bar_in_its_middle_rows() {
        // Worked out by hand: copy pixel (i, j) of the box has its centre at
        // u = i - 9.5, v = j - 1.5, which lies in image pixel
        // floor(20 + u cos 30 - v sin 30), floor(15 + u sin 30 + v cos 30).
        // That pixel is bar for columns 4 to 14 of row 1 and 5 to 15 of row 2,
        // and nowhere in rows 0 and 3. The closest of these points is 0.013 px
        // from the side of a pixel.
        let bytes = bar_image();
        let frame = Frame::new(40, 30, &bytes).expect("a frame");
        let upright = Upright::new(&frame, BAR_BOX);
        assert_eq!(upright.area, area(ROOM, ROOM, 20, 4));
        let rows: Vec<String> = (0..4)
            .map(|y| {
                (0..20)
                    .map(|x| match upright.at(ROOM + x, ROOM + y) {
                        Some(BAR) => '#',
                        Some(BAR_BACKGROUND) => '.',
                        other => panic!("({x}, {y}) is {other:?}"),
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            rows,
            [
                "....................",
                "....###########.....",
                ".....###########....",
                "....................",
            ]
        );
    }

    #[test]
    fn the_copy_takes_the_pixel_each_centre_falls_in() {
        // Red is x and green is y. The 30 x 20 box at (10, 40) turned a quarter
        // has its centre at (25, 50); copy pixel (i, j) of the box has its
        // centre at u = i - 14.5, v = j - 9.5, which lies at
        // x = 25 - v = 34.5 - j and y = 50 + u = 35.5 + i, in image pixel
        // (34 - j, 35 + i).
        let mut bytes = Vec::new();
        for y in 0..100u8 {
            for x in 0..60u8 {
                bytes.extend_from_slice(&[x, y, 7, 255]);
            }
        }
        let frame = Frame::new(60, 100, &bytes).expect("a frame");
        let upright = Upright::new(&frame, turned(10, 40, 30, 20, 90.0));
        assert_eq!((upright.width(), upright.height()), (u32::MAX, u32::MAX));
        assert_eq!(upright.area, area(ROOM, ROOM, 30, 20));
        assert_eq!(upright.at(ROOM, ROOM), Some([34, 35, 7]));
        assert_eq!(upright.at(ROOM + 29, ROOM + 19), Some([15, 64, 7]));
        // Round the box it goes on the same way: i = j = -2 is (36, 33).
        assert_eq!(upright.at(ROOM - 2, ROOM - 2), Some([36, 33, 7]));
    }

    #[test]
    fn copy_pixels_from_outside_the_image_are_not_there() {
        // The 3 x 22 box at (10, 0) turned a quarter, in a 20 x 11 image: copy
        // pixel (i, j) has its centre at u = i - 1, v = j - 10.5, so it is
        // image pixel (22 - j, 10 + i). Only column 0 (row 10) is in the image,
        // and only from row 3 (column 19) on.
        let bytes: Vec<u8> = (0..20 * 11).flat_map(|_| [200, 100, 50, 255]).collect();
        let frame = Frame::new(20, 11, &bytes).expect("a frame");
        let upright = Upright::new(&frame, turned(10, 0, 3, 22, 90.0));
        for j in 0..22 {
            for i in 0..3 {
                let expected = (i == 0 && j >= 3).then_some([200, 100, 50]);
                assert_eq!(upright.at(ROOM + i, ROOM + j), expected, "({i}, {j})");
            }
        }
        // Round the box, the copy reaches past the top and the left of the
        // image too. i = -4, j = 6 is image (16, 6), which is there, but
        // i = -4, j = 26 is (-4, 6) and i = 2, j = 25 is (-3, 12).
        assert_eq!(upright.at(ROOM - 4, ROOM + 6), Some([200, 100, 50]));
        assert_eq!(upright.at(ROOM - 4, ROOM + 26), None);
        assert_eq!(upright.at(ROOM + 2, ROOM + 25), None);
        // Column 0 and row 0 of the image are in it: i = 0, j = 22 is (0, 10)
        // and i = -10, j = 3 is (19, 0).
        assert_eq!(upright.at(ROOM, ROOM + 22), Some([200, 100, 50]));
        assert_eq!(upright.at(ROOM - 10, ROOM + 3), Some([200, 100, 50]));
    }

    #[test]
    fn each_pixel_takes_the_copy_pixel_its_centre_falls_in() {
        // A 3 x 2 box at (2, 2) turned 90 degrees has its centre at (3.5, 3)
        // and covers x 2.5 to 4.5 and y 1.5 to 4.5: columns 2 to 4 and rows 1
        // to 4, with centres on all four edges. Pixel (x, y) has u = y - 2.5
        // and v = 3 - x, so it falls in copy column floor(u + 1.5) = y - 1 and
        // row floor(v + 1) = 4 - x. Row 4 gives column 3 and column 2 gives row
        // 2, just past the copy, and they take its last column and row.
        let mask = AreaMask::new(10, 10, turned(2, 2, 3, 2, 90.0));
        assert_eq!(mask.bounds, area(2, 1, 3, 4));
        let copy: Vec<usize> = mask.copy_pixels().collect();
        assert_eq!(copy, [3, 3, 0, 4, 4, 1, 5, 5, 2, 5, 5, 2]);
        // Upright, every pixel is its own.
        let upright = AreaMask::new(10, 10, area(2, 2, 3, 2));
        assert_eq!(
            upright.copy_pixels().collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn turned_boxes_overlap_only_when_they_share_area() {
        // The 3 x 2 box at (10, 10) turned 90 degrees has its centre at
        // (11.5, 11) and covers x 10.5 to 12.5 and y 9.5 to 12.5.
        let a = turned(10, 10, 3, 2, 90.0);
        // An upright box from x 13 is 0.5 px away along the x axis.
        assert!(!boxes_overlap(a, area(13, 10, 4, 2)));
        // From x 12 it reaches 0.5 px into it.
        assert!(boxes_overlap(a, area(12, 10, 4, 2)));
        // The same turned box at (12, 10) covers x 12.5 to 14.5: it touches
        // along an edge, which is no overlap. One pixel nearer, it overlaps.
        assert!(!boxes_overlap(a, turned(12, 10, 3, 2, 90.0)));
        assert!(boxes_overlap(a, turned(11, 10, 3, 2, 90.0)));
        // At (12, 13) it covers x 12.5 to 14.5 and y 12.5 to 15.5: the two
        // touch only at the corner (12.5, 12.5).
        assert!(!boxes_overlap(a, turned(12, 13, 3, 2, 90.0)));
        // The order does not matter.
        assert!(!boxes_overlap(turned(12, 13, 3, 2, 90.0), a));
        assert!(boxes_overlap(area(12, 10, 4, 2), a));
    }

    #[test]
    fn a_turned_box_can_be_kept_apart_by_its_own_side_alone() {
        // The 4 x 4 box at (0, 0) turned 45 degrees is the diamond
        // |x - 2| + |y - 2| <= 2 sqrt(2) = 2.83, reaching x and y from -0.83 to
        // 4.83. The upright box from (4, 4) to (6, 6) overlaps that along both
        // the x and the y axis, but its corner (4, 4) has |dx| + |dy| = 4, so
        // the diamond's own side keeps them apart. The box from (3, 3) has its
        // corner inside the diamond (2 < 2.83).
        let diamond = turned(0, 0, 4, 4, 45.0);
        assert!(!boxes_overlap(diamond, area(4, 4, 2, 2)));
        assert!(!boxes_overlap(area(4, 4, 2, 2), diamond));
        assert!(boxes_overlap(diamond, area(3, 3, 2, 2)));
    }

    #[test]
    fn a_box_turned_30_degrees_is_kept_apart_by_its_normal_alone() {
        // The 20 x 2 box at (0, 9) turned 30 degrees has its centre at
        // (10, 10), its length along L = (cos 30, sin 30) = (0.866, 0.5) and
        // its normal N = (-0.5, 0.866). It reaches 10 along L and 1 along N, so
        // 10 x 0.866 + 0.5 = 9.16 across x and 10 x 0.5 + 0.866 = 5.87 down y.
        // A 2 x 2 upright square reaches 1 x (0.5 + 0.866) = 1.37 along N.
        // The square at (9, 12) has its centre at (10, 13), offset (0, 3):
        // 3 x 0.866 = 2.60 along N, more than 1 + 1.37 = 2.37, so the boxes
        // are apart. Along L (1.5 < 11.37), x (0 < 10.16) and y (3 < 6.87) they
        // overlap, so only N keeps them apart.
        let bar = turned(0, 9, 20, 2, 30.0);
        let square = area(9, 12, 2, 2);
        assert!(!boxes_overlap(bar, square));
        assert!(!boxes_overlap(square, bar));
        // The square at (9, 11), offset (0, 2), is 2 x 0.866 = 1.73 along N,
        // less than 2.37, so they overlap.
        assert!(boxes_overlap(bar, area(9, 11, 2, 2)));
        assert!(boxes_overlap(area(9, 11, 2, 2), bar));
    }

    #[test]
    fn at_angle_0_the_mask_is_the_box() {
        let mask = AreaMask::new(10, 8, turned(2, 3, 5, 4, 0.0));
        assert_eq!(mask.bounds, area(2, 3, 5, 4));
        assert_eq!(mask.inside, vec![true; 20]);
    }

    #[test]
    fn a_quarter_turn_keeps_the_pixel_centres_on_all_four_edges() {
        // A 3 x 22 box at (10, 0) has its centre at (11.5, 11). Turned a quarter
        // it is 22 wide and 3 high: x from 0.5 to 22.5 and y from 9.5 to 12.5.
        // Pixel centres lie on all four edges: columns 0 and 22, rows 9 and 12.
        // Edges count as inside, so the mask is columns 0 to 22 (23) in rows 9
        // to 12 (4), 92 pixels. Exact quarter turns keep every edge alike.
        let mask = AreaMask::new(30, 30, turned(10, 0, 3, 22, 90.0));
        assert_eq!(mask.bounds, area(0, 9, 23, 4));
        assert_eq!(mask.inside, vec![true; 92]);
        // A quarter turn the other way round gives the same pixels.
        let other_way = AreaMask::new(30, 30, turned(10, 0, 3, 22, -90.0));
        assert_eq!(other_way.bounds, mask.bounds);
        assert_eq!(other_way.inside, mask.inside);
    }

    #[test]
    fn half_a_turn_is_the_box_itself() {
        // Turned 180 or -180 degrees, a box covers its own pixels.
        for angle in [180.0, -180.0] {
            let mask = AreaMask::new(10, 8, turned(2, 3, 5, 4, angle));
            assert_eq!(mask.bounds, area(2, 3, 5, 4), "{angle}");
            assert_eq!(mask.inside, vec![true; 20], "{angle}");
        }
    }

    #[test]
    fn the_mask_is_clipped_to_the_image() {
        // The 3 x 22 box of the quarter-turn test, in an image 20 wide and 11
        // high: only columns 0 to 19 and rows 9 and 10 are left.
        let mask = AreaMask::new(20, 11, turned(10, 0, 3, 22, 90.0));
        assert_eq!(mask.bounds, area(0, 9, 20, 2));
        assert_eq!(mask.inside, vec![true; 40]);
    }

    #[test]
    fn local_coordinates_turn_clockwise_on_screen() {
        // A 4 x 2 box at the origin has its centre at (2, 1). Turned 90 degrees
        // clockwise on screen (y down), its width points down, so the point one
        // below the centre is one along the width.
        let quarter = Turned::new(turned(0, 0, 4, 2, 90.0));
        assert_eq!(quarter.local(2.0, 2.0), (1.0, 0.0));
        // And the point one to the right of the centre is one up its height.
        assert_eq!(quarter.local(3.0, 1.0), (0.0, -1.0));
        // At 30 degrees the width points along (cos 30, sin 30).
        let thirty = Turned::new(turned(0, 0, 4, 2, 30.0));
        let (u, v) = thirty.local(2.0 + 3f64.sqrt() / 2.0, 1.5);
        assert!((u - 1.0).abs() < 1e-12 && v.abs() < 1e-12, "{u} {v}");
    }

    #[test]
    fn sines_of_quarter_turns_are_exact() {
        assert_eq!(sin_cos(0.0), (0.0, 1.0));
        assert_eq!(sin_cos(90.0), (1.0, 0.0));
        assert_eq!(sin_cos(180.0), (0.0, -1.0));
        assert_eq!(sin_cos(-90.0), (-1.0, 0.0));
        assert_eq!(sin_cos(-180.0), (0.0, -1.0));
        let (sin, cos) = sin_cos(30.0);
        assert!((sin - 0.5).abs() < 1e-15 && (cos - 3f64.sqrt() / 2.0).abs() < 1e-15);
    }
}
