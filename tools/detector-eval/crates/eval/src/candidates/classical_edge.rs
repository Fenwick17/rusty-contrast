//! A small classical edge-density detector, used as a fair free baseline.
//!
//! It is deliberately simple: Sobel gradient, an Otsu threshold, a horizontal
//! morphological closing, connected components, then a size/aspect filter and
//! a light line grouping. It has no model and no training data. If it does not
//! work on photos, the report says so rather than tuning it forever.

use detector_eval_corpus::BoxRect;
use image::RgbImage;

use super::CandidateOutput;
use std::collections::BTreeMap;
use std::time::Instant;

/// Run the edge detector over the corpus.
pub fn run(images: &[detector_eval_corpus::CorpusImage]) -> anyhow::Result<CandidateOutput> {
    let mut detections = BTreeMap::new();
    let mut times_ms = BTreeMap::new();
    for image in images {
        let rgb = detector_eval_corpus::decode_rgb(&image.path)
            .map_err(|error| anyhow::anyhow!("decoding {}: {error}", image.path.display()))?;
        let start = Instant::now();
        let boxes = detect(&rgb);
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        detections.insert(image.name.clone(), boxes);
        times_ms.insert(image.name.clone(), elapsed);
    }
    Ok(CandidateOutput {
        detections,
        times_ms,
        prob_maps: BTreeMap::new(),
        raw_prob_maps: BTreeMap::new(),
        load_ms: None,
    })
}

/// Minimum component height in pixels.
const MIN_HEIGHT: u32 = 8;
/// Maximum component height as a fraction of the image height.
const MAX_HEIGHT_FRACTION: f64 = 0.6;
/// Minimum component width in pixels.
const MIN_WIDTH: u32 = 8;
/// Minimum component area in pixels.
const MIN_AREA: u32 = 30;
/// Minimum width/height ratio of a text line.
const MIN_ASPECT: f64 = 1.0;
/// Maximum width/height ratio of a text line.
const MAX_ASPECT: f64 = 40.0;
/// Horizontal closing radius in pixels.
const CLOSE_RADIUS: u32 = 9;

/// Detect text-like boxes in an RGB image.
#[must_use]
pub fn detect(image: &RgbImage) -> Vec<BoxRect> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let gray = grayscale(image);
    let gradient = sobel(&gray, width, height);
    let threshold = otsu(&gradient);
    let edges: Vec<bool> = gradient.iter().map(|&value| value > threshold).collect();
    let closed = close_horizontal(&edges, width, height, CLOSE_RADIUS);
    let components = connected_components(&closed, width, height);

    let mut candidates = Vec::new();
    for component in components {
        let component_width = component.max_x - component.min_x + 1;
        let component_height = component.max_y - component.min_y + 1;
        if component_height < MIN_HEIGHT
            || component_width < MIN_WIDTH
            || component.area < MIN_AREA
            || f64::from(component_height) > MAX_HEIGHT_FRACTION * f64::from(height)
        {
            continue;
        }
        let aspect = f64::from(component_width) / f64::from(component_height);
        if !(MIN_ASPECT..=MAX_ASPECT).contains(&aspect) {
            continue;
        }
        let box_area = f64::from(component_width) * f64::from(component_height);
        let score = f64::from(component.area) / box_area;
        candidates.push(BoxRect::new(
            f64::from(component.min_x),
            f64::from(component.min_y),
            f64::from(component_width),
            f64::from(component_height),
            score,
        ));
    }

    group_lines(candidates, width, height)
}

fn grayscale(image: &RgbImage) -> Vec<u8> {
    image
        .pixels()
        .map(|pixel| {
            let [r, g, b] = pixel.0;
            // Rec. 601 luma, integer arithmetic.
            ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000) as u8
        })
        .collect()
}

fn sobel(gray: &[u8], width: u32, height: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut out = vec![0u8; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let at = |dx: isize, dy: isize| -> i32 {
                let px = (x as isize + dx) as usize;
                let py = (y as isize + dy) as usize;
                i32::from(gray[py * w + px])
            };
            let gx = -at(-1, -1) + at(1, -1) - 2 * at(-1, 0) + 2 * at(1, 0) - at(-1, 1) + at(1, 1);
            let gy = -at(-1, -1) - 2 * at(0, -1) - at(1, -1) + at(-1, 1) + 2 * at(0, 1) + at(1, 1);
            let magnitude = (gx * gx + gy * gy).isqrt().min(255);
            out[y * w + x] = magnitude as u8;
        }
    }
    out
}

/// Otsu's threshold for an 8-bit histogram.
fn otsu(values: &[u8]) -> u8 {
    let mut histogram = [0u64; 256];
    for &value in values {
        histogram[value as usize] += 1;
    }
    let total: u64 = values.len() as u64;
    if total == 0 {
        return 0;
    }
    let sum: u64 = histogram
        .iter()
        .enumerate()
        .map(|(value, &count)| value as u64 * count)
        .sum();
    let mut sum_background = 0u64;
    let mut weight_background = 0u64;
    let mut best_variance = -1.0f64;
    let mut best_threshold = 0u8;
    for (value, &count) in histogram.iter().enumerate() {
        weight_background += count;
        if weight_background == 0 {
            continue;
        }
        let weight_foreground = total - weight_background;
        if weight_foreground == 0 {
            break;
        }
        sum_background += value as u64 * count;
        let mean_background = sum_background as f64 / weight_background as f64;
        let mean_foreground = (sum - sum_background) as f64 / weight_foreground as f64;
        let variance = weight_background as f64
            * weight_foreground as f64
            * (mean_background - mean_foreground).powi(2);
        if variance > best_variance {
            best_variance = variance;
            best_threshold = value as u8;
        }
    }
    best_threshold
}

fn close_horizontal(mask: &[bool], width: u32, height: u32, radius: u32) -> Vec<bool> {
    let w = width as usize;
    let h = height as usize;
    let r = radius as usize;
    let mut dilated = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if mask[y * w + x] {
                let start = x.saturating_sub(r);
                let end = (x + r).min(w - 1);
                for px in start..=end {
                    dilated[y * w + px] = true;
                }
            }
        }
    }
    let mut eroded = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let start = x.saturating_sub(r);
            let end = (x + r).min(w - 1);
            eroded[y * w + x] = (start..=end).all(|px| dilated[y * w + px]);
        }
    }
    eroded
}

#[derive(Debug, Clone, Copy)]
struct Component {
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
    area: u32,
}

fn connected_components(mask: &[bool], width: u32, height: u32) -> Vec<Component> {
    let w = width as usize;
    let h = height as usize;
    let mut visited = vec![false; w * h];
    let mut components = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !mask[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        stack.push(start);
        let mut component = Component {
            min_x: u32::MAX,
            min_y: u32::MAX,
            max_x: 0,
            max_y: 0,
            area: 0,
        };
        while let Some(index) = stack.pop() {
            let x = index % w;
            let y = index / w;
            component.min_x = component.min_x.min(x as u32);
            component.min_y = component.min_y.min(y as u32);
            component.max_x = component.max_x.max(x as u32);
            component.max_y = component.max_y.max(y as u32);
            component.area += 1;
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let neighbour = ny as usize * w + nx as usize;
                    if mask[neighbour] && !visited[neighbour] {
                        visited[neighbour] = true;
                        stack.push(neighbour);
                    }
                }
            }
        }
        components.push(component);
    }
    components
}

/// Merge boxes that sit on the same line. Two boxes join when their vertical
/// centres are within half the taller box and their horizontal gap is at most
/// 1.5 times the taller box.
fn group_lines(boxes: Vec<BoxRect>, width: u32, height: u32) -> Vec<BoxRect> {
    let mut groups: Vec<BoxRect> = Vec::new();
    for candidate in boxes {
        let mut merged = false;
        for group in &mut groups {
            let taller = group.height.max(candidate.height);
            let centre_a = group.y + group.height / 2.0;
            let centre_b = candidate.y + candidate.height / 2.0;
            let vertical_gap = (centre_a - centre_b).abs();
            let horizontal_gap = if candidate.x > group.right() {
                candidate.x - group.right()
            } else if group.x > candidate.right() {
                group.x - candidate.right()
            } else {
                0.0
            };
            if vertical_gap <= taller / 2.0 && horizontal_gap <= taller * 1.5 {
                let x0 = group.x.min(candidate.x);
                let y0 = group.y.min(candidate.y);
                let x1 = group.right().max(candidate.right());
                let y1 = group.bottom().max(candidate.bottom());
                *group = BoxRect::new(x0, y0, x1 - x0, y1 - y0, group.score.max(candidate.score));
                merged = true;
                break;
            }
        }
        if !merged {
            groups.push(candidate);
        }
    }
    groups.retain(|group| {
        group.width >= 1.0
            && group.height >= 1.0
            && group.right() <= f64::from(width)
            && group.bottom() <= f64::from(height)
    });
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otsu_separates_two_peaks() {
        // Ten pixels at 10 and ten at 200. The threshold must fall between the
        // peaks so the two classes are separated.
        let mut values = vec![10u8; 10];
        values.extend(std::iter::repeat_n(200u8, 10));
        let threshold = otsu(&values);
        assert!((10..200).contains(&threshold), "threshold was {threshold}");
    }

    #[test]
    fn connected_components_counts_hand_drawn_blocks() {
        // 4x4 mask:
        // 1 1 0 0
        // 1 1 0 0
        // 0 0 0 0
        // 0 0 0 1
        // Two components: a 2x2 block (area 4) and a single pixel (area 1).
        // The single pixel is not diagonally adjacent to the block.
        let mask = [
            true, true, false, false, //
            true, true, false, false, //
            false, false, false, false, //
            false, false, false, true,
        ];
        let components = connected_components(&mask, 4, 4);
        assert_eq!(components.len(), 2);
        let mut areas: Vec<u32> = components.iter().map(|c| c.area).collect();
        areas.sort_unstable();
        assert_eq!(areas, vec![1, 4]);
    }

    #[test]
    fn horizontal_closing_fills_a_small_gap() {
        // A 1x9 row with a 4-pixel gap in the middle, closed with radius 2.
        let mut mask = vec![false; 9];
        for x in [0, 1, 2, 6, 7, 8] {
            mask[x] = true;
        }
        let closed = close_horizontal(&mask, 9, 1, 2);
        assert!(closed.iter().all(|&value| value));
    }
}
