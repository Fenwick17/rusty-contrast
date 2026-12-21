//! A small rectangle of pixels and the shape operations the text finder needs.

use std::collections::VecDeque;

use crate::report::AreaBox;
use crate::rotated::Picture;

/// Parts of the text smaller than this are specks, not letters.
pub(crate) const MIN_SHAPE_PIXELS: usize = 8;

/// The opaque RGB pixels of one rectangle of a picture, row by row.
///
/// In the upright copy of a turned area some pixels come from outside the
/// image. They are treated as pixels beyond the side of the grid are: they are
/// no one's neighbours and are in no square.
#[derive(Debug)]
pub(crate) struct Grid {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<[u8; 3]>,
    /// Which pixels come from outside the image. Their colour is black.
    pub(crate) outside: Vec<bool>,
}

/// How many chosen pixels lie above and to the left of every point, which gives
/// the number in any box without looking at its pixels.
pub(crate) struct Counts {
    across: usize,
    above_left: Vec<usize>,
}

impl Counts {
    pub(crate) fn within(&self, b: Bounds) -> usize {
        let at = |x: usize, y: usize| self.above_left[y * self.across + x];
        at(b.right + 1, b.bottom + 1) + at(b.left, b.top)
            - at(b.left, b.bottom + 1)
            - at(b.right + 1, b.top)
    }
}

/// The largest difference between two colours in any one channel.
pub(crate) fn distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    let [r, g, bl] = std::array::from_fn(|channel| a[channel].abs_diff(b[channel]));
    r.max(g).max(bl)
}

/// The middle value of each channel (the upper one of an even count).
pub(crate) fn median(colours: impl Iterator<Item = [u8; 3]>) -> Option<[u8; 3]> {
    let colours: Vec<[u8; 3]> = colours.collect();
    if colours.is_empty() {
        return None;
    }
    Some(std::array::from_fn(|channel| {
        let mut values: Vec<u8> = colours.iter().map(|colour| colour[channel]).collect();
        upper_middle(&mut values)
    }))
}

/// The middle of a list that is not empty (the upper one of an even count).
pub(crate) fn upper_middle(values: &mut [u8]) -> u8 {
    let middle = values.len() / 2;
    *values.select_nth_unstable(middle).1
}

/// The smallest box round some pixels, with inclusive edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bounds {
    pub(crate) left: usize,
    pub(crate) right: usize,
    pub(crate) top: usize,
    pub(crate) bottom: usize,
}

impl Bounds {
    pub(crate) fn width(&self) -> usize {
        self.right - self.left + 1
    }

    pub(crate) fn height(&self) -> usize {
        self.bottom - self.top + 1
    }

    pub(crate) fn overlaps(&self, other: Self) -> bool {
        self.left <= other.right
            && other.left <= self.right
            && self.top <= other.bottom
            && other.top <= self.bottom
    }

    pub(crate) fn contains(&self, (x, y): (usize, usize)) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }
}

impl Grid {
    /// Copy a rectangle that lies inside the picture.
    pub(crate) fn new(picture: &impl Picture, area: AreaBox) -> Self {
        let rows = area.y..area.y + area.height;
        let read: Vec<Option<[u8; 3]>> = rows
            .flat_map(|y| (area.x..area.x + area.width).map(move |x| (x, y)))
            .map(|(x, y)| picture.at(x, y))
            .collect();
        Self {
            width: area.width as usize,
            height: area.height as usize,
            pixels: read.iter().map(|pixel| pixel.unwrap_or([0; 3])).collect(),
            outside: read.iter().map(Option::is_none).collect(),
        }
    }

    pub(crate) fn bounds_of_all(&self) -> Bounds {
        Bounds {
            left: 0,
            right: self.width - 1,
            top: 0,
            bottom: self.height - 1,
        }
    }

    pub(crate) fn position(&self, index: usize) -> (usize, usize) {
        (index % self.width, index / self.width)
    }

    /// The pixels up to `radius` away in every direction, including `index`,
    /// that are in the image.
    pub(crate) fn square(&self, index: usize, radius: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = self.position(index);
        self.within(
            Bounds {
                left: x,
                right: x,
                top: y,
                bottom: y,
            }
            .grown(radius, self),
        )
        .filter(|&near| !self.outside[near])
    }

    /// Every pixel of a box.
    pub(crate) fn within(&self, b: Bounds) -> impl Iterator<Item = usize> + use<> {
        let width = self.width;
        (b.top..=b.bottom).flat_map(move |y| y * width + b.left..=y * width + b.right)
    }

    /// The pixels above, below, left and right that are in the image.
    pub(crate) fn neighbours(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = self.position(index);
        [
            (y > 0).then(|| index - self.width),
            (y + 1 < self.height).then(|| index + self.width),
            (x > 0).then(|| index - 1),
            (x + 1 < self.width).then(|| index + 1),
        ]
        .into_iter()
        .flatten()
        .filter(|&next| !self.outside[next])
    }

    pub(crate) fn median(&self, indices: impl Iterator<Item = usize>) -> Option<[u8; 3]> {
        median(indices.map(|index| self.pixels[index]))
    }

    pub(crate) fn bounds(&self, indices: &[usize]) -> Option<Bounds> {
        let (&first, rest) = indices.split_first()?;
        let (x, y) = self.position(first);
        let start = Bounds {
            left: x,
            right: x,
            top: y,
            bottom: y,
        };
        Some(rest.iter().fold(start, |b, &index| {
            let (x, y) = self.position(index);
            Bounds {
                left: b.left.min(x),
                right: b.right.max(x),
                top: b.top.min(y),
                bottom: b.bottom.max(y),
            }
        }))
    }

    /// For every pixel, how many steps it is to the nearest pixel outside
    /// `inside`. Beyond the grid counts as outside, so this is how deep a pixel
    /// sits in its stroke.
    pub(crate) fn depth(&self, inside: &[bool]) -> Vec<usize> {
        let mut depth = vec![0; inside.len()];
        let mut layer: Vec<usize> = (0..inside.len())
            .filter(|&index| {
                inside[index]
                    && (self.on_border(index) || self.square(index, 1).any(|near| !inside[near]))
            })
            .collect();
        let mut steps = 0;
        while !layer.is_empty() {
            steps += 1;
            for &index in &layer {
                depth[index] = steps;
            }
            let mut next: Vec<usize> = (layer.iter())
                .flat_map(|&index| self.square(index, 1))
                .filter(|&near| inside[near] && depth[near] == 0)
                .collect();
            next.sort_unstable();
            next.dedup();
            layer = next;
        }
        depth
    }

    /// Whether one of the eight pixels round `index` is beyond the grid or
    /// outside the image. In a grid with no outside pixels this is a pixel on
    /// the side of the grid.
    fn on_border(&self, index: usize) -> bool {
        self.square(index, 1).count() < 9
    }

    /// The 8-connected parts of `inside`, without the specks.
    pub(crate) fn shapes(&self, inside: &[bool]) -> Vec<Vec<usize>> {
        let mut shapes =
            self.connected(inside.to_vec(), |index| self.square(index, 1), |_, _| true);
        shapes.retain(|shape| shape.len() >= MIN_SHAPE_PIXELS);
        shapes
    }

    /// Groups of neighbouring pixels outside `taken`, where each step from one
    /// pixel to the next changes the colour by at most `step`. Pixels from
    /// outside the image are in no group.
    pub(crate) fn similar_groups(&self, taken: &[bool], step: u8) -> Vec<Vec<usize>> {
        self.connected(
            (taken.iter().zip(&self.outside))
                .map(|(&taken, &outside)| !taken && !outside)
                .collect(),
            |index| self.neighbours(index),
            |a, b| distance(self.pixels[a], self.pixels[b]) <= step,
        )
    }

    /// Prepare to count pixels of `inside` in many boxes.
    pub(crate) fn counts(&self, inside: &[bool]) -> Counts {
        let across = self.width + 1;
        let mut above_left = vec![0; across * (self.height + 1)];
        for (index, &is_inside) in inside.iter().enumerate() {
            let (x, y) = self.position(index);
            let at = (y + 1) * across + x + 1;
            above_left[at] = above_left[at - 1] + above_left[at - across]
                - above_left[at - across - 1]
                + usize::from(is_inside);
        }
        Counts { across, above_left }
    }

    /// Split the `waiting` pixels into connected groups.
    fn connected<I: Iterator<Item = usize>>(
        &self,
        mut waiting: Vec<bool>,
        around: impl Fn(usize) -> I,
        joined: impl Fn(usize, usize) -> bool,
    ) -> Vec<Vec<usize>> {
        let mut groups = Vec::new();
        for start in 0..waiting.len() {
            if !std::mem::take(&mut waiting[start]) {
                continue;
            }
            let mut group = Vec::new();
            let mut queue = VecDeque::from([start]);
            while let Some(index) = queue.pop_front() {
                group.push(index);
                for next in around(index) {
                    if waiting[next] && joined(index, next) {
                        waiting[next] = false;
                        queue.push_back(next);
                    }
                }
            }
            groups.push(group);
        }
        groups
    }

    /// For every pixel, the nearest pixel of `text` and how far away it is.
    /// `None` when there is no text.
    pub(crate) fn nearest(&self, text: &[bool]) -> Vec<Option<(usize, usize)>> {
        let mut nearest: Vec<Option<(usize, usize)>> = (text.iter().enumerate())
            .map(|(index, &is_text)| is_text.then_some((index, 0)))
            .collect();
        let mut queue: VecDeque<usize> = (0..text.len()).filter(|&index| text[index]).collect();
        while let Some(index) = queue.pop_front() {
            let Some((source, far)) = nearest[index] else {
                continue;
            };
            for next in self.square(index, 1) {
                if nearest[next].is_none() {
                    nearest[next] = Some((source, far + 1));
                    queue.push_back(next);
                }
            }
        }
        nearest
    }

    /// For every pixel, the nearest pixel of `text` by straight distance. Of
    /// equals, the upper one, then the left one. `None` when there is no text.
    pub(crate) fn nearest_straight(&self, text: &[bool]) -> Vec<Option<usize>> {
        // The nearest in each pixel's own row first.
        let mut in_row: Vec<Option<usize>> = vec![None; text.len()];
        for start in (0..text.len()).step_by(self.width) {
            let row = start..start + self.width;
            let mut last = None;
            for index in row.clone() {
                last = if text[index] { Some(index) } else { last };
                in_row[index] = last;
            }
            let mut next = None;
            for index in row.rev() {
                next = if text[index] { Some(index) } else { next };
                let nearer =
                    |next: usize| in_row[index].is_none_or(|last| next - index < index - last);
                if next.is_some_and(nearer) {
                    in_row[index] = next;
                }
            }
        }
        // Then, down each column, the row that is best from where on.
        let mut nearest = vec![None; text.len()];
        for x in 0..self.width {
            let at = |y: i64| y as usize * self.width + x;
            // How far row `y` has its text to the side, squared.
            let beside = |y: i64| (in_row[at(y)]).map(|text| (text.abs_diff(at(y)) as i64).pow(2));
            let mut best: Vec<(i64, i64)> = Vec::new();
            for y in 0..self.height as i64 {
                let Some(own) = beside(y) else {
                    continue;
                };
                let squared = |row: i64, from: i64| beside(row).unwrap_or(0) + (row - from).pow(2);
                while let Some(&(upper, start)) = best.last()
                    && squared(y, start) < squared(upper, start)
                {
                    best.pop();
                }
                // The upper row is at least as near down to some row.
                let start = best.last().map_or(0, |&(upper, _)| {
                    let more = own + y * y - squared(upper, 0);
                    more.div_euclid(2 * (y - upper)) + 1
                });
                best.push((y, start));
            }
            let mut best = best.into_iter().peekable();
            let mut current = None;
            for y in 0..self.height as i64 {
                while let Some((row, _)) = best.next_if(|&(_, start)| start <= y) {
                    current = in_row[at(row)];
                }
                nearest[at(y)] = current;
            }
        }
        nearest
    }
}

impl Bounds {
    /// The box with `by` more pixels on every side, kept inside the grid.
    pub(crate) fn grown(self, by: usize, grid: &Grid) -> Self {
        Self {
            left: self.left.saturating_sub(by),
            right: (self.right + by).min(grid.width - 1),
            top: self.top.saturating_sub(by),
            bottom: (self.bottom + by).min(grid.height - 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    const B: [u8; 3] = [0, 0, 0];
    const W: [u8; 3] = [255, 255, 255];

    /// A grid and mask from rows of text, `#` for inside.
    fn picture(rows: &[&str]) -> (Grid, Vec<bool>) {
        let inside: Vec<bool> = rows.concat().chars().map(|c| c == '#').collect();
        let grid = Grid {
            width: rows[0].len(),
            height: rows.len(),
            pixels: inside.iter().map(|&i| if i { W } else { B }).collect(),
            outside: vec![false; inside.len()],
        };
        (grid, inside)
    }

    #[test]
    fn grid_copies_only_the_asked_rectangle() {
        // 4x3 frame where red is x and green is y.
        let bytes: Vec<u8> = (0..3u8)
            .flat_map(|y| (0..4u8).flat_map(move |x| [x, y, 7, 255]))
            .collect();
        let frame = Frame::new(4, 3, &bytes).expect("frame");
        let area = AreaBox {
            x: 1,
            y: 1,
            width: 2,
            height: 2,
            angle: 0.0,
        };
        let grid = Grid::new(&frame, area);
        assert_eq!((grid.width, grid.height), (2, 2));
        assert_eq!(grid.pixels, [[1, 1, 7], [2, 1, 7], [1, 2, 7], [2, 2, 7]]);
    }

    #[test]
    fn distance_is_the_largest_channel_difference() {
        assert_eq!(distance([10, 20, 30], [13, 20, 30]), 3);
        assert_eq!(distance([10, 20, 30], [10, 15, 30]), 5);
        assert_eq!(distance([10, 20, 30], [11, 22, 39]), 9);
        assert_eq!(distance([1, 2, 3], [1, 2, 3]), 0);
    }

    #[test]
    fn medians_take_the_middle_or_the_upper_of_two() {
        assert_eq!(upper_middle(&mut [9, 1, 5]), 5);
        assert_eq!(upper_middle(&mut [9, 1, 5, 7]), 7);
        assert_eq!(upper_middle(&mut [4]), 4);
        // Each channel on its own.
        let colours = [[1, 30, 5], [2, 10, 5], [3, 20, 9]];
        assert_eq!(median(colours.into_iter()), Some([2, 20, 5]));
        assert_eq!(median(std::iter::empty()), None);
    }

    #[test]
    fn bounds_measure_hold_and_overlap() {
        let b = Bounds {
            left: 2,
            right: 4,
            top: 1,
            bottom: 5,
        };
        assert_eq!((b.width(), b.height()), (3, 5));
        for inside in [(2, 1), (4, 5), (3, 3)] {
            assert!(b.contains(inside), "{inside:?}");
        }
        for outside in [(1, 3), (5, 3), (3, 0), (3, 6)] {
            assert!(!b.contains(outside), "{outside:?}");
        }
        let at = |left, right, top, bottom| Bounds {
            left,
            right,
            top,
            bottom,
        };
        for touching in [at(4, 9, 5, 9), at(0, 2, 0, 1), at(3, 3, 3, 3)] {
            assert!(b.overlaps(touching), "{touching:?}");
            assert!(touching.overlaps(b), "{touching:?}");
        }
        for apart in [
            at(5, 9, 1, 5),
            at(0, 1, 1, 5),
            at(2, 4, 6, 9),
            at(2, 4, 0, 0),
        ] {
            assert!(!b.overlaps(apart), "{apart:?}");
            assert!(!apart.overlaps(b), "{apart:?}");
        }
    }

    #[test]
    fn squares_and_boxes_stop_at_the_edges() {
        let (grid, _) = picture(&["....", "....", "...."]);
        // Index 5 is (1, 1).
        assert_eq!(grid.position(6), (2, 1));
        assert_eq!(
            grid.square(5, 1).collect::<Vec<_>>(),
            [0, 1, 2, 4, 5, 6, 8, 9, 10]
        );
        assert_eq!(grid.square(11, 1).collect::<Vec<_>>(), [6, 7, 10, 11]);
        assert_eq!(grid.square(5, 9).count(), 12);
        assert_eq!(grid.within(grid.bounds_of_all()).count(), 12);
    }

    #[test]
    fn neighbours_are_the_four_sides_inside_the_grid() {
        let (grid, _) = picture(&["...", "...", "..."]);
        let sorted = |index| {
            let mut all: Vec<usize> = grid.neighbours(index).collect();
            all.sort_unstable();
            all
        };
        assert_eq!(sorted(4), [1, 3, 5, 7]);
        assert_eq!(sorted(0), [1, 3]);
        assert_eq!(sorted(8), [5, 7]);
        assert_eq!(sorted(2), [1, 5]);
    }

    #[test]
    fn bounds_of_pixels_hold_them_all() {
        let (grid, _) = picture(&["....", "....", "...."]);
        // (3, 0), (1, 1) and (2, 2).
        assert_eq!(
            grid.bounds(&[3, 5, 10]),
            Some(Bounds {
                left: 1,
                right: 3,
                top: 0,
                bottom: 2
            })
        );
        assert_eq!(grid.bounds(&[]), None);
    }

    #[test]
    fn depth_counts_steps_from_the_outside() {
        let (grid, inside) = picture(&[
            ".......", //
            ".#####.", ".#####.", ".#####.", ".#####.", ".#####.", ".......",
        ]);
        #[rustfmt::skip]
        let expected = [
            0, 0, 0, 0, 0, 0, 0,
            0, 1, 1, 1, 1, 1, 0,
            0, 1, 2, 2, 2, 1, 0,
            0, 1, 2, 3, 2, 1, 0,
            0, 1, 2, 2, 2, 1, 0,
            0, 1, 1, 1, 1, 1, 0,
            0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(grid.depth(&inside), expected);
    }

    #[test]
    fn beyond_the_grid_counts_as_outside_for_depth() {
        let (grid, inside) = picture(&["###", "###", "###"]);
        assert_eq!(grid.depth(&inside), [1, 1, 1, 1, 2, 1, 1, 1, 1]);
    }

    /// [`picture`], where `o` is a pixel from outside the image.
    fn picture_with_holes(rows: &[&str]) -> (Grid, Vec<bool>) {
        let (mut grid, inside) = picture(rows);
        grid.outside = rows.concat().chars().map(|c| c == 'o').collect();
        (grid, inside)
    }

    /// A white picture whose listed pixels are outside the image.
    struct Holes {
        width: u32,
        height: u32,
        holes: Vec<(u32, u32)>,
    }

    impl Picture for Holes {
        fn width(&self) -> u32 {
            self.width
        }

        fn height(&self) -> u32 {
            self.height
        }

        fn at(&self, x: u32, y: u32) -> Option<[u8; 3]> {
            (!self.holes.contains(&(x, y))).then_some(W)
        }
    }

    #[test]
    fn a_grid_marks_the_pixels_from_outside_the_image_and_makes_them_black() {
        let holes = Holes {
            width: 4,
            height: 3,
            holes: vec![(1, 1), (3, 2)],
        };
        let area = AreaBox {
            x: 1,
            y: 1,
            width: 3,
            height: 2,
            angle: 0.0,
        };
        let grid = Grid::new(&holes, area);
        assert_eq!(grid.outside, [true, false, false, false, false, true]);
        assert_eq!(grid.pixels, [B, W, W, W, W, B]);
    }

    #[test]
    fn outside_pixels_are_no_neighbours_and_in_no_square() {
        let (grid, _) = picture_with_holes(&[".o.", "o..", "..."]);
        // The middle pixel, 4, has neighbours 1, 3, 5 and 7; 1 and 3 are gone.
        assert_eq!(grid.neighbours(4).collect::<Vec<_>>(), [7, 5]);
        assert_eq!(grid.square(4, 1).collect::<Vec<_>>(), [0, 2, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn outside_pixels_count_as_outside_for_depth_also_at_a_corner() {
        // Without the hole, pixel 6 (row 1, column 1) would be 2 deep and the
        // middle 3, as in `depth_counts_steps_from_the_outside`. The hole
        // touches pixel 6 only at a corner, and that makes it the edge of the
        // stroke, 1 deep, so the middle, next to it, is 2 deep.
        let (grid, inside) = picture_with_holes(&["o####", "#####", "#####", "#####", "#####"]);
        #[rustfmt::skip]
        let expected = [
            0, 1, 1, 1, 1,
            1, 1, 2, 2, 1,
            1, 2, 2, 2, 1,
            1, 2, 2, 2, 1,
            1, 1, 1, 1, 1,
        ];
        assert_eq!(grid.depth(&inside), expected);
    }

    #[test]
    fn outside_pixels_never_join_a_group_or_make_a_path() {
        // Outside pixels are black. Two black pixels with a hole between them
        // are two groups, and the hole is in neither.
        let (grid, _) = picture_with_holes(&[".o."]);
        assert_eq!(grid.similar_groups(&[false; 3], 0), [vec![0], vec![2]]);
        // Pixel 0 is text, and every pixel round it is outside, so no other
        // pixel can be reached from it. Pixel 8 would be 2 away through 4.
        let (grid, inside) = picture_with_holes(&["#o.", "oo.", "..."]);
        assert_eq!(grid.nearest(&inside)[8], None);
    }

    #[test]
    fn shapes_join_at_corners_and_leave_out_specks() {
        let (grid, inside) = picture(&[
            "####....#",
            "....####.", // Joined to the first row only at a corner.
            ".........",
            "#######..", // Seven pixels: one too few.
        ]);
        let shapes = grid.shapes(&inside);
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].len(), 9);
    }

    #[test]
    fn similar_groups_split_where_the_colour_jumps() {
        let grey = |v: u8| [v, v, v];
        let grid = Grid {
            width: 6,
            height: 1,
            pixels: vec![grey(0), grey(8), grey(16), grey(25), grey(30), grey(30)],
            outside: vec![false; 6],
        };
        let taken = [false, false, false, false, false, true];
        // Steps of 8 join, the step of 9 does not, and taken pixels are left out.
        assert_eq!(grid.similar_groups(&taken, 8), [vec![0, 1, 2], vec![3, 4]]);
    }

    #[test]
    fn similar_groups_do_not_join_at_corners() {
        let (grid, _) = picture(&["#.", ".#"]);
        assert_eq!(grid.similar_groups(&[false; 4], 0).len(), 4);
    }

    #[test]
    fn the_nearest_by_straight_distance_is_not_the_fewest_steps_away() {
        // From (0, 0), (3, 3) is 4.24 away and (4, 0) is 4.
        let (grid, text) = picture(&["....#", ".....", ".....", "...#."]);
        let nearest = grid.nearest_straight(&text);
        assert_eq!(nearest[0], Some(4));
        // (2, 2) is 1.41 from (3, 3), and (4, 2) also, against 2 from (4, 0).
        assert_eq!((nearest[12], nearest[14]), (Some(18), Some(18)));
        assert_eq!(nearest[18], Some(18));
        assert_eq!(grid.nearest_straight(&[false; 20]), vec![None; 20]);
    }

    #[test]
    fn of_equally_near_text_the_upper_then_the_left_one_is_nearest() {
        let (grid, text) = picture(&["#.#", "...", "#.#"]);
        let nearest = grid.nearest_straight(&text);
        assert_eq!(nearest[4], Some(0));
        assert_eq!((nearest[1], nearest[7]), (Some(0), Some(6)));
        assert_eq!((nearest[3], nearest[5]), (Some(0), Some(2)));
    }

    #[test]
    fn the_nearest_by_straight_distance_is_found_everywhere() {
        // Against looking at every text pixel, in patterns thin to dense.
        for every in [2, 3, 7, 13, 41, 97] {
            for (width, height) in [(1, 30), (30, 1), (17, 11)] {
                let text: Vec<bool> = (0..width * height)
                    .map(|index| (index * index + 3 * index + 5) % every == 0)
                    .collect();
                let rows: Vec<String> = (text.chunks(width))
                    .map(|row| row.iter().map(|&t| if t { '#' } else { '.' }).collect())
                    .collect();
                let (grid, _) = picture(&rows.iter().map(String::as_str).collect::<Vec<_>>());
                let squared = |a: usize, b: usize| {
                    let ((ax, ay), (bx, by)) = (grid.position(a), grid.position(b));
                    ax.abs_diff(bx).pow(2) + ay.abs_diff(by).pow(2)
                };
                // The first of the least, in the order of the grid.
                let expected: Vec<Option<usize>> = (0..text.len())
                    .map(|index| {
                        (0..text.len())
                            .filter(|&other| text[other])
                            .min_by_key(|&other| squared(index, other))
                    })
                    .collect();
                assert_eq!(grid.nearest_straight(&text), expected);
            }
        }
    }

    #[test]
    fn the_nearer_side_of_a_row_is_nearest() {
        // From 1, the text at 0 is 1 away and that at 4 is 3; from 3, the
        // other way round.
        let (grid, text) = picture(&["#...#"]);
        let nearest = grid.nearest_straight(&text);
        assert_eq!(nearest, vec![Some(0), Some(0), Some(0), Some(4), Some(4)]);
    }

    #[test]
    fn the_nearest_by_straight_distance_is_found_in_scattered_text() {
        // Against looking at every text pixel, with text scattered by a simple
        // number sequence so that most pixels have text on both sides.
        for every in [2, 3, 5, 9] {
            for (width, height) in [(30, 1), (17, 11), (9, 23)] {
                let mut state: u32 = 12_345;
                let text: Vec<bool> = (0..width * height)
                    .map(|_| {
                        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                        (state >> 16).is_multiple_of(every)
                    })
                    .collect();
                let rows: Vec<String> = (text.chunks(width))
                    .map(|row| row.iter().map(|&t| if t { '#' } else { '.' }).collect())
                    .collect();
                let (grid, _) = picture(&rows.iter().map(String::as_str).collect::<Vec<_>>());
                let squared = |a: usize, b: usize| {
                    let ((ax, ay), (bx, by)) = (grid.position(a), grid.position(b));
                    ax.abs_diff(bx).pow(2) + ay.abs_diff(by).pow(2)
                };
                let expected: Vec<Option<usize>> = (0..text.len())
                    .map(|index| {
                        (0..text.len())
                            .filter(|&other| text[other])
                            .min_by_key(|&other| squared(index, other))
                    })
                    .collect();
                assert!(text.iter().any(|&t| t), "{every} {width}x{height}");
                assert_eq!(grid.nearest_straight(&text), expected);
            }
        }
    }

    #[test]
    fn nearest_gives_the_closest_text_and_how_far_it_is() {
        let (grid, inside) = picture(&["#.....#"]);
        let nearest = grid.nearest(&inside);
        assert_eq!(nearest[0], Some((0, 0)));
        assert_eq!(nearest[2], Some((0, 2)));
        assert_eq!(nearest[4], Some((6, 2)));
        // Diagonal steps count as one.
        let (grid, inside) = picture(&["#...", "....", "...."]);
        assert_eq!(grid.nearest(&inside)[10], Some((0, 2)));
        assert_eq!(grid.nearest(&[false; 12]), vec![None; 12]);
    }

    #[test]
    fn counts_give_the_number_in_any_box() {
        let (grid, inside) = picture(&["#.#.", ".##.", "#..#"]);
        let counts = grid.counts(&inside);
        assert_eq!(counts.within(grid.bounds_of_all()), 6);
        for (index, &is_inside) in inside.iter().enumerate() {
            let (x, y) = grid.position(index);
            let one = Bounds {
                left: x,
                right: x,
                top: y,
                bottom: y,
            };
            assert_eq!(counts.within(one), usize::from(is_inside), "{index}");
        }
        // Columns 1 and 2 of the first two rows: `.#` over `##`.
        let middle = Bounds {
            left: 1,
            right: 2,
            top: 0,
            bottom: 1,
        };
        assert_eq!(counts.within(middle), 3);
    }
}
