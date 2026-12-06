//! Pure large-text refinement prototype for the detector evaluation.
//!
//! The method and every constant are documented in `docs/DETECTOR-EVAL.md`
//! (Slice 5c.2-1c) and were fixed before the experiment was run. This module
//! has no IO, no threads and no clock: it takes a raw RGB buffer and seed boxes
//! and returns refined boxes. It is a prototype in the evaluation tool only;
//! `framecheck-core` is untouched.

use std::collections::BTreeMap;

use detector_eval_corpus::BoxRect;

/// Per-channel text tolerance, shared with `framecheck-core`.
pub const TEXT_TOLERANCE: u8 = 12;
/// Ring expansion as a fraction of the seed height.
pub const RING_MARGIN: f64 = 0.5;
/// Bits per channel used for colour clustering.
pub const QUANT_BITS: u32 = 4;
/// Minimum share of the seed a cluster needs to be a text candidate.
pub const MIN_CLUSTER_SHARE: f64 = 0.05;
/// Maximum horizontal gap, as a fraction of the seed height.
pub const MAX_GAP: f64 = 1.0;
/// Minimum area of a mask component, in pixels.
pub const MIN_COMPONENT_AREA: usize = 4;
/// Maximum refined height, as a multiple of the seed height.
pub const MAX_HEIGHT_FACTOR: f64 = 1.5;

#[derive(Debug, Clone, Copy, Default)]
struct Cluster {
    count: usize,
    sum_r: u64,
    sum_g: u64,
    sum_b: u64,
}

impl Cluster {
    fn add(&mut self, r: u8, g: u8, b: u8) {
        self.count += 1;
        self.sum_r += u64::from(r);
        self.sum_g += u64::from(g);
        self.sum_b += u64::from(b);
    }

    fn mean(self) -> (u8, u8, u8) {
        let count = self.count.max(1) as u64;
        (
            ((self.sum_r + count / 2) / count) as u8,
            ((self.sum_g + count / 2) / count) as u8,
            ((self.sum_b + count / 2) / count) as u8,
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct Component {
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
    area: usize,
}

/// A seed-cluster candidate: `(distance, count, quantised key, mean colour)`.
type TextCandidate = (f64, usize, u32, (u8, u8, u8));

/// Refine every seed box. A seed that cannot be refined is returned unchanged.
#[must_use]
pub fn refine_boxes(rgb: &[u8], width: u32, height: u32, seeds: &[BoxRect]) -> Vec<BoxRect> {
    seeds
        .iter()
        .map(|seed| refine_box(rgb, width, height, seed))
        .collect()
}

/// Refine one seed box.
#[must_use]
pub fn refine_box(rgb: &[u8], width: u32, height: u32, seed: &BoxRect) -> BoxRect {
    let w = width as usize;
    let h_img = height as usize;
    if w == 0 || h_img == 0 || rgb.len() < w * h_img * 3 {
        return *seed;
    }
    let x0 = seed.x.floor().max(0.0) as usize;
    let y0 = seed.y.floor().max(0.0) as usize;
    let x1 = (seed.right().ceil().max(0.0) as usize).min(w);
    let y1 = (seed.bottom().ceil().max(0.0) as usize).min(h_img);
    if x1 <= x0 || y1 <= y0 {
        return *seed;
    }
    let band_height = y1 - y0;

    // The ring around the seed, expanded by half the seed height.
    let margin = (RING_MARGIN * band_height as f64).round() as usize;
    let rx0 = x0.saturating_sub(margin);
    let rx1 = (x1 + margin).min(w);
    let ry0 = y0.saturating_sub(margin);
    let ry1 = (y1 + margin).min(h_img);

    let mut seed_clusters: BTreeMap<u32, Cluster> = BTreeMap::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let (r, g, b) = pixel(rgb, w, x, y);
            seed_clusters
                .entry(quantise(r, g, b))
                .or_default()
                .add(r, g, b);
        }
    }
    let seed_total = (x1 - x0) * (y1 - y0);

    let mut ring_clusters: BTreeMap<u32, Cluster> = BTreeMap::new();
    for y in ry0..ry1 {
        for x in rx0..rx1 {
            if x >= x0 && x < x1 && y >= y0 && y < y1 {
                continue;
            }
            let (r, g, b) = pixel(rgb, w, x, y);
            ring_clusters
                .entry(quantise(r, g, b))
                .or_default()
                .add(r, g, b);
        }
    }
    let Some((&ring_key, _)) = ring_clusters
        .iter()
        .max_by(|a, b| a.1.count.cmp(&b.1.count).then_with(|| b.0.cmp(a.0)))
    else {
        return *seed;
    };
    let ring_colour = ring_clusters[&ring_key].mean();

    // The dominant seed cluster that differs most from the ring.
    let mut best: Option<TextCandidate> = None;
    for (&key, cluster) in &seed_clusters {
        let share = cluster.count as f64 / seed_total as f64;
        if share < MIN_CLUSTER_SHARE {
            continue;
        }
        let colour = cluster.mean();
        let distance = colour_distance(colour, ring_colour);
        let better = match best {
            None => true,
            Some((best_distance, best_count, best_key, _)) => {
                distance > best_distance
                    || (distance == best_distance
                        && (cluster.count > best_count
                            || (cluster.count == best_count && key < best_key)))
            }
        };
        if better {
            best = Some((distance, cluster.count, key, colour));
        }
    }
    let Some((_, _, _, text_colour)) = best else {
        return *seed;
    };

    // A mask of pixels within the text tolerance, restricted to the band.
    let band_width = w;
    let mut mask = vec![false; band_width * band_height];
    for y in 0..band_height {
        for x in 0..band_width {
            let (r, g, b) = pixel(rgb, w, x, y + y0);
            if within(r, g, b, text_colour, TEXT_TOLERANCE) {
                mask[y * band_width + x] = true;
            }
        }
    }
    let components = components(&mask, band_width, band_height, y0);
    if components.is_empty() {
        return *seed;
    }

    // Seed components: those that overlap the seed's horizontal range.
    let mut included = vec![false; components.len()];
    let mut gx0 = w;
    let mut gx1 = 0;
    let mut gy0 = h_img;
    let mut gy1 = 0;
    for (index, component) in components.iter().enumerate() {
        if component.max_x >= x0 && component.min_x < x1 {
            included[index] = true;
            gx0 = gx0.min(component.min_x);
            gx1 = gx1.max(component.max_x);
            gy0 = gy0.min(component.min_y);
            gy1 = gy1.max(component.max_y);
        }
    }
    if gx0 > gx1 {
        return *seed;
    }

    // Grow left and right through components within the fixed gap.
    let max_gap = (MAX_GAP * band_height as f64).round() as usize;
    loop {
        let mut changed = false;
        for (index, component) in components.iter().enumerate() {
            if included[index] {
                continue;
            }
            let gap = if component.max_x < gx0 {
                gx0 - component.max_x - 1
            } else if component.min_x > gx1 {
                component.min_x - gx1 - 1
            } else {
                0
            };
            if gap <= max_gap {
                included[index] = true;
                gx0 = gx0.min(component.min_x);
                gx1 = gx1.max(component.max_x);
                gy0 = gy0.min(component.min_y);
                gy1 = gy1.max(component.max_y);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // The refined box is the grown extent. The band already limits the height
    // to the seed height, so the 1.5x cap can never bind; it is a guard.
    let mut refined_y0 = gy0;
    let mut refined_y1 = gy1 + 1;
    let max_height = (MAX_HEIGHT_FACTOR * band_height as f64).round() as usize;
    if refined_y1 - refined_y0 > max_height {
        let centre = (y0 + y1) / 2;
        refined_y0 = centre.saturating_sub(max_height / 2);
        refined_y1 = (refined_y0 + max_height).min(h_img);
    }
    BoxRect::new(
        gx0 as f64,
        refined_y0 as f64,
        (gx1 + 1 - gx0) as f64,
        (refined_y1 - refined_y0) as f64,
        seed.score,
    )
}

fn pixel(rgb: &[u8], width: usize, x: usize, y: usize) -> (u8, u8, u8) {
    let offset = (y * width + x) * 3;
    (rgb[offset], rgb[offset + 1], rgb[offset + 2])
}

fn quantise(r: u8, g: u8, b: u8) -> u32 {
    let shift = 8 - QUANT_BITS;
    (u32::from(r) >> shift) << (2 * QUANT_BITS)
        | (u32::from(g) >> shift) << QUANT_BITS
        | (u32::from(b) >> shift)
}

fn colour_distance(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let dr = f64::from(a.0) - f64::from(b.0);
    let dg = f64::from(a.1) - f64::from(b.1);
    let db = f64::from(a.2) - f64::from(b.2);
    dr * dr + dg * dg + db * db
}

fn within(r: u8, g: u8, b: u8, colour: (u8, u8, u8), tolerance: u8) -> bool {
    r.abs_diff(colour.0) <= tolerance
        && g.abs_diff(colour.1) <= tolerance
        && b.abs_diff(colour.2) <= tolerance
}

/// 8-connected components of the band mask, in image coordinates.
fn components(mask: &[bool], width: usize, height: usize, y_offset: usize) -> Vec<Component> {
    let mut visited = vec![false; mask.len()];
    let mut components = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        let mut component = Component {
            min_x: width,
            max_x: 0,
            min_y: height,
            max_y: 0,
            area: 0,
        };
        while let Some(index) = stack.pop() {
            let x = index % width;
            let y = index / width;
            component.min_x = component.min_x.min(x);
            component.max_x = component.max_x.max(x);
            component.min_y = component.min_y.min(y);
            component.max_y = component.max_y.max(y);
            component.area += 1;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i64 + dx;
                    let ny = y as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                        continue;
                    }
                    let neighbour = ny as usize * width + nx as usize;
                    if mask[neighbour] && !visited[neighbour] {
                        visited[neighbour] = true;
                        stack.push(neighbour);
                    }
                }
            }
        }
        if component.area >= MIN_COMPONENT_AREA {
            component.min_y += y_offset;
            component.max_y += y_offset;
            components.push(component);
        }
    }
    components
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, background: (u8, u8, u8)) -> Vec<u8> {
        let mut rgb = vec![0u8; width * height * 3];
        fill(&mut rgb, width, 0, 0, width, height, background);
        rgb
    }

    fn fill(
        rgb: &mut [u8],
        width: usize,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        colour: (u8, u8, u8),
    ) {
        for y in y0..y1 {
            for x in x0..x1 {
                let offset = (y * width + x) * 3;
                rgb[offset] = colour.0;
                rgb[offset + 1] = colour.1;
                rgb[offset + 2] = colour.2;
            }
        }
    }

    #[test]
    fn a_partial_seed_grows_through_the_word_gaps() {
        let width = 40;
        let height = 20;
        let white = (255, 255, 255);
        let mut rgb = image(width, height, (0, 0, 0));
        fill(&mut rgb, width, 2, 5, 8, 10, white);
        fill(&mut rgb, width, 12, 5, 18, 10, white);
        fill(&mut rgb, width, 22, 5, 28, 10, white);

        let seed = BoxRect::new(2.0, 5.0, 6.0, 5.0, 1.0);
        let refined = refine_box(&rgb, width as u32, height as u32, &seed);

        // Hand arithmetic: the three glyphs span x = 2..27 inclusive, so the
        // refined box is x 2, width 26, y 5, height 5.
        assert_eq!(refined, BoxRect::new(2.0, 5.0, 26.0, 5.0, 1.0));
    }

    #[test]
    fn a_gap_larger_than_the_seed_height_stops_the_growth() {
        let width = 40;
        let height = 20;
        let white = (255, 255, 255);
        let mut rgb = image(width, height, (0, 0, 0));
        fill(&mut rgb, width, 2, 5, 8, 10, white);
        fill(&mut rgb, width, 30, 5, 36, 10, white);

        let seed = BoxRect::new(2.0, 5.0, 6.0, 5.0, 1.0);
        let refined = refine_box(&rgb, width as u32, height as u32, &seed);

        // Hand arithmetic: the gap is 30 - 7 - 1 = 22 px, larger than the
        // fixed 5 px limit, so the seed is unchanged.
        assert_eq!(refined, seed);
    }

    #[test]
    fn the_cluster_farthest_from_the_ring_becomes_the_text_colour() {
        let width = 40;
        let height = 20;
        let white = (255, 255, 255);
        let grey = (128, 128, 128);
        let mut rgb = image(width, height, (0, 0, 0));
        // The seed contains white text and a grey background half.
        fill(&mut rgb, width, 2, 5, 6, 10, white);
        fill(&mut rgb, width, 6, 5, 10, 10, grey);
        // A white glyph just outside the seed, within the growth gap.
        fill(&mut rgb, width, 10, 5, 16, 10, white);

        let seed = BoxRect::new(2.0, 5.0, 8.0, 5.0, 1.0);
        let refined = refine_box(&rgb, width as u32, height as u32, &seed);

        // Hand arithmetic: white differs from the black ring more than grey,
        // so the mask follows the white glyphs. They span x = 2..15 inclusive:
        // x 2, width 14, y 5, height 5.
        assert_eq!(refined, BoxRect::new(2.0, 5.0, 14.0, 5.0, 1.0));
    }

    #[test]
    fn the_band_clips_a_component_that_is_taller_than_the_seed() {
        let width = 20;
        let height = 20;
        let white = (255, 255, 255);
        let mut rgb = image(width, height, (0, 0, 0));
        // A tall white bar; the seed covers only its middle.
        fill(&mut rgb, width, 5, 2, 8, 18, white);

        let seed = BoxRect::new(5.0, 8.0, 3.0, 4.0, 1.0);
        let refined = refine_box(&rgb, width as u32, height as u32, &seed);

        // Hand arithmetic: the band is y = 8..12, so the refined box cannot be
        // taller than the 4 px seed: x 5, width 3, y 8, height 4.
        assert_eq!(refined, BoxRect::new(5.0, 8.0, 3.0, 4.0, 1.0));
    }

    #[test]
    fn a_seed_with_no_ring_is_kept_unchanged() {
        let width = 5;
        let height = 5;
        let rgb = image(width, height, (10, 20, 30));

        let seed = BoxRect::new(0.0, 0.0, 5.0, 5.0, 0.5);
        let refined = refine_box(&rgb, width as u32, height as u32, &seed);

        assert_eq!(refined, seed);
    }

    #[test]
    fn the_score_is_preserved() {
        let width = 20;
        let height = 10;
        let white = (255, 255, 255);
        let mut rgb = image(width, height, (0, 0, 0));
        fill(&mut rgb, width, 2, 3, 6, 8, white);

        let seed = BoxRect::new(2.0, 3.0, 4.0, 5.0, 0.875);
        let refined = refine_box(&rgb, width as u32, height as u32, &seed);

        assert!((refined.score - 0.875).abs() < 1e-12);
    }
}
