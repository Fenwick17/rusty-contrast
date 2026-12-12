//! Region grouping for failing text pixels.
//!
//! Failing pixels are bucketed into square cells of `region_gap` pixels. Cells
//! that touch (8-neighbour) are connected with union-find, and each connected
//! group becomes a region. The bounding box comes from the actual pixels, not
//! the cells, so a region never grows beyond the pixels it contains.
//!
//! Regions are sorted worst first (lowest worst ratio first). The ordering is
//! deterministic: ties break on the bounding box, then on the pixel count.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Serialize;

use crate::bands::{Severity, classify};
use crate::contrast::percentile;

/// A failing pixel and its contrast ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FailingPixel {
    /// Horizontal pixel coordinate.
    pub x: u32,
    /// Vertical pixel coordinate.
    pub y: u32,
    /// Contrast ratio at this pixel.
    pub ratio: f64,
}

/// A connected group of failing pixels.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Region {
    /// Left edge of the bounding box.
    pub x: u32,
    /// Top edge of the bounding box.
    pub y: u32,
    /// Width of the bounding box in pixels.
    pub width: u32,
    /// Height of the bounding box in pixels.
    pub height: u32,
    /// Number of failing pixels in the region.
    pub failing_pixels: usize,
    /// Lowest ratio in the region.
    pub worst_ratio: f64,
    /// Median ratio in the region.
    pub median_ratio: f64,
    /// Severity of the worst pixel in the region.
    pub severity: Severity,
}

/// Group failing pixels into regions.
///
/// `gap` is the cell size in pixels. A gap of zero is treated as one pixel so
/// the function is total; the CLI rejects zero before calling it.
///
/// The returned regions are sorted by worst ratio ascending (worst first).
#[must_use]
pub fn group_regions(pixels: &[FailingPixel], gap: u32, threshold: f64) -> Vec<Region> {
    let mut regions: Vec<Region> = group_indices(pixels, gap)
        .into_iter()
        .map(|indices| build_region(pixels, &indices, threshold))
        .collect();
    regions.sort_by(|a, b| {
        a.worst_ratio
            .total_cmp(&b.worst_ratio)
            .then_with(|| a.y.cmp(&b.y))
            .then_with(|| a.x.cmp(&b.x))
            .then_with(|| a.height.cmp(&b.height))
            .then_with(|| a.width.cmp(&b.width))
            .then_with(|| a.failing_pixels.cmp(&b.failing_pixels))
    });
    regions
}

/// Group pixel indices into connected components.
fn group_indices(pixels: &[FailingPixel], gap: u32) -> Vec<Vec<usize>> {
    if pixels.is_empty() {
        return Vec::new();
    }
    let gap = gap.max(1);

    let mut cells: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (index, pixel) in pixels.iter().enumerate() {
        cells
            .entry((pixel.x / gap, pixel.y / gap))
            .or_default()
            .push(index);
    }

    let cells: Vec<((u32, u32), Vec<usize>)> = cells.into_iter().collect();
    let index_of: BTreeMap<(u32, u32), usize> = cells
        .iter()
        .enumerate()
        .map(|(index, (cell, _))| (*cell, index))
        .collect();
    let mut union_find = UnionFind::new(cells.len());
    for (index, ((x, y), _)) in cells.iter().enumerate() {
        for dx in -1i64..=1 {
            for dy in -1i64..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (Ok(nx), Ok(ny)) = (
                    u32::try_from(i64::from(*x) + dx),
                    u32::try_from(i64::from(*y) + dy),
                ) else {
                    continue;
                };
                if let Some(&neighbour) = index_of.get(&(nx, ny)) {
                    union_find.union(index, neighbour);
                }
            }
        }
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, (_, indices)) in cells.iter().enumerate() {
        groups
            .entry(union_find.find(index))
            .or_default()
            .extend_from_slice(indices);
    }

    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    for group in &mut groups {
        group.sort_unstable();
    }
    groups.sort_by(|a, b| a[0].cmp(&b[0]));
    groups
}

/// Build a region from a non-empty set of pixel indices.
fn build_region(pixels: &[FailingPixel], indices: &[usize], threshold: f64) -> Region {
    debug_assert!(!indices.is_empty());
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut ratios = Vec::with_capacity(indices.len());
    for &index in indices {
        let pixel = pixels[index];
        min_x = min_x.min(pixel.x);
        min_y = min_y.min(pixel.y);
        max_x = max_x.max(pixel.x);
        max_y = max_y.max(pixel.y);
        ratios.push(pixel.ratio);
    }
    ratios.sort_unstable_by(f64::total_cmp);
    let worst_ratio = ratios[0];
    Region {
        x: min_x,
        y: min_y,
        width: max_x - min_x + 1,
        height: max_y - min_y + 1,
        failing_pixels: indices.len(),
        worst_ratio,
        median_ratio: percentile(&ratios, 0.5),
        severity: classify(worst_ratio, threshold),
    }
}

/// Disjoint-set forest with path compression and union by rank.
///
/// Shared with [`crate::detect`], which groups text components into lines.
pub(crate) struct UnionFind {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl UnionFind {
    pub(crate) fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
            rank: vec![0; len],
        }
    }

    pub(crate) fn find(&mut self, mut index: usize) -> usize {
        // The loop is bounded by the number of nodes. Path compression makes
        // it terminate in O(log n) in practice, and the bound keeps a broken
        // parent link from looping forever.
        for _ in 0..self.parent.len() {
            let parent = self.parent[index];
            if parent == index {
                return index;
            }
            let grandparent = self.parent[parent];
            self.parent[index] = grandparent;
            index = grandparent;
        }
        index
    }

    pub(crate) fn union(&mut self, a: usize, b: usize) {
        let root_a = self.find(a);
        let root_b = self.find(b);
        if root_a == root_b {
            return;
        }
        match self.rank[root_a].cmp(&self.rank[root_b]) {
            Ordering::Less => self.parent[root_a] = root_b,
            Ordering::Greater => self.parent[root_b] = root_a,
            Ordering::Equal => {
                self.parent[root_b] = root_a;
                self.rank[root_a] += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn find_follows_parent_links_to_the_root() {
        // Build a chain 0 -> 1 -> 2 without calling union, so the test never
        // calls find on a root. The mutant that replaces `!=` with `==` would
        // loop forever on a root, so this shape catches it without hanging.
        let mut uf = UnionFind::new(3);
        uf.parent = vec![1, 2, 2];
        assert_eq!(uf.find(0), 2);
        assert_eq!(uf.find(1), 2);
    }

    fn pixel(x: u32, y: u32, ratio: f64) -> FailingPixel {
        FailingPixel { x, y, ratio }
    }

    #[test]
    fn no_failing_pixels_gives_an_empty_list() {
        assert!(group_regions(&[], 12, 4.5).is_empty());
    }

    #[test]
    fn two_separated_rectangles_are_two_regions() {
        // Two 2x2 rectangles far apart, with different ratios.
        let mut pixels = Vec::new();
        for y in 0..2 {
            for x in 0..2 {
                pixels.push(pixel(x, y, 4.0));
            }
        }
        for y in 10..12 {
            for x in 10..12 {
                pixels.push(pixel(x, y, 2.0));
            }
        }

        let regions = group_regions(&pixels, 2, 4.5);
        assert_eq!(regions.len(), 2);

        // Worst first: the 2.0 rectangle is severe.
        assert_eq!(regions[0].x, 10);
        assert_eq!(regions[0].y, 10);
        assert_eq!(regions[0].width, 2);
        assert_eq!(regions[0].height, 2);
        assert_eq!(regions[0].failing_pixels, 4);
        assert!((regions[0].worst_ratio - 2.0).abs() < 1e-12);
        assert_eq!(regions[0].severity, Severity::Severe);

        assert_eq!(regions[1].x, 0);
        assert_eq!(regions[1].y, 0);
        assert_eq!(regions[1].width, 2);
        assert_eq!(regions[1].height, 2);
        assert_eq!(regions[1].failing_pixels, 4);
        assert!((regions[1].worst_ratio - 4.0).abs() < 1e-12);
        assert_eq!(regions[1].severity, Severity::Fail);
    }

    #[test]
    fn rectangles_closer_than_gap_merge() {
        // Two 1x1 pixels in adjacent cells merge into one region.
        let pixels = [pixel(0, 0, 4.0), pixel(2, 0, 4.0)];
        let regions = group_regions(&pixels, 3, 4.5);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].x, 0);
        assert_eq!(regions[0].y, 0);
        assert_eq!(regions[0].width, 3);
        assert_eq!(regions[0].height, 1);
        assert_eq!(regions[0].failing_pixels, 2);
    }

    #[test]
    fn rectangles_further_than_gap_stay_separate() {
        // Two 1x1 pixels in cells that do not touch.
        let pixels = [pixel(0, 0, 4.0), pixel(4, 0, 4.0)];
        let regions = group_regions(&pixels, 2, 4.5);
        assert_eq!(regions.len(), 2);
    }

    #[test]
    fn vertical_cells_are_connected() {
        // (0,0) and (0,2) are in vertically adjacent cells when gap = 2.
        let pixels = [pixel(0, 0, 4.0), pixel(0, 2, 4.0)];
        let regions = group_regions(&pixels, 2, 4.5);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].width, 1);
        assert_eq!(regions[0].height, 3);
    }

    #[test]
    fn diagonal_cells_are_connected() {
        // (0,0) and (2,2) are in diagonally adjacent cells when gap = 2.
        let pixels = [pixel(0, 0, 4.0), pixel(2, 2, 4.0)];
        let regions = group_regions(&pixels, 2, 4.5);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].width, 3);
        assert_eq!(regions[0].height, 3);
    }

    #[test]
    fn non_square_image_regions_away_from_origin() {
        // 7x5 image; a 2x2 block at (4,1) and a single pixel at (6,4).
        let mut pixels = Vec::new();
        for y in 1..3 {
            for x in 4..6 {
                pixels.push(pixel(x, y, 3.0));
            }
        }
        pixels.push(pixel(6, 4, 2.0));

        let regions = group_regions(&pixels, 1, 4.5);
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].x, 6);
        assert_eq!(regions[0].y, 4);
        assert_eq!(regions[0].width, 1);
        assert_eq!(regions[0].height, 1);
        assert_eq!(regions[1].x, 4);
        assert_eq!(regions[1].y, 1);
        assert_eq!(regions[1].width, 2);
        assert_eq!(regions[1].height, 2);
    }

    #[test]
    fn output_is_deterministic() {
        let pixels = [
            pixel(0, 0, 3.0),
            pixel(1, 0, 3.0),
            pixel(10, 10, 2.0),
            pixel(11, 10, 2.0),
        ];
        let first = group_regions(&pixels, 2, 4.5);
        let second = group_regions(&pixels, 2, 4.5);
        assert_eq!(first, second);
    }

    #[test]
    fn union_by_rank_keeps_trees_shallow() {
        // Union by rank should raise the rank of the surviving root. A mutant
        // that multiplies the rank by one leaves it at zero and fails here.
        let mut union_find = UnionFind::new(4);
        union_find.union(0, 1);
        union_find.union(2, 3);
        union_find.union(0, 2);
        let root = union_find.find(0);
        assert_eq!(union_find.rank[root], 2);
    }

    #[test]
    fn zero_gap_is_treated_as_one_pixel() {
        let pixels = [pixel(0, 0, 4.0), pixel(1, 0, 4.0)];
        let regions = group_regions(&pixels, 0, 4.5);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].failing_pixels, 2);
    }

    #[test]
    fn median_ratio_is_reported() {
        let pixels = [pixel(0, 0, 2.0), pixel(1, 0, 3.0), pixel(2, 0, 4.0)];
        let regions = group_regions(&pixels, 1, 4.5);
        assert_eq!(regions.len(), 1);
        assert!((regions[0].median_ratio - 3.0).abs() < 1e-12);
    }

    proptest! {
        #[test]
        fn every_pixel_belongs_to_exactly_one_region(
            pixels in prop::collection::vec(
                (0u32..40, 0u32..40, 1.0f64..21.0),
                0..80,
            ),
            gap in 1u32..12,
        ) {
            let pixels: Vec<FailingPixel> = pixels
                .into_iter()
                .map(|(x, y, ratio)| pixel(x, y, ratio))
                .collect();
            let groups = group_indices(&pixels, gap);
            let mut seen = vec![false; pixels.len()];
            for group in &groups {
                for &index in group {
                    prop_assert!(!seen[index], "pixel {index} appears in more than one region");
                    seen[index] = true;
                }
            }
            prop_assert!(seen.iter().all(|&value| value));
        }

        #[test]
        fn region_pixel_counts_sum_to_total(
            pixels in prop::collection::vec(
                (0u32..40, 0u32..40, 1.0f64..21.0),
                0..80,
            ),
            gap in 1u32..12,
        ) {
            let pixels: Vec<FailingPixel> = pixels
                .into_iter()
                .map(|(x, y, ratio)| pixel(x, y, ratio))
                .collect();
            let regions = group_regions(&pixels, gap, 4.5);
            let total: usize = regions.iter().map(|region| region.failing_pixels).sum();
            prop_assert_eq!(total, pixels.len());
        }

        #[test]
        fn bounding_box_contains_all_region_pixels(
            pixels in prop::collection::vec(
                (0u32..40, 0u32..40, 1.0f64..21.0),
                0..80,
            ),
            gap in 1u32..12,
        ) {
            let pixels: Vec<FailingPixel> = pixels
                .into_iter()
                .map(|(x, y, ratio)| pixel(x, y, ratio))
                .collect();
            for group in group_indices(&pixels, gap) {
                let region = build_region(&pixels, &group, 4.5);
                for &index in &group {
                    let pixel = pixels[index];
                    prop_assert!(pixel.x >= region.x);
                    prop_assert!(pixel.y >= region.y);
                    prop_assert!(pixel.x < region.x + region.width);
                    prop_assert!(pixel.y < region.y + region.height);
                }
            }
        }
    }
}
