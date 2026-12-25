//! Post-processing for an external text-detection model.
//!
//! The browser runs the PP-OCRv6 tiny DBNet detector with `onnxruntime-web`
//! in a Web Worker. JavaScript only runs the model; this module does everything
//! else: it computes the model input size, prepares the NCHW tensor from RGBA8
//! pixels, and turns the model's probability map into line boxes.
//!
//! Everything here is pure, deterministic and model-agnostic. There is no IO,
//! no clock, no threads and no model file, so the module builds for
//! `wasm32-unknown-unknown` and is unit-tested with hand-computed values.
//!
//! The post-process is a port of `tools/detector-eval/node/paddle_detect.mjs`
//! (`dbPostProcess` plus `mergeLines`) with one deliberate change: the
//! horizontal gap in the line merge is measured against the shorter box, not
//! the taller one. See [`MERGE_HORIZONTAL_GAP_FACTOR`] and `docs/DECISIONS.md`.
//!
//! The parameters and the evidence for them are recorded in
//! `docs/DETECTOR-EVAL.md` and `docs/DECISIONS.md`.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::report::{AreaBox, is_upright};
use crate::rotated::{Turned, boxes_overlap, sin_cos};

/// The default cap for the longer image side before detection.
///
/// This is the cap used by the evaluation tool. It is also the size at which
/// the model was measured in the browser.
pub const DEFAULT_INPUT_CAP: u32 = 960;

/// PP-OCRv6 requires input dimensions that are multiples of this value.
pub const INPUT_MULTIPLE: u32 = 32;

/// Default probability threshold for the DBNet binary mask.
///
/// PaddleOCR reference default, chosen in `docs/DETECTOR-EVAL.md` over the
/// earlier Slice 5c.2-1 value of 0.2.
pub const DEFAULT_PIXEL_THRESHOLD: f64 = 0.3;

/// Default mean-probability threshold for keeping a connected component.
///
/// PaddleOCR reference default, chosen in `docs/DETECTOR-EVAL.md` over the
/// earlier Slice 5c.2-1 value of 0.4.
pub const DEFAULT_BOX_THRESHOLD: f64 = 0.6;

/// Default DBNet unclip ratio.
///
/// Chosen in `docs/DETECTOR-EVAL.md` ("Unclip ratio, corrected metric",
/// pre-registered 2026-12-11) over the earlier Slice 5c.2-1 value of 1.5. The
/// corrected text-pixel-recall rule chose 1.20: no wrong High, 29 correct High
/// against 25 at 1.5, and no line loses more than 0.05 recall.
pub const DEFAULT_UNCLIP_RATIO: f64 = 1.2;

/// ImageNet mean, in RGB order. The model tensor is BGR, so the red channel
/// uses index 0, green index 1 and blue index 2.
pub const IMAGENET_MEAN_RGB: [f64; 3] = [0.485, 0.456, 0.406];

/// ImageNet standard deviation, in RGB order.
pub const IMAGENET_STD_RGB: [f64; 3] = [0.229, 0.224, 0.225];

/// Minimum width and height of a connected component in the probability map,
/// in map pixels. A one-pixel line is noise, not text.
pub const MIN_COMPONENT_SIDE: u32 = 2;

/// Minimum width and height of an output box, in original-image pixels. This
/// matches the JavaScript prototype.
pub const MIN_BOX_SIDE: f64 = 3.0;

/// A box covering more than this share of the original image is a background
/// detection, not a text line. Matches the JavaScript prototype.
pub const MAX_BOX_AREA_SHARE: f64 = 0.9;

/// Maximum width-to-height (or height-to-width) ratio of an output box.
/// Matches the JavaScript prototype.
pub const MAX_BOX_ASPECT: f64 = 50.0;

/// Two boxes are candidates for a line merge when their vertical centre
/// distance is at most this fraction of the taller box's height.
pub const MERGE_VERTICAL_CENTRE_FRACTION: f64 = 0.5;

/// Two boxes are candidates for a line merge when their horizontal gap is at
/// most this multiple of the **shorter** box's height.
///
/// The prototype uses the taller box here. A tall vertical detection can then
/// bridge several stacked lines: on `photo-contrast-7.jpg` a 341 px tall box
/// reached across a 390 px gap to three line boxes and merged them into one.
/// Measuring the gap against the shorter box keeps a legitimate merge between
/// boxes of similar height while refusing to let a tall box swallow a much
/// shorter one far away. The reasoning and the before/after scores are in
/// `docs/DETECTOR-EVAL.md` and `docs/DECISIONS.md`.
pub const MERGE_HORIZONTAL_GAP_FACTOR: f64 = 1.5;

/// Maximum number of passes over the boxes when resolving overlaps.
const MAX_OVERLAP_PASSES: usize = 10;

/// A pair is left alone when the overlap on the resolving axis is more than
/// this fraction of the smaller box's extent on that axis.
const MAX_RESOLVED_OVERLAP_FRACTION: f64 = 0.5;

/// A box is left alone when resolving would make it smaller than this
/// fraction of its original extent on the resolving axis.
const MIN_RESOLVED_BOX_FRACTION: f64 = 0.5;

/// A shape shorter than this along its long side, in map pixels, is too short to
/// show a direction. A 2 px bump at one end of a 24 px shape tilts it by 4.8
/// degrees.
const MIN_TURNED_LENGTH: f64 = 24.0;

/// A shape is too square to show a direction when its long side is under this
/// many times its short side.
const MIN_TURNED_ASPECT: f64 = 3.0;

/// A shape is turned only when its turned rectangle covers at most this share of
/// its upright one. A real slant saves far more; a letter that sticks out does not.
const MAX_TURNED_AREA_SHARE: f64 = 0.85;

/// Two turned lines can be joined, or share out an overlap, when their angles
/// differ by at most this many degrees.
const MAX_ANGLE_DIFFERENCE: f64 = 5.0;

/// Tuning for the DBNet post-process.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct DetectorParams {
    /// Probability threshold for the binary mask. A map value is set only when
    /// it is strictly greater than this.
    pub pixel_threshold: f64,
    /// Minimum mean probability of a connected component. The comparison is
    /// inclusive, matching the prototype.
    pub box_threshold: f64,
    /// DBNet unclip ratio. Zero disables the outward offset.
    pub unclip_ratio: f64,
    /// The smallest slant, in degrees from level and from vertical, at which a
    /// line gets a turned box. `None`, the default, keeps every box upright.
    /// Registered in `docs/DETECTOR-EVAL.md`, "Turned boxes from Find text".
    pub turn_threshold: Option<f64>,
}

impl Default for DetectorParams {
    fn default() -> Self {
        Self {
            pixel_threshold: DEFAULT_PIXEL_THRESHOLD,
            box_threshold: DEFAULT_BOX_THRESHOLD,
            unclip_ratio: DEFAULT_UNCLIP_RATIO,
            turn_threshold: None,
        }
    }
}

/// One detected line box, in original-image pixels.
///
/// `x`, `y`, `width` and `height` are the box before it is turned, as in
/// [`AreaBox`]. A turned box has whole pixels and fits in the image before the turn.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ModelBox {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width. Never negative; boxes with zero size are dropped.
    pub width: f64,
    /// Height. Never negative; boxes with zero size are dropped.
    pub height: f64,
    /// Mean probability of the component(s) that produced the box.
    pub score: f64,
    /// How far the box is turned about its centre, in whole degrees, clockwise
    /// on screen, over -90 and up to 90. Left out of the JSON at 0.
    #[serde(default, skip_serializing_if = "is_upright")]
    pub angle: f64,
}

/// Why a model input or probability map could not be processed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TextModelError {
    /// The image width or height is zero.
    #[error("image width and height must be non-zero")]
    EmptyImage,
    /// `width * height * 4` does not fit in `usize`.
    #[error("image dimensions overflow the address space")]
    TooLarge,
    /// The RGBA buffer is the wrong length.
    #[error("expected {expected} RGBA bytes, got {actual}")]
    BufferSize { expected: usize, actual: usize },
    /// The probability map width or height is zero.
    #[error("probability map width and height must be non-zero")]
    EmptyMap,
    /// `map_width * map_height` does not fit in `usize`.
    #[error("probability map dimensions overflow the address space")]
    MapTooLarge,
    /// The probability map is the wrong length.
    #[error("expected {expected} probability values, got {actual}")]
    MapSize { expected: usize, actual: usize },
    /// The probability map contains NaN or an infinity.
    #[error("probability map contains a non-finite value at index {index}")]
    NonFiniteMap { index: usize },
    /// A threshold, also the turning one, or the unclip ratio is NaN or infinite.
    #[error("detector thresholds and unclip ratio must be finite")]
    NonFiniteParams,
}

/// Compute the model input size for an image.
///
/// The longer side is scaled to at most `cap` (use [`DEFAULT_INPUT_CAP`] for
/// PP-OCRv6), the image is never upscaled, and each side is then rounded to
/// the nearest multiple of [`INPUT_MULTIPLE`], with a minimum of
/// [`INPUT_MULTIPLE`]. This matches the evaluation tool's resize rule, so
/// 1280x720 with a 960 px cap becomes 960x544.
///
/// Rounding can make a side slightly larger than its scaled value (100x50
/// becomes 96x64), which is intended: the model needs multiples of 32. A zero
/// width or height returns `(0, 0)` because there is no image to size.
#[must_use]
pub fn detector_input_size(width: u32, height: u32, cap: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0);
    }
    let longer = width.max(height);
    let scale = (f64::from(cap) / f64::from(longer)).min(1.0);
    (
        round_to_multiple(scaled_dimension(width, scale)),
        round_to_multiple(scaled_dimension(height, scale)),
    )
}

/// Convert RGBA8 pixels into the model's NCHW float32 tensor.
///
/// `rgba` must be exactly `width * height * 4` bytes and is expected to have
/// been resized to [`detector_input_size`]. The alpha channel is ignored.
/// The output is three planar channels in BGR order, scaled to `1/255` and
/// normalised with [`IMAGENET_MEAN_RGB`] and [`IMAGENET_STD_RGB`], exactly as
/// the evaluation tool does.
///
/// # Errors
///
/// Returns [`TextModelError::EmptyImage`] if either dimension is zero,
/// [`TextModelError::TooLarge`] if the output length overflows `usize`, or
/// [`TextModelError::BufferSize`] if `rgba` is not exactly
/// `width * height * 4` bytes.
pub fn prepare_input(rgba: &[u8], width: u32, height: u32) -> Result<Vec<f32>, TextModelError> {
    if width == 0 || height == 0 {
        return Err(TextModelError::EmptyImage);
    }
    let plane = (width as usize)
        .checked_mul(height as usize)
        .ok_or(TextModelError::TooLarge)?;
    let expected = plane.checked_mul(4).ok_or(TextModelError::TooLarge)?;
    if rgba.len() != expected {
        return Err(TextModelError::BufferSize {
            expected,
            actual: rgba.len(),
        });
    }
    let output_len = plane.checked_mul(3).ok_or(TextModelError::TooLarge)?;
    let mut data = vec![0.0f32; output_len];
    let width = width as usize;
    for y in 0..height as usize {
        for x in 0..width {
            let source = (y * width + x) * 4;
            let target = y * width + x;
            // The prototype divides in JavaScript's double precision and
            // stores into a Float32Array, so do the arithmetic in f64.
            let red = f64::from(rgba[source]) / 255.0;
            let green = f64::from(rgba[source + 1]) / 255.0;
            let blue = f64::from(rgba[source + 2]) / 255.0;
            data[target] = ((blue - IMAGENET_MEAN_RGB[2]) / IMAGENET_STD_RGB[2]) as f32;
            data[plane + target] = ((green - IMAGENET_MEAN_RGB[1]) / IMAGENET_STD_RGB[1]) as f32;
            data[2 * plane + target] = ((red - IMAGENET_MEAN_RGB[0]) / IMAGENET_STD_RGB[0]) as f32;
        }
    }
    Ok(data)
}

/// Turn a DBNet probability map into line boxes in original-image pixels.
///
/// `map` is row-major, one probability per model pixel, and must be exactly
/// `map_width * map_height` values. The boxes are scaled from the map to the
/// original image, clamped to it, merged into lines, and sorted by `y` then
/// `x`. The result is deterministic.
///
/// With [`DetectorParams::turn_threshold`], a line that clearly slants gets a box
/// turned with it, if that box fits in the image before the turn. All other
/// shapes go through the same steps as without it.
///
/// # Errors
///
/// Returns [`TextModelError::EmptyMap`] or [`TextModelError::EmptyImage`] for
/// a zero dimension, [`TextModelError::MapSize`] if the map length does not
/// match, [`TextModelError::NonFiniteMap`] for NaN or an infinity in the map,
/// and [`TextModelError::NonFiniteParams`] for a non-finite threshold or
/// unclip ratio. It never panics on bad input.
pub fn boxes_from_map(
    map: &[f32],
    map_width: u32,
    map_height: u32,
    original_width: u32,
    original_height: u32,
    params: DetectorParams,
) -> Result<Vec<ModelBox>, TextModelError> {
    if map_width == 0 || map_height == 0 {
        return Err(TextModelError::EmptyMap);
    }
    if original_width == 0 || original_height == 0 {
        return Err(TextModelError::EmptyImage);
    }
    if !params.pixel_threshold.is_finite()
        || !params.box_threshold.is_finite()
        || !params.unclip_ratio.is_finite()
        || params
            .turn_threshold
            .is_some_and(|slant| !slant.is_finite())
    {
        return Err(TextModelError::NonFiniteParams);
    }
    let map_width_usize = map_width as usize;
    let map_height_usize = map_height as usize;
    let map_len = map_width_usize
        .checked_mul(map_height_usize)
        .ok_or(TextModelError::MapTooLarge)?;
    if map.len() != map_len {
        return Err(TextModelError::MapSize {
            expected: map_len,
            actual: map.len(),
        });
    }

    let mut binary = vec![false; map_len];
    for (index, &value) in map.iter().enumerate() {
        if !value.is_finite() {
            return Err(TextModelError::NonFiniteMap { index });
        }
        binary[index] = f64::from(value) > params.pixel_threshold;
    }

    let mut visited = vec![false; map_len];
    let mut stack: Vec<usize> = Vec::new();
    let mut shapes = Vec::new();
    // The first and last pixel of the current shape in each row of the map.
    let mut rows = vec![(map_width, 0); map_height_usize];
    let scale_x = f64::from(original_width) / f64::from(map_width);
    let scale_y = f64::from(original_height) / f64::from(map_height);

    for start in 0..map_len {
        if !binary[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        stack.push(start);
        let mut min_x = map_width;
        let mut min_y = map_height;
        let mut max_x = 0;
        let mut max_y = 0;
        let mut sum = 0.0f64;
        let mut count = 0usize;
        while let Some(index) = stack.pop() {
            let x = (index % map_width_usize) as u32;
            let y = (index / map_width_usize) as u32;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            let row = &mut rows[y as usize];
            *row = (row.0.min(x), row.1.max(x));
            sum += f64::from(map[index]);
            count += 1;
            for (dx, dy) in NEIGHBOURS {
                // `checked_add_signed` handles the negative offsets without
                // signed casts, and returns `None` at the map edge.
                let Some(nx) = x.checked_add_signed(dx) else {
                    continue;
                };
                let Some(ny) = y.checked_add_signed(dy) else {
                    continue;
                };
                if nx >= map_width || ny >= map_height {
                    continue;
                }
                let neighbour = (ny as usize) * map_width_usize + (nx as usize);
                if binary[neighbour] && !visited[neighbour] {
                    visited[neighbour] = true;
                    stack.push(neighbour);
                }
            }
        }

        let hull = params.turn_threshold.map(|_| {
            let corners = (min_y..=max_y).flat_map(|y| {
                let (first, last) = rows[y as usize];
                [(first, y), (last + 1, y), (first, y + 1), (last + 1, y + 1)]
            });
            convex_hull(
                corners
                    .map(|(x, y)| (f64::from(x) * scale_x, f64::from(y) * scale_y))
                    .collect(),
            )
        });
        rows[min_y as usize..=max_y as usize].fill((map_width, 0));

        let score = sum / count as f64;
        if score < params.box_threshold {
            continue;
        }
        let component_width = f64::from(max_x - min_x + 1);
        let component_height = f64::from(max_y - min_y + 1);
        if component_width < f64::from(MIN_COMPONENT_SIDE)
            || component_height < f64::from(MIN_COMPONENT_SIDE)
        {
            continue;
        }

        let mut x0 = f64::from(min_x);
        let mut y0 = f64::from(min_y);
        let mut x1 = f64::from(max_x) + 1.0;
        let mut y1 = f64::from(max_y) + 1.0;
        let distance = (component_width * component_height * params.unclip_ratio)
            / (2.0 * (component_width + component_height));
        x0 = (x0 - distance).max(0.0);
        y0 = (y0 - distance).max(0.0);
        x1 = (x1 + distance).min(f64::from(map_width));
        y1 = (y1 + distance).min(f64::from(map_height));

        let candidate = ModelBox {
            x: x0 * scale_x,
            y: y0 * scale_y,
            width: (x1 - x0) * scale_x,
            height: (y1 - y0) * scale_y,
            score,
            angle: 0.0,
        };
        let image = (original_width, original_height);
        shapes.push(Shape {
            upright: has_line_size(candidate.width, candidate.height, image).then_some(candidate),
            hull: hull.unwrap_or_default(),
            score,
        });
    }

    let mut turned = match params.turn_threshold {
        Some(threshold) => take_turned_lines(
            &mut shapes,
            threshold,
            params.unclip_ratio,
            (scale_x, scale_y),
            (original_width, original_height),
        ),
        None => Vec::new(),
    };
    let mut merged = merge_lines(shapes.iter().filter_map(|shape| shape.upright).collect());
    merged.retain_mut(|candidate| {
        let Some(clamped) = clamp_box(*candidate, original_width, original_height) else {
            return false;
        };
        *candidate = clamped;
        true
    });
    resolve_overlaps(&mut merged);
    resolve_turned_overlaps(&mut turned, (original_width, original_height));
    merged.append(&mut turned);
    sort_boxes(&mut merged);
    Ok(merged)
}

/// Whether a box of this size can be a line of text in the image.
fn has_line_size(width: f64, height: f64, image: (u32, u32)) -> bool {
    width >= MIN_BOX_SIDE
        && height >= MIN_BOX_SIDE
        && width * height <= MAX_BOX_AREA_SHARE * f64::from(image.0) * f64::from(image.1)
        && width.max(height) / width.min(height) <= MAX_BOX_ASPECT
}

/// One shape of the map that is probable enough to be text.
struct Shape {
    /// Its upright box, unless that cannot be a line of text.
    upright: Option<ModelBox>,
    /// The convex hull of its pixels in the image. Empty when nothing is turned.
    hull: Vec<(f64, f64)>,
    score: f64,
}

/// The convex hull of some points, in order round it.
fn convex_hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = (f64, f64)>| {
        let mut side: Vec<(f64, f64)> = Vec::new();
        for point in points {
            while let [.., a, b] = side[..] {
                let cross = (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0);
                if cross > 0.0 {
                    break;
                }
                side.pop();
            }
            side.push(point);
        }
        // The last point starts the other side.
        side.pop();
        side
    };
    let mut hull = half(&mut points.iter().copied());
    hull.append(&mut half(&mut points.iter().rev().copied()));
    hull
}

/// How far some points reach in one direction, from least to most.
fn reach(points: &[(f64, f64)], (x, y): (f64, f64)) -> (f64, f64) {
    points
        .iter()
        .map(|point| point.0 * x + point.1 * y)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(least, most), at| {
            (least.min(at), most.max(at))
        })
}

/// The same direction of a line as an angle over -90 and up to 90 degrees.
fn line_angle(angle: f64) -> f64 {
    let angle = angle % 180.0;
    if angle > 90.0 {
        angle - 180.0
    } else if angle <= -90.0 {
        angle + 180.0
    } else {
        angle
    }
}

/// The smallest rectangle round a shape, at any angle.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fitted {
    /// The angle of the long side, not rounded.
    angle: f64,
    long: f64,
    short: f64,
}

/// The smallest rectangle round a convex hull. It always has a side along an edge
/// of the hull. Of equally small ones, the least turned is taken.
fn smallest_rectangle(hull: &[(f64, f64)]) -> Option<Fitted> {
    /// Differences under this share are rounding.
    const SAME: f64 = 1e-9;
    let mut best: Option<Fitted> = None;
    for (index, from) in hull.iter().enumerate() {
        let to = hull[(index + 1) % hull.len()];
        let edge = (to.0 - from.0, to.1 - from.1);
        let length = edge.0.hypot(edge.1);
        let along = (edge.0 / length, edge.1 / length);
        let side = |direction| {
            let (least, most) = reach(hull, direction);
            most - least
        };
        let (width, height) = (side(along), side((-along.1, along.0)));
        let angle = along.1.atan2(along.0).to_degrees();
        let (angle, across) = (line_angle(angle), line_angle(angle + 90.0));
        let is_square = (width - height).abs() <= SAME * width;
        let is_wide = if is_square {
            angle.abs() <= across.abs()
        } else {
            width > height
        };
        let fitted = Fitted {
            angle: if is_wide { angle } else { across },
            long: width.max(height),
            short: width.min(height),
        };
        let is_better = best.is_none_or(|best| {
            let (area, least) = (fitted.long * fitted.short, best.long * best.short);
            if (area - least).abs() <= SAME * least {
                fitted.angle.abs() < best.angle.abs()
            } else {
                area < least
            }
        });
        if is_better {
            best = Some(fitted);
        }
    }
    best
}

/// What a shape shows about the direction of its text.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Direction {
    /// It slants by this many whole degrees.
    Slanted(f64),
    /// It is long enough to show that it is level or upright.
    Level,
    /// It is too short or too square to tell.
    Undecided,
}

/// The direction of a shape. `scale` is the size of a map pixel in the image.
fn direction(hull: &[(f64, f64)], scale: (f64, f64), threshold: f64) -> Direction {
    let Some(fitted) = smallest_rectangle(hull) else {
        return Direction::Undecided;
    };
    let (sin, cos) = sin_cos(fitted.angle);
    let length_in_map = fitted.long * (cos / scale.0).hypot(sin / scale.1);
    if length_in_map < MIN_TURNED_LENGTH || fitted.long < MIN_TURNED_ASPECT * fitted.short {
        return Direction::Undecided;
    }
    let slant = fitted.angle.abs().min(90.0 - fitted.angle.abs());
    let (left, right) = reach(hull, (1.0, 0.0));
    let (top, bottom) = reach(hull, (0.0, 1.0));
    let upright_area = (right - left) * (bottom - top);
    if slant < threshold || fitted.long * fitted.short > MAX_TURNED_AREA_SHARE * upright_area {
        return Direction::Level;
    }
    Direction::Slanted(line_angle(fitted.angle.round()))
}

/// A box in a turned frame: how far it reaches along the text and down.
#[derive(Debug, Clone, Copy)]
struct Reach {
    along: (f64, f64),
    down: (f64, f64),
}

impl Reach {
    /// A shape measured at an angle and grown by the unclip formula.
    fn of(hull: &[(f64, f64)], angle: f64, unclip_ratio: f64) -> Self {
        let (sin, cos) = sin_cos(angle);
        let (along, down) = (reach(hull, (cos, sin)), reach(hull, (-sin, cos)));
        let (width, height) = (along.1 - along.0, down.1 - down.0);
        let distance = width * height * unclip_ratio / (2.0 * (width + height));
        Self {
            along: (along.0 - distance, along.1 + distance),
            down: (down.0 - distance, down.1 + distance),
        }
    }

    fn width(self) -> f64 {
        self.along.1 - self.along.0
    }

    fn height(self) -> f64 {
        self.down.1 - self.down.0
    }

    /// The smallest box round both.
    fn with(self, other: Self) -> Self {
        let join = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
        Self {
            along: join(self.along, other.along),
            down: join(self.down, other.down),
        }
    }

    /// Whether two boxes are on one line: the two distance rules of
    /// [`merge_lines`].
    fn is_on_line_with(self, other: Self) -> bool {
        let centre = |reach: Self| (reach.down.0 + reach.down.1) / 2.0;
        let taller = self.height().max(other.height());
        let shorter = self.height().min(other.height());
        let gap = (other.along.0 - self.along.1)
            .max(self.along.0 - other.along.1)
            .max(0.0);
        (centre(self) - centre(other)).abs() <= taller * MERGE_VERTICAL_CENTRE_FRACTION
            && gap <= shorter * MERGE_HORIZONTAL_GAP_FACTOR
    }
}

/// A turned line: the numbers of its shapes, and its angle in whole degrees.
struct Line {
    members: Vec<usize>,
    angle: f64,
}

impl Line {
    /// Its box at an angle, round every shape grown by its own size.
    fn reach(&self, shapes: &[Shape], angle: f64, unclip_ratio: f64) -> Reach {
        let grown = |&index: &usize| Reach::of(&shapes[index].hull, angle, unclip_ratio);
        let first = grown(&self.members[0]);
        self.members[1..].iter().map(grown).fold(first, Reach::with)
    }

    /// Fit the angle again to all of the shapes.
    fn fit(&mut self, shapes: &[Shape]) {
        let points = self
            .members
            .iter()
            .flat_map(|&index| shapes[index].hull.iter().copied());
        if let Some(fitted) = smallest_rectangle(&convex_hull(points.collect())) {
            self.angle = line_angle(fitted.angle.round());
        }
    }

    /// Its box in whole pixels, or `None` if that does not fit in the image
    /// before it is turned.
    fn to_box(&self, shapes: &[Shape], unclip_ratio: f64, image: (u32, u32)) -> Option<ModelBox> {
        let reach = self.reach(shapes, self.angle, unclip_ratio);
        let (sin, cos) = sin_cos(self.angle);
        let along = (reach.along.0 + reach.along.1) / 2.0;
        let down = (reach.down.0 + reach.down.1) / 2.0;
        let centre = (cos * along - sin * down, sin * along + cos * down);
        let score = |&index: &usize| shapes[index].score;
        let box_ = ModelBox {
            x: whole(centre.0 - reach.width() / 2.0),
            y: whole(centre.1 - reach.height() / 2.0),
            width: whole(reach.width()),
            height: whole(reach.height()),
            score: self.members.iter().map(score).fold(0.0, f64::max),
            angle: self.angle,
        };
        fits(&box_, image).then_some(box_)
    }
}

/// The nearest whole pixel, never written as `-0`.
fn whole(value: f64) -> f64 {
    value.round() + 0.0
}

/// Whether a box fits in the image before it is turned.
fn fits(box_: &ModelBox, image: (u32, u32)) -> bool {
    box_.x >= 0.0
        && box_.y >= 0.0
        && box_.x + box_.width <= f64::from(image.0)
        && box_.y + box_.height <= f64::from(image.1)
}

/// How far apart the directions of two lines are, from 0 to 90 degrees.
fn angle_difference(a: f64, b: f64) -> f64 {
    line_angle(a - b).abs()
}

/// Take the slanted lines out of the shapes and give their turned boxes. The
/// shapes that are left get upright boxes, also those of a line whose turned box
/// does not fit in the image.
fn take_turned_lines(
    shapes: &mut Vec<Shape>,
    threshold: f64,
    unclip_ratio: f64,
    scale: (f64, f64),
    image: (u32, u32),
) -> Vec<ModelBox> {
    let mut lines: Vec<Line> = Vec::new();
    let mut undecided = Vec::new();
    let mut taken = vec![false; shapes.len()];
    for (index, shape) in shapes.iter().enumerate() {
        let angle = match direction(&shape.hull, scale, threshold) {
            Direction::Slanted(angle) => angle,
            Direction::Level => continue,
            Direction::Undecided => {
                undecided.push(index);
                continue;
            }
        };
        let own = Reach::of(&shape.hull, angle, unclip_ratio);
        if !has_line_size(own.width(), own.height(), image) {
            taken[index] = true;
            continue;
        }
        let joined = lines.iter_mut().find(|line| {
            let length = line.reach(shapes, line.angle, unclip_ratio).width();
            let frame = if length >= own.width() {
                line.angle
            } else {
                angle
            };
            angle_difference(line.angle, angle) <= MAX_ANGLE_DIFFERENCE
                && (line.reach(shapes, frame, unclip_ratio)).is_on_line_with(Reach::of(
                    &shape.hull,
                    frame,
                    unclip_ratio,
                ))
        });
        if let Some(line) = joined {
            line.members.push(index);
            line.fit(shapes);
        } else {
            lines.push(Line {
                members: vec![index],
                angle,
            });
        }
    }
    for index in undecided {
        if shapes[index].upright.is_none() {
            continue;
        }
        let joined = lines.iter_mut().find(|line| {
            (line.reach(shapes, line.angle, unclip_ratio)).is_on_line_with(Reach::of(
                &shapes[index].hull,
                line.angle,
                unclip_ratio,
            ))
        });
        if let Some(line) = joined {
            line.members.push(index);
        }
    }

    let mut boxes = Vec::new();
    for line in &lines {
        if let Some(box_) = line.to_box(shapes, unclip_ratio, image) {
            boxes.push(box_);
            for &index in &line.members {
                taken[index] = true;
            }
        }
    }
    let mut taken = taken.into_iter();
    shapes.retain(|_| taken.next() != Some(true));
    boxes
}

/// A turned box, which has whole pixels, as an area.
fn to_area(box_: &ModelBox) -> AreaBox {
    AreaBox {
        x: box_.x as u32,
        y: box_.y as u32,
        width: box_.width as u32,
        height: box_.height as u32,
        angle: box_.angle,
    }
}

/// The top and the left of a box in the image, after it is turned.
fn top_left(box_: &ModelBox) -> (f64, f64) {
    if box_.angle == 0.0 {
        return (box_.y, box_.x);
    }
    let corners = Turned::new(to_area(box_)).corners();
    (reach(&corners, (0.0, 1.0)).0, reach(&corners, (1.0, 0.0)).0)
}

/// Top to bottom, then left to right.
fn page_order(a: &ModelBox, b: &ModelBox) -> Ordering {
    let (a, b) = (top_left(a), top_left(b));
    a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1))
}

/// Share out the overlap of turned boxes at nearly the same angle, with the limits
/// and the number of passes of [`resolve_overlaps`]. Other pairs are left alone.
fn resolve_turned_overlaps(boxes: &mut [ModelBox], image: (u32, u32)) {
    let mut working: Vec<(ModelBox, (f64, f64))> = boxes
        .iter()
        .map(|box_| (*box_, (box_.width, box_.height)))
        .collect();
    for _ in 0..MAX_OVERLAP_PASSES {
        working.sort_by(|a, b| page_order(&a.0, &b.0));
        let mut changed = false;
        for first in 0..working.len() {
            for second in (first + 1)..working.len() {
                if let Some((a, b)) = share_overlap(working[first], working[second], image) {
                    working[first].0 = a;
                    working[second].0 = b;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (target, (box_, _)) in boxes.iter_mut().zip(working) {
        *target = box_;
    }
}

/// Two overlapping turned boxes after each gave up half of the overlap on the side
/// that faces the other, or `None` when they are left alone. Each box comes with
/// its width and height before any overlap was shared out.
fn share_overlap(
    (first, first_original): (ModelBox, (f64, f64)),
    (second, second_original): (ModelBox, (f64, f64)),
    image: (u32, u32),
) -> Option<(ModelBox, ModelBox)> {
    let (first_area, second_area) = (to_area(&first), to_area(&second));
    if angle_difference(first.angle, second.angle) > MAX_ANGLE_DIFFERENCE
        || !boxes_overlap(first_area, second_area)
    {
        return None;
    }
    // Measured in the frame of the longer box.
    let (sin, cos) = sin_cos(if first.width >= second.width {
        first.angle
    } else {
        second.angle
    });
    let corners = [first_area, second_area].map(|area| Turned::new(area).corners());
    let overlap_along = |direction| {
        let (a, b) = (reach(&corners[0], direction), reach(&corners[1], direction));
        a.1.min(b.1) - a.0.max(b.0)
    };
    let (along, down) = ((cos, sin), (-sin, cos));
    // The smaller overlap is shared out. A tie takes the one along the text.
    let is_along = overlap_along(along) <= overlap_along(down);
    let axis = if is_along { along } else { down };
    let overlap = overlap_along(axis);
    let side = |width, height| if is_along { width } else { height };
    let sides = [&first, &second].map(|box_| side(box_.width, box_.height));
    if overlap > sides[0].min(sides[1]) * MAX_RESOLVED_OVERLAP_FRACTION {
        return None;
    }
    // From the first box to the second.
    let centre = |corners: &[(f64, f64); 4]| {
        let (least, most) = reach(corners, axis);
        least + most
    };
    let facing = if centre(&corners[0]) <= centre(&corners[1]) {
        axis
    } else {
        (-axis.0, -axis.1)
    };
    let cut = |box_: ModelBox, original: (f64, f64), facing: (f64, f64)| {
        let old = side(box_.width, box_.height);
        // Rounded down, so that every cut is at least one pixel.
        let new = (old - overlap / 2.0).floor();
        if new < MIN_BOX_SIDE || new < side(original.0, original.1) * MIN_RESOLVED_BOX_FRACTION {
            return None;
        }
        // The box's own side can point the other way, as at 88 and -89 degrees.
        let (sin, cos) = sin_cos(box_.angle);
        let own = if is_along { (cos, sin) } else { (-sin, cos) };
        let back = (own.0 * facing.0 + own.1 * facing.1).signum() * (old - new) / 2.0;
        let (width, height) = if is_along {
            (new, box_.height)
        } else {
            (box_.width, new)
        };
        let result = ModelBox {
            x: whole(box_.x + (box_.width - width) / 2.0 - own.0 * back),
            y: whole(box_.y + (box_.height - height) / 2.0 - own.1 * back),
            width,
            height,
            ..box_
        };
        fits(&result, image).then_some(result)
    };
    let first = cut(first, first_original, facing)?;
    let second = cut(second, second_original, (-facing.0, -facing.1))?;
    Some((first, second))
}

/// The eight 8-connected neighbours, in a fixed order.
const NEIGHBOURS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// Scale a dimension, rounding to the nearest integer. Values below 1 become 0
/// and are raised to the minimum multiple later.
fn scaled_dimension(value: u32, scale: f64) -> u32 {
    (f64::from(value) * scale).round() as u32
}

/// Round a value to the nearest multiple of [`INPUT_MULTIPLE`], at least one
/// multiple. The intermediate arithmetic is in `u64` so a very large `u32`
/// cannot overflow.
fn round_to_multiple(value: u32) -> u32 {
    let multiple = u64::from(INPUT_MULTIPLE);
    let rounded = (u64::from(value) + multiple / 2) / multiple * multiple;
    u32::try_from(rounded)
        .unwrap_or(u32::MAX)
        .max(INPUT_MULTIPLE)
}

/// Merge boxes that sit on the same line.
///
/// A box joins the first group whose vertical centres are within
/// [`MERGE_VERTICAL_CENTRE_FRACTION`] of the taller box and whose horizontal
/// gap is within [`MERGE_HORIZONTAL_GAP_FACTOR`] of the shorter box. The
/// merged group is the bounding box and keeps the highest score. This mirrors
/// the prototype's first-match, single-pass behaviour.
fn merge_lines(boxes: Vec<ModelBox>) -> Vec<ModelBox> {
    let mut groups: Vec<ModelBox> = Vec::new();
    for box_ in boxes {
        let mut merged = false;
        for group in &mut groups {
            let taller = group.height.max(box_.height);
            let shorter = group.height.min(box_.height);
            let centre_a = group.y + group.height / 2.0;
            let centre_b = box_.y + box_.height / 2.0;
            let vertical_gap = (centre_a - centre_b).abs();
            let group_right = group.x + group.width;
            let box_right = box_.x + box_.width;
            // The gap is positive only when the boxes do not overlap; a
            // negative difference is clamped to zero. Writing it as a pair of
            // maxima avoids a strict comparison that has no observable effect
            // at the touching edge.
            let horizontal_gap = (box_.x - group_right).max(group.x - box_right).max(0.0);
            if vertical_gap <= taller * MERGE_VERTICAL_CENTRE_FRACTION
                && horizontal_gap <= shorter * MERGE_HORIZONTAL_GAP_FACTOR
            {
                let x0 = group.x.min(box_.x);
                let y0 = group.y.min(box_.y);
                let x1 = group_right.max(box_right);
                let y1 = (group.y + group.height).max(box_.y + box_.height);
                group.x = x0;
                group.y = y0;
                group.width = x1 - x0;
                group.height = y1 - y0;
                group.score = group.score.max(box_.score);
                merged = true;
                break;
            }
        }
        if !merged {
            groups.push(box_);
        }
    }
    groups
}

/// Clip a box to the original image. A box with no area left is dropped.
fn clamp_box(mut box_: ModelBox, original_width: u32, original_height: u32) -> Option<ModelBox> {
    let max_x = f64::from(original_width);
    let max_y = f64::from(original_height);
    let x0 = box_.x.clamp(0.0, max_x);
    let y0 = box_.y.clamp(0.0, max_y);
    let x1 = (box_.x + box_.width).clamp(0.0, max_x);
    let y1 = (box_.y + box_.height).clamp(0.0, max_y);
    let width = (x1 - x0).max(0.0);
    let height = (y1 - y0).max(0.0);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    box_.x = x0;
    box_.y = y0;
    box_.width = width;
    box_.height = height;
    Some(box_)
}

/// Sort top to bottom, then left to right. A turned box goes by its bounds.
fn sort_boxes(boxes: &mut [ModelBox]) {
    boxes.sort_by(page_order);
}

/// Resolve overlapping model boxes by moving their shared boundary to the
/// midpoint of the overlap.
///
/// Only model suggestions reach this function; hand-drawn and Add area boxes
/// never do. A pair is resolved along the axis where the overlap is smaller,
/// and only when the overlap is at most half of the smaller box's extent on
/// that axis and neither box would shrink below [`MIN_BOX_SIDE`] or half of its
/// original extent. Pairs that fail either check are left unchanged, so the
/// page's existing overlap message still applies. Nothing is dropped or merged.
///
/// The boxes are sorted by `y` then `x` before each pass, so the result does
/// not depend on the input order. At most [`MAX_OVERLAP_PASSES`] passes are
/// made; a pass that changes nothing ends the loop.
fn resolve_overlaps(boxes: &mut [ModelBox]) {
    // Keep the size each box had before any resolution, so the 50 percent
    // shrink limit is measured against the original suggestion.
    let mut working: Vec<(ModelBox, f64, f64)> = boxes
        .iter()
        .map(|box_| (*box_, box_.width, box_.height))
        .collect();
    for _ in 0..MAX_OVERLAP_PASSES {
        working.sort_by(|a, b| {
            a.0.y
                .total_cmp(&b.0.y)
                .then_with(|| a.0.x.total_cmp(&b.0.x))
        });
        let mut changed = false;
        for first in 0..working.len() {
            for second in (first + 1)..working.len() {
                let (before, after) = working.split_at_mut(second);
                let (first_box, first_width, first_height) = &mut before[first];
                let (second_box, second_width, second_height) = &mut after[0];
                if resolve_pair(
                    first_box,
                    (*first_width, *first_height),
                    second_box,
                    (*second_width, *second_height),
                ) {
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (target, (box_, _, _)) in boxes.iter_mut().zip(working) {
        *target = box_;
    }
}

/// Resolve one overlapping pair. Returns `true` when the pair was changed.
///
/// `first_original` and `second_original` are the boxes' `(width, height)`
/// before any resolution, used for the 50 percent shrink limit.
fn resolve_pair(
    first: &mut ModelBox,
    first_original: (f64, f64),
    second: &mut ModelBox,
    second_original: (f64, f64),
) -> bool {
    let first_right = first.x + first.width;
    let first_bottom = first.y + first.height;
    let second_right = second.x + second.width;
    let second_bottom = second.y + second.height;
    let overlap_x = (first_right.min(second_right) - first.x.max(second.x)).max(0.0);
    let overlap_y = (first_bottom.min(second_bottom) - first.y.max(second.y)).max(0.0);
    if overlap_x <= 0.0 || overlap_y <= 0.0 {
        return false;
    }

    // Resolve along the axis with the smaller overlap. A tie resolves `x`.
    let resolve_x = overlap_x <= overlap_y;
    let (overlap, first_start, first_end, second_start, second_end) = if resolve_x {
        (overlap_x, first.x, first_right, second.x, second_right)
    } else {
        (overlap_y, first.y, first_bottom, second.y, second_bottom)
    };
    let smaller_extent = (first_end - first_start).min(second_end - second_start);
    if overlap > smaller_extent * MAX_RESOLVED_OVERLAP_FRACTION {
        return false;
    }

    // A resolvable pair is strictly interleaved on the resolving axis: the low
    // box starts and ends first. Equal starts or ends make the overlap the whole
    // smaller extent, which the fraction check above already rejected.
    let (first_is_low, low_start, low_end, high_start, high_end) =
        match first_start.total_cmp(&second_start) {
            Ordering::Less => (true, first_start, first_end, second_start, second_end),
            Ordering::Greater => (false, second_start, second_end, first_start, first_end),
            Ordering::Equal => return false,
        };
    let (low_original, high_original) = if resolve_x {
        if first_is_low {
            (first_original.0, second_original.0)
        } else {
            (second_original.0, first_original.0)
        }
    } else {
        // Sorting by `y` then `x` guarantees `first.y <= second.y`; equal
        // starts are rejected above, so the first box is always the low box.
        (first_original.1, second_original.1)
    };
    let midpoint = (low_start.max(high_start) + low_end.min(high_end)) / 2.0;
    let new_low_extent = midpoint - low_start;
    let new_high_extent = high_end - midpoint;
    let low_too_small =
        new_low_extent < MIN_BOX_SIDE || new_low_extent < low_original * MIN_RESOLVED_BOX_FRACTION;
    let high_too_small = new_high_extent < MIN_BOX_SIDE
        || new_high_extent < high_original * MIN_RESOLVED_BOX_FRACTION;
    if low_too_small || high_too_small {
        return false;
    }

    if resolve_x {
        if first_is_low {
            first.width = midpoint - first.x;
            second.x = midpoint;
            second.width = second_right - midpoint;
        } else {
            second.width = midpoint - second.x;
            first.x = midpoint;
            first.width = first_right - midpoint;
        }
    } else {
        // The first box is always the low box on the `y` axis.
        first.height = midpoint - first.y;
        second.y = midpoint;
        second.height = second_bottom - midpoint;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn map_with(width: u32, height: u32, blobs: &[(u32, u32, u32, u32, f32)]) -> Vec<f32> {
        let mut map = vec![0.0f32; (width * height) as usize];
        for &(x, y, blob_width, blob_height, value) in blobs {
            for row in y..y + blob_height {
                for column in x..x + blob_width {
                    map[(row * width + column) as usize] = value;
                }
            }
        }
        map
    }

    fn box_(x: f64, y: f64, width: f64, height: f64, score: f64) -> ModelBox {
        ModelBox {
            x,
            y,
            width,
            height,
            score,
            angle: 0.0,
        }
    }

    fn assert_box(actual: &ModelBox, x: f64, y: f64, width: f64, height: f64, score: f64) {
        assert!((actual.x - x).abs() < 1e-12, "x {} != {x}", actual.x);
        assert!((actual.y - y).abs() < 1e-12, "y {} != {y}", actual.y);
        assert!(
            (actual.width - width).abs() < 1e-12,
            "width {} != {width}",
            actual.width
        );
        assert!(
            (actual.height - height).abs() < 1e-12,
            "height {} != {height}",
            actual.height
        );
        assert!(
            (actual.score - score).abs() < 1e-12,
            "score {} != {score}",
            actual.score
        );
    }

    fn default_params() -> DetectorParams {
        DetectorParams::default()
    }

    #[test]
    fn input_size_matches_the_eval_resize_rule() {
        assert_eq!(detector_input_size(1280, 720, 960), (960, 544));
        assert_eq!(detector_input_size(720, 1280, 960), (544, 960));
        assert_eq!(detector_input_size(100, 50, 960), (96, 64));
        assert_eq!(detector_input_size(960, 960, 960), (960, 960));
        assert_eq!(detector_input_size(33, 33, 960), (32, 32));
        assert_eq!(detector_input_size(1, 1, 960), (32, 32));
        // 405 * 0.75 = 303.75 -> 304 -> 320. Truncating instead of rounding
        // would give 303 -> 288.
        assert_eq!(detector_input_size(1280, 405, 960), (960, 320));
        // The cap is used: 360 -> 352.
        assert_eq!(detector_input_size(1280, 720, 640), (640, 352));
    }

    #[test]
    fn input_size_has_no_meaning_for_a_zero_dimension() {
        assert_eq!(detector_input_size(0, 0, 960), (0, 0));
        assert_eq!(detector_input_size(0, 5, 960), (0, 0));
        assert_eq!(detector_input_size(5, 0, 960), (0, 0));
    }

    #[test]
    fn prepare_input_is_nchw_bgr_with_imagenet_normalisation() {
        // 2x1: red then green. Alpha is 255 and 128; it must be ignored.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 128];
        let data = prepare_input(&rgba, 2, 1).expect("valid input");
        assert_eq!(data.len(), 6);
        let plane = 2;
        // Pixel 0, red: B=0, G=0, R=1.
        assert_eq!(data[0], ((0.0 - 0.406) / 0.225) as f32);
        assert_eq!(data[plane], ((0.0 - 0.456) / 0.224) as f32);
        assert_eq!(data[2 * plane], ((1.0 - 0.485) / 0.229) as f32);
        // Pixel 1, green: B=0, G=1, R=0.
        assert_eq!(data[1], ((0.0 - 0.406) / 0.225) as f32);
        assert_eq!(data[plane + 1], ((1.0 - 0.456) / 0.224) as f32);
        assert_eq!(data[2 * plane + 1], ((0.0 - 0.485) / 0.229) as f32);
    }

    #[test]
    fn prepare_input_ignores_alpha() {
        let opaque = prepare_input(&[10, 20, 30, 255], 1, 1).expect("valid input");
        let translucent = prepare_input(&[10, 20, 30, 0], 1, 1).expect("valid input");
        assert_eq!(opaque, translucent);
    }

    #[test]
    fn prepare_input_handles_rows_and_a_nonzero_blue_channel() {
        // 2x2: red, green on the first row; blue, white on the second.
        let rgba = [
            255, 0, 0, 255, // (0, 0) red
            0, 255, 0, 255, // (1, 0) green
            0, 0, 255, 255, // (0, 1) blue
            255, 255, 255, 255, // (1, 1) white
        ];
        let data = prepare_input(&rgba, 2, 2).expect("valid input");
        assert_eq!(data.len(), 12);
        let plane = 4;
        let blue_low = ((0.0 - 0.406) / 0.225) as f32;
        let blue_high = ((1.0 - 0.406) / 0.225) as f32;
        let green_low = ((0.0 - 0.456) / 0.224) as f32;
        let green_high = ((1.0 - 0.456) / 0.224) as f32;
        let red_low = ((0.0 - 0.485) / 0.229) as f32;
        let red_high = ((1.0 - 0.485) / 0.229) as f32;
        assert_eq!(&data[0..plane], &[blue_low, blue_low, blue_high, blue_high]);
        assert_eq!(
            &data[plane..2 * plane],
            &[green_low, green_high, green_low, green_high]
        );
        assert_eq!(
            &data[2 * plane..3 * plane],
            &[red_high, red_low, red_low, red_high]
        );
    }

    #[test]
    fn prepare_input_rejects_bad_input() {
        assert_eq!(
            prepare_input(&[0, 0, 0, 255], 2, 1),
            Err(TextModelError::BufferSize {
                expected: 8,
                actual: 4,
            })
        );
        assert_eq!(prepare_input(&[], 0, 1), Err(TextModelError::EmptyImage));
        assert_eq!(prepare_input(&[], 1, 0), Err(TextModelError::EmptyImage));
    }

    #[test]
    fn one_blob_produces_the_hand_computed_box() {
        // Component bbox 3x2 at (2, 1). Unclip distance is
        // (3 * 2 * 1.2) / (2 * (3 + 2)) = 0.72, so the box is
        // (1.28, 0.28) with size 4.44 x 3.44.
        let map = map_with(8, 4, &[(2, 1, 3, 2, 0.75)]);
        let boxes = boxes_from_map(&map, 8, 4, 8, 4, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 1);
        assert_box(&boxes[0], 1.28, 0.28, 4.44, 3.44, 0.75);
    }

    #[test]
    fn two_blobs_on_one_line_merge() {
        // Two 3x3 blobs at rows 1..=3. Unclip distance is
        // (3 * 3 * 1.2) / (2 * (3 + 3)) = 0.9, so the unclipped boxes are
        // (0, 0.1, 3.9, 4.8) and (5.1, 0.1, 4.8, 4.8); the horizontal gap is
        // 1.2, below 1.5 * the shorter height (7.2). The merged box is
        // (0, 0.1) with size 9.9 x 4.8.
        let map = map_with(16, 6, &[(0, 1, 3, 3, 0.75), (6, 1, 3, 3, 0.875)]);
        let boxes = boxes_from_map(&map, 16, 6, 16, 6, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 1);
        assert_box(&boxes[0], 0.0, 0.1, 9.9, 4.8, 0.875);
    }

    #[test]
    fn two_blobs_on_different_lines_do_not_merge() {
        // Two 3x3 blobs, one at rows 0..=2 and one at rows 5..=7. Unclip
        // distance is 0.9, so the boxes are (0.1, 0, 4.8, 3.9) and
        // (0.1, 4.1, 4.8, 3.9); the vertical centre distance is 4.1, above
        // half the taller height (1.95).
        let map = map_with(8, 8, &[(1, 0, 3, 3, 0.75), (1, 5, 3, 3, 0.875)]);
        let boxes = boxes_from_map(&map, 8, 8, 8, 8, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 2);
        assert_box(&boxes[0], 0.1, 0.0, 4.8, 3.9, 0.75);
        assert_box(&boxes[1], 0.1, 4.1, 4.8, 3.9, 0.875);
    }

    #[test]
    fn blob_below_the_box_threshold_is_dropped() {
        let map = map_with(8, 4, &[(2, 1, 3, 2, 0.5)]);
        let boxes = boxes_from_map(&map, 8, 4, 8, 4, default_params()).expect("valid map");
        assert!(boxes.is_empty());
    }

    #[test]
    fn all_zero_map_has_no_boxes() {
        let map = vec![0.0f32; 8 * 4];
        let boxes = boxes_from_map(&map, 8, 4, 8, 4, default_params()).expect("valid map");
        assert!(boxes.is_empty());
    }

    #[test]
    fn boxes_touching_each_edge_are_clamped() {
        // Four 3x3 corner blobs on a 20x20 map. Unclip distance is
        // (3 * 3 * 1.2) / (2 * (3 + 3)) = 0.9, so each box is 3.9 x 3.9 and is
        // clipped at the two edges it touches.
        let map = map_with(
            20,
            20,
            &[
                (0, 0, 3, 3, 0.75),
                (17, 0, 3, 3, 0.75),
                (0, 17, 3, 3, 0.75),
                (17, 17, 3, 3, 0.75),
            ],
        );
        let boxes = boxes_from_map(&map, 20, 20, 20, 20, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 4);
        assert_box(&boxes[0], 0.0, 0.0, 3.9, 3.9, 0.75);
        assert_box(&boxes[1], 16.1, 0.0, 3.9, 3.9, 0.75);
        assert_box(&boxes[2], 0.0, 16.1, 3.9, 3.9, 0.75);
        assert_box(&boxes[3], 16.1, 16.1, 3.9, 3.9, 0.75);
    }

    #[test]
    fn boxes_scale_to_the_original_image() {
        // A 2x2 blob at (4, 2) becomes a 3.2 x 3.2 box in map pixels: the
        // unclip distance is (2 * 2 * 1.2) / (2 * (2 + 2)) = 0.6. The original
        // is 24x18, so scale_x is 2 and scale_y is 3.
        let map = map_with(12, 6, &[(4, 2, 2, 2, 0.75)]);
        let boxes = boxes_from_map(&map, 12, 6, 24, 18, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 1);
        assert_box(&boxes[0], 6.8, 4.2, 6.4, 9.6, 0.75);
    }

    #[test]
    fn pixel_threshold_is_strictly_greater() {
        // Three pixels are 0.9 and one is exactly 0.25. With a strict `>`,
        // the 0.25 corner is excluded and the component score is 0.9. With
        // `>=` it is included and the score is 0.7375.
        let params = DetectorParams {
            pixel_threshold: 0.25,
            box_threshold: 0.5,
            unclip_ratio: 1.2,
            turn_threshold: None,
        };
        let mut map = map_with(8, 4, &[(2, 1, 2, 2, 0.75)]);
        map[11] = 0.25;
        let boxes = boxes_from_map(&map, 8, 4, 8, 4, params).expect("valid map");
        assert_eq!(boxes.len(), 1);
        // Component bbox 2x2 at (2, 1); unclip distance
        // (2 * 2 * 1.2) / (2 * (2 + 2)) = 0.6, so the box is (1.4, 0.4) with
        // size 3.2 x 3.2.
        assert_box(&boxes[0], 1.4, 0.4, 3.2, 3.2, 0.75);
    }

    #[test]
    fn box_threshold_is_inclusive() {
        // A 2x2 blob of exactly 0.5 has mean 0.5. The comparison is `<`, so
        // it is kept; a `<=` mutant would drop it.
        let params = DetectorParams {
            pixel_threshold: 0.3,
            box_threshold: 0.5,
            unclip_ratio: 1.2,
            turn_threshold: None,
        };
        let map = map_with(8, 4, &[(2, 1, 2, 2, 0.5)]);
        let boxes = boxes_from_map(&map, 8, 4, 8, 4, params).expect("valid map");
        assert_eq!(boxes.len(), 1);
        // Component bbox 2x2 at (2, 1); unclip distance
        // (2 * 2 * 1.2) / (2 * (2 + 2)) = 0.6, so the box is (1.4, 0.4) with
        // size 3.2 x 3.2.
        assert_box(&boxes[0], 1.4, 0.4, 3.2, 3.2, 0.5);
    }

    #[test]
    fn one_pixel_wide_or_tall_components_are_dropped() {
        let map = map_with(8, 8, &[(1, 1, 1, 5, 0.75), (4, 6, 5, 1, 0.75)]);
        let boxes = boxes_from_map(&map, 8, 8, 8, 8, default_params()).expect("valid map");
        assert!(boxes.is_empty());
    }

    #[test]
    fn one_pixel_components_are_dropped_even_with_a_large_unclip() {
        // With an unclip ratio of 3 a 1x10 bar grows to a box about 3.7 x 12.7,
        // which passes the later size filters. It must still be rejected by
        // the component-side filter.
        let params = DetectorParams {
            pixel_threshold: 0.3,
            box_threshold: 0.6,
            unclip_ratio: 3.0,
            turn_threshold: None,
        };
        let vertical = map_with(12, 12, &[(5, 1, 1, 10, 0.75)]);
        assert!(
            boxes_from_map(&vertical, 12, 12, 12, 12, params)
                .expect("valid map")
                .is_empty()
        );
        let horizontal = map_with(12, 12, &[(1, 5, 10, 1, 0.75)]);
        assert!(
            boxes_from_map(&horizontal, 12, 12, 12, 12, params)
                .expect("valid map")
                .is_empty()
        );
    }

    #[test]
    fn boxes_smaller_than_three_pixels_are_dropped() {
        let params = DetectorParams {
            pixel_threshold: 0.3,
            box_threshold: 0.6,
            unclip_ratio: 0.0,
            turn_threshold: None,
        };
        let small = map_with(8, 8, &[(1, 1, 2, 2, 0.75)]);
        assert!(
            boxes_from_map(&small, 8, 8, 8, 8, params)
                .expect("valid map")
                .is_empty()
        );
        let exact = map_with(8, 8, &[(1, 1, 3, 3, 0.75)]);
        let boxes = boxes_from_map(&exact, 8, 8, 8, 8, params).expect("valid map");
        assert_eq!(boxes.len(), 1);
        assert_box(&boxes[0], 1.0, 1.0, 3.0, 3.0, 0.75);
        // A box narrow in one dimension and tall in the other is also dropped.
        let narrow = map_with(8, 8, &[(1, 1, 2, 5, 0.75)]);
        assert!(
            boxes_from_map(&narrow, 8, 8, 8, 8, params)
                .expect("valid map")
                .is_empty()
        );
        let short = map_with(8, 8, &[(1, 1, 5, 2, 0.75)]);
        assert!(
            boxes_from_map(&short, 8, 8, 8, 8, params)
                .expect("valid map")
                .is_empty()
        );
    }

    #[test]
    fn a_box_covering_the_whole_image_is_dropped() {
        let map = vec![0.75f32; 8 * 8];
        let boxes = boxes_from_map(&map, 8, 8, 8, 8, default_params()).expect("valid map");
        assert!(boxes.is_empty());
    }

    #[test]
    fn box_area_share_boundary_is_exclusive() {
        // A 9x10 box in a 10x10 image has area 90 = 0.9 * 100. The comparison
        // is `>`, so the box is kept.
        let params = DetectorParams {
            pixel_threshold: 0.3,
            box_threshold: 0.6,
            unclip_ratio: 0.0,
            turn_threshold: None,
        };
        let map = map_with(10, 10, &[(0, 0, 9, 10, 0.75)]);
        let boxes = boxes_from_map(&map, 10, 10, 10, 10, params).expect("valid map");
        assert_eq!(boxes.len(), 1);
        assert_box(&boxes[0], 0.0, 0.0, 9.0, 10.0, 0.75);
    }

    #[test]
    fn box_aspect_boundary_is_exclusive() {
        // Map 10x100 with a 2x100 component. With a 1000x4 original the box
        // is 200x4, aspect 50, and is kept. With 1020x4 it is 204x4, aspect
        // 51, and is dropped.
        let params = DetectorParams {
            pixel_threshold: 0.3,
            box_threshold: 0.6,
            unclip_ratio: 0.0,
            turn_threshold: None,
        };
        let map = map_with(10, 100, &[(0, 0, 2, 100, 0.75)]);
        let kept = boxes_from_map(&map, 10, 100, 1000, 4, params).expect("valid map");
        assert_eq!(kept.len(), 1);
        assert_box(&kept[0], 0.0, 0.0, 200.0, 4.0, 0.75);
        let dropped = boxes_from_map(&map, 10, 100, 1020, 4, params).expect("valid map");
        assert!(dropped.is_empty());
    }

    #[test]
    fn neighbours_are_the_eight_connected_offsets() {
        assert_eq!(
            NEIGHBOURS,
            [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ]
        );
    }

    #[test]
    fn diagonal_pixels_form_one_component() {
        // Two diagonal pixels are 8-connected, so the component bbox is 2x2
        // and passes the minimum-size filter. Under 4-connectivity they would
        // be two 1x1 components and both would be dropped.
        let mut map = vec![0.0f32; 8 * 4];
        map[9] = 0.75;
        map[18] = 0.75;
        let boxes = boxes_from_map(&map, 8, 4, 8, 4, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 1);
        // Component bbox 2x2 at (1, 1); unclip distance
        // (2 * 2 * 1.2) / (2 * (2 + 2)) = 0.6, so the box is (0.4, 0.4) with
        // size 3.2 x 3.2.
        assert_box(&boxes[0], 0.4, 0.4, 3.2, 3.2, 0.75);
    }

    #[test]
    fn boxes_from_map_rejects_bad_input() {
        let params = default_params();
        assert_eq!(
            boxes_from_map(&[], 0, 4, 8, 4, params),
            Err(TextModelError::EmptyMap)
        );
        assert_eq!(
            boxes_from_map(&[], 8, 0, 8, 4, params),
            Err(TextModelError::EmptyMap)
        );
        assert_eq!(
            boxes_from_map(&[], 8, 4, 0, 4, params),
            Err(TextModelError::EmptyImage)
        );
        assert_eq!(
            boxes_from_map(&[], 8, 4, 8, 0, params),
            Err(TextModelError::EmptyImage)
        );
        assert_eq!(
            boxes_from_map(&[0.0; 31], 8, 4, 8, 4, params),
            Err(TextModelError::MapSize {
                expected: 32,
                actual: 31,
            })
        );
        let mut map = vec![0.0f32; 32];
        map[7] = f32::NAN;
        assert_eq!(
            boxes_from_map(&map, 8, 4, 8, 4, params),
            Err(TextModelError::NonFiniteMap { index: 7 })
        );
        for bad in [
            DetectorParams {
                pixel_threshold: f64::NAN,
                ..params
            },
            DetectorParams {
                box_threshold: f64::NAN,
                ..params
            },
            DetectorParams {
                unclip_ratio: f64::INFINITY,
                ..params
            },
        ] {
            assert_eq!(
                boxes_from_map(&[0.0; 32], 8, 4, 8, 4, bad),
                Err(TextModelError::NonFiniteParams)
            );
        }
    }

    #[test]
    fn merge_uses_the_taller_box_for_vertical_tolerance() {
        // Heights 10 and 4, centres 3 apart. The taller half-height (5)
        // allows the merge; the shorter half-height (2) would not.
        let merged = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 10.0, 0.9),
            box_(25.0, 6.0, 20.0, 4.0, 0.8),
        ]);
        assert_eq!(merged.len(), 1);
        assert_box(&merged[0], 0.0, 0.0, 45.0, 10.0, 0.9);
    }

    #[test]
    fn merge_uses_the_shorter_box_for_the_horizontal_gap() {
        // Heights 20 and 10, gap 20. The taller reference would allow 30 px,
        // the shorter reference allows 15 px, so the boxes stay separate.
        let separate = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 20.0, 0.9),
            box_(40.0, 5.0, 20.0, 10.0, 0.8),
        ]);
        assert_eq!(separate.len(), 2);
        // A gap of exactly 15 is allowed.
        let merged = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 20.0, 0.9),
            box_(35.0, 5.0, 20.0, 10.0, 0.8),
        ]);
        assert_eq!(merged.len(), 1);
        assert_box(&merged[0], 0.0, 0.0, 55.0, 20.0, 0.9);
    }

    #[test]
    fn merge_handles_a_box_to_the_left() {
        let merged = merge_lines(vec![
            box_(40.0, 0.0, 20.0, 20.0, 0.9),
            box_(0.0, 0.0, 20.0, 20.0, 0.8),
        ]);
        assert_eq!(merged.len(), 1);
        assert_box(&merged[0], 0.0, 0.0, 60.0, 20.0, 0.9);
    }

    #[test]
    fn merge_does_not_join_a_far_box_to_the_left() {
        // Heights 10 and a gap of 20: above the 15 px limit. This also pins
        // the left-side gap arithmetic.
        let separate = merge_lines(vec![
            box_(40.0, 0.0, 20.0, 10.0, 0.9),
            box_(0.0, 0.0, 20.0, 10.0, 0.8),
        ]);
        assert_eq!(separate.len(), 2);
    }

    #[test]
    fn merge_updates_the_bounding_box() {
        let merged = merge_lines(vec![
            box_(5.0, 5.0, 20.0, 20.0, 0.9),
            box_(30.0, 5.0, 20.0, 20.0, 0.8),
        ]);
        assert_eq!(merged.len(), 1);
        assert_box(&merged[0], 5.0, 5.0, 45.0, 20.0, 0.9);
    }

    #[test]
    fn merge_handles_overlapping_boxes() {
        let merged = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 20.0, 0.9),
            box_(10.0, 0.0, 20.0, 20.0, 0.8),
        ]);
        assert_eq!(merged.len(), 1);
        assert_box(&merged[0], 0.0, 0.0, 30.0, 20.0, 0.9);
    }

    #[test]
    fn merge_vertical_boundary_is_inclusive() {
        // Centres exactly 10 apart, taller height 20: allowed.
        let merged = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 20.0, 0.9),
            box_(25.0, 10.0, 20.0, 20.0, 0.8),
        ]);
        assert_eq!(merged.len(), 1);
        assert_box(&merged[0], 0.0, 0.0, 45.0, 30.0, 0.9);
        // 10.5 apart: rejected.
        let separate = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 20.0, 0.9),
            box_(25.0, 10.5, 20.0, 20.0, 0.8),
        ]);
        assert_eq!(separate.len(), 2);
    }

    #[test]
    fn merge_keeps_the_highest_score() {
        let merged = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 20.0, 0.7),
            box_(10.0, 0.0, 20.0, 20.0, 0.9),
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].score, 0.9);
    }

    #[test]
    fn a_box_merges_into_the_first_matching_group_only() {
        // The third box is within reach of both tall groups. The prototype
        // merges into the first and stops, leaving the second group alone.
        let merged = merge_lines(vec![
            box_(0.0, 0.0, 20.0, 100.0, 0.9),
            box_(300.0, 0.0, 20.0, 100.0, 0.8),
            box_(140.0, 0.0, 20.0, 100.0, 0.7),
        ]);
        assert_eq!(merged.len(), 2);
        assert_box(&merged[0], 0.0, 0.0, 160.0, 100.0, 0.9);
        assert_box(&merged[1], 300.0, 0.0, 20.0, 100.0, 0.8);
    }

    #[test]
    fn clamp_box_clips_to_the_image_and_drops_empty_boxes() {
        let clipped = clamp_box(box_(-5.0, -2.0, 10.0, 5.0, 0.9), 10, 10).expect("non-empty");
        assert_box(&clipped, 0.0, 0.0, 5.0, 3.0, 0.9);
        let clipped = clamp_box(box_(8.0, 8.0, 10.0, 10.0, 0.9), 10, 10).expect("non-empty");
        assert_box(&clipped, 8.0, 8.0, 2.0, 2.0, 0.9);
        assert!(clamp_box(box_(10.0, 0.0, 5.0, 5.0, 0.9), 10, 10).is_none());
        assert!(clamp_box(box_(0.0, 10.0, 5.0, 5.0, 0.9), 10, 10).is_none());
        assert!(clamp_box(box_(0.0, 0.0, 0.0, 5.0, 0.9), 10, 10).is_none());
        assert!(clamp_box(box_(0.0, 0.0, 5.0, 0.0, 0.9), 10, 10).is_none());
    }

    #[test]
    fn boxes_sort_by_y_then_x() {
        let mut boxes = vec![
            box_(5.0, 2.0, 1.0, 1.0, 0.9),
            box_(1.0, 1.0, 1.0, 1.0, 0.9),
            box_(3.0, 2.0, 1.0, 1.0, 0.9),
            box_(0.0, 2.0, 1.0, 1.0, 0.9),
        ];
        sort_boxes(&mut boxes);
        let coordinates: Vec<(f64, f64)> = boxes.iter().map(|b| (b.x, b.y)).collect();
        assert_eq!(
            coordinates,
            vec![(1.0, 1.0), (0.0, 2.0), (3.0, 2.0), (5.0, 2.0)]
        );
    }

    #[test]
    fn two_stacked_boxes_overlapping_by_six_pixels_split_at_the_midpoint() {
        // The overlap is y 44..50, so the midpoint is 47. The upper box keeps
        // 0..47 and the lower box keeps 47..94; they touch at 47.
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 50.0, 0.9),
            box_(0.0, 44.0, 100.0, 50.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_eq!(boxes.len(), 2);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 47.0, 0.9);
        assert_box(&boxes[1], 0.0, 47.0, 100.0, 47.0, 0.8);
    }

    #[test]
    fn three_stacked_lines_resolve_to_touching_boxes() {
        // First the 0..50 and 44..94 boxes split at 47. Then the resulting
        // 47..94 box and the 88..138 box split at 91. The middle box keeps
        // 47..91 and the last box keeps 91..138.
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 50.0, 0.9),
            box_(0.0, 44.0, 100.0, 50.0, 0.8),
            box_(0.0, 88.0, 100.0, 50.0, 0.7),
        ];
        resolve_overlaps(&mut boxes);
        assert_eq!(boxes.len(), 3);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 47.0, 0.9);
        assert_box(&boxes[1], 0.0, 47.0, 100.0, 44.0, 0.8);
        assert_box(&boxes[2], 0.0, 91.0, 100.0, 47.0, 0.7);
    }

    #[test]
    fn a_large_overlap_is_left_alone() {
        // The y overlap is 40 px, more than half of the 50 px smaller extent.
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 50.0, 0.9),
            box_(0.0, 10.0, 100.0, 50.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 50.0, 0.9);
        assert_box(&boxes[1], 0.0, 10.0, 100.0, 50.0, 0.8);
    }

    #[test]
    fn a_box_that_would_become_too_small_is_left_alone() {
        // The 1 px overlap passes the fraction check, but splitting at 2.5
        // would leave both boxes 2.5 px tall, below MIN_BOX_SIDE (3).
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 3.0, 0.9),
            box_(0.0, 2.0, 100.0, 3.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 3.0, 0.9);
        assert_box(&boxes[1], 0.0, 2.0, 100.0, 3.0, 0.8);
    }

    #[test]
    fn touching_boxes_are_unchanged() {
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 50.0, 0.9),
            box_(0.0, 50.0, 100.0, 50.0, 0.8),
            box_(100.0, 0.0, 50.0, 100.0, 0.7),
        ];
        let mut expected = boxes.clone();
        sort_boxes(&mut expected);
        resolve_overlaps(&mut boxes);
        assert_eq!(boxes, expected);
    }

    #[test]
    fn resolution_is_deterministic() {
        let boxes = vec![
            box_(0.0, 0.0, 100.0, 50.0, 0.9),
            box_(0.0, 44.0, 100.0, 50.0, 0.8),
            box_(0.0, 88.0, 100.0, 50.0, 0.7),
        ];
        let mut forward = boxes.clone();
        let mut reversed = boxes;
        reversed.reverse();
        resolve_overlaps(&mut forward);
        resolve_overlaps(&mut reversed);
        assert_eq!(forward, reversed);
    }

    #[test]
    fn resolution_needs_a_second_pass() {
        // A-B is skipped while A is 200 wide. A-C then shrinks A to 150, so
        // the second pass can split A-B at 145. A single pass would leave A
        // and B overlapping by 10 px.
        let mut boxes = vec![
            box_(0.0, 0.0, 200.0, 1000.0, 0.9),
            box_(140.0, 0.0, 20.0, 20.0, 0.8),
            box_(100.0, 30.0, 200.0, 1000.0, 0.7),
        ];
        resolve_overlaps(&mut boxes);
        assert_eq!(boxes.len(), 3);
        assert_box(&boxes[0], 0.0, 0.0, 145.0, 1000.0, 0.9);
        assert_box(&boxes[1], 145.0, 0.0, 15.0, 20.0, 0.8);
        assert_box(&boxes[2], 150.0, 30.0, 150.0, 1000.0, 0.7);
    }

    #[test]
    fn only_the_low_box_would_become_too_small() {
        // The split at 12.5 leaves the low box 2.5 px tall, below MIN_BOX_SIDE,
        // while the high box stays 17.5 px tall.
        let mut boxes = vec![
            box_(0.0, 10.0, 100.0, 3.0, 0.9),
            box_(0.0, 12.0, 100.0, 18.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 0.0, 10.0, 100.0, 3.0, 0.9);
        assert_box(&boxes[1], 0.0, 12.0, 100.0, 18.0, 0.8);
    }

    #[test]
    fn only_the_high_box_would_become_too_small() {
        // The split at 7.75 leaves the high box 2.25 px tall, below
        // MIN_BOX_SIDE, while the low box stays 7.75 px tall.
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 8.5, 0.9),
            box_(0.0, 7.0, 100.0, 3.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 8.5, 0.9);
        assert_box(&boxes[1], 0.0, 7.0, 100.0, 3.0, 0.8);
    }

    #[test]
    fn a_low_box_exactly_at_the_minimum_is_resolved() {
        // The split at 3 leaves the low box exactly MIN_BOX_SIDE tall, which
        // is allowed.
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 4.0, 0.9),
            box_(0.0, 2.0, 100.0, 8.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 3.0, 0.9);
        assert_box(&boxes[1], 0.0, 3.0, 100.0, 7.0, 0.8);
    }

    #[test]
    fn a_high_box_exactly_at_the_minimum_is_resolved() {
        // The split at 7 leaves the high box exactly MIN_BOX_SIDE tall, which
        // is allowed.
        let mut boxes = vec![
            box_(0.0, 0.0, 100.0, 8.0, 0.9),
            box_(0.0, 6.0, 100.0, 4.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 0.0, 0.0, 100.0, 7.0, 0.9);
        assert_box(&boxes[1], 0.0, 7.0, 100.0, 3.0, 0.8);
    }

    #[test]
    fn the_second_box_can_be_the_low_box() {
        // Sorting by y puts the box at x 100 first, but the overlap is resolved
        // on x, where the second box starts at x 50 and is the low box.
        let mut boxes = vec![
            box_(100.0, 0.0, 100.0, 100.0, 0.9),
            box_(50.0, 10.0, 100.0, 100.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 125.0, 0.0, 75.0, 100.0, 0.9);
        assert_box(&boxes[1], 50.0, 10.0, 75.0, 100.0, 0.8);
    }

    #[test]
    fn a_small_first_box_with_a_large_start_still_limits_the_overlap() {
        // The first box is only 10 px wide but starts at x 100. The overlap is
        // 6 px, more than half of that 10 px extent, so the pair is left alone.
        let mut boxes = vec![
            box_(100.0, 0.0, 10.0, 10.0, 0.9),
            box_(104.0, 0.0, 100.0, 100.0, 0.8),
        ];
        resolve_overlaps(&mut boxes);
        assert_box(&boxes[0], 100.0, 0.0, 10.0, 10.0, 0.9);
        assert_box(&boxes[1], 104.0, 0.0, 100.0, 100.0, 0.8);
    }

    #[test]
    fn the_fifty_percent_shrink_limit_uses_the_original_size() {
        // The low box is already 60 px wide but its original width was 100. A
        // split at 50 leaves exactly half the original, so it is allowed.
        let mut first = box_(0.0, 0.0, 60.0, 100.0, 0.9);
        let mut second = box_(40.0, 0.0, 100.0, 100.0, 0.8);
        assert!(resolve_pair(
            &mut first,
            (100.0, 100.0),
            &mut second,
            (100.0, 100.0),
        ));
        assert_box(&first, 0.0, 0.0, 50.0, 100.0, 0.9);
        assert_box(&second, 50.0, 0.0, 90.0, 100.0, 0.8);

        // A split at 49 leaves less than half the original, so it is refused.
        let mut first = box_(0.0, 0.0, 60.0, 100.0, 0.9);
        let mut second = box_(38.0, 0.0, 100.0, 100.0, 0.8);
        assert!(!resolve_pair(
            &mut first,
            (100.0, 100.0),
            &mut second,
            (100.0, 100.0),
        ));
        assert_box(&first, 0.0, 0.0, 60.0, 100.0, 0.9);
        assert_box(&second, 38.0, 0.0, 100.0, 100.0, 0.8);
    }

    #[test]
    fn the_fifty_percent_shrink_limit_applies_to_the_high_box() {
        // The high box is already 65 px wide but its original width was 100. A
        // split at 85 leaves exactly half the original, so it is allowed.
        let mut first = box_(0.0, 0.0, 100.0, 100.0, 0.9);
        let mut second = box_(70.0, 0.0, 65.0, 100.0, 0.8);
        assert!(resolve_pair(
            &mut first,
            (100.0, 100.0),
            &mut second,
            (100.0, 100.0),
        ));
        assert_box(&first, 0.0, 0.0, 85.0, 100.0, 0.9);
        assert_box(&second, 85.0, 0.0, 50.0, 100.0, 0.8);

        // A split at 85 leaves the high box 49 px, below half its original.
        let mut first = box_(0.0, 0.0, 100.0, 100.0, 0.9);
        let mut second = box_(70.0, 0.0, 64.0, 100.0, 0.8);
        assert!(!resolve_pair(
            &mut first,
            (100.0, 100.0),
            &mut second,
            (100.0, 100.0),
        ));
        assert_box(&first, 0.0, 0.0, 100.0, 100.0, 0.9);
        assert_box(&second, 70.0, 0.0, 64.0, 100.0, 0.8);
    }

    fn boxes_overlap(first: &ModelBox, second: &ModelBox) -> bool {
        let first_right = first.x + first.width;
        let first_bottom = first.y + first.height;
        let second_right = second.x + second.width;
        let second_bottom = second.y + second.height;
        first.x.max(second.x) < first_right.min(second_right)
            && first.y.max(second.y) < first_bottom.min(second_bottom)
    }

    // Turned boxes. The slanted bar is a stair of blocks 4 wide and 3 high, each
    // starting at the far corner of the one before, so its hull is a bar along
    // the 3-4-5 slope. Seen along that slope, n blocks are 5n long, and the free
    // corners of a block, (4, 0) and (0, 3), are 2.4 to either side: 4.8 high.

    fn stair(map: &mut [f32], width: u32, start: (u32, u32), blocks: std::ops::Range<u32>) {
        for block in blocks {
            for y in 0..3 {
                for x in 0..4 {
                    let (x, y) = (start.0 + 4 * block + x, start.1 + 3 * block + y);
                    map[(y * width + x) as usize] = 0.75;
                }
            }
        }
    }

    fn turning(threshold: f64) -> DetectorParams {
        DetectorParams {
            turn_threshold: Some(threshold),
            ..DetectorParams::default()
        }
    }

    fn turned_box(x: f64, y: f64, width: f64, height: f64, angle: f64) -> ModelBox {
        ModelBox {
            angle,
            ..box_(x, y, width, height, 0.75)
        }
    }

    fn assert_fitted(points: &[(f64, f64)], angle: f64, long: f64, short: f64) {
        let fitted = smallest_rectangle(&convex_hull(points.to_vec())).expect("a hull");
        assert!((fitted.angle - angle).abs() < 1e-6, "{fitted:?}");
        assert!((fitted.long - long).abs() < 1e-9, "{fitted:?}");
        assert!((fitted.short - short).abs() < 1e-9, "{fitted:?}");
    }

    #[test]
    fn the_hull_keeps_only_the_outer_corners() {
        let points = vec![
            (2.0, 2.0),
            (4.0, 0.0),
            (0.0, 0.0),
            (2.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
        ];
        assert_eq!(
            convex_hull(points),
            [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]
        );
    }

    #[test]
    fn the_smallest_rectangle_of_a_3_4_5_bar_is_the_bar() {
        // 50 along (4, 3) / 5 is (40, 30), and 10 across it is (-6, 8).
        // atan(3 / 4) = 36.8698976 degrees.
        let bar = [(0.0, 0.0), (40.0, 30.0), (34.0, 38.0), (-6.0, 8.0)];
        assert_fitted(&bar, 36.869_897_6, 50.0, 10.0);
        // A point inside changes nothing.
        let mut more = bar.to_vec();
        more.push((20.0, 20.0));
        assert_fitted(&more, 36.869_897_6, 50.0, 10.0);
        // Rising instead of falling, and steep: atan(4 / 3) = 53.1301024.
        assert_fitted(&bar.map(|(x, y)| (x, -y)), -36.869_897_6, 50.0, 10.0);
        assert_fitted(&bar.map(|(x, y)| (y, x)), 53.130_102_4, 50.0, 10.0);
        // Turned by half a turn it is the same bar.
        assert_fitted(&bar.map(|(x, y)| (-x, -y)), 36.869_897_6, 50.0, 10.0);
    }

    #[test]
    fn an_upright_bar_reads_as_90_degrees_and_a_square_as_level() {
        let bar = |width, height| [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)];
        assert_fitted(&bar(2.0, 10.0), 90.0, 10.0, 2.0);
        assert_fitted(&bar(10.0, 2.0), 0.0, 10.0, 2.0);
        assert_fitted(&bar(10.0, 10.0), 0.0, 10.0, 10.0);
    }

    #[test]
    fn of_equally_small_rectangles_the_least_turned_is_taken() {
        // Every rectangle on a side of a right triangle has twice its area: 4 x 3
        // on the short sides, and 5 x 2.4 on the long one, at -36.87 degrees.
        assert_fitted(&[(0.0, 0.0), (4.0, 0.0), (0.0, 3.0)], 0.0, 4.0, 3.0);
        assert_fitted(&[(0.0, 3.0), (4.0, 3.0), (4.0, 0.0)], 0.0, 4.0, 3.0);
    }

    #[test]
    fn line_angles_run_from_over_minus_90_to_90() {
        assert_eq!(line_angle(-90.0), 90.0);
        assert_eq!(line_angle(90.0), 90.0);
        assert_eq!(line_angle(91.0), -89.0);
        assert_eq!(line_angle(-91.0), 89.0);
        assert_eq!(line_angle(180.0), 0.0);
        assert_eq!(angle_difference(88.0, -89.0), 3.0);
        assert_eq!(angle_difference(-10.0, 10.0), 20.0);
    }

    /// The corners of a bar along `(x, y)`, with its other side along `(-y, x)`.
    fn bar(x: f64, y: f64, across: f64) -> [(f64, f64); 4] {
        let (u, v) = (-y * across, x * across);
        [(0.0, 0.0), (x, y), (x + u, y + v), (u, v)]
    }

    #[test]
    fn a_short_or_nearly_square_shape_has_no_direction() {
        let one = (1.0, 1.0);
        // 20 x 5 along the 3-4-5 slope: under 24 long.
        assert_eq!(
            direction(&bar(16.0, 12.0, 0.25), one, 5.0),
            Direction::Undecided
        );
        // 25 x 5: long enough, and five times as long as high.
        let long = bar(20.0, 15.0, 0.2);
        assert_eq!(direction(&long, one, 5.0), Direction::Slanted(37.0));
        // The same shape where a map pixel is 2 image pixels: 12.5 map pixels.
        assert_eq!(direction(&long, (2.0, 2.0), 5.0), Direction::Undecided);
        // Where it is only 2 wide, the map length is |(10, 15)| = 18.03; where it is
        // only 2 high, |(20, 7.5)| = 21.36; both are too short.
        assert_eq!(direction(&long, (2.0, 1.0), 5.0), Direction::Undecided);
        assert_eq!(direction(&long, (1.0, 2.0), 5.0), Direction::Undecided);
        // 35 x 10 is 3.5 to 1, and 25 x 10 only 2.5 to 1.
        let wide = bar(28.0, 21.0, 10.0 / 35.0);
        assert_eq!(direction(&wide, one, 5.0), Direction::Slanted(37.0));
        assert_eq!(
            direction(&bar(20.0, 15.0, 0.4), one, 5.0),
            Direction::Undecided
        );
        assert_eq!(direction(&[], one, 5.0), Direction::Undecided);
    }

    #[test]
    fn a_small_slant_from_level_or_from_vertical_is_level() {
        // Slope 1 in 16 is 3.576 degrees. The bar is 96.2 x 8.0 = 771, against
        // 96.5 x 14 = 1351 upright.
        let one = (1.0, 1.0);
        let slight = bar(96.0, 6.0, 1.0 / 12.0);
        assert_eq!(direction(&slight, one, 3.0), Direction::Slanted(4.0));
        assert_eq!(direction(&slight, one, 5.0), Direction::Level);
        // The angle is tested before it is rounded to 4.
        assert_eq!(direction(&slight, one, 4.0), Direction::Level);
        // 90 - 3.576 = 86.424, the same slant from vertical.
        let steep = slight.map(|(x, y)| (y, x));
        assert_eq!(direction(&steep, one, 3.0), Direction::Slanted(86.0));
        assert_eq!(direction(&steep, one, 5.0), Direction::Level);
    }

    #[test]
    fn a_slant_that_saves_little_area_is_level() {
        // The long edge from (80, 0) to (0, 10) slants by 7.1 degrees. The point
        // (2, 0) is 780 / 80.62 from it, so the rectangle there has an area of
        // 780, which is 97.5% of the upright 80 x 10.
        let points = [(2.0, 0.0), (80.0, 0.0), (0.0, 10.0), (0.0, 2.0)];
        let hull = convex_hull(points.to_vec());
        assert_fitted(
            &points,
            -7.125_016_3,
            6500.0f64.sqrt(),
            780.0 / 6500.0f64.sqrt(),
        );
        assert_eq!(direction(&hull, (1.0, 1.0), 5.0), Direction::Level);
    }

    #[test]
    fn a_slanted_bar_gets_a_turned_box_in_whole_pixels() {
        // 12 blocks from (20, 20) end at (68, 56), so the middle is (44, 38). The
        // slope is 36.87 degrees, which rounds to 37 (sin 0.6018150, cos 0.7986355).
        // At 37 degrees the corners reach from 0 to 48 cos + 36 sin = 59.99984 along,
        // and down from -4 sin - 11 (4 sin - 3 cos) = -2.53215 to 3 cos = 2.39591:
        // 4.92806. The growth is 59.99984 * 4.92806 * 0.6 / 64.92790 = 2.73241, so
        // the box is 65.465 x 10.393 and starts at (44 - 32.732, 38 - 5.196).
        let mut map = map_with(128, 96, &[]);
        stair(&mut map, 128, (20, 20), 0..12);
        let boxes = boxes_from_map(&map, 128, 96, 128, 96, turning(5.0)).expect("valid map");
        assert_eq!(boxes, [turned_box(11.0, 33.0, 65.0, 10.0, 37.0)]);
    }

    #[test]
    fn nothing_is_turned_by_default() {
        // The same bar covers 48 x 36 upright. The growth is
        // 48 * 36 * 1.2 / (2 * 84) = 12.342857.
        let mut map = map_with(128, 96, &[]);
        stair(&mut map, 128, (20, 20), 0..12);
        let boxes = boxes_from_map(&map, 128, 96, 128, 96, default_params()).expect("valid map");
        assert_eq!(boxes.len(), 1);
        let growth = 2073.6 / 168.0;
        assert_box(
            &boxes[0],
            20.0 - growth,
            20.0 - growth,
            48.0 + 2.0 * growth,
            36.0 + 2.0 * growth,
            0.75,
        );
        assert_eq!(boxes[0].angle, 0.0);
    }

    #[test]
    fn the_angle_is_measured_in_image_pixels() {
        // The map is 120 x 90 and the image 120 x 120, so blocks of 4 x 3 are 4 x 4
        // and the bar slants by 45 degrees: 48 * sqrt(2) = 67.882 long and
        // 4 * sqrt(2) = 5.657 high. The growth is 384 * 0.6 / 73.539 = 3.133, so
        // the box is 74.148 x 11.923. It starts at (30, 20 * 4 / 3) in the image,
        // so its middle is (54, 50.667).
        let mut map = map_with(120, 90, &[]);
        stair(&mut map, 120, (30, 20), 0..12);
        let boxes = boxes_from_map(&map, 120, 90, 120, 120, turning(5.0)).expect("valid map");
        assert_eq!(boxes, [turned_box(17.0, 45.0, 74.0, 12.0, 45.0)]);
    }

    #[test]
    fn a_turned_box_that_does_not_fit_stays_upright() {
        // From (0, 0) the middle is (24, 18), under half of 65 from the left edge.
        let mut map = map_with(128, 96, &[]);
        stair(&mut map, 128, (0, 0), 0..12);
        let turned = boxes_from_map(&map, 128, 96, 128, 96, turning(5.0)).expect("valid map");
        let upright = boxes_from_map(&map, 128, 96, 128, 96, default_params()).expect("valid map");
        assert_eq!(turned.len(), 1);
        // The growth is 12.342857 as above, cut at the left and the top.
        let growth = 2073.6 / 168.0;
        assert_box(&turned[0], 0.0, 0.0, 48.0 + growth, 36.0 + growth, 0.75);
        assert_eq!(turned, upright);
    }

    #[test]
    fn the_fit_limit_includes_the_edges() {
        let image = (100, 50);
        assert!(fits(&turned_box(0.0, 0.0, 100.0, 50.0, 10.0), image));
        assert!(!fits(&turned_box(-1.0, 0.0, 100.0, 50.0, 10.0), image));
        assert!(!fits(&turned_box(0.0, -1.0, 100.0, 50.0, 10.0), image));
        assert!(!fits(&turned_box(1.0, 0.0, 100.0, 50.0, 10.0), image));
        assert!(!fits(&turned_box(0.0, 1.0, 100.0, 50.0, 10.0), image));
    }

    #[test]
    fn two_parts_of_a_slanted_line_become_one_box() {
        // Blocks 0 to 7 and 10 to 17: a gap of 10 along the slope, under 1.5 times
        // the height of about 10. Each part is 39.99990 x 4.88264 at 37 degrees and
        // grows by 2.61088. Together they reach 32 blocks' width: 40 cos + 30 sin =
        // 49.99987 further along and 0.11354 further up, so the box is
        // 95.2215 x 10.2179 about (20 + 36, 20 + 27).
        let mut map = map_with(128, 96, &[]);
        stair(&mut map, 128, (20, 20), 0..8);
        stair(&mut map, 128, (20, 20), 10..18);
        let boxes = boxes_from_map(&map, 128, 96, 128, 96, turning(5.0)).expect("valid map");
        assert_eq!(boxes, [turned_box(8.0, 42.0, 95.0, 10.0, 37.0)]);
    }

    #[test]
    fn slanted_lines_side_by_side_stay_apart() {
        // The second bar is 24 lower, which is 24 cos = 19.2 across the slope: more
        // than half the height of 10. Its middle is 24 lower too.
        let mut map = map_with(128, 96, &[]);
        stair(&mut map, 128, (20, 20), 0..12);
        stair(&mut map, 128, (20, 44), 0..12);
        let boxes = boxes_from_map(&map, 128, 96, 128, 96, turning(5.0)).expect("valid map");
        assert_eq!(
            boxes,
            [
                turned_box(11.0, 33.0, 65.0, 10.0, 37.0),
                turned_box(11.0, 57.0, 65.0, 10.0, 37.0),
            ]
        );
    }

    #[test]
    fn a_short_word_joins_a_slanted_line() {
        // A 6 x 6 square from (73, 58) is too short to show a direction. Measured
        // from (20, 20) at 37 degrees it is 6 (cos + sin) = 8.40270 each way about
        // (69.398, -0.95759), and grows by 0.3 * 8.40270 = 2.52081, so it starts at
        // 62.676: just before the bar's end at 62.732. Together they reach from
        // -2.73241 to 76.12017 along and from -7.67975 to 5.76458 down: 78.853 x
        // 13.444 about (49.8813, 41.3182).
        let mut map = map_with(128, 96, &[(73, 58, 6, 6, 0.875)]);
        stair(&mut map, 128, (20, 20), 0..12);
        let boxes = boxes_from_map(&map, 128, 96, 128, 96, turning(5.0)).expect("valid map");
        let expected = ModelBox {
            score: 0.875,
            ..turned_box(10.0, 35.0, 79.0, 13.0, 37.0)
        };
        assert_eq!(boxes, [expected]);
    }

    #[test]
    fn a_short_word_away_from_the_line_keeps_its_upright_box() {
        // The square at (100, 10) is far above the bar. Its growth is
        // 6 * 6 * 1.2 / 24 = 1.8. It is higher, so it comes first.
        let mut map = map_with(128, 96, &[(100, 10, 6, 6, 0.75)]);
        stair(&mut map, 128, (20, 20), 0..12);
        let boxes = boxes_from_map(&map, 128, 96, 128, 96, turning(5.0)).expect("valid map");
        assert_eq!(boxes.len(), 2);
        assert_box(&boxes[0], 98.2, 8.2, 9.6, 9.6, 0.75);
        assert_eq!(boxes[1], turned_box(11.0, 33.0, 65.0, 10.0, 37.0));
    }

    #[test]
    fn a_turned_box_is_sorted_by_its_bounds() {
        // Turned by 90 degrees about (130, 60), 60 x 20 reaches from y 30 to 90 and
        // from x 120 to 140.
        let turned = turned_box(100.0, 50.0, 60.0, 20.0, 90.0);
        let above = box_(125.0, 30.0, 10.0, 5.0, 0.75);
        let below = box_(0.0, 40.0, 10.0, 5.0, 0.75);
        let mut boxes = [below, above, turned];
        sort_boxes(&mut boxes);
        assert_eq!(boxes, [turned, above, below]);
    }

    fn shared(a: ModelBox, b: ModelBox) -> [ModelBox; 2] {
        let mut boxes = [a, b];
        resolve_turned_overlaps(&mut boxes, (400, 400));
        sort_boxes(&mut boxes);
        boxes
    }

    #[test]
    fn turned_lines_share_out_a_small_overlap() {
        // Two 60 x 20 boxes at 20 degrees (sin 0.3420, cos 0.9397), centred on
        // (100, 100) and (94, 116). The second is 6 sin + 16 cos = 17.0872 lower
        // across the text, so they overlap by 2.9128. Each gives up 1.4564 and is
        // rounded down to 18, and its middle moves 1 away, by (0.3420, -0.9397):
        // to (100.342, 99.060) and (93.658, 116.940).
        assert_eq!(
            shared(
                turned_box(70.0, 90.0, 60.0, 20.0, 20.0),
                turned_box(64.0, 106.0, 60.0, 20.0, 20.0),
            ),
            [
                turned_box(70.0, 90.0, 60.0, 18.0, 20.0),
                turned_box(64.0, 108.0, 60.0, 18.0, 20.0),
            ]
        );
        // Centred on (100, 100) and (153, 119): 53 cos + 19 sin = 56.3021 apart
        // along the text, an overlap of 3.6979. Each gives up 1.8490 and becomes
        // 58 long, about (99.060, 99.658) and (153.940, 119.342).
        assert_eq!(
            shared(
                turned_box(70.0, 90.0, 60.0, 20.0, 20.0),
                turned_box(123.0, 109.0, 60.0, 20.0, 20.0),
            ),
            [
                turned_box(70.0, 90.0, 58.0, 20.0, 20.0),
                turned_box(125.0, 109.0, 58.0, 20.0, 20.0),
            ]
        );
    }

    #[test]
    fn a_box_gives_up_the_side_that_faces_the_other_at_either_end_of_the_scale() {
        // Both boxes stand upright, centred on (100, 100) and (84, 100), and
        // overlap by 4 across. At -90 degrees the box's own sides point the other
        // way from those at 90. Each loses 2, and its middle moves 1 away.
        let boxes = shared(
            turned_box(70.0, 90.0, 60.0, 20.0, 90.0),
            turned_box(54.0, 90.0, 60.0, 20.0, -90.0),
        );
        assert_eq!(
            boxes,
            [
                turned_box(53.0, 91.0, 60.0, 18.0, -90.0),
                turned_box(71.0, 91.0, 60.0, 18.0, 90.0),
            ]
        );
    }

    #[test]
    fn some_turned_overlaps_are_left_alone() {
        let first = turned_box(70.0, 90.0, 60.0, 20.0, 20.0);
        // Centred 2 left and 6 down: 2 sin + 6 cos = 6.32 across the text, so the
        // overlap is 13.68, over half of 20.
        let near = turned_box(68.0, 96.0, 60.0, 20.0, 20.0);
        assert_eq!(shared(first, near), [first, near]);
        // The overlap that was shared out above, with 6 degrees between the boxes.
        let other = turned_box(64.0, 106.0, 60.0, 20.0, 26.0);
        let mut boxes = [first, other];
        resolve_turned_overlaps(&mut boxes, (400, 400));
        assert_eq!(boxes, [first, other]);
        // Boxes that only touch: 20 apart at 90 degrees.
        let upright = turned_box(70.0, 90.0, 60.0, 20.0, 90.0);
        let touching = turned_box(50.0, 90.0, 60.0, 20.0, 90.0);
        assert_eq!(shared(upright, touching), [touching, upright]);
    }

    #[test]
    fn a_cut_that_pushes_a_box_out_of_the_image_is_not_made() {
        // At 45 degrees, centred on (39, 61) and (30, 70): 18 / sqrt(2) = 12.73
        // across the text, an overlap of 7.27. Each would become 16 high, and the
        // middle of the second would move 1.41 to the left, so x would be -1.
        let first = turned_box(9.0, 51.0, 60.0, 20.0, 45.0);
        let at_edge = turned_box(0.0, 60.0, 60.0, 20.0, 45.0);
        let mut boxes = [first, at_edge];
        resolve_turned_overlaps(&mut boxes, (400, 400));
        assert_eq!(boxes, [first, at_edge]);
    }

    #[test]
    fn a_turning_threshold_that_is_not_a_number_is_an_error() {
        let map = map_with(8, 4, &[]);
        assert_eq!(
            boxes_from_map(&map, 8, 4, 8, 4, turning(f64::NAN)),
            Err(TextModelError::NonFiniteParams)
        );
    }

    #[test]
    fn level_text_is_the_same_with_and_without_turning() {
        // Two parts of a level line, a short word and a second line that overlaps.
        let blobs = [
            (4, 10, 40, 8, 0.75),
            (50, 11, 30, 7, 0.875),
            (90, 10, 8, 8, 0.75),
            (4, 22, 60, 8, 0.75),
        ];
        let map = map_with(128, 96, &blobs);
        let on = boxes_from_map(&map, 128, 96, 200, 150, turning(3.0)).expect("valid map");
        let off = boxes_from_map(&map, 128, 96, 200, 150, default_params()).expect("valid map");
        assert_eq!(on, off);
    }

    proptest! {
        #[test]
        fn boxes_stay_inside_the_image_and_are_deterministic(
            (map_width, map_height, original_width, original_height, values) in
                (1u32..=16, 1u32..=16, 1u32..=200, 1u32..=200).prop_flat_map(
                    |(map_width, map_height, original_width, original_height)| {
                        let len = (map_width as usize) * (map_height as usize);
                        (
                            Just(map_width),
                            Just(map_height),
                            Just(original_width),
                            Just(original_height),
                            prop::collection::vec(0.0f32..=1.0, len),
                        )
                    },
                )
        ) {
            let params = default_params();
            let first = boxes_from_map(
                &values,
                map_width,
                map_height,
                original_width,
                original_height,
                params,
            ).expect("valid map");
            let second = boxes_from_map(
                &values,
                map_width,
                map_height,
                original_width,
                original_height,
                params,
            ).expect("valid map");
            prop_assert_eq!(&first, &second);
            for box_ in &first {
                prop_assert!(box_.x >= 0.0);
                prop_assert!(box_.y >= 0.0);
                prop_assert!(box_.width >= 0.0);
                prop_assert!(box_.height >= 0.0);
                // `x + width` recomputes a value that was clamped to the
                // image; allow a few ulps of floating-point round-trip.
                prop_assert!(box_.x + box_.width <= f64::from(original_width) + 1e-9);
                prop_assert!(box_.y + box_.height <= f64::from(original_height) + 1e-9);
                prop_assert!(box_.score.is_finite());
            }
        }

        #[test]
        fn resolved_boxes_do_not_overlap(
            (width, height, overlap_x, overlap_y, columns, rows) in
                (10.0f64..=50.0, 10.0f64..=50.0, 1.0f64..=2.0, 1.0f64..=2.0, 1usize..=4, 1usize..=4)
        ) {
            // A grid whose neighbours overlap by at most 2 px. Every pair is
            // resolvable, so no pair may share pixels afterwards.
            let mut boxes = Vec::new();
            for row in 0..rows {
                for column in 0..columns {
                    boxes.push(box_(
                        column as f64 * (width - overlap_x),
                        row as f64 * (height - overlap_y),
                        width,
                        height,
                        0.9,
                    ));
                }
            }
            resolve_overlaps(&mut boxes);
            for (index, first) in boxes.iter().enumerate() {
                for second in &boxes[index + 1..] {
                    prop_assert!(!boxes_overlap(first, second));
                }
            }
        }

        #[test]
        fn resolution_keeps_every_box_inside_its_original(
            raw in prop::collection::vec(
                (0.0f64..=100.0, 0.0f64..=100.0, 1.0f64..=50.0, 1.0f64..=50.0),
                0..=8,
            )
        ) {
            let original: Vec<ModelBox> = raw
                .iter()
                .enumerate()
                .map(|(index, &(x, y, width, height))| box_(x, y, width, height, index as f64))
                .collect();
            let mut boxes = original.clone();
            resolve_overlaps(&mut boxes);
            for resolved in &boxes {
                let source = original
                    .iter()
                    .find(|candidate| candidate.score.total_cmp(&resolved.score).is_eq())
                    .expect("the score identifies the source box");
                prop_assert!(resolved.x >= source.x - 1e-9);
                prop_assert!(resolved.y >= source.y - 1e-9);
                prop_assert!(resolved.x + resolved.width <= source.x + source.width + 1e-9);
                prop_assert!(resolved.y + resolved.height <= source.y + source.height + 1e-9);
                prop_assert!(resolved.width >= 0.0);
                prop_assert!(resolved.height >= 0.0);
            }
        }
    }
}
