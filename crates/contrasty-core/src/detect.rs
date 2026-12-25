//! Automatic text-area suggestions for flat graphics.
//!
//! This module proposes likely text lines in a flat graphic so the user can
//! accept or dismiss them. It never measures anything and never adds an area:
//! a proposal is only a suggestion. Photos are out of scope; when the palette
//! says the image looks photographic, the module returns no proposals and a
//! warning instead of guessing.
//!
//! # Algorithm
//!
//! 1. Take the dominant colours from
//!    [`crate::palette::dominant_colours_with_min_share`] with
//!    [`MIN_CANDIDATE_SHARE`] (0.01 percent). If the image is not a flat
//!    graphic, stop with a warning.
//! 2. Candidate colours are the top [`MAX_CANDIDATE_COLOURS`] palette colours
//!    whose share is at most [`MAX_CANDIDATE_SHARE`]. A colour covering more
//!    than a third of the image is a background, not text.
//! 3. For each candidate colour, build a mask of pixels within
//!    [`DetectConfig::text_tolerance`] (per channel) and label 8-connected
//!    components. Keep components that are tall enough, large enough and not
//!    taller than [`MAX_COMPONENT_HEIGHT_PERCENT`] percent of the image. A
//!    candidate with more than [`MAX_COMPONENTS_PER_COLOUR`] components is
//!    treated as noise and skipped with a warning.
//! 4. Group components into lines by unioning components whose bounding boxes,
//!    each expanded by a margin derived from its own height (horizontally
//!    `max(2, round(0.8 x own height))`, vertically `round(0.3 x own height)`),
//!    touch. A pair's reach is the sum of the two margins, so the larger margin
//!    dominates. This attaches i-dots and joins letters and words without one
//!    shared median for the colour.
//! 5. Accept a line when it has at least [`MIN_LINE_COMPONENTS`] components, a
//!    fill ratio in [`MIN_FILL_RATIO`]..=[`MAX_FILL_RATIO`] and a height of at
//!    least [`MIN_LINE_HEIGHT`] pixels. A line with at least
//!    [`HIGH_MIN_COMPONENTS`] components and a fill ratio in
//!    [`HIGH_MIN_FILL_RATIO`]..=[`HIGH_MAX_FILL_RATIO`] is high confidence;
//!    everything else is low confidence with a reason.
//! 6. Pad each accepted line by `max(4, round(0.3 x median component height))`
//!    on every side, where the median is over that line's own components,
//!    clamped to the image, so flat-mode measurement has background pixels
//!    around the text.
//! 7. Resolve overlaps: sort by confidence (high first), then area descending.
//!    If a padded box overlaps an accepted box, retry with zero padding; if it
//!    still overlaps, drop it with a warning naming its position.
//! 8. The proposal colour is the most common exact colour inside the line's
//!    mask pixels (ties keep the lowest colour value), not the bucket
//!    representative.
//! 9. Output is sorted top to bottom, then left to right, and truncated to
//!    [`DetectConfig::max_proposals`]. The result is fully deterministic.
//!
//! # Known limits
//!
//! The palette merges neighbouring 4-bit colour buckets. Text that is almost
//! the same colour as its background (for example white on `#F0F0F0`) lands in
//! the same bucket as the background, so the background's share hides it and
//! no proposal is made. This is documented in `docs/DECISIONS.md`; the module
//! does not try to hide it.
//!
//! Grouping and padding are scale-free: each component's margin comes from its
//! own height and each line's padding from that line's median height, so one
//! colour used at two text sizes is not forced onto a single colour-wide
//! median. Candidate colours come from the palette with a minimum share of
//! [`MIN_CANDIDATE_SHARE`] (0.01 percent), far below the swatches' 0.1 percent,
//! so a small caption in its own colour is still considered.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::color::Rgb8;
use crate::flat::{DEFAULT_TEXT_TOLERANCE, hex_colour};
use crate::frame::Frame;
use crate::palette::{dominant_colours_with_min_share, pack, unpack};
use crate::regions::UnionFind;
use crate::rotated::Picture;

/// How many palette colours are considered as text candidates.
pub const MAX_CANDIDATE_COLOURS: usize = 12;

/// A colour covering more than this share of the image is treated as a
/// background, not text.
pub const MAX_CANDIDATE_SHARE: f64 = 0.35;

/// The smallest share a colour may have to be considered a text candidate:
/// 0.01 percent. This is below the palette's [`crate::palette::MIN_SHARE`]
/// (0.1 percent) so a small caption in its own colour is not dropped before
/// detection. The fixture evidence is in `docs/DECISIONS.md`.
pub const MIN_CANDIDATE_SHARE: f64 = 0.0001;

/// Minimum height of a connected component, in pixels.
pub const MIN_COMPONENT_HEIGHT: u32 = 6;

/// Minimum area of a connected component, in pixels.
pub const MIN_COMPONENT_AREA: usize = 8;

/// A component taller than this percentage of the image is not a glyph.
pub const MAX_COMPONENT_HEIGHT_PERCENT: u64 = 60;

/// A candidate colour that produces more components than this is noise.
pub const MAX_COMPONENTS_PER_COLOUR: usize = 20_000;

/// Minimum number of components in an accepted line.
pub const MIN_LINE_COMPONENTS: usize = 2;

/// Minimum fill ratio of an accepted line.
pub const MIN_FILL_RATIO: f64 = 0.05;

/// Maximum fill ratio of an accepted line. Solid rectangles, logos and
/// underlines have a higher fill and are rejected.
pub const MAX_FILL_RATIO: f64 = 0.65;

/// Minimum height of an accepted line, in pixels.
pub const MIN_LINE_HEIGHT: u32 = 6;

/// Minimum number of components for a high-confidence line.
pub const HIGH_MIN_COMPONENTS: usize = 3;

/// Minimum fill ratio for a high-confidence line.
pub const HIGH_MIN_FILL_RATIO: f64 = 0.10;

/// Maximum fill ratio for a high-confidence line.
pub const HIGH_MAX_FILL_RATIO: f64 = 0.60;

/// Minimum padding around a proposal, in pixels.
pub const PADDING_MIN: u32 = 4;

/// Padding as a fraction of the line's median component height.
pub const PADDING_FRACTION: f64 = 0.3;

/// Minimum horizontal expansion when grouping components, in pixels.
pub const HORIZONTAL_EXPAND_MIN: u32 = 2;

/// Horizontal expansion as a fraction of the median component height.
pub const HORIZONTAL_EXPAND_FRACTION: f64 = 0.8;

/// Vertical expansion as a fraction of the median component height.
pub const VERTICAL_EXPAND_FRACTION: f64 = 0.3;

/// Default maximum number of proposals.
pub const DEFAULT_MAX_PROPOSALS: usize = 20;

/// The warning returned when the image looks photographic.
pub const PHOTOGRAPHIC_WARNING: &str = "This image looks photographic; automatic suggestions only work on flat graphics with solid-colour text.";

/// Tuning for automatic text suggestions.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct DetectConfig {
    /// Maximum per-channel difference for a pixel to match a candidate colour.
    pub text_tolerance: u8,
    /// Maximum number of proposals to return.
    pub max_proposals: usize,
}

impl Default for DetectConfig {
    fn default() -> Self {
        Self {
            text_tolerance: DEFAULT_TEXT_TOLERANCE,
            max_proposals: DEFAULT_MAX_PROPOSALS,
        }
    }
}

/// How much a proposal can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Confidence {
    /// At least three components and a typical text fill ratio.
    High,
    /// Accepted, but with few components or an unusual fill ratio.
    Low,
}

impl Confidence {
    /// The lowercase label used in JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
        }
    }
}

/// One suggested text area, ready to use as a [`crate::flat::FlatArea`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Proposal {
    /// The most common exact colour inside the line's mask pixels.
    pub colour: Rgb8,
    /// Left edge of the padded box.
    pub x: u32,
    /// Top edge of the padded box.
    pub y: u32,
    /// Width of the padded box.
    pub width: u32,
    /// Height of the padded box.
    pub height: u32,
    /// Number of connected components grouped into this line.
    pub glyph_count: usize,
    /// How much the proposal can be trusted.
    pub confidence: Confidence,
    /// Why the proposal is low confidence; empty for high confidence.
    pub reason: &'static str,
}

/// The result of one automatic suggestion pass.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Detection {
    /// Suggested areas, sorted top to bottom then left to right.
    pub proposals: Vec<Proposal>,
    /// Whether the image looked like a flat graphic.
    pub flat_graphic: bool,
    /// Warnings, including the photographic warning and dropped proposals.
    pub warnings: Vec<String>,
}

/// Propose likely text areas in a flat graphic.
///
/// This never measures contrast and never adds an area. When the image looks
/// photographic it returns no proposals and a warning. The result is
/// deterministic for the same frame and config.
#[must_use]
pub fn propose_text_areas(frame: &Frame, config: &DetectConfig) -> Detection {
    propose_text_areas_impl(frame, config, true)
}

/// Dev-only entry point used by the detector evaluation spike
/// (`tools/detector-eval`).
///
/// It runs exactly the same algorithm as [`propose_text_areas`] but does not
/// stop when the palette says the image looks photographic, so the flat-graphic
/// proposer can be measured on photos as a classical baseline. It is not part
/// of the shipped API and the app never calls it.
#[doc(hidden)]
#[must_use]
pub fn propose_text_areas_ignoring_flatness(frame: &Frame, config: &DetectConfig) -> Detection {
    propose_text_areas_impl(frame, config, false)
}

fn propose_text_areas_impl(
    frame: &Frame,
    config: &DetectConfig,
    require_flat_graphic: bool,
) -> Detection {
    let palette =
        dominant_colours_with_min_share(frame, MAX_CANDIDATE_COLOURS, MIN_CANDIDATE_SHARE);
    if require_flat_graphic && !palette.flat_graphic {
        return Detection {
            proposals: Vec::new(),
            flat_graphic: false,
            warnings: vec![PHOTOGRAPHIC_WARNING.to_string()],
        };
    }

    let mut warnings = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    for colour in palette
        .colours
        .iter()
        .filter(|colour| colour.share <= MAX_CANDIDATE_SHARE)
    {
        match candidate_lines(frame, colour.colour, config.text_tolerance) {
            Ok(mut found) => lines.append(&mut found),
            Err(CandidateError::TooManyComponents) => warnings.push(format!(
                "skipped colour {} because it produced more than {} components (noise)",
                hex_colour(colour.colour),
                MAX_COMPONENTS_PER_COLOUR
            )),
        }
    }

    let proposals: Vec<Proposal> = lines
        .iter()
        .map(|line| line.proposal().cut_to(frame.width(), frame.height()))
        .collect();
    let mut order: Vec<usize> = (0..proposals.len()).collect();
    order.sort_by(|&a, &b| {
        confidence_rank(proposals[b].confidence)
            .cmp(&confidence_rank(proposals[a].confidence))
            .then_with(|| area(&proposals[b]).cmp(&area(&proposals[a])))
            .then_with(|| proposals[a].y.cmp(&proposals[b].y))
            .then_with(|| proposals[a].x.cmp(&proposals[b].x))
    });

    let mut accepted: Vec<Proposal> = Vec::new();
    for index in order {
        let proposal = proposals[index];
        let tight = lines[index].tight_box();
        if accepted.iter().any(|other| overlaps(other, &proposal)) {
            let retry = Proposal {
                x: tight.min_x,
                y: tight.min_y,
                width: tight.width(),
                height: tight.height(),
                ..proposal
            };
            if accepted.iter().any(|other| overlaps(other, &retry)) {
                warnings.push(format!(
                    "dropped a suggestion at x {}, y {} because it overlaps another suggestion",
                    tight.min_x, tight.min_y
                ));
                continue;
            }
            accepted.push(retry);
        } else {
            accepted.push(proposal);
        }
    }

    accepted.truncate(config.max_proposals);
    accepted.sort_by(|a, b| a.y.cmp(&b.y).then_with(|| a.x.cmp(&b.x)));

    Detection {
        proposals: accepted,
        flat_graphic: palette.flat_graphic,
        warnings,
    }
}

/// Why a candidate colour could not be processed.
enum CandidateError {
    /// The colour produced more components than [`MAX_COMPONENTS_PER_COLOUR`].
    TooManyComponents,
}

/// A connected component of one candidate colour's mask.
#[derive(Debug, Clone, Copy)]
struct Component {
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
    area: usize,
}

impl Component {
    fn height(self) -> u32 {
        self.max_y - self.min_y + 1
    }
}

/// One accepted text line before padding and overlap resolution.
#[derive(Debug, Clone, Copy)]
struct Line {
    colour: Rgb8,
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
    glyph_count: usize,
    fill_ratio: f64,
    median_height: u32,
}

impl Line {
    fn tight_box(self) -> Rect {
        Rect {
            min_x: self.min_x,
            min_y: self.min_y,
            max_x: self.max_x,
            max_y: self.max_y,
        }
    }

    fn proposal(self) -> Proposal {
        let pad =
            ((PADDING_FRACTION * f64::from(self.median_height)).round() as u32).max(PADDING_MIN);
        let padded = self.tight_box().expand(pad);
        let (confidence, reason) = if self.glyph_count < HIGH_MIN_COMPONENTS {
            (Confidence::Low, "fewer than 3 glyphs")
        } else if self.fill_ratio < HIGH_MIN_FILL_RATIO {
            (Confidence::Low, "fill ratio below 0.10")
        } else if self.fill_ratio > HIGH_MAX_FILL_RATIO {
            (Confidence::Low, "fill ratio above 0.60")
        } else {
            (Confidence::High, "")
        };
        Proposal {
            colour: self.colour,
            x: padded.min_x,
            y: padded.min_y,
            width: padded.width(),
            height: padded.height(),
            glyph_count: self.glyph_count,
            confidence,
            reason,
        }
    }
}

impl Proposal {
    /// Cut off what the padding put past the right and bottom edge of the image.
    /// The box must start inside the image; padding already stops at 0.
    fn cut_to(self, image_width: u32, image_height: u32) -> Self {
        Self {
            width: self.width.min(image_width - self.x),
            height: self.height.min(image_height - self.y),
            ..self
        }
    }
}

/// An axis-aligned rectangle with inclusive edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
}

impl Rect {
    fn width(self) -> u32 {
        self.max_x - self.min_x + 1
    }

    fn height(self) -> u32 {
        self.max_y - self.min_y + 1
    }

    fn expand(self, pad: u32) -> Self {
        Self {
            min_x: self.min_x.saturating_sub(pad),
            min_y: self.min_y.saturating_sub(pad),
            max_x: self.max_x.saturating_add(pad),
            max_y: self.max_y.saturating_add(pad),
        }
    }
}

/// Find the accepted lines for one candidate colour.
fn candidate_lines(
    frame: &Frame,
    colour: Rgb8,
    tolerance: u8,
) -> Result<Vec<Line>, CandidateError> {
    candidate_lines_in_region(
        frame,
        frame.height(),
        crate::report::AreaBox {
            x: 0,
            y: 0,
            width: frame.width(),
            height: frame.height(),
            angle: 0.0,
        },
        colour,
        tolerance,
    )
}

/// Find the accepted lines for one candidate colour inside `area`.
///
/// This is the shared implementation behind [`candidate_lines`] and the text
/// colour estimator. The mask is restricted to `area`, but the component
/// height cap stays relative to the full image, exactly as the flat-graphic
/// proposer applies it: `image_height` is the image's height, also when
/// `picture` is the upright copy of a turned area. Pixels from outside the
/// image are never in the mask. An area that is not fully inside the picture
/// returns no lines instead of panicking.
fn candidate_lines_in_region(
    picture: &impl Picture,
    image_height: u32,
    area: crate::report::AreaBox,
    colour: Rgb8,
    tolerance: u8,
) -> Result<Vec<Line>, CandidateError> {
    // The buffers cover the area only, so a small box on a large photo stays
    // cheap. Components are area-local; a line is moved back to frame
    // coordinates when it is accepted.
    let width = area.width as usize;
    let height = area.height as usize;
    let right = u64::from(area.x) + u64::from(area.width);
    let bottom = u64::from(area.y) + u64::from(area.height);
    // A zero-width or zero-height area loops no times and returns no lines,
    // so only the frame bounds need an explicit guard. The estimator rejects
    // zero-size areas with a typed error before calling this helper.
    if right > u64::from(picture.width()) || bottom > u64::from(picture.height()) {
        return Ok(Vec::new());
    }

    let mut mask = vec![false; width * height];
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let Some([r, g, b]) = picture.at(x, y) else {
                continue;
            };
            if within(r, g, b, colour, tolerance) {
                mask[(y - area.y) as usize * width + (x - area.x) as usize] = true;
            }
        }
    }

    let mut component_id = vec![u32::MAX; width * height];
    // A processed flag marks pixels that have already been popped. It is a
    // safety guard: a correct flood fill never re-queues a pixel, but the
    // guard keeps a malformed queue from looping forever.
    let mut processed = vec![false; width * height];
    let mut components: Vec<Component> = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || component_id[start] != u32::MAX {
            continue;
        }
        if components.len() >= MAX_COMPONENTS_PER_COLOUR {
            return Err(CandidateError::TooManyComponents);
        }
        let id = components.len() as u32;
        components.push(flood_fill(
            &mask,
            &mut component_id,
            &mut processed,
            width,
            height,
            start,
            id,
        ));
    }

    let max_height = (u64::from(image_height) * MAX_COMPONENT_HEIGHT_PERCENT / 100) as u32;
    let kept: Vec<usize> = components
        .iter()
        .enumerate()
        .filter(|(_, component)| {
            let height = component.height();
            height >= MIN_COMPONENT_HEIGHT
                && component.area >= MIN_COMPONENT_AREA
                && height <= max_height
        })
        .map(|(index, _)| index)
        .collect();
    if kept.len() < MIN_LINE_COMPONENTS {
        return Ok(Vec::new());
    }

    let mut lines = Vec::new();
    for group in group_components(&components, &kept) {
        if group.len() < MIN_LINE_COMPONENTS {
            continue;
        }
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0;
        let mut max_y = 0;
        let mut mask_pixels = 0usize;
        let mut heights = Vec::with_capacity(group.len());
        for &index in &group {
            let component = components[kept[index]];
            min_x = min_x.min(component.min_x);
            min_y = min_y.min(component.min_y);
            max_x = max_x.max(component.max_x);
            max_y = max_y.max(component.max_y);
            mask_pixels += component.area;
            heights.push(component.height());
        }
        heights.sort_unstable();
        let median_height = heights[heights.len() / 2];
        let line_height = max_y - min_y + 1;
        if line_height < MIN_LINE_HEIGHT {
            continue;
        }
        let bbox_area = u64::from(max_x - min_x + 1) * u64::from(line_height);
        let fill_ratio = mask_pixels as f64 / bbox_area as f64;
        if !(MIN_FILL_RATIO..=MAX_FILL_RATIO).contains(&fill_ratio) {
            continue;
        }
        let colour = line_colour(
            picture,
            area,
            &component_id,
            &components,
            &kept,
            &group,
            Rect {
                min_x,
                min_y,
                max_x,
                max_y,
            },
        );
        lines.push(Line {
            colour,
            min_x: area.x + min_x,
            min_y: area.y + min_y,
            max_x: area.x + max_x,
            max_y: area.y + max_y,
            glyph_count: group.len(),
            fill_ratio,
            median_height,
        });
    }
    Ok(lines)
}

/// Flood-fill one 8-connected component and record its bounding box and area.
fn flood_fill(
    mask: &[bool],
    component_id: &mut [u32],
    processed: &mut [bool],
    width: usize,
    height: usize,
    start: usize,
    id: u32,
) -> Component {
    let mut stack = vec![start];
    component_id[start] = id;
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut area = 0usize;
    while let Some(index) = stack.pop() {
        if processed[index] {
            continue;
        }
        processed[index] = true;
        let x = index % width;
        let y = index / width;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        area += 1;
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
                if !mask[neighbour] {
                    continue;
                }
                if component_id[neighbour] != u32::MAX {
                    continue;
                }
                component_id[neighbour] = id;
                stack.push(neighbour);
            }
        }
    }
    Component {
        min_x: min_x as u32,
        min_y: min_y as u32,
        max_x: max_x as u32,
        max_y: max_y as u32,
        area,
    }
}

/// Group kept components into lines.
///
/// Each component is expanded by a margin derived from its own height:
/// `max(HORIZONTAL_EXPAND_MIN, round(HORIZONTAL_EXPAND_FRACTION * height))`
/// horizontally and `round(VERTICAL_EXPAND_FRACTION * height)` vertically.
/// Two components are unioned when their expanded boxes touch. Each box is
/// expanded by its own margin, so a pair's reach is the sum of the two margins
/// and the larger margin dominates. This keeps a large headline and a small
/// caption in the same colour from sharing one median height.
///
/// A sweep over the left edge keeps the comparison count down; the result is
/// independent of visit order because union-find connectivity is.
fn group_components(components: &[Component], kept: &[usize]) -> Vec<Vec<usize>> {
    let count = kept.len();
    let horizontal: Vec<u32> = kept
        .iter()
        .map(|&index| {
            let height = components[index].height();
            ((HORIZONTAL_EXPAND_FRACTION * f64::from(height)).round() as u32)
                .max(HORIZONTAL_EXPAND_MIN)
        })
        .collect();
    let vertical: Vec<u32> = kept
        .iter()
        .map(|&index| {
            (VERTICAL_EXPAND_FRACTION * f64::from(components[index].height())).round() as u32
        })
        .collect();
    let max_horizontal = horizontal.iter().copied().max().unwrap_or(0);

    let mut union_find = UnionFind::new(count);
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&index| components[kept[index]].min_x);
    let mut active: Vec<usize> = Vec::new();
    for &index in &order {
        let current = components[kept[index]];
        // A component can only touch a future one if its own margin plus the
        // largest margin in the set reaches the current left edge. This keeps
        // the active set small without changing the result.
        active.retain(|&other| {
            let other_box = components[kept[other]];
            u64::from(other_box.max_x) + u64::from(horizontal[other]) + u64::from(max_horizontal)
                >= u64::from(current.min_x)
        });
        for &other in &active {
            let other_box = components[kept[other]];
            if touch(
                current,
                horizontal[index],
                vertical[index],
                other_box,
                horizontal[other],
                vertical[other],
            ) {
                union_find.union(index, other);
            }
        }
        active.push(index);
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..count {
        groups
            .entry(union_find.find(index))
            .or_default()
            .push(index);
    }
    groups.into_values().collect()
}

/// Whether two component boxes, each expanded by its own margin, touch.
fn touch(
    a: Component,
    a_horizontal: u32,
    a_vertical: u32,
    b: Component,
    b_horizontal: u32,
    b_vertical: u32,
) -> bool {
    let a_horizontal = i64::from(a_horizontal);
    let a_vertical = i64::from(a_vertical);
    let b_horizontal = i64::from(b_horizontal);
    let b_vertical = i64::from(b_vertical);
    let a_min_x = i64::from(a.min_x) - a_horizontal;
    let a_max_x = i64::from(a.max_x) + a_horizontal;
    let b_min_x = i64::from(b.min_x) - b_horizontal;
    let b_max_x = i64::from(b.max_x) + b_horizontal;
    let a_min_y = i64::from(a.min_y) - a_vertical;
    let a_max_y = i64::from(a.max_y) + a_vertical;
    let b_min_y = i64::from(b.min_y) - b_vertical;
    let b_max_y = i64::from(b.max_y) + b_vertical;
    a_min_x <= b_max_x && b_min_x <= a_max_x && a_min_y <= b_max_y && b_min_y <= a_max_y
}

/// Whether `area` contains at least one accepted text line in `colour`.
///
/// This is the component and fill-ratio test used by the text colour
/// estimator. It calls the same implementation as [`candidate_lines`], so the
/// two cannot drift apart.
pub(crate) fn region_has_accepted_line(
    picture: &impl Picture,
    image_height: u32,
    area: crate::report::AreaBox,
    colour: Rgb8,
    tolerance: u8,
) -> bool {
    matches!(
        candidate_lines_in_region(picture, image_height, area, colour, tolerance),
        Ok(lines) if !lines.is_empty()
    )
}

/// The most common exact colour among the line's mask pixels.
///
/// `component_id` and `bbox` are local to `area`.
fn line_colour(
    picture: &impl Picture,
    area: crate::report::AreaBox,
    component_id: &[u32],
    components: &[Component],
    kept: &[usize],
    group: &[usize],
    bbox: Rect,
) -> Rgb8 {
    let width = area.width as usize;
    let mut in_line = vec![false; components.len()];
    for &index in group {
        in_line[kept[index]] = true;
    }
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for y in bbox.min_y..=bbox.max_y {
        for x in bbox.min_x..=bbox.max_x {
            let index = y as usize * width + x as usize;
            let id = component_id[index];
            if id != u32::MAX && in_line[id as usize] {
                let [r, g, b] = picture
                    .at(area.x + x, area.y + y)
                    .expect("line pixels are in the mask, so in the image");
                *counts.entry(pack(r, g, b)).or_insert(0) += 1;
            }
        }
    }
    let (&packed, _) = counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .expect("an accepted line has at least one mask pixel");
    unpack(packed)
}

/// Whether a pixel is within `tolerance` of `colour` on every channel.
pub(crate) fn within(r: u8, g: u8, b: u8, colour: Rgb8, tolerance: u8) -> bool {
    r.abs_diff(colour.r) <= tolerance
        && g.abs_diff(colour.g) <= tolerance
        && b.abs_diff(colour.b) <= tolerance
}

/// Rank a confidence for sorting: high before low.
fn confidence_rank(confidence: Confidence) -> u8 {
    match confidence {
        Confidence::High => 1,
        Confidence::Low => 0,
    }
}

/// Area of a proposal's box.
fn area(proposal: &Proposal) -> u64 {
    u64::from(proposal.width) * u64::from(proposal.height)
}

/// Whether two proposal boxes share at least one pixel.
fn overlaps(a: &Proposal, b: &Proposal) -> bool {
    let a_right = u64::from(a.x) + u64::from(a.width);
    let a_bottom = u64::from(a.y) + u64::from(a.height);
    let b_right = u64::from(b.x) + u64::from(b.width);
    let b_bottom = u64::from(b.y) + u64::from(b.height);
    u64::from(a.x) < b_right
        && u64::from(b.x) < a_right
        && u64::from(a.y) < b_bottom
        && u64::from(b.y) < a_bottom
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Build a frame from a background colour and a list of solid rectangles.
    fn frame_with(
        width: u32,
        height: u32,
        background: Rgb8,
        rects: &[(u32, u32, u32, u32, Rgb8)],
    ) -> Vec<u8> {
        let mut buffer = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let colour = rects
                    .iter()
                    .find(|&&(rx, ry, rw, rh, _)| x >= rx && x < rx + rw && y >= ry && y < ry + rh)
                    .map_or(background, |&(_, _, _, _, colour)| colour);
                buffer.extend_from_slice(&[colour.r, colour.g, colour.b, 255]);
            }
        }
        buffer
    }

    fn detect(buffer: &[u8], width: u32, height: u32) -> Detection {
        let frame = Frame::new(width, height, buffer).expect("valid frame");
        propose_text_areas(&frame, &DetectConfig::default())
    }

    /// A row of `count` 12x24 glyphs starting at `(x, y)` with `gap` pixels
    /// between them.
    fn glyph_row(
        x: u32,
        y: u32,
        count: u32,
        gap: u32,
        colour: Rgb8,
    ) -> Vec<(u32, u32, u32, u32, Rgb8)> {
        (0..count)
            .map(|index| (x + index * (12 + gap), y, 12, 24, colour))
            .collect()
    }

    #[test]
    fn an_area_outside_the_frame_has_no_accepted_line() {
        let buffer = frame_with(40, 40, Rgb8::WHITE, &[]);
        let frame = Frame::new(40, 40, &buffer).expect("valid frame");
        for area in [
            crate::report::AreaBox {
                x: 30,
                y: 10,
                width: 20,
                height: 10,
                angle: 0.0,
            },
            crate::report::AreaBox {
                x: 10,
                y: 30,
                width: 10,
                height: 20,
                angle: 0.0,
            },
            crate::report::AreaBox {
                x: 0,
                y: 0,
                width: 0,
                height: 10,
                angle: 0.0,
            },
            crate::report::AreaBox {
                x: 0,
                y: 0,
                width: 10,
                height: 0,
                angle: 0.0,
            },
            // Past the right edge at the end of the number range, where
            // x + width does not fit in a u32.
            crate::report::AreaBox {
                x: u32::MAX - 4,
                y: 10,
                width: 8,
                height: 10,
                angle: 0.0,
            },
        ] {
            assert!(!region_has_accepted_line(
                &frame,
                frame.height(),
                area,
                Rgb8::WHITE,
                DEFAULT_TEXT_TOLERANCE
            ));
        }
    }

    #[test]
    fn a_row_of_glyphs_is_one_high_confidence_proposal() {
        // 400x200 navy, one row of six 12x24 white glyphs with 10 px gaps.
        // Tight box: x 40..161 (width 122), y 30..53 (height 24).
        // Fill: 6 * 12 * 24 / (122 * 24) = 1728 / 2928 = 0.5902.
        // Padding: round(0.3 * 24) = 7. Padded box: x 33, y 23, 136 x 38.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(400, 200, navy, &glyph_row(40, 30, 6, 10, white));
        let detection = detect(&buffer, 400, 200);

        assert!(detection.flat_graphic);
        assert_eq!(detection.proposals.len(), 1);
        let proposal = detection.proposals[0];
        assert_eq!(proposal.colour, white);
        assert_eq!(proposal.x, 33);
        assert_eq!(proposal.y, 23);
        assert_eq!(proposal.width, 136);
        assert_eq!(proposal.height, 38);
        assert_eq!(proposal.glyph_count, 6);
        assert_eq!(proposal.confidence, Confidence::High);
        assert_eq!(proposal.reason, "");
    }

    #[test]
    fn two_rows_are_two_proposals_sorted_top_to_bottom() {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let mut rects = glyph_row(40, 30, 6, 10, white);
        rects.extend(glyph_row(40, 120, 6, 10, white));
        let buffer = frame_with(400, 200, navy, &rects);
        let detection = detect(&buffer, 400, 200);

        assert_eq!(detection.proposals.len(), 2);
        assert!(detection.proposals[0].y < detection.proposals[1].y);
    }

    #[test]
    fn a_photographic_image_returns_no_proposals_and_a_warning() {
        // A smooth gradient is not a flat graphic.
        let mut buffer = Vec::new();
        for y in 0..200u32 {
            for x in 0..400u32 {
                let r = (x * 255 / 399) as u8;
                let g = (y * 255 / 199) as u8;
                let b = ((x + y) * 255 / 599) as u8;
                buffer.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let detection = detect(&buffer, 400, 200);
        assert!(!detection.flat_graphic);
        assert!(detection.proposals.is_empty());
        assert_eq!(detection.warnings, vec![PHOTOGRAPHIC_WARNING.to_string()]);
    }

    #[test]
    fn the_dev_entry_point_ignores_the_flatness_gate() {
        // A gradient background is not a flat graphic, but it carries a row of
        // white glyphs. The shipped entry point refuses to guess on a photo;
        // the dev-only entry point used by the detector evaluation runs the
        // same algorithm anyway. The gradient is capped at 200 per channel so
        // no background pixel is within the default tolerance of white.
        let mut buffer = Vec::new();
        for y in 0..200u32 {
            for x in 0..400u32 {
                let r = (x * 200 / 399) as u8;
                let g = (y * 200 / 199) as u8;
                let b = ((x + y) * 200 / 599) as u8;
                buffer.extend_from_slice(&[r, g, b, 255]);
            }
        }
        // Six 20x40 white glyphs with 20 px gaps at (40, 30). The white share
        // is 6 percent, above the gradient's heaviest bucket, so white is a
        // candidate colour. Tight box: x 40..260, y 30..70; centre (150, 50).
        for index in 0..6u32 {
            let rx = 40 + index * 40;
            for y in 30..70u32 {
                for x in rx..rx + 20 {
                    let index = ((y * 400 + x) * 4) as usize;
                    buffer[index..index + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        let frame = Frame::new(400, 200, &buffer).expect("valid frame");

        let shipped = propose_text_areas(&frame, &DetectConfig::default());
        assert!(!shipped.flat_graphic);
        assert!(shipped.proposals.is_empty());
        assert_eq!(shipped.warnings, vec![PHOTOGRAPHIC_WARNING.to_string()]);

        let dev = propose_text_areas_ignoring_flatness(&frame, &DetectConfig::default());
        assert!(!dev.flat_graphic);
        assert!(
            !dev.proposals.is_empty(),
            "the dev entry point must run the algorithm on a photo"
        );
        // At least one proposal must contain the glyph row's centre (150, 50).
        assert!(
            dev.proposals
                .iter()
                .any(|p| p.x <= 150 && p.y <= 50 && p.x + p.width > 150 && p.y + p.height > 50),
            "expected a proposal over the glyph row, got {:?}",
            dev.proposals
        );
    }

    #[test]
    fn a_single_solid_rectangle_is_not_text() {
        // One large white panel on navy: one component, rejected.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(400, 200, navy, &[(100, 40, 200, 120, white)]);
        let detection = detect(&buffer, 400, 200);
        assert!(detection.flat_graphic);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn a_thin_line_is_not_text() {
        // A 2 px underline is below the minimum component height.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(400, 200, navy, &[(40, 100, 300, 2, white)]);
        let detection = detect(&buffer, 400, 200);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn a_single_glyph_is_not_text() {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(400, 200, navy, &[(40, 30, 12, 24, white)]);
        let detection = detect(&buffer, 400, 200);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn two_glyphs_are_low_confidence() {
        // Two glyphs with an 18 px gap: fill = 24 / 42 = 0.571, so the only
        // reason for low confidence is the component count.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(400, 200, navy, &glyph_row(40, 30, 2, 18, white));
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].confidence, Confidence::Low);
        assert_eq!(detection.proposals[0].reason, "fewer than 3 glyphs");
    }

    #[test]
    fn the_blind_spot_yields_no_proposals() {
        // White text on #F0F0F0: both land in the same 4-bit bucket, so the
        // background's share hides the text. This documents a known limit.
        let background = Rgb8::new(0xf0, 0xf0, 0xf0);
        let white = Rgb8::WHITE;
        let buffer = frame_with(400, 200, background, &glyph_row(40, 30, 6, 10, white));
        let detection = detect(&buffer, 400, 200);
        assert!(detection.flat_graphic);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn the_most_common_exact_colour_wins() {
        // Two glyphs of one colour and one of another: the proposal colour is
        // the more common exact colour.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let off_white = Rgb8::new(0xfa, 0xfa, 0xfa);
        let mut rects = glyph_row(40, 30, 2, 10, white);
        rects.extend(glyph_row(40 + 2 * 22, 30, 1, 10, off_white));
        let buffer = frame_with(400, 200, navy, &rects);
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].colour, white);
    }

    #[test]
    fn max_proposals_limits_the_output() {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let mut rects = Vec::new();
        for row in 0..4 {
            rects.extend(glyph_row(40, 20 + row * 40, 6, 10, white));
        }
        let buffer = frame_with(400, 200, navy, &rects);
        let frame = Frame::new(400, 200, &buffer).expect("valid frame");
        let config = DetectConfig {
            max_proposals: 2,
            ..DetectConfig::default()
        };
        let detection = propose_text_areas(&frame, &config);
        assert_eq!(detection.proposals.len(), 2);
    }

    #[test]
    fn proposals_are_deterministic() {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let mut rects = glyph_row(40, 30, 6, 10, white);
        rects.extend(glyph_row(40, 120, 6, 10, white));
        let buffer = frame_with(400, 200, navy, &rects);
        let first = detect(&buffer, 400, 200);
        let second = detect(&buffer, 400, 200);
        assert_eq!(first, second);
    }

    #[test]
    fn confidence_labels_are_stable() {
        assert_eq!(Confidence::High.label(), "high");
        assert_eq!(Confidence::Low.label(), "low");
    }

    fn proposal_box(x: u32, y: u32, width: u32, height: u32) -> Proposal {
        Proposal {
            colour: Rgb8::WHITE,
            x,
            y,
            width,
            height,
            glyph_count: 6,
            confidence: Confidence::High,
            reason: "",
        }
    }

    fn line(glyph_count: usize, fill_ratio: f64) -> Line {
        Line {
            colour: Rgb8::WHITE,
            min_x: 0,
            min_y: 0,
            max_x: 11,
            max_y: 23,
            glyph_count,
            fill_ratio,
            median_height: 24,
        }
    }

    fn component(min_x: u32, min_y: u32, max_x: u32, max_y: u32) -> Component {
        Component {
            min_x,
            min_y,
            max_x,
            max_y,
            area: 288,
        }
    }

    #[test]
    fn component_height_is_inclusive() {
        let component = Component {
            min_x: 0,
            min_y: 5,
            max_x: 0,
            max_y: 10,
            area: 6,
        };
        assert_eq!(component.height(), 6);
    }

    #[test]
    fn confidence_rank_puts_high_first() {
        assert!(confidence_rank(Confidence::High) > confidence_rank(Confidence::Low));
    }

    #[test]
    fn area_is_width_times_height() {
        assert_eq!(area(&proposal_box(0, 0, 136, 38)), 136 * 38);
    }

    #[test]
    fn overlaps_detects_shared_pixels_and_allows_touching() {
        let a = proposal_box(0, 0, 10, 10);
        let inside = proposal_box(5, 5, 10, 10);
        let right = proposal_box(10, 0, 10, 10);
        let below = proposal_box(0, 10, 10, 10);
        assert!(overlaps(&a, &inside));
        assert!(overlaps(&inside, &a));
        assert!(!overlaps(&a, &right));
        assert!(!overlaps(&right, &a));
        assert!(!overlaps(&a, &below));
        assert!(!overlaps(&below, &a));
    }

    #[test]
    fn within_requires_every_channel() {
        let colour = Rgb8::WHITE;
        assert!(within(255, 255, 255, colour, 12));
        assert!(within(243, 243, 243, colour, 12));
        assert!(!within(243, 243, 242, colour, 12));
        assert!(!within(255, 255, 100, colour, 12));
    }

    #[test]
    fn confidence_boundaries_are_inclusive() {
        assert_eq!(line(3, 0.10).proposal().confidence, Confidence::High);
        assert_eq!(line(3, 0.099).proposal().confidence, Confidence::Low);
        assert_eq!(line(3, 0.60).proposal().confidence, Confidence::High);
        assert_eq!(line(3, 0.601).proposal().confidence, Confidence::Low);
        assert_eq!(line(2, 0.30).proposal().confidence, Confidence::Low);
        assert_eq!(line(3, 0.30).proposal().confidence, Confidence::High);
    }

    #[test]
    fn padding_uses_the_median_component_height() {
        // median 24: max(4, round(0.3 * 24)) = 7. The left and top edges clamp
        // to the image, so only the right and bottom padding show.
        let proposal = line(6, 0.30).proposal();
        assert_eq!(proposal.x, 0);
        assert_eq!(proposal.y, 0);
        assert_eq!(proposal.width, 12 + 7);
        assert_eq!(proposal.height, 24 + 7);
    }

    #[test]
    fn padding_follows_the_line_median_height() {
        // A line whose own median height is 48 pads by round(0.3 * 48) = 14,
        // not by the 7 used for a 24 px line. The left and top edges clamp to
        // the image, so only the right and bottom padding show.
        let mut tall = line(6, 0.30);
        tall.median_height = 48;
        let proposal = tall.proposal();
        assert_eq!(proposal.x, 0);
        assert_eq!(proposal.y, 0);
        assert_eq!(proposal.width, 12 + 14);
        assert_eq!(proposal.height, 24 + 14);
    }

    #[test]
    fn grouping_uses_the_horizontal_expansion() {
        let wide = [component(0, 0, 11, 23), component(50, 0, 61, 23)];
        // Both heights are 24, so each margin is 19. Gap 38: expansion 19
        // leaves 30 < 31, so two groups.
        assert_eq!(group_components(&wide, &[0, 1]).len(), 2);
        let closer = [component(0, 0, 11, 23), component(42, 0, 53, 23)];
        // Gap 30: expansion 19 overlaps (30 >= 23), so one group.
        assert_eq!(group_components(&closer, &[0, 1]).len(), 1);
    }

    #[test]
    fn grouping_uses_the_vertical_expansion() {
        let close = [component(0, 0, 11, 23), component(0, 30, 11, 53)];
        // Gap 6: expansion 7 overlaps (30 >= 23), so one group.
        assert_eq!(group_components(&close, &[0, 1]).len(), 1);
        let far = [component(0, 0, 11, 23), component(0, 44, 11, 67)];
        // Gap 20: expansion 7 leaves 30 < 37, so two groups.
        assert_eq!(group_components(&far, &[0, 1]).len(), 2);
    }

    #[test]
    fn grouping_uses_each_component_own_margin() {
        // A 48 px glyph and a 12 px glyph 30 px apart. The tall glyph's margin
        // is round(0.8 * 48) = 38 and the short one's is 10, so the pair's
        // reach is 48 and the 30 px gap closes. A colour-wide median would
        // have used one margin for both.
        let mixed = [component(0, 0, 19, 47), component(50, 0, 55, 11)];
        assert_eq!(group_components(&mixed, &[0, 1]).len(), 1);
    }

    #[test]
    fn grouping_keeps_small_components_far_apart_separate() {
        // Two 12 px glyphs 40 px apart: the margin is 10, so 2 * 10 - 1 = 19
        // is below the 40 px gap and they stay separate even though a taller
        // component elsewhere would raise the colour-wide median.
        let small = [component(0, 0, 5, 11), component(46, 0, 51, 11)];
        assert_eq!(group_components(&small, &[0, 1]).len(), 2);
    }

    #[test]
    fn touch_expands_each_box_by_its_own_margin() {
        // Each case flips the result if one side of the expansion is changed.
        let a = component(10, 0, 10, 0);
        let b = component(0, 0, 0, 0);
        // a_min_x = 10 - 5 = 5 > b_max_x = 0 + 3 = 3: no touch. Dividing
        // a.min_x by a_horizontal would give 2 <= 3 and wrongly touch.
        assert!(!touch(a, 5, 0, b, 3, 0));
        // a_max_x = 10 + 20 = 30 >= b_min_x = -2: touch. Subtracting the
        // margin would give -10 < -2 and wrongly separate.
        assert!(touch(a, 20, 0, b, 2, 0));
        // b_min_x = 0 - 20 = -20 <= a_max_x = 12: touch. Adding the margin
        // would give 20 > 12 and wrongly separate.
        assert!(touch(a, 2, 0, b, 20, 0));
        // b_max_x = 0 + 5 = 5 >= a_min_x = 1: touch. Multiplying would give
        // 0 and wrongly separate.
        assert!(touch(component(3, 0, 3, 0), 2, 0, b, 5, 0));

        let upper = component(0, 10, 0, 10);
        let lower = component(0, 12, 0, 12);
        // a_max_y = 10 + 5 = 15 >= b_min_y = 12: touch. Subtracting would
        // give 5 < 12 and wrongly separate.
        assert!(touch(upper, 2, 5, lower, 2, 0));
        let above = component(0, 0, 0, 0);
        // b_min_y = 0 - 20 = -20 <= a_max_y = 10: touch. Adding would give
        // 20 > 10 and wrongly separate.
        assert!(touch(upper, 2, 0, above, 2, 20));
    }

    #[test]
    fn touch_is_symmetric_for_boxes_apart() {
        // a spans x 0..20 with horizontal margin 20, b spans x 100..105 with
        // horizontal margin 2; both span y 0..10 with no vertical margin.
        let a = component(0, 0, 20, 10);
        let b = component(100, 0, 105, 10);
        // a expanded: x -20..40. b expanded: x 98..107. 98 <= 40 is false, so
        // the boxes do not touch. The `+` to `*` mutant makes
        // a_max_x = 20 * 20 = 400, and 98 <= 400 would wrongly touch.
        assert!(!touch(a, 20, 0, b, 2, 0));
        // Swapped: a expanded x 98..107, b expanded x -20..40. 98 <= 40 is
        // false, so still no touch.
        assert!(!touch(b, 2, 0, a, 20, 0));
    }

    #[test]
    fn touch_uses_subtraction_for_the_right_box() {
        // a spans x 0..40 with horizontal margin 1, b spans x 100..105 with
        // horizontal margin 50; both span y 0..10 with no vertical margin.
        let a = component(0, 0, 40, 10);
        let b = component(100, 0, 105, 10);
        // a expanded: x -1..41. b expanded: x 50..155. 50 <= 41 is false, so
        // the boxes do not touch. The `-` to `/` mutant makes
        // b_min_x = 100 / 50 = 2, and 2 <= 41 would wrongly touch.
        assert!(!touch(a, 1, 0, b, 50, 0));
    }

    #[test]
    fn touch_is_symmetric_for_boxes_that_touch() {
        // a spans x 0..20 with horizontal margin 20, b spans x 30..35 with
        // horizontal margin 2; both span y 0..10 with no vertical margin.
        let a = component(0, 0, 20, 10);
        let b = component(30, 0, 35, 10);
        // a expanded: x -20..40. b expanded: x 28..37. -20 <= 37 and
        // 28 <= 40, so the boxes touch.
        assert!(touch(a, 20, 0, b, 2, 0));
        // Swapped: a expanded x 28..37, b expanded x -20..40. 28 <= 40 and
        // -20 <= 37, so they still touch.
        assert!(touch(b, 2, 0, a, 20, 0));
    }

    #[test]
    fn touch_is_symmetric_for_boxes_separated_vertically() {
        // Both boxes span x 0..20 with horizontal margin 20, so their x ranges
        // overlap. a spans y 0..10 with vertical margin 2 and b spans y
        // 100..110 with vertical margin 2.
        let a = component(0, 0, 20, 10);
        let b = component(0, 100, 20, 110);
        // a expanded: y -2..12. b expanded: y 98..112. 98 <= 12 is false, so
        // the boxes do not touch even though their x ranges overlap.
        assert!(!touch(a, 20, 2, b, 20, 2));
        // Swapped: a expanded y 98..112, b expanded y -2..12. 98 <= 12 is
        // false, so still no touch.
        assert!(!touch(b, 20, 2, a, 20, 2));
    }

    #[test]
    fn a_dense_row_is_rejected_by_the_fill_bound() {
        // Six 12x24 glyphs with 6 px gaps fill 1728 / (102 * 24) = 0.706,
        // above the 0.65 accept bound.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let buffer = frame_with(400, 200, navy, &glyph_row(40, 30, 6, 6, Rgb8::WHITE));
        let detection = detect(&buffer, 400, 200);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn a_tall_component_is_not_text() {
        // Two 10x150 rectangles are taller than 60 percent of the 200 px image.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            400,
            200,
            navy,
            &[(40, 25, 10, 150, white), (70, 25, 10, 150, white)],
        );
        let detection = detect(&buffer, 400, 200);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn components_of_different_heights_group_into_one_line() {
        // Heights 6, 12, 24 and 48 with 12 px gaps. Each pair's reach is the
        // sum of its two own margins, so every gap is closed and the four
        // components form one line. A colour-wide median is no longer involved.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            400,
            200,
            navy,
            &[
                (40, 50, 12, 6, white),
                (64, 50, 12, 12, white),
                (88, 50, 12, 24, white),
                (112, 50, 12, 48, white),
            ],
        );
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        let proposal = detection.proposals[0];
        assert_eq!(proposal.glyph_count, 4);
        // Tight box: x 40..123 (width 84), y 50..97 (height 48). The line's
        // own median height is 24, so padding is max(4, round(0.3 * 24)) = 7.
        // Using the smallest height (6) instead would pad by 4 and give
        // x 36, y 46, 92 x 56.
        assert_eq!(proposal.x, 33);
        assert_eq!(proposal.y, 43);
        assert_eq!(proposal.width, 98);
        assert_eq!(proposal.height, 62);
    }

    #[test]
    fn a_component_at_the_left_edge_is_not_pruned_before_grouping() {
        // A 1x8 component at x 0 and another at x 10. The left one's max_x is
        // 0, so a prune that multiplies instead of adds would drop it before
        // the pair is checked. They group into one low-confidence line.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            100,
            50,
            navy,
            &[(0, 20, 1, 8, white), (10, 20, 1, 8, white)],
        );
        let detection = detect(&buffer, 100, 50);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].glyph_count, 2);
    }

    #[test]
    fn a_u_shape_is_one_component_not_text() {
        // A U shape is one 8-connected component, so it is not a line.
        // Splitting the horizontal bottom bar would turn it into a line.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            100,
            100,
            navy,
            &[
                (40, 40, 2, 20, white),
                (60, 40, 2, 20, white),
                (40, 58, 22, 2, white),
            ],
        );
        let detection = detect(&buffer, 100, 100);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn a_pi_shape_is_one_component_not_text() {
        // Two 1x20 vertical bars joined by an 11x1 horizontal bar at the top.
        // The horizontal bar is the only connection; skipping horizontal
        // neighbours would split the shape into two kept components that group
        // into a line.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            100,
            100,
            navy,
            &[
                (0, 0, 1, 20, white),
                (10, 0, 1, 20, white),
                (0, 0, 11, 1, white),
            ],
        );
        let detection = detect(&buffer, 100, 100);
        assert!(detection.proposals.is_empty());
    }

    #[test]
    fn a_vertical_line_stays_one_component() {
        // Two 1x8 vertical lines are two components and group into a line. If
        // vertical neighbours were skipped, each line would split into single
        // pixels and be filtered.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            100,
            100,
            navy,
            &[(40, 40, 1, 8, white), (50, 40, 1, 8, white)],
        );
        let detection = detect(&buffer, 100, 100);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].glyph_count, 2);
    }

    #[test]
    fn a_line_of_exactly_six_pixels_is_accepted() {
        // Two 2x6 components with an 8 px gap: the line is exactly 6 px tall.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            100,
            50,
            navy,
            &[(40, 20, 2, 6, white), (50, 20, 2, 6, white)],
        );
        let detection = detect(&buffer, 100, 50);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].glyph_count, 2);
    }

    #[test]
    fn a_row_at_the_left_edge_keeps_its_glyph_count() {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let buffer = frame_with(400, 200, navy, &glyph_row(0, 30, 6, 10, Rgb8::WHITE));
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].glyph_count, 6);
        assert_eq!(detection.proposals[0].x, 0);
    }

    #[test]
    fn a_row_at_the_top_edge_keeps_its_glyph_count() {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let buffer = frame_with(400, 200, navy, &glyph_row(40, 0, 6, 10, Rgb8::WHITE));
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].glyph_count, 6);
        assert_eq!(detection.proposals[0].y, 0);
    }

    #[test]
    fn a_narrow_row_at_the_left_edge_stays_high_confidence() {
        // Three 2x24 glyphs with 27 px gaps at x = 0, 29 and 58. The tight box
        // is 60 x 24, so the fill is 144 / 1440 = 0.10, the high-confidence
        // boundary. Dropping the left column (23 pixels) would lower the fill
        // to 0.084 and make it low confidence.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            400,
            200,
            navy,
            &[
                (0, 30, 2, 24, white),
                (29, 30, 2, 24, white),
                (58, 30, 2, 24, white),
            ],
        );
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].confidence, Confidence::High);
    }

    #[test]
    fn a_narrow_row_at_the_top_edge_stays_low_confidence() {
        // Three 6x6 glyphs with 5 px gaps at y = 0. The tight box is 28 x 6, so
        // the fill is 108 / 168 = 0.643, above the 0.60 high-confidence bound.
        // Dropping the top row (15 pixels) would lower the fill to 0.554 and
        // make it high confidence.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let buffer = frame_with(
            400,
            200,
            navy,
            &[
                (0, 0, 6, 6, white),
                (11, 0, 6, 6, white),
                (22, 0, 6, 6, white),
            ],
        );
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        assert_eq!(detection.proposals[0].confidence, Confidence::Low);
    }

    #[test]
    fn an_overlapping_padded_box_retries_with_no_padding() {
        // Two rows of different colours, 7 px apart: the padded boxes overlap
        // but the tight boxes do not. The second proposal is retried with no
        // padding, so its box is the tight box.
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let white = Rgb8::WHITE;
        let orange = Rgb8::new(0xf2, 0xc4, 0x00);
        let mut rects = glyph_row(40, 30, 6, 10, white);
        rects.extend(glyph_row(40, 61, 6, 10, orange));
        let buffer = frame_with(400, 200, navy, &rects);
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 2);
        assert_eq!(detection.proposals[0].colour, white);
        assert_eq!(detection.proposals[0].x, 33);
        assert_eq!(detection.proposals[0].y, 23);
        assert_eq!(detection.proposals[0].width, 136);
        assert_eq!(detection.proposals[0].height, 38);
        assert_eq!(detection.proposals[1].colour, orange);
        assert_eq!(detection.proposals[1].x, 40);
        assert_eq!(detection.proposals[1].y, 61);
        assert_eq!(detection.proposals[1].width, 122);
        assert_eq!(detection.proposals[1].height, 24);
    }

    /// A deterministic pseudo-random flat graphic: white specks on navy.
    fn speckled(width: u32, height: u32, seed: u32) -> Vec<u8> {
        let mut buffer = Vec::with_capacity((width * height * 4) as usize);
        let background = Rgb8::new(0x1e, 0x3a, 0x5f);
        for y in 0..height {
            for x in 0..width {
                let hash = x.wrapping_mul(0x9e37_79b1)
                    ^ y.wrapping_mul(0x85eb_ca77)
                    ^ seed.wrapping_mul(0xc2b2_ae3d);
                let colour = if hash.is_multiple_of(17) {
                    Rgb8::WHITE
                } else {
                    background
                };
                buffer.extend_from_slice(&[colour.r, colour.g, colour.b, 255]);
            }
        }
        buffer
    }

    /// The box of the only proposal for one row of six 12x24 glyphs, 10 px
    /// apart, at `(x, y)` in a 400x200 image. The row is 6 * 12 + 5 * 10 = 122
    /// px wide and the padding is round(0.3 * 24) = 7.
    fn only_box_for_a_row_at(x: u32, y: u32) -> (u32, u32, u32, u32) {
        let navy = Rgb8::new(0x1e, 0x3a, 0x5f);
        let buffer = frame_with(400, 200, navy, &glyph_row(x, y, 6, 10, Rgb8::WHITE));
        let detection = detect(&buffer, 400, 200);
        assert_eq!(detection.proposals.len(), 1);
        let found = detection.proposals[0];
        (found.x, found.y, found.width, found.height)
    }

    #[test]
    fn padding_stops_at_the_right_edge() {
        // The row ends at 274 + 122 = 396, so 7 px of padding would end at 403.
        // The box starts at 267 and ends at 400: 133 px, not 136.
        assert_eq!(only_box_for_a_row_at(274, 30), (267, 23, 133, 38));
    }

    #[test]
    fn padding_stops_at_the_bottom_edge() {
        // The row ends at 172 + 24 = 196, so 7 px of padding would end at 203.
        // The box starts at 165 and ends at 200: 35 px, not 38.
        assert_eq!(only_box_for_a_row_at(40, 172), (33, 165, 136, 35));
    }

    #[test]
    fn padding_that_just_reaches_the_edges_is_whole() {
        // 271 + 122 + 7 = 400 and 169 + 24 + 7 = 200, so nothing is cut.
        assert_eq!(only_box_for_a_row_at(271, 169), (264, 162, 136, 38));
    }

    #[test]
    fn the_picture_that_failed_at_random_stays_inside() {
        // Found by the property test below on 2026-12-25: a box ran past both
        // the right and the bottom edge.
        let (width, height) = (48, 91);
        let detection = detect(&speckled(width, height, 1_811_599_787), width, height);
        assert!(!detection.proposals.is_empty());
        for proposal in &detection.proposals {
            assert!(proposal.x + proposal.width <= width);
            assert!(proposal.y + proposal.height <= height);
        }
    }

    proptest! {
        #[test]
        fn proposals_stay_inside_the_image_and_do_not_overlap(
            width in 40u32..100,
            height in 40u32..100,
            seed in any::<u32>(),
        ) {
            let buffer = speckled(width, height, seed);
            let frame = Frame::new(width, height, &buffer).expect("valid frame");
            let detection = propose_text_areas(&frame, &DetectConfig::default());
            for proposal in &detection.proposals {
                prop_assert!(proposal.x < width);
                prop_assert!(proposal.y < height);
                prop_assert!(proposal.x + proposal.width <= width);
                prop_assert!(proposal.y + proposal.height <= height);
                prop_assert!(proposal.width > 0);
                prop_assert!(proposal.height > 0);
            }
            for (index, first) in detection.proposals.iter().enumerate() {
                for second in &detection.proposals[index + 1..] {
                    prop_assert!(!overlaps(first, second));
                }
            }
            prop_assert!(detection.proposals.len() <= DEFAULT_MAX_PROPOSALS);
        }
    }
}
