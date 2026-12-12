//! A small rectangle of pixels and the shape operations the text finder needs.

use std::collections::VecDeque;

use crate::frame::Frame;
use crate::report::AreaBox;

/// Parts of the text smaller than this are specks, not letters.
pub(crate) const MIN_SHAPE_PIXELS: usize = 8;

/// The opaque RGB pixels of one rectangle of a frame, row by row.
#[derive(Debug)]
pub(crate) struct Grid {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<[u8; 3]>,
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
    /// Copy a rectangle that lies inside the frame.
    pub(crate) fn new(frame: &Frame, area: AreaBox) -> Self {
        let rows = area.y..area.y + area.height;
        let pixels = rows
            .flat_map(|y| (area.x..area.x + area.width).map(move |x| (x, y)))
            .map(|(x, y)| {
                let pixel = frame.pixel(x, y).expect("the area is inside the frame");
                [pixel.r, pixel.g, pixel.b]
            })
            .collect();
        Self {
            width: area.width as usize,
            height: area.height as usize,
            pixels,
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

    /// The pixels up to `radius` away in every direction, including `index`.
    pub(crate) fn square(
        &self,
        index: usize,
        radius: usize,
    ) -> impl Iterator<Item = usize> + use<> {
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
    }

    /// Every pixel of a box.
    pub(crate) fn within(&self, b: Bounds) -> impl Iterator<Item = usize> + use<> {
        let width = self.width;
        (b.top..=b.bottom).flat_map(move |y| y * width + b.left..=y * width + b.right)
    }

    /// The pixels above, below, left and right.
    pub(crate) fn neighbours(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, y) = self.position(index);
        [
            (y > 0).then(|| index - self.width),
            (y + 1 < self.height).then(|| index + self.width),
            (x > 0).then(|| index - 1),
            (x + 1 < self.width).then(|| index + 1),
        ]
        .into_iter()
        .flatten()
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

    fn on_border(&self, index: usize) -> bool {
        self.neighbours(index).count() < 4
    }

    /// The 8-connected parts of `inside`, without the specks.
    pub(crate) fn shapes(&self, inside: &[bool]) -> Vec<Vec<usize>> {
        let mut shapes =
            self.connected(inside.to_vec(), |index| self.square(index, 1), |_, _| true);
        shapes.retain(|shape| shape.len() >= MIN_SHAPE_PIXELS);
        shapes
    }

    /// Groups of neighbouring pixels outside `taken`, where each step from one
    /// pixel to the next changes the colour by at most `step`.
    pub(crate) fn similar_groups(&self, taken: &[bool], step: u8) -> Vec<Vec<usize>> {
        self.connected(
            taken.iter().map(|taken| !taken).collect(),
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
