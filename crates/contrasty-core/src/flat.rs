//! Contrast analysis of a flattened image.
//!
//! In this mode the user has only the finished image (no separate text layer)
//! and supplies one or more areas plus the solid colour of the text in each
//! area. The text pixels are identified by colour proximity, the blended
//! anti-aliased pixels around them are excluded, and the remaining background
//! pixels are scored against the text colour.
//!
//! The method, per area:
//!
//! 1. **Text pixels** are pixels within [`FlatConfig::text_tolerance`] (a
//!    per-channel maximum) of the area's text colour.
//! 2. **Edge pixels** are non-text pixels within [`FlatConfig::edge_radius`]
//!    (Chebyshev distance) of a text pixel. They are blended glyph edges and
//!    are excluded from measurement, so a soft outline does not cause false
//!    failures.
//! 3. **Background pixels** are everything else in the area. Each is scored
//!    with the same WCAG contrast function as the text-layer mode.
//!
//! Text can also change colour, as a gradient or a fade does. Matching one
//! colour would then measure the text against itself, so [`crate::text_finder`]
//! follows the colour along the letters, and every background pixel is scored
//! against the text colour next to it. How far that is trusted depends on where
//! the colour came from; see [`FlatArea::estimated`].
//!
//! This mode assumes opaque text. There is no compositing and no alpha
//! handling: the image is treated as opaque RGB and its alpha channel is
//! ignored. Text with an outline, shadow or glow is measured but never
//! confirmed. Nor is a pass when something behind the text has its colour, because
//! letters in front of it cannot be seen.
//!
//! Failing background pixels are grouped into regions with the same grid-bucket
//! method as the text-layer mode. Areas must not overlap, so every pixel has
//! at most one text colour and the band map stays unambiguous.

use serde::Serialize;

use crate::bands::{BAND_NON_TEXT, Severity, classify};
use crate::color::{Rgb8, contrast_ratio};
use crate::contrast::percentile;
use crate::effect::{depends_on_effect, passes_with_effect};
use crate::frame::Frame;
use crate::memory::AreaMemory;
use crate::palette::{count_colours, pack, unpack};
use crate::regions::{FailingPixel, Region, group_regions};
use crate::report::{AreaBox, BandCounts};
use crate::rotated::{AreaMask, boxes_overlap};
use crate::text_finder::{
    FinderConfig, FoundText, GradientPlace, NotFound, TextColours, TextFinder,
};
use crate::typed_gradient::{Gradient, Mismatch, SeenGradient, TALLEST_LETTER_PX};

/// Default per-channel text tolerance, chosen from the JPEG tolerance sweep.
///
/// The sweep is recorded in `docs/DECISIONS.md`; 12 is the smallest candidate
/// that recovers at least 98% of true text pixels and at least 98% of true
/// background pixels on the well-separated fixtures at JPEG quality 75 or
/// better.
pub const DEFAULT_TEXT_TOLERANCE: u8 = 12;

/// Per-channel distance at which a measured background colour is considered
/// "near" the text colour for the reliability check.
///
/// This is deliberately independent of [`FlatConfig::text_tolerance`]. A
/// background pixel that is within the active tolerance is classified as text
/// and never measured, so the reliability check needs a wider reference to
/// catch backgrounds that are close enough to be confused with the text.
pub const NEAR_TEXT_TOLERANCE: u8 = 32;

/// Default maximum share of an area's box that may match the text colour
/// before the separation is considered unreliable.
pub const DEFAULT_MAX_TEXT_SHARE: f64 = 0.40;

/// Classification-map byte for a pixel outside every area.
pub const CLASS_OUTSIDE: u8 = 0;
/// Classification-map byte for a pixel that matches the area's text colour.
pub const CLASS_TEXT: u8 = 1;
/// Classification-map byte for a non-text pixel excluded as a blended edge.
pub const CLASS_EDGE: u8 = 2;
/// Classification-map byte for a measured background pixel.
pub const CLASS_BACKGROUND: u8 = 3;

/// How much the text/background separation in an area can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Reliability {
    /// The separation is reliable.
    Ok,
    /// The separation is unreliable: too much of the box matches the text
    /// colour, or the measured background is close to the text colour.
    Low,
}

impl Reliability {
    /// The lowercase label used in text and JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Low => "low",
        }
    }
}

/// Outcome of one area or of the whole flattened-image check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Status {
    /// The measured result passes and the separation is reliable.
    Pass,
    /// The measured result fails.
    Fail,
    /// The result cannot be verified: the measured result would pass but the
    /// separation is unreliable, there was nothing to measure, or the text has
    /// an outline.
    Unverified,
}

impl Status {
    /// The lowercase label used in text and JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Unverified => "unverified",
        }
    }
}

/// Machine-readable reason an area could not be verified.
///
/// An area with a confirmed result has no reason. An area that could not be
/// measured, or that holds outlined text, carries one, and the report also
/// carries the matching human-readable message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AreaReason {
    /// No pixel in the area matched the text colour within tolerance.
    NoTextPixels,
    /// The text has an outline, shadow or glow, and its fill colour would fail on its own.
    OutlinedFillFails,
    /// The text has an outline, shadow or glow, and its fill colour would pass on its own.
    OutlinedFillPasses,
    /// The text colour was estimated, and the contrast is so close to the limit
    /// that a small error in the estimate would change the answer.
    TooCloseToCall,
    /// The text colour was estimated, and the text could not be told apart from
    /// the picture behind it.
    TextNotSeparated,
    /// The text colour changes so quickly that something behind the text could
    /// be missed.
    SteepGradient,
    /// The text colour was estimated, and the text seems to have an outline,
    /// shadow or glow.
    LooksOutlined,
    /// Something behind the text has the same colour as the text, so letters may
    /// be hidden.
    LettersMayBeHidden,
    /// The area seems to hold two lines of text in different colours, and each
    /// needs an area of its own.
    OtherTextInArea,
    /// The text does not have the gradient the user gave, so nothing was
    /// measured.
    GradientNotMatched,
    /// The text has the gradient the user gave, but the other way round.
    /// Nothing was measured.
    GradientReversed,
    /// The text has a gradient the user gave, and its letters are too small to
    /// measure against it. Nothing was measured.
    GradientTextTooSmall,
}

impl AreaReason {
    /// The human-readable message for this reason.
    ///
    /// The message names the text colour and the active tolerance so the user
    /// can check the colour or raise the tolerance.
    #[must_use]
    pub fn message(self, colour: Rgb8, tolerance: u8) -> String {
        match self {
            Self::NoTextPixels => format!(
                "No pixels in this area match the text colour {} within tolerance {tolerance}. Check the colour, or raise the text tolerance.",
                hex_colour(colour)
            ),
            Self::TooCloseToCall => {
                "The contrast is very close to the limit, too close to call from colours read out of an image. Increase the contrast a little, or set the text colour yourself to get a result.".to_string()
            }
            Self::TextNotSeparated => {
                "The text could not be clearly told apart from the picture behind it, so this cannot be confirmed. Try a tighter area, or set the text colour yourself.".to_string()
            }
            Self::SteepGradient => {
                "The text colour changes very quickly, so this cannot be confirmed. The numbers are a guide. Use your own judgement.".to_string()
            }
            Self::LooksOutlined => {
                "The text seems to have an outline, shadow or glow, so this cannot be confirmed. If it does not have one, set the text colour yourself.".to_string()
            }
            Self::GradientNotMatched => {
                "The text in this area does not match this gradient, so it was not measured. Check the two colours and the direction, draw the box closer to the text, or use one colour.".to_string()
            }
            Self::GradientReversed => {
                "The gradient seems to run the other way. Swap the two colours, or change the direction.".to_string()
            }
            Self::GradientTextTooSmall => format!(
                "This text is too small to check against a gradient: letters must be at least {TALLEST_LETTER_PX} px tall in the image. Make it larger, or use one colour."
            ),
            Self::LettersMayBeHidden => format!(
                "Part of the background may be the same colour as the text, {}, and could hide some letters. This cannot be confirmed. Look at the image: if any letter is hard to read, the contrast fails there.",
                hex_colour(colour)
            ),
            Self::OtherTextInArea => {
                "This box seems to hold two lines in different colours. Draw one area for each line.".to_string()
            }
            Self::OutlinedFillFails => format!(
                "On its own, the text colour {} does not have enough contrast with what is around it. The outline, shadow or glow may make the text easier to read, but this tool cannot confirm WCAG colour contrast for text with these effects. Use your own judgement.",
                hex_colour(colour)
            ),
            Self::OutlinedFillPasses => format!(
                "On its own, the text colour {} has enough contrast with what is around it. The outline, shadow or glow changes how the text looks, so this tool cannot confirm WCAG colour contrast for text with these effects. Use your own judgement.",
                hex_colour(colour)
            ),
        }
    }

    /// The message for an area. Where [`AreaReason::message`] names the text
    /// colour, an area with a gradient says "the gradient" instead, and where it
    /// says to set the text colour, it says what to check about the gradient.
    #[must_use]
    pub fn message_for(self, area: &FlatArea, tolerance: u8) -> String {
        let fill = match (area.gradient, self) {
            (Some(_), Self::TextNotSeparated) => {
                return "Some of the letters could not be told apart from the picture, so this can't be confirmed. Check the two gradient colours and the direction, or draw the box closer to the text.".to_string();
            }
            (Some(_), Self::TooCloseToCall) => {
                return "The contrast is close to the limit, so this can't be confirmed. Check the two gradient colours and the direction, or look at it by eye.".to_string();
            }
            (Some(_), Self::LettersMayBeHidden) => {
                return "Part of the background may have the same colours as the gradient, and could hide some letters. This cannot be confirmed. Look at the image: if any letter is hard to read, the contrast fails there.".to_string();
            }
            (Some(_), Self::OutlinedFillFails) => {
                "does not have enough contrast with what is around it. The outline, shadow or glow may make the text easier to read, but"
            }
            (Some(_), Self::OutlinedFillPasses) => {
                "has enough contrast with what is around it. The outline, shadow or glow changes how the text looks, so"
            }
            _ => return self.message(area.colour, tolerance),
        };
        format!(
            "On its own, the gradient {fill} this tool cannot confirm WCAG colour contrast for text with these effects. Use your own judgement."
        )
    }
}

/// Machine-readable note on a confirmed result.
///
/// A note never changes the result or its numbers. The page has the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum AreaNote {
    /// The area fails by a little and its text is very thin, so blurred strokes
    /// may make the failing share look higher than it is.
    ThinTextFail,
    /// The user marked the text as having an outline, shadow or glow, and its
    /// colour passes at every distance measured from the letters, so the pass does
    /// not depend on that effect.
    EffectNotNeeded,
}

/// A user-supplied area and the colour of the text inside it.
///
/// Coordinates are in pixels, top-left origin. `width` and `height` must be
/// positive and the area, before it is turned, must lie fully inside the image.
/// A turned area may reach past the image; only its pixels in the image count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlatArea {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The colour of the text in this area. For text that changes colour, any
    /// one of its colours. With a `gradient`, its `from`.
    pub colour: Rgb8,
    /// The two colours and the direction of the text's gradient, when the user
    /// gave them. The text must match it, or the area is not measured.
    pub gradient: Option<Gradient>,
    /// Whether the user says the text has an outline, shadow or glow. Such text
    /// never fails. It passes only in a colour that the user typed or confirmed,
    /// and only when it does not need the effect; otherwise it is
    /// [`Status::Unverified`].
    pub outlined: bool,
    /// Whether `colour` was estimated from the image.
    ///
    /// A colour the user gives is trusted: that colour and its gradual changes
    /// are the text. An estimate can be wrong, so the text is found from the
    /// image as well, and a pass needs that to be clear. Otherwise the area is
    /// [`Status::Unverified`] with a reason.
    pub estimated: bool,
    /// Whether `colour` is a guess that the user picked from a few and has not
    /// confirmed. It is measured as a colour the user gave, but text with an
    /// outline, shadow or glow does not pass in it: the guess can be the effect.
    pub suggested: bool,
    /// How far the box is turned about its centre, in degrees, clockwise on
    /// screen, from -180 to 180. At 0 the area is the box.
    pub angle: f64,
}

impl FlatArea {
    /// Build an area. Bounds are checked by [`analyse_flat`].
    pub const fn new(x: u32, y: u32, width: u32, height: u32, colour: Rgb8) -> Self {
        Self {
            x,
            y,
            width,
            height,
            colour,
            gradient: None,
            outlined: false,
            estimated: false,
            suggested: false,
            angle: 0.0,
        }
    }

    /// Turn the box about its centre by `angle` degrees, clockwise on screen.
    #[must_use]
    pub const fn with_angle(mut self, angle: f64) -> Self {
        self.angle = angle;
        self
    }

    /// The box and its angle.
    pub(crate) const fn bounds(&self) -> AreaBox {
        AreaBox {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            angle: self.angle,
        }
    }

    /// Give the text a gradient in place of one colour. It is never an estimate.
    #[must_use]
    pub const fn with_gradient(mut self, gradient: Gradient) -> Self {
        self.colour = gradient.from;
        self.gradient = Some(gradient);
        self.estimated = false;
        self
    }

    /// Mark the colour as estimated from the image rather than given.
    #[must_use]
    pub const fn with_estimated_colour(mut self) -> Self {
        self.estimated = true;
        self
    }

    /// Mark the colour as a guess that the user picked and has not confirmed.
    #[must_use]
    pub const fn with_suggested_colour(mut self) -> Self {
        self.suggested = true;
        self
    }

    /// Mark the text in this area as having an outline, shadow or glow.
    #[must_use]
    pub const fn with_outline(mut self) -> Self {
        self.outlined = true;
        self
    }
}

/// Tuning for a flattened-image contrast check.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FlatConfig {
    /// Minimum acceptable contrast ratio.
    pub threshold: f64,
    /// Fail when more than this percentage of measured background pixels are
    /// below `threshold`.
    pub max_failing_pct: f64,
    /// Grid cell size, in pixels, used to group failing background pixels.
    pub region_gap: u32,
    /// Maximum per-channel difference for a pixel to count as text colour.
    pub text_tolerance: u8,
    /// Chebyshev radius around text pixels where non-text pixels are treated as
    /// blended edges and excluded from measurement.
    pub edge_radius: u32,
    /// Maximum share of an area's box that may match the text colour before the
    /// separation is considered unreliable. Expressed as a fraction (0.0-1.0).
    pub max_text_share: f64,
}

impl Default for FlatConfig {
    fn default() -> Self {
        Self {
            threshold: 4.5,
            max_failing_pct: 5.0,
            region_gap: 12,
            text_tolerance: DEFAULT_TEXT_TOLERANCE,
            edge_radius: 2,
            max_text_share: DEFAULT_MAX_TEXT_SHARE,
        }
    }
}

impl FlatConfig {
    /// The WCAG large-text threshold (3:1) with the default other settings.
    pub fn large_text() -> Self {
        Self {
            threshold: 3.0,
            ..Self::default()
        }
    }

    /// Check that every setting is in its accepted range.
    ///
    /// # Errors
    ///
    /// Returns [`FlatConfigError`] for the first setting that is out of range:
    /// `max_failing_pct` outside `0.0..=100.0`, `max_text_share` outside
    /// `0.0..=1.0`, `threshold` outside `1.0..=21.0`, or `region_gap` equal to
    /// zero. The order matches the CLI's original validation order.
    pub fn validate(&self) -> Result<(), FlatConfigError> {
        if !(0.0..=100.0).contains(&self.max_failing_pct) {
            return Err(FlatConfigError::MaxFailingPct {
                value: self.max_failing_pct,
            });
        }
        if !(0.0..=1.0).contains(&self.max_text_share) {
            return Err(FlatConfigError::MaxTextShare {
                value: self.max_text_share,
            });
        }
        if !(1.0..=21.0).contains(&self.threshold) {
            return Err(FlatConfigError::Threshold {
                value: self.threshold,
            });
        }
        if self.region_gap == 0 {
            return Err(FlatConfigError::RegionGap);
        }
        Ok(())
    }
}

/// Why a [`FlatConfig`] is invalid.
///
/// The messages match the CLI flags so the CLI can surface them unchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum FlatConfigError {
    /// The threshold is outside `1.0..=21.0`.
    #[error("--threshold must be between 1 and 21, got {value}")]
    Threshold { value: f64 },
    /// The maximum failing percentage is outside `0.0..=100.0`.
    #[error("--max-failing-pct must be between 0 and 100, got {value}")]
    MaxFailingPct { value: f64 },
    /// The maximum text share is outside `0.0..=1.0`.
    #[error("--max-text-share must be between 0 and 1, got {value}")]
    MaxTextShare { value: f64 },
    /// The region gap is zero.
    #[error("--region-gap must be a positive integer")]
    RegionGap,
}

/// The background next to one third of text that changes colour from end to end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[non_exhaustive]
pub struct GradientPart {
    /// Which third of the text.
    pub part: GradientPlace,
    /// Median ratio of the background next to it.
    pub median_ratio: f64,
    /// Percentage of that background below the threshold.
    pub failing_pct: f64,
    /// Number of background pixels next to it.
    pub background_pixel_count: usize,
}

/// Summary statistics for one area.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FlatAreaFinding {
    /// The area this finding describes.
    pub area: FlatArea,
    /// Lowest ratio across measured background pixels.
    pub worst_ratio: f64,
    /// 5th-percentile ratio.
    pub p05_ratio: f64,
    /// Median ratio.
    pub median_ratio: f64,
    /// Percentage of measured background pixels below the threshold.
    pub failing_pct: f64,
    /// Number of pixels matching the text colour.
    pub text_pixel_count: usize,
    /// Number of measured background pixels (text and edges excluded).
    pub background_pixel_count: usize,
    /// Share of the area's box that matched the text colour, as a fraction.
    pub text_share: f64,
    /// Whether the text/background separation can be trusted.
    pub reliability: Reliability,
    /// The area's outcome: pass, fail, or unverified.
    pub status: Status,
    /// Whether this area failed (`failing_pct > max_failing_pct`). Always false
    /// for outlined text.
    pub failed: bool,
    /// Why this area could not be verified, when it was not measured, its text
    /// has an outline or its estimated colour is not certain enough.
    pub reason: Option<AreaReason>,
    /// What to know about a confirmed result, when there is something.
    pub note: Option<AreaNote>,
    /// Whether text the user marked as outlined has enough contrast next to its
    /// letters and not further out, so that it needs its outline, shadow or
    /// glow. Only looked at for clear text in a colour the user gave. It never
    /// changes the result.
    pub depends_on_effect: bool,
    /// The colours of the text, when it is not one colour.
    pub text_colours: Option<TextColours>,
    /// The thirds of text that changes colour from end to end, in order. A third
    /// without background next to it is `None`, and so are all for other text.
    pub gradient_parts: [Option<GradientPart>; 3],
    /// The part of the area's gradient that the letters show, when it has one
    /// and was measured.
    pub seen_gradient: Option<SeenGradient>,
    /// With a typed gradient, the most rows of the area that one letter covers.
    /// `None` when the box was too small or the text was not matched.
    pub tallest_letter_px: Option<u32>,
}

/// One area's finding plus its regions and band counts.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FlatAreaResult {
    pub finding: FlatAreaFinding,
    /// Failing background pixels grouped into regions, worst first.
    pub regions: Vec<Region>,
    /// Band counts over the measured background pixels of this area.
    pub bands: BandCounts,
}

/// The result of a flattened-image check across every area.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FlatResult {
    pub width: u32,
    pub height: u32,
    /// One byte per pixel: `0` not measured, `1` pass, `2` fail, `3` severe.
    pub band_map: Vec<u8>,
    /// One byte per pixel: `0` outside areas, `1` text, `2` excluded edge,
    /// `3` measured background. This is an additive view of the same masks
    /// used for the band map; it does not affect any measurement.
    pub classification_map: Vec<u8>,
    pub areas: Vec<FlatAreaResult>,
    /// Whether any area failed.
    pub failed: bool,
    /// Overall outcome: fail if any area fails, else unverified if any area is
    /// unverified, else pass.
    pub status: Status,
    /// One warning per low-reliability area, naming the area and the reason.
    pub warnings: Vec<String>,
}

/// Why a flattened-image check could not run.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum FlatError {
    /// An area has a zero width or height.
    #[error("area {index} has zero width or height; width and height must be positive")]
    EmptyArea { index: usize },
    /// An area is not fully inside the image.
    #[error(
        "area {index} at ({x}, {y}) {width}x{height} is outside the {frame_width}x{frame_height} image"
    )]
    AreaOutOfBounds {
        index: usize,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        frame_width: u32,
        frame_height: u32,
    },
    /// Two areas overlap, which would make the band map ambiguous.
    #[error("areas {first} and {second} overlap; areas must not overlap")]
    OverlappingAreas { first: usize, second: usize },
    /// An area's angle is not a number of degrees from -180 to 180.
    #[error("area {index} has an angle of {angle}; use a number of degrees from -180 to 180")]
    InvalidAngle { index: usize, angle: f64 },
    /// No pixel in an area matches the text colour.
    ///
    /// [`analyse_flat`] no longer returns this: an area with no text pixels is
    /// reported as [`Status::Unverified`] with [`AreaReason::NoTextPixels`]. The
    /// CLI constructs this variant to keep its documented exit-2 behaviour.
    #[error(
        "no pixels in area {index} match text colour {colour} within tolerance {tolerance}; check the colour or raise --text-tolerance"
    )]
    NoTextPixels {
        index: usize,
        colour: String,
        tolerance: u8,
    },
    /// No pixel is left to measure after excluding text and edge pixels.
    #[error(
        "no background pixels remain in area {index} after excluding text and edges; the area may be too small or --edge-radius too large"
    )]
    NoBackgroundPixels { index: usize },
}

/// Analyse a flattened image against one or more areas.
///
/// # Errors
///
/// Returns [`FlatError`] if an area is empty, out of bounds or overlaps another
/// area, or if no background pixel remains to measure in an area. An area with
/// no text pixels is not an error: it is reported as [`Status::Unverified`] with
/// [`AreaReason::NoTextPixels`], so the other areas are still measured.
///
/// # Panics
///
/// In debug builds, panics if the frame has no pixels. [`Frame::new`] rejects
/// empty frames, so this cannot happen through the public API.
pub fn analyse_flat(
    frame: &Frame,
    areas: &[FlatArea],
    config: &FlatConfig,
) -> Result<FlatResult, FlatError> {
    check_flat_again(frame, areas, config, &mut AreaMemory::default())
}

/// [`analyse_flat`], using the answers in `memory` for areas that were checked
/// before. `memory` must only have been used with this image.
///
/// # Errors
///
/// The same as [`analyse_flat`].
pub fn check_flat_again(
    frame: &Frame,
    areas: &[FlatArea],
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Result<FlatResult, FlatError> {
    validate_areas(frame, areas)?;

    let frame_width = frame.width() as usize;
    let pixel_count = frame_width * frame.height() as usize;
    let mut band_map = vec![BAND_NON_TEXT; pixel_count];
    let mut classification_map = vec![CLASS_OUTSIDE; pixel_count];
    let mut area_results = Vec::with_capacity(areas.len());
    let mut warnings = Vec::new();

    for (index, area) in areas.iter().enumerate() {
        let mask = AreaMask::new(frame.width(), frame.height(), area.bounds());
        let one_colour = if area.gradient.is_some() {
            Vec::new()
        } else {
            classify_area(
                frame,
                area,
                &mask,
                config.text_tolerance,
                config.edge_radius,
            )
        };
        if area.gradient.is_none() && !one_colour.contains(&Pixel::Text) {
            // An area with no text pixels is not measured and never passes or
            // fails. It still gets a report entry so one empty area cannot
            // blank the results for the other areas.
            area_results.push(not_measured(*area, AreaReason::NoTextPixels));
            continue;
        }

        let question = (*area, *config);
        let checked = memory.checked.get(&question).unwrap_or_else(|| {
            let answer = match area.gradient {
                Some(gradient) => check_gradient(frame, area, &mask, gradient, config, memory),
                None => check_area(frame, area, &mask, one_colour, config, memory),
            };
            memory.checked.keep(question, answer.clone());
            answer
        });
        let checked = checked.ok_or(FlatError::NoBackgroundPixels { index: index + 1 })?;
        for ((x, y), (class, band)) in mask.pixels().zip(checked.maps) {
            let pixel = y as usize * frame_width + x as usize;
            classification_map[pixel] = class;
            band_map[pixel] = band;
        }
        if checked.result.finding.reliability == Reliability::Low {
            warnings.push(low_reliability_warning(
                index + 1,
                checked.result.finding.text_share,
                config.max_text_share,
                checked.dominant_background,
                area.colour,
            ));
        }
        area_results.push(checked.result);
    }

    let failed = area_results.iter().any(|area| area.finding.failed);
    let status = overall_status(area_results.iter().map(|area| area.finding.status));

    Ok(FlatResult {
        width: frame.width(),
        height: frame.height(),
        band_map,
        classification_map,
        areas: area_results,
        failed,
        status,
        warnings,
    })
}

/// The entry for an area whose text has not the colour or gradient given.
fn not_measured(area: FlatArea, reason: AreaReason) -> FlatAreaResult {
    FlatAreaResult {
        finding: FlatAreaFinding {
            area,
            worst_ratio: 0.0,
            p05_ratio: 0.0,
            median_ratio: 0.0,
            failing_pct: 0.0,
            text_pixel_count: 0,
            background_pixel_count: 0,
            text_share: 0.0,
            reliability: Reliability::Ok,
            status: Status::Unverified,
            failed: false,
            reason: Some(reason),
            note: None,
            depends_on_effect: false,
            text_colours: None,
            gradient_parts: [None; 3],
            seen_gradient: None,
            tallest_letter_px: None,
        },
        regions: Vec::new(),
        bands: BandCounts::from_counts(0, 0, 0, 0),
    }
}

/// What one pixel of an area is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pixel {
    Text,
    /// A blended edge, which is not measured.
    Edge,
    /// Background, and the text colour to compare it with.
    Background(Rgb8),
}

/// One measured area.
#[derive(Clone)]
pub(crate) struct Checked {
    result: FlatAreaResult,
    /// The classification and band of each pixel of the area, in the order of
    /// [`AreaMask::pixels`].
    maps: Vec<(u8, u8)>,
    dominant_background: Rgb8,
    /// Percentage of the background that passes or fails by very little or
    /// fails outright.
    close_pct: f64,
}

/// Measure one area, given which pixels match its colour.
///
/// Returns `None` when there is no background to measure.
fn check_area(
    frame: &Frame,
    area: &FlatArea,
    mask: &AreaMask,
    one_colour: Vec<Pixel>,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Option<Checked> {
    let finder = finder_for(frame, area, config);
    // The user has said what an outlined text is, so its fill is measured like a
    // given colour; the result is not confirmed for an estimate.
    if area.estimated && !area.outlined {
        let found = finder.in_image(Some(area.colour), memory);
        let (two_lines, has_patch) =
            (found.as_ref()).map_or((false, false), |found| (found.two_lines, found.has_patch));
        // Only a measurement of the text found can pass here.
        let checked = check_estimated(frame, area, mask, found, one_colour, config)?;
        return Some(checked.for_one_line(two_lines).with_patch(has_patch));
    }
    // What stands out in the image comes first, because it sees the whole of a
    // strong gradient. It must hold the given colour, and only matters when it
    // is more text than that one colour.
    let more_text = |found: &FoundText| {
        !found.rejected && holds(found, &one_colour) && adds_text(found, &one_colour)
    };
    let in_image = finder.in_image(None, memory).ok();
    let two_lines = in_image.as_ref().is_some_and(|found| found.two_lines);
    let found = in_image
        .map(|found| on_area(found, mask))
        .filter(more_text)
        .or_else(|| {
            (finder.starting_from(area.colour).ok())
                .map(|found| on_area(found, mask))
                .filter(more_text)
        })
        .and_then(|found| {
            let checked = measure_found(frame, mask, area, &found, config)?;
            Some((about_given(&found, checked, area, config), found.has_patch))
        });
    let (mut checked, has_patch) = match found {
        Some(measured) => measured,
        None => {
            let plain = measure_one_colour(frame, mask, area, &one_colour, config)?;
            // Every pixel of the colour counted as text here, also any behind it.
            let has_patch =
                plain.result.finding.status == Status::Pass && finder.has_solid_patch(area.colour);
            (plain.with_patch(has_patch), false)
        }
    };
    let fill_fails = checked.result.finding.failed;
    checked = checked.for_one_line(two_lines).with_patch(has_patch);
    if area.outlined {
        let finding = &mut checked.result.finding;
        if passes_with_effect(frame, area, &finder, finding, config) {
            finding.note = Some(AreaNote::EffectNotNeeded);
            return Some(checked);
        }
        checked = checked.outlined(fill_fails);
        let finding = &mut checked.result.finding;
        // The rings are only as good as the letters they are measured from.
        let is_clear = !area.estimated
            && !two_lines
            && !has_patch
            && finding.text_colours.is_none()
            && finding.text_share <= config.max_text_share;
        finding.depends_on_effect = is_clear && depends_on_effect(frame, area, &finder, config);
    }
    Some(checked)
}

pub(crate) fn finder_for(frame: &Frame, area: &FlatArea, config: &FlatConfig) -> TextFinder {
    TextFinder::new(
        frame,
        area.bounds(),
        FinderConfig {
            tolerance: config.text_tolerance,
            edge_radius: config.edge_radius as usize,
        },
    )
}

/// Measure one area whose text has a gradient the user gave.
///
/// Text that does not match it is not measured, because the numbers would come
/// from a gradient that is known to be wrong.
fn check_gradient(
    frame: &Frame,
    area: &FlatArea,
    mask: &AreaMask,
    gradient: Gradient,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Option<Checked> {
    let nothing = |reason, tallest_letter_px| {
        let mut result = not_measured(*area, reason);
        result.finding.tallest_letter_px = tallest_letter_px;
        Some(Checked {
            result,
            maps: vec![(CLASS_OUTSIDE, BAND_NON_TEXT); mask.pixels().count()],
            dominant_background: area.colour,
            close_pct: 0.0,
        })
    };
    // No letter in a box this low can be large enough.
    if area.height < TALLEST_LETTER_PX {
        return nothing(AreaReason::GradientTextTooSmall, None);
    }
    let finder = finder_for(frame, area, config);
    let text = match finder.with_gradient(gradient, memory) {
        Ok(text) => text,
        Err(Mismatch::Reversed) => return nothing(AreaReason::GradientReversed, None),
        Err(Mismatch::NotMatched) => return nothing(AreaReason::GradientNotMatched, None),
    };
    let tallest = Some(text.tallest_letter_px);
    if text.tallest_letter_px < TALLEST_LETTER_PX {
        return nothing(AreaReason::GradientTextTooSmall, tallest);
    }
    let found = on_area(text.found, mask);
    let mut checked = measure_found(frame, mask, area, &found, config)?;
    checked.result.finding.seen_gradient = Some(text.seen);
    checked.result.finding.tallest_letter_px = tallest;
    if area.outlined {
        let fill_fails = checked.result.finding.failed;
        return Some(checked.outlined(fill_fails));
    }
    let checked = about_given(&found, checked, area, config);
    if checked.result.finding.status != Status::Pass {
        return Some(checked);
    }
    let failing = checked.result.finding.failing_pct;
    Some(if found.rejected {
        checked.unverified(AreaReason::TextNotSeparated)
    } else if found.has_patch {
        checked.with_patch(true)
    } else if failing > THICK_PASS_FACTOR * config.max_failing_pct {
        // Pixels that lost colour can hide a little of the background.
        checked.unverified(AreaReason::TooCloseToCall)
    } else {
        checked
    })
}

/// What the text found says about a result for a given colour.
fn about_given(
    found: &FoundText,
    mut checked: Checked,
    area: &FlatArea,
    config: &FlatConfig,
) -> Checked {
    if found.steep {
        return checked.unverified(AreaReason::SteepGradient);
    }
    if !area.outlined && blur_may_fail(found, &checked, config) {
        checked.result.finding.note = Some(AreaNote::ThinTextFail);
    }
    checked
}

/// The text found, for the area's pixels in the order of [`AreaMask::pixels`].
///
/// The finder looks at a turned area in its upright copy, so each pixel takes
/// the class of the copy pixel its centre falls in (`docs/ROTATION-DESIGN.md`,
/// section 2). Nothing is measured on the copy: the contrast is measured on the
/// image's own pixels. At angle 0 the text is as found.
fn on_area(found: FoundText, mask: &AreaMask) -> FoundText {
    let copy: Vec<usize> = mask.copy_pixels().collect();
    FoundText {
        text: copy.iter().map(|&index| found.text[index]).collect(),
        compare_with: copy
            .iter()
            .map(|&index| found.compare_with[index])
            .collect(),
        thirds: (found.thirds.as_ref())
            .map(|thirds| copy.iter().map(|&index| thirds[index]).collect()),
        ..found
    }
}

/// Whether the text found has pixels of the area's own colour.
fn holds(found: &FoundText, one_colour: &[Pixel]) -> bool {
    (found.text.iter().zip(one_colour)).any(|(&is_text, &pixel)| is_text && pixel == Pixel::Text)
}

/// Whether the text found is more than the area's own colour and its edges.
fn adds_text(found: &FoundText, one_colour: &[Pixel]) -> bool {
    let added = (found.text.iter().zip(one_colour))
        .filter(|&(&is_text, pixel)| is_text && matches!(pixel, Pixel::Background(_)))
        .count();
    added >= MIN_ADDED_TEXT
}

/// Fewer pixels than this are specks, not more text.
const MIN_ADDED_TEXT: usize = 8;

/// Measure an area whose colour is an estimate.
///
/// `found` is the text found in the image. When the text cannot be told apart,
/// the plain measurement still counts if it fails. A pass is not trusted,
/// because the estimate may be wrong.
fn check_estimated(
    frame: &Frame,
    area: &FlatArea,
    mask: &AreaMask,
    found: Result<FoundText, NotFound>,
    one_colour: Vec<Pixel>,
    config: &FlatConfig,
) -> Option<Checked> {
    let reason = match found.map(|found| on_area(found, mask)) {
        Err(NotFound::LooksOutlined) => AreaReason::LooksOutlined,
        Err(NotFound::NotSeparated) => AreaReason::TextNotSeparated,
        Ok(found) => {
            // The result must be about the colour the user sees on the area.
            let checked = Some(&found)
                .filter(|found| holds(found, &one_colour))
                .and_then(|found| measure_found(frame, mask, area, found, config));
            match checked {
                Some(checked) => match trust(&found, &checked, config) {
                    Trust::Clear => return Some(checked),
                    Trust::TooClose => {
                        return Some(checked.unverified(AreaReason::TooCloseToCall));
                    }
                    Trust::Steep => {
                        return Some(checked.unverified(AreaReason::SteepGradient));
                    }
                    Trust::NotSeparated => AreaReason::TextNotSeparated,
                },
                None => AreaReason::TextNotSeparated,
            }
        }
    };
    let plain = measure_one_colour(frame, mask, area, &one_colour, config)?;
    // Nothing is ever a pass or a fail when the text may have an outline.
    let fails = plain.result.finding.failed && reason != AreaReason::LooksOutlined;
    Some(if fails {
        plain
    } else {
        plain.unverified(reason)
    })
}

/// How far a measurement of text found from the image can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trust {
    Clear,
    TooClose,
    Steep,
    NotSeparated,
}

/// Blur alone can push pixels of thin text under the threshold, so thin text
/// needs a larger failing share to be a clear fail. Thick text measures cleanly,
/// so it needs a smaller share to be a clear pass.
const THIN_FAIL_FACTOR: f64 = 3.0;
const THICK_PASS_FACTOR: f64 = 0.6;
/// A clear pass also holds with this much more contrast than the threshold.
const CLOSE_FACTOR: f64 = 1.1;

/// Whether thin text fails by so little that blur alone could be the cause.
fn blur_may_fail(found: &FoundText, checked: &Checked, config: &FlatConfig) -> bool {
    let limit = config.max_failing_pct;
    let failing = checked.result.finding.failing_pct;
    found.thin && failing > limit && failing <= THIN_FAIL_FACTOR * limit
}

fn trust(found: &FoundText, checked: &Checked, config: &FlatConfig) -> Trust {
    if found.steep && !found.rejected {
        return Trust::Steep;
    }
    let limit = config.max_failing_pct;
    let failing = checked.result.finding.failing_pct;
    if failing > limit {
        return if blur_may_fail(found, checked, config) {
            Trust::TooClose
        } else {
            Trust::Clear
        };
    }
    if found.rejected {
        return Trust::NotSeparated;
    }
    if checked.close_pct > limit || (!found.thin && failing > THICK_PASS_FACTOR * limit) {
        return Trust::TooClose;
    }
    Trust::Clear
}

impl Checked {
    /// Text with an outline, shadow or glow that is measured and not confirmed.
    /// `fill_fails` is whether its colour fails on its own.
    fn outlined(self, fill_fails: bool) -> Self {
        let reason = if fill_fails {
            AreaReason::OutlinedFillFails
        } else {
            AreaReason::OutlinedFillPasses
        };
        self.unverified(reason)
    }

    /// A pass or a fail is about one line of text. With two lines in the area it
    /// would mix them, so it is not confirmed.
    fn for_one_line(mut self, two_lines: bool) -> Self {
        if !two_lines || self.result.finding.status == Status::Unverified {
            return self;
        }
        self.result.finding.note = None;
        self.unverified(AreaReason::OtherTextInArea)
    }

    /// A pass is not confirmed when something with the colours of the text is
    /// far thicker than its strokes, because letters in front of it cannot be
    /// seen. A fail stands.
    fn with_patch(self, has_patch: bool) -> Self {
        if has_patch && self.result.finding.status == Status::Pass {
            self.unverified(AreaReason::LettersMayBeHidden)
        } else {
            self
        }
    }

    fn unverified(mut self, reason: AreaReason) -> Self {
        let finding = &mut self.result.finding;
        finding.status = Status::Unverified;
        finding.failed = false;
        finding.reason = Some(reason);
        self
    }
}

/// Measure the text found, each background pixel against the text next to it.
fn measure_found(
    frame: &Frame,
    mask: &AreaMask,
    area: &FlatArea,
    found: &FoundText,
    config: &FlatConfig,
) -> Option<Checked> {
    let pixels: Vec<Pixel> = (found.text.iter().zip(&found.compare_with))
        .map(|(&is_text, &compare_with)| match compare_with {
            _ if is_text => Pixel::Text,
            Some(colour) => Pixel::Background(colour),
            None => Pixel::Edge,
        })
        .collect();
    let mut checked = measure(frame, mask, area, &pixels, config)?;
    let finding = &mut checked.result.finding;
    finding.text_colours = found.colours;
    if let Some(thirds) = &found.thirds {
        finding.gradient_parts = gradient_parts(frame, mask, &pixels, thirds, config.threshold);
    }
    Some(checked)
}

/// Measure the background next to each third of the text on its own. It only
/// describes the result, which [`measure`] gives for the whole area.
fn gradient_parts(
    frame: &Frame,
    mask: &AreaMask,
    pixels: &[Pixel],
    thirds: &[GradientPlace],
    threshold: f64,
) -> [Option<GradientPart>; 3] {
    GradientPlace::ALL.map(|part| {
        let mut ratios: Vec<f64> = (mask.pixels().zip(pixels).zip(thirds))
            .filter(|&(_, &third)| third == part)
            .filter_map(|(((x, y), &pixel), _)| match pixel {
                Pixel::Background(colour) => {
                    Some(contrast_ratio(colour, opaque_pixel(frame, x, y)))
                }
                Pixel::Text | Pixel::Edge => None,
            })
            .collect();
        if ratios.is_empty() {
            return None;
        }
        ratios.sort_unstable_by(f64::total_cmp);
        let failing = (ratios.iter())
            .filter(|&&ratio| classify(ratio, threshold) != Severity::Pass)
            .count();
        Some(GradientPart {
            part,
            median_ratio: percentile(&ratios, 0.5),
            failing_pct: 100.0 * failing as f64 / ratios.len() as f64,
            background_pixel_count: ratios.len(),
        })
    })
}

/// Measure the pixels that match one colour. The separation is only as good as
/// that colour, so it also gets the reliability check.
fn measure_one_colour(
    frame: &Frame,
    mask: &AreaMask,
    area: &FlatArea,
    pixels: &[Pixel],
    config: &FlatConfig,
) -> Option<Checked> {
    let mut checked = measure(frame, mask, area, pixels, config)?;
    let finding = &mut checked.result.finding;
    finding.reliability = reliability(
        finding.text_share,
        checked.dominant_background,
        area.colour,
        config.max_text_share,
    );
    finding.status = area_status(finding.failed, finding.reliability);
    Some(checked)
}

/// Score every background pixel of an area, on the image's own pixels inside
/// the mask. `None` when there is none.
fn measure(
    frame: &Frame,
    mask: &AreaMask,
    area: &FlatArea,
    pixels: &[Pixel],
    config: &FlatConfig,
) -> Option<Checked> {
    let mut ratios = Vec::new();
    let mut failing_pixels = Vec::new();
    let mut pass = 0usize;
    let mut fail = 0usize;
    let mut severe = 0usize;
    let mut background_colours: Vec<u32> = Vec::new();
    let mut maps = Vec::with_capacity(pixels.len());

    for ((x, y), &pixel) in mask.pixels().zip(pixels) {
        let text_colour = match pixel {
            Pixel::Text => {
                maps.push((CLASS_TEXT, BAND_NON_TEXT));
                continue;
            }
            Pixel::Edge => {
                maps.push((CLASS_EDGE, BAND_NON_TEXT));
                continue;
            }
            Pixel::Background(text_colour) => text_colour,
        };
        let background = opaque_pixel(frame, x, y);
        background_colours.push(pack(background.r, background.g, background.b));
        let ratio = contrast_ratio(text_colour, background);
        ratios.push(ratio);
        let severity = classify(ratio, config.threshold);
        match severity {
            Severity::Pass => pass += 1,
            Severity::Fail => fail += 1,
            Severity::Severe => severe += 1,
        }
        if severity != Severity::Pass {
            failing_pixels.push(FailingPixel { x, y, ratio });
        }
        maps.push((CLASS_BACKGROUND, severity.band()));
    }

    if ratios.is_empty() {
        return None;
    }
    ratios.sort_unstable_by(f64::total_cmp);
    let background_pixel_count = ratios.len();
    let share_of_background = |count: usize| 100.0 * count as f64 / background_pixel_count as f64;
    let failing_pct = share_of_background(failing_pixels.len());
    let failed = failing_pct > config.max_failing_pct;
    let text_pixel_count = pixels.iter().filter(|&&pixel| pixel == Pixel::Text).count();
    let box_pixels = u64::from(area.width) * u64::from(area.height);
    let close = ratios.partition_point(|&ratio| ratio < CLOSE_FACTOR * config.threshold);

    Some(Checked {
        result: FlatAreaResult {
            finding: FlatAreaFinding {
                area: *area,
                worst_ratio: ratios[0],
                p05_ratio: percentile(&ratios, 0.05),
                median_ratio: percentile(&ratios, 0.5),
                failing_pct,
                text_pixel_count,
                background_pixel_count,
                text_share: text_share(text_pixel_count, box_pixels),
                reliability: Reliability::Ok,
                status: area_status(failed, Reliability::Ok),
                failed,
                reason: None,
                note: None,
                depends_on_effect: false,
                text_colours: None,
                gradient_parts: [None; 3],
                seen_gradient: None,
                tallest_letter_px: None,
            },
            regions: group_regions(&failing_pixels, config.region_gap, config.threshold),
            bands: BandCounts::from_counts(pass, fail, severe, background_pixel_count),
        },
        maps,
        dominant_background: dominant_colour(&mut background_colours),
        close_pct: share_of_background(close),
    })
}

/// One pixel of an area that was checked to lie inside the frame.
fn opaque_pixel(frame: &Frame, x: u32, y: u32) -> Rgb8 {
    let pixel = (frame.pixel(x, y)).expect("area pixels were validated to be inside the frame");
    Rgb8::new(pixel.r, pixel.g, pixel.b)
}

/// Format an 8-bit colour as `#rrggbb`.
#[must_use]
pub fn hex_colour(colour: Rgb8) -> String {
    format!("#{:02x}{:02x}{:02x}", colour.r, colour.g, colour.b)
}

/// Share of an area's box that matched the text colour, as a fraction.
///
/// Returns `0.0` for an empty box. The box pixel count is a `u64` so the
/// product of two `u32` dimensions cannot overflow on a 32-bit target.
#[must_use]
pub fn text_share(text_pixels: usize, box_pixels: u64) -> f64 {
    if box_pixels == 0 {
        0.0
    } else {
        text_pixels as f64 / box_pixels as f64
    }
}

/// Whether the text/background separation can be trusted.
///
/// The separation is low when too much of the box matches the text colour, or
/// when the dominant measured background colour is within
/// [`NEAR_TEXT_TOLERANCE`] of the text colour.
#[must_use]
pub fn reliability(
    text_share: f64,
    dominant_background: Rgb8,
    text_colour: Rgb8,
    max_text_share: f64,
) -> Reliability {
    if text_share > max_text_share
        || rgb_close_to(dominant_background, text_colour, NEAR_TEXT_TOLERANCE)
    {
        Reliability::Low
    } else {
        Reliability::Ok
    }
}

/// The outcome of one area from its measured result and reliability.
///
/// A failing area stays [`Status::Fail`] regardless of reliability; a passing
/// area with low reliability becomes [`Status::Unverified`].
#[must_use]
pub fn area_status(failed: bool, reliability: Reliability) -> Status {
    if failed {
        Status::Fail
    } else if reliability == Reliability::Low {
        Status::Unverified
    } else {
        Status::Pass
    }
}

/// Combine area statuses: fail wins, then unverified, then pass.
#[must_use]
pub fn overall_status(statuses: impl IntoIterator<Item = Status>) -> Status {
    let mut overall = Status::Pass;
    for status in statuses {
        match status {
            Status::Fail => return Status::Fail,
            Status::Unverified => overall = Status::Unverified,
            Status::Pass => {}
        }
    }
    overall
}

/// The most common packed colour; a tie keeps the lowest colour value.
fn dominant_colour(packed: &mut [u32]) -> Rgb8 {
    count_colours(packed)
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(colour, _)| unpack(colour))
        .expect("background pixels are non-empty")
}

fn rgb_close_to(a: Rgb8, b: Rgb8, tolerance: u8) -> bool {
    a.r.abs_diff(b.r) <= tolerance
        && a.g.abs_diff(b.g) <= tolerance
        && a.b.abs_diff(b.b) <= tolerance
}

fn low_reliability_warning(
    index: usize,
    share: f64,
    max_share: f64,
    dominant_background: Rgb8,
    text_colour: Rgb8,
) -> String {
    let mut reasons = Vec::new();
    if share > max_share {
        reasons.push(format!(
            "text share {:.1}% exceeds the {:.1}% limit",
            share * 100.0,
            max_share * 100.0
        ));
    }
    if rgb_close_to(dominant_background, text_colour, NEAR_TEXT_TOLERANCE) {
        reasons.push(format!(
            "measured background {} is within {} of text colour {}",
            hex_colour(dominant_background),
            NEAR_TEXT_TOLERANCE,
            hex_colour(text_colour)
        ));
    }
    format!("area {index}: {}", reasons.join("; "))
}

/// The angles an area may have, in degrees. -180 and 180 are the same turn.
pub(crate) const ANGLES: std::ops::RangeInclusive<f64> = -180.0..=180.0;

fn validate_areas(frame: &Frame, areas: &[FlatArea]) -> Result<(), FlatError> {
    for (index, area) in areas.iter().enumerate() {
        let index = index + 1;
        if area.width == 0 || area.height == 0 {
            return Err(FlatError::EmptyArea { index });
        }
        if !ANGLES.contains(&area.angle) {
            return Err(FlatError::InvalidAngle {
                index,
                angle: area.angle,
            });
        }
        let right = u64::from(area.x) + u64::from(area.width);
        let bottom = u64::from(area.y) + u64::from(area.height);
        if right > u64::from(frame.width()) || bottom > u64::from(frame.height()) {
            return Err(FlatError::AreaOutOfBounds {
                index,
                x: area.x,
                y: area.y,
                width: area.width,
                height: area.height,
                frame_width: frame.width(),
                frame_height: frame.height(),
            });
        }
    }
    for first in 0..areas.len() {
        for second in first + 1..areas.len() {
            if areas_overlap(&areas[first], &areas[second]) {
                return Err(FlatError::OverlappingAreas {
                    first: first + 1,
                    second: second + 1,
                });
            }
        }
    }
    Ok(())
}

/// Whether two areas share any pixels' worth of area. Areas that only touch
/// do not. Upright areas are compared in whole pixels, as they always were.
fn areas_overlap(a: &FlatArea, b: &FlatArea) -> bool {
    if a.angle != 0.0 || b.angle != 0.0 {
        return boxes_overlap(a.bounds(), b.bounds());
    }
    let a_right = u64::from(a.x) + u64::from(a.width);
    let a_bottom = u64::from(a.y) + u64::from(a.height);
    let b_right = u64::from(b.x) + u64::from(b.width);
    let b_bottom = u64::from(b.y) + u64::from(b.height);
    u64::from(a.x) < b_right
        && u64::from(b.x) < a_right
        && u64::from(a.y) < b_bottom
        && u64::from(b.y) < a_bottom
}

/// Which pixels of an area match its colour, and which are blended edges next
/// to those, in the order of [`AreaMask::pixels`].
///
/// Only the image's own pixels inside the mask are looked at, so a pixel of the
/// colour just outside the area makes no edge inside it.
fn classify_area(
    frame: &Frame,
    area: &FlatArea,
    mask: &AreaMask,
    tolerance: u8,
    edge_radius: u32,
) -> Vec<Pixel> {
    let bounds = mask.bounds;
    let width = bounds.width as usize;
    let height = bounds.height as usize;
    let rows = bounds.y..bounds.y + bounds.height;
    let mut pixels: Vec<Option<Pixel>> = (rows
        .flat_map(|y| (bounds.x..bounds.x + width as u32).map(move |x| (x, y))))
    .zip(&mask.inside)
    .map(|((x, y), &inside)| {
        inside.then(|| {
            if rgb_close_to(opaque_pixel(frame, x, y), area.colour, tolerance) {
                Pixel::Text
            } else {
                Pixel::Background(area.colour)
            }
        })
    })
    .collect();

    // Beyond the larger dimension every non-text pixel is an edge, so clamping
    // keeps the loop bounded for very large radii.
    let radius = edge_radius.min(bounds.width.max(bounds.height)) as usize;
    for y in 0..height {
        for x in 0..width {
            if pixels[y * width + x] != Some(Pixel::Text) {
                continue;
            }
            for near_y in y.saturating_sub(radius)..=(y + radius).min(height - 1) {
                for near_x in x.saturating_sub(radius)..=(x + radius).min(width - 1) {
                    if let Some(near @ (Pixel::Background(_) | Pixel::Edge)) =
                        &mut pixels[near_y * width + near_x]
                    {
                        *near = Pixel::Edge;
                    }
                }
            }
        }
    }
    pixels.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::BAND_PASS;
    use crate::color::Rgba8;
    use crate::test_letters::lift;
    use crate::text_finder::ColourChange;
    use proptest::prelude::*;

    fn buffer(width: u32, height: u32, pixels: &[Rgba8]) -> Vec<u8> {
        assert_eq!(pixels.len(), (width * height) as usize);
        pixels.iter().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()
    }

    /// The text and edge pixels of one colour, as two masks.
    struct AreaMasks {
        text: Vec<bool>,
        edge: Vec<bool>,
    }

    /// The pixels of an area in an image.
    fn mask_of(image: &Frame, area: &FlatArea) -> AreaMask {
        AreaMask::new(image.width(), image.height(), area.bounds())
    }

    fn masks(image: &Frame, area: &FlatArea, tolerance: u8, edge_radius: u32) -> AreaMasks {
        let mask = mask_of(image, area);
        let pixels = classify_area(image, area, &mask, tolerance, edge_radius);
        AreaMasks {
            text: pixels.iter().map(|&p| p == Pixel::Text).collect(),
            edge: pixels.iter().map(|&p| p == Pixel::Edge).collect(),
        }
    }

    fn frame<'a>(width: u32, height: u32, bytes: &'a [u8]) -> Frame<'a> {
        Frame::new(width, height, bytes).expect("valid frame")
    }

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn validate_accepts_every_boundary() {
        let lower = FlatConfig {
            threshold: 1.0,
            max_failing_pct: 0.0,
            max_text_share: 0.0,
            region_gap: 1,
            ..FlatConfig::default()
        };
        assert!(lower.validate().is_ok());

        let upper = FlatConfig {
            threshold: 21.0,
            max_failing_pct: 100.0,
            max_text_share: 1.0,
            region_gap: u32::MAX,
            ..FlatConfig::default()
        };
        assert!(upper.validate().is_ok());
    }

    #[test]
    fn validate_accepts_just_inside_each_boundary() {
        let config = FlatConfig {
            threshold: 1.000_001,
            max_failing_pct: 0.000_001,
            max_text_share: 0.000_001,
            region_gap: 2,
            ..FlatConfig::default()
        };
        assert!(config.validate().is_ok());

        let config = FlatConfig {
            threshold: 20.999_999,
            max_failing_pct: 99.999_999,
            max_text_share: 0.999_999,
            region_gap: 2,
            ..FlatConfig::default()
        };
        assert!(config.validate().is_ok());
    }

    #[test]
    fn validate_rejects_threshold_just_outside() {
        for value in [0.999_999, 21.000_001] {
            let config = FlatConfig {
                threshold: value,
                ..FlatConfig::default()
            };
            assert!(
                matches!(config.validate(), Err(FlatConfigError::Threshold { .. })),
                "threshold {value} should be rejected"
            );
        }
    }

    #[test]
    fn validate_rejects_max_failing_pct_just_outside() {
        for value in [-0.000_001, 100.000_001] {
            let config = FlatConfig {
                max_failing_pct: value,
                ..FlatConfig::default()
            };
            assert!(
                matches!(
                    config.validate(),
                    Err(FlatConfigError::MaxFailingPct { .. })
                ),
                "max_failing_pct {value} should be rejected"
            );
        }
    }

    #[test]
    fn validate_rejects_max_text_share_just_outside() {
        for value in [-0.000_001, 1.000_001] {
            let config = FlatConfig {
                max_text_share: value,
                ..FlatConfig::default()
            };
            assert!(
                matches!(config.validate(), Err(FlatConfigError::MaxTextShare { .. })),
                "max_text_share {value} should be rejected"
            );
        }
    }

    #[test]
    fn validate_rejects_zero_region_gap() {
        let config = FlatConfig {
            region_gap: 0,
            ..FlatConfig::default()
        };
        assert!(matches!(config.validate(), Err(FlatConfigError::RegionGap)));
    }

    #[test]
    fn config_errors_keep_the_cli_messages() {
        assert_eq!(
            FlatConfigError::Threshold { value: 0.5 }.to_string(),
            "--threshold must be between 1 and 21, got 0.5"
        );
        assert_eq!(
            FlatConfigError::MaxFailingPct { value: -1.0 }.to_string(),
            "--max-failing-pct must be between 0 and 100, got -1"
        );
        assert_eq!(
            FlatConfigError::MaxTextShare { value: 1.1 }.to_string(),
            "--max-text-share must be between 0 and 1, got 1.1"
        );
        assert_eq!(
            FlatConfigError::RegionGap.to_string(),
            "--region-gap must be a positive integer"
        );
    }

    #[test]
    fn a_turned_area_is_measured_on_the_image_pixels_inside_it() {
        // Design section 5, "30-degree bar": a black bar on #777777 with the
        // 20 x 4 box turned 30 degrees round it (`rotated::tests::BAR_BOX`).
        // Worked out by hand from |u| <= 10, |v| <= 2 for the box and |u| <= 6,
        // |v| <= 1 for the bar: 80 pixels inside, 24 of them bar. The pixels
        // inside within 2 (Chebyshev) of the bar are 40 edges, which leaves 16
        // background pixels, all #777777. The bar is no letter, so the finder
        // gives nothing and the one-colour check measures it.
        use crate::rotated::tests::{BAR_BOX, bar_image};
        let bytes = bar_image();
        let image = frame(40, 30, &bytes);
        let area = FlatArea::new(10, 13, 20, 4, Rgb8::BLACK).with_angle(BAR_BOX.angle);
        let result = analyse_flat(&image, &[area], &FlatConfig::default()).expect("a result");
        let finding = &result.areas[0].finding;
        assert_eq!(finding.text_pixel_count, 24);
        assert_eq!(finding.background_pixel_count, 16);
        // WCAG: #777777 is (119 / 255 + 0.055) / 1.055 to the power 2.4 =
        // 0.184475, and against black (0.184475 + 0.05) / 0.05 = 4.6895.
        let grey = ((119.0 / 255.0 + 0.055) / 1.055_f64).powf(2.4);
        let expected = (grey + 0.05) / 0.05;
        assert!(
            approx_eq(finding.worst_ratio, expected),
            "{}",
            finding.worst_ratio
        );
        assert!(
            approx_eq(finding.median_ratio, expected),
            "{}",
            finding.median_ratio
        );
        assert_eq!(finding.status, Status::Pass);
        // Only the 80 pixels inside are classified; the rest of the image is
        // outside every area.
        let classes = |class: u8| {
            (result.classification_map.iter())
                .filter(|&&c| c == class)
                .count()
        };
        assert_eq!(classes(CLASS_TEXT), 24);
        assert_eq!(classes(CLASS_EDGE), 40);
        assert_eq!(classes(CLASS_BACKGROUND), 16);
        assert_eq!(classes(CLASS_OUTSIDE), 40 * 30 - 80);
        // The band map marks only the 16 measured pixels, all passing.
        let bands = |band: u8| (result.band_map.iter()).filter(|&&b| b == band).count();
        assert_eq!(bands(crate::bands::BAND_PASS), 16);
        assert_eq!(bands(BAND_NON_TEXT), 40 * 30 - 16);
    }

    #[test]
    fn a_45_degree_area_measures_only_the_144_pixels_inside_it() {
        // Design section 5, "45-degree measurement": in a 20 x 20 image the box
        // (4, 4, 12, 12) at 45 degrees holds the pixels with |dx| + |dy| <= 6√2
        // about (10, 10): 36 per quadrant, 144 in all. The 4 centre pixels are
        // black text, the other pixels inside white, the pixels outside #777777.
        // The edges are the 6 x 6 block round the text less the text: 32. That
        // leaves 108 background pixels, all white: 21:1 = (1 + 0.05) / 0.05.
        let bytes: Vec<u8> = (0..20)
            .flat_map(|y| (0..20).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let (dx, dy) = (f64::from(x) + 0.5 - 10.0, f64::from(y) + 0.5 - 10.0);
                if dx.abs() + dy.abs() > 6.0 * 2.0_f64.sqrt() {
                    [0x77, 0x77, 0x77, 255]
                } else if (9..=10).contains(&x) && (9..=10).contains(&y) {
                    [0, 0, 0, 255]
                } else {
                    [255; 4]
                }
            })
            .collect();
        let image = frame(20, 20, &bytes);
        let area = FlatArea::new(4, 4, 12, 12, Rgb8::BLACK).with_angle(45.0);
        let config = FlatConfig::default();
        let result = analyse_flat(&image, &[area], &config).expect("a result");
        let finding = &result.areas[0].finding;
        assert_eq!(finding.text_pixel_count, 4);
        assert_eq!(finding.background_pixel_count, 108);
        assert!(
            approx_eq(finding.worst_ratio, 21.0),
            "{}",
            finding.worst_ratio
        );
        assert!(
            approx_eq(finding.median_ratio, 21.0),
            "{}",
            finding.median_ratio
        );
        assert_eq!(finding.status, Status::Pass);
        let classes = |class: u8| {
            (result.classification_map.iter())
                .filter(|&&c| c == class)
                .count()
        };
        assert_eq!(classes(CLASS_TEXT), 4);
        assert_eq!(classes(CLASS_EDGE), 32);
        assert_eq!(classes(CLASS_BACKGROUND), 108);
        assert_eq!(classes(CLASS_OUTSIDE), 400 - 144);

        // One solid colour gives the finder no extra text, so the one-colour
        // path measures it.
        let mask = AreaMask::new(20, 20, area.bounds());
        let one_colour = classify_area(
            &image,
            &area,
            &mask,
            config.text_tolerance,
            config.edge_radius,
        );
        let finder = TextFinder::new(
            &image,
            area.bounds(),
            FinderConfig {
                tolerance: config.text_tolerance,
                edge_radius: config.edge_radius as usize,
            },
        );
        let mut memory = AreaMemory::default();
        for found in [
            finder.in_image(None, &mut memory).ok(),
            finder.starting_from(area.colour).ok(),
        ]
        .into_iter()
        .flatten()
        {
            assert!(!adds_text(&on_area(found, &mask), &one_colour));
        }
        let plain =
            measure_one_colour(&image, &mask, &area, &one_colour, &config).expect("a background");
        assert_eq!(&plain.result.finding, finding);
    }

    /// A 60 x 100 white image with two black bars, x 16 to 35 and y 37 to 40
    /// and 49 to 52.
    fn two_bars() -> Vec<u8> {
        (0..100)
            .flat_map(|y| (0..60).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let bar =
                    (16..=35).contains(&x) && ((37..=40).contains(&y) || (49..=52).contains(&y));
                if bar { [0, 0, 0, 255] } else { [255; 4] }
            })
            .collect()
    }

    #[test]
    fn a_turned_area_is_not_answered_from_what_was_found_upright() {
        // The box of `a_quarter_turned_area_takes_the_found_text_from_its_upright_copy`,
        // checked turned and then upright with one memory, gives the upright
        // answer of a fresh check: the angle is part of what is remembered.
        let bytes = two_bars();
        let image = frame(60, 100, &bytes);
        let upright = FlatArea::new(10, 40, 31, 20, Rgb8::BLACK).with_estimated_colour();
        let turned = upright.with_angle(90.0);
        let config = FlatConfig::default();
        let mut memory = AreaMemory::default();
        let first = check_flat_again(&image, &[turned], &config, &mut memory).expect("a result");
        let second = check_flat_again(&image, &[upright], &config, &mut memory).expect("a result");
        let fresh = analyse_flat(&image, &[upright], &config).expect("a result");
        assert_eq!(second, fresh);
        assert_ne!(second.areas[0].finding, first.areas[0].finding);
        // And back again, from memory, the turned answer is the same.
        let again = check_flat_again(&image, &[turned], &config, &mut memory).expect("a result");
        assert_eq!(again, first);
    }

    #[test]
    fn turned_areas_overlap_when_they_share_area() {
        // Upright, the 3 x 2 boxes at (10, 10) and (10, 12) touch along y 12.
        // Turned 90 degrees about its centre (11.5, 11), the first reaches
        // y 12.5, 0.5 px into the second.
        let bytes = [255u8; 20 * 20 * 4];
        let image = frame(20, 20, &bytes);
        let first = FlatArea::new(10, 10, 3, 2, Rgb8::BLACK);
        let second = FlatArea::new(10, 12, 3, 2, Rgb8::BLACK);
        let config = FlatConfig::default();
        assert!(analyse_flat(&image, &[first, second], &config).is_ok());
        assert_eq!(
            analyse_flat(&image, &[first.with_angle(90.0), second], &config),
            Err(FlatError::OverlappingAreas {
                first: 1,
                second: 2
            })
        );
        assert_eq!(
            analyse_flat(&image, &[second, first.with_angle(90.0)], &config),
            Err(FlatError::OverlappingAreas {
                first: 1,
                second: 2
            })
        );
    }

    #[test]
    fn an_angle_must_be_degrees_from_minus_180_to_180() {
        let bytes = [255u8; 20 * 20 * 4];
        let image = frame(20, 20, &bytes);
        let area = FlatArea::new(5, 5, 4, 4, Rgb8::BLACK);
        let config = FlatConfig::default();
        for angle in [-180.0, -30.0, 0.0, 30.0, 180.0] {
            assert!(
                analyse_flat(&image, &[area.with_angle(angle)], &config).is_ok(),
                "{angle}"
            );
        }
        for angle in [-180.5, 181.0, f64::INFINITY, f64::NAN] {
            let error = analyse_flat(&image, &[area, area.with_angle(angle)], &config)
                .expect_err("an invalid angle");
            assert!(
                matches!(error, FlatError::InvalidAngle { index: 2, angle: got } if got.to_bits() == angle.to_bits()),
                "{error:?}"
            );
        }
        assert_eq!(
            FlatError::InvalidAngle {
                index: 2,
                angle: 200.0
            }
            .to_string(),
            "area 2 has an angle of 200; use a number of degrees from -180 to 180"
        );
    }

    #[test]
    fn a_quarter_turned_area_takes_the_found_text_from_its_upright_copy() {
        // A 60 x 100 white image with two black bars, x 16 to 35 and y 37 to 40
        // and 49 to 52. The 31 x 20 box at (10, 40) turned 90 degrees covers
        // x 15 to 35 and y 34 to 65 (672 pixels). Its upright copy's pixel
        // (i, j) is image pixel (35 - j, 35 + i), so the bars are two glyphs
        // in copy columns 2 to 5 and 14 to 17, the copy's full height, which
        // the finder reads as the text.
        //
        // Image pixel (x, y) falls in copy column y - 34 and row 35 - x. Row 65
        // and column 15 fall just past the copy and take its last column and
        // row. So rows 36 to 39 and 48 to 51 are text (8 x 21 = 168), rows
        // within 2 of those are edges (168), and rows 42 to 45 and 54 to 65 are
        // background (16 x 21 = 336), all white: 21:1 against black.
        let bytes = two_bars();
        let image = frame(60, 100, &bytes);
        let area = FlatArea::new(10, 40, 31, 20, Rgb8::BLACK)
            .with_angle(90.0)
            .with_estimated_colour();
        let result = analyse_flat(&image, &[area], &FlatConfig::default()).expect("a result");
        let finding = &result.areas[0].finding;
        // An estimated colour is confirmed only when the finder read the text.
        assert_eq!(finding.status, Status::Pass);
        assert_eq!(finding.reason, None);
        assert_eq!(finding.text_pixel_count, 168);
        assert_eq!(finding.background_pixel_count, 336);
        assert!(
            approx_eq(finding.worst_ratio, 21.0),
            "{}",
            finding.worst_ratio
        );
        assert!(
            approx_eq(finding.median_ratio, 21.0),
            "{}",
            finding.median_ratio
        );
        // Row 65, beyond the copy's last column, is measured background.
        let row_65 = &result.classification_map[65 * 60 + 15..=65 * 60 + 35];
        assert_eq!(row_65, [CLASS_BACKGROUND; 21]);
    }

    #[test]
    fn white_text_on_777_background_fails() {
        // 4x4 of #777777 with the left half replaced by white text; every
        // remaining #777777 pixel is 4.48:1 against white.
        let mut pixels = vec![Rgba8::new(0x77, 0x77, 0x77, 255); 16];
        for y in 0..4 {
            for x in 0..2 {
                pixels[y * 4 + x] = Rgba8::new(255, 255, 255, 255);
            }
        }
        let bytes = buffer(4, 4, &pixels);
        let image = frame(4, 4, &bytes);
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        let finding = result.areas[0].finding;
        assert_eq!(finding.text_pixel_count, 8);
        assert_eq!(finding.background_pixel_count, 8);
        assert!(approx_eq(finding.failing_pct, 100.0));
        assert!((finding.worst_ratio - 4.48).abs() < 0.01);
        assert!(approx_eq(finding.failing_pct, 100.0));
        assert!(finding.failed);
        assert!(result.failed);
    }

    #[test]
    fn white_text_on_black_passes_at_21() {
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 16];
        for y in 0..4 {
            for x in 0..2 {
                pixels[y * 4 + x] = Rgba8::new(255, 255, 255, 255);
            }
        }
        let bytes = buffer(4, 4, &pixels);
        let image = frame(4, 4, &bytes);
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        assert!((result.areas[0].finding.worst_ratio - 21.0).abs() < 1e-9);
        assert!(!result.failed);
    }

    #[test]
    fn band_map_covers_the_whole_frame_and_marks_only_background() {
        // 4x2 frame; area covers only the right half.
        let mut pixels = vec![Rgba8::new(255, 255, 255, 255); 8];
        // text pixel at (2,0), black elsewhere in the area's left column.
        pixels[2] = Rgba8::new(0, 0, 0, 255);
        let bytes = buffer(4, 2, &pixels);
        let image = frame(4, 2, &bytes);
        let area = FlatArea::new(2, 0, 2, 2, Rgb8::new(0, 0, 0));
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        assert_eq!(result.band_map.len(), 8);
        // Outside the area stays non-text.
        assert_eq!(result.band_map[0], BAND_NON_TEXT);
        assert_eq!(result.band_map[1], BAND_NON_TEXT);
        assert_eq!(result.band_map[4], BAND_NON_TEXT);
        assert_eq!(result.band_map[5], BAND_NON_TEXT);
        // The text pixel itself stays non-text.
        assert_eq!(result.band_map[2], BAND_NON_TEXT);
        // Background pixels in the area are measured.
        assert_eq!(result.band_map[3], BAND_PASS);
        assert_eq!(result.band_map[6], BAND_PASS);
        assert_eq!(result.band_map[7], BAND_PASS);
    }

    #[test]
    fn classification_map_marks_text_edge_and_background() {
        // 5x1: text at x=0, a blended edge at x=1, background from x=2.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(128, 128, 128, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(5, 1, &pixels);
        let image = frame(5, 1, &bytes);
        let area = FlatArea::new(0, 0, 5, 1, Rgb8::WHITE);
        let result = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                edge_radius: 1,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");

        assert_eq!(result.classification_map.len(), 5);
        assert_eq!(result.classification_map[0], CLASS_TEXT);
        assert_eq!(result.classification_map[1], CLASS_EDGE);
        assert_eq!(result.classification_map[2], CLASS_BACKGROUND);
        assert_eq!(result.classification_map[3], CLASS_BACKGROUND);
        assert_eq!(result.classification_map[4], CLASS_BACKGROUND);
    }

    #[test]
    fn classification_map_marks_pixels_outside_areas_as_outside() {
        // 4x2 frame; the area covers only the right half. Each row has a white
        // text pixel at x=2 and a black background pixel at x=3.
        let pixels = [
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(4, 2, &pixels);
        let image = frame(4, 2, &bytes);
        let area = FlatArea::new(2, 0, 2, 2, Rgb8::WHITE);
        let result = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");

        assert_eq!(result.classification_map.len(), 8);
        for index in [0, 1, 4, 5] {
            assert_eq!(
                result.classification_map[index], CLASS_OUTSIDE,
                "index {index}"
            );
        }
        for index in [2, 6] {
            assert_eq!(
                result.classification_map[index], CLASS_TEXT,
                "index {index}"
            );
        }
        for index in [3, 7] {
            assert_eq!(
                result.classification_map[index], CLASS_BACKGROUND,
                "index {index}"
            );
        }
    }

    #[test]
    fn classification_map_agrees_with_the_band_map() {
        // 7x1: a white text pixel, then two black, two #777777 and two #999999
        // background pixels. Every measured background pixel has a non-zero
        // band; every text, edge and outside pixel has band 0.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0x77, 0x77, 0x77, 255),
            Rgba8::new(0x77, 0x77, 0x77, 255),
            Rgba8::new(0x99, 0x99, 0x99, 255),
            Rgba8::new(0x99, 0x99, 0x99, 255),
        ];
        let bytes = buffer(7, 1, &pixels);
        let image = frame(7, 1, &bytes);
        let area = FlatArea::new(0, 0, 7, 1, Rgb8::WHITE);
        let result = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                edge_radius: 0,
                text_tolerance: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");

        for (index, (&class, &band)) in result
            .classification_map
            .iter()
            .zip(result.band_map.iter())
            .enumerate()
        {
            assert_eq!(
                class == CLASS_BACKGROUND,
                band != BAND_NON_TEXT,
                "index {index}: class {class}, band {band}"
            );
        }
    }

    #[test]
    fn classification_map_handles_multiple_areas() {
        // 4x1: white text at x=0 over black, white text at x=2 over black.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(4, 1, &pixels);
        let image = frame(4, 1, &bytes);
        let areas = [
            FlatArea::new(0, 0, 2, 1, Rgb8::WHITE),
            FlatArea::new(2, 0, 2, 1, Rgb8::WHITE),
        ];
        let result = analyse_flat(
            &image,
            &areas,
            &FlatConfig {
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");

        assert_eq!(
            result.classification_map,
            vec![CLASS_TEXT, CLASS_BACKGROUND, CLASS_TEXT, CLASS_BACKGROUND]
        );
    }

    #[test]
    fn a_soft_edge_inside_the_radius_is_excluded() {
        // 5x1: text at x=0, a blended edge at x=1, background from x=2.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(128, 128, 128, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(5, 1, &pixels);
        let image = frame(5, 1, &bytes);
        let area = FlatArea::new(0, 0, 5, 1, Rgb8::WHITE);

        let with_radius = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                edge_radius: 1,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");
        assert_eq!(with_radius.areas[0].finding.text_pixel_count, 1);
        assert_eq!(with_radius.areas[0].finding.background_pixel_count, 3);

        let without_radius = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");
        assert_eq!(without_radius.areas[0].finding.background_pixel_count, 4);
    }

    #[test]
    fn text_tolerance_admits_nearby_colours() {
        // Actual text is #fefefe; with tolerance 2 it is text for #ffffff.
        let pixels = [
            Rgba8::new(0xfe, 0xfe, 0xfe, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(3, 1, &pixels);
        let image = frame(3, 1, &bytes);
        let area = FlatArea::new(0, 0, 3, 1, Rgb8::WHITE);

        let result = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                text_tolerance: 2,
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");
        assert_eq!(result.areas[0].finding.text_pixel_count, 1);

        let result = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                text_tolerance: 0,
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");
        let finding = result.areas[0].finding;
        assert_eq!(finding.text_pixel_count, 0);
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::NoTextPixels));
    }

    #[test]
    fn empty_area_is_an_error() {
        let pixels = [Rgba8::new(255, 255, 255, 255)];
        let bytes = buffer(1, 1, &pixels);
        let image = frame(1, 1, &bytes);
        let area = FlatArea::new(0, 0, 0, 1, Rgb8::WHITE);
        let error = analyse_flat(&image, &[area], &FlatConfig::default()).unwrap_err();
        assert_eq!(error, FlatError::EmptyArea { index: 1 });
    }

    #[test]
    fn out_of_bounds_area_is_an_error() {
        let pixels = vec![Rgba8::new(255, 255, 255, 255); 8];
        let bytes = buffer(4, 2, &pixels);
        let image = frame(4, 2, &bytes);
        let area = FlatArea::new(3, 0, 2, 1, Rgb8::WHITE);
        let error = analyse_flat(&image, &[area], &FlatConfig::default()).unwrap_err();
        assert!(matches!(
            error,
            FlatError::AreaOutOfBounds {
                index: 1,
                frame_width: 4,
                frame_height: 2,
                ..
            }
        ));
    }

    #[test]
    fn overlapping_areas_are_an_error() {
        let pixels = vec![Rgba8::new(255, 255, 255, 255); 16];
        let bytes = buffer(4, 4, &pixels);
        let image = frame(4, 4, &bytes);
        let areas = [
            FlatArea::new(0, 0, 2, 2, Rgb8::WHITE),
            FlatArea::new(1, 1, 2, 2, Rgb8::WHITE),
        ];
        let error = analyse_flat(&image, &areas, &FlatConfig::default()).unwrap_err();
        assert_eq!(
            error,
            FlatError::OverlappingAreas {
                first: 1,
                second: 2
            }
        );
    }

    #[test]
    fn areas_that_only_touch_do_not_overlap() {
        // 4x1: white text at x=0 over black, then white text at x=2 over black.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(4, 1, &pixels);
        let image = frame(4, 1, &bytes);
        let areas = [
            FlatArea::new(0, 0, 2, 1, Rgb8::WHITE),
            FlatArea::new(2, 0, 2, 1, Rgb8::WHITE),
        ];
        let result = analyse_flat(
            &image,
            &areas,
            &FlatConfig {
                edge_radius: 0,
                ..FlatConfig::default()
            },
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn no_background_pixels_is_an_error() {
        // Every pixel is text: after exclusion nothing is measured.
        let pixels = vec![Rgba8::new(255, 255, 255, 255); 4];
        let bytes = buffer(2, 2, &pixels);
        let image = frame(2, 2, &bytes);
        let area = FlatArea::new(0, 0, 2, 2, Rgb8::WHITE);
        let error = analyse_flat(&image, &[area], &FlatConfig::default()).unwrap_err();
        assert_eq!(error, FlatError::NoBackgroundPixels { index: 1 });
    }

    #[test]
    fn no_text_colour_in_area_is_unverified() {
        let pixels = vec![Rgba8::new(0, 0, 0, 255); 4];
        let bytes = buffer(2, 2, &pixels);
        let image = frame(2, 2, &bytes);
        let area = FlatArea::new(0, 0, 2, 2, Rgb8::WHITE);
        let result = analyse_flat(&image, &[area], &FlatConfig::default()).expect("analysis");
        let finding = result.areas[0].finding;
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::NoTextPixels));
        assert_eq!(finding.text_pixel_count, 0);
        assert_eq!(finding.background_pixel_count, 0);
        assert_eq!(finding.worst_ratio, 0.0);
        assert_eq!(finding.p05_ratio, 0.0);
        assert_eq!(finding.median_ratio, 0.0);
        assert_eq!(finding.failing_pct, 0.0);
        assert_eq!(finding.text_share, 0.0);
        assert_eq!(finding.reliability, Reliability::Ok);
        assert!(!finding.failed);
        assert_eq!(result.status, Status::Unverified);
        assert!(!result.failed);
        assert!(result.warnings.is_empty());
        assert_eq!(result.areas[0].bands, BandCounts::from_counts(0, 0, 0, 0));
        assert!(result.areas[0].regions.is_empty());
        assert_eq!(
            AreaReason::NoTextPixels.message(Rgb8::WHITE, 12),
            "No pixels in this area match the text colour #ffffff within tolerance 12. Check the colour, or raise the text tolerance."
        );
    }

    #[test]
    fn one_empty_and_one_valid_area_are_both_reported() {
        // 8x1: the left area has one white text pixel and three black
        // background pixels; the right area is all black, so it has no text.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(8, 1, &pixels);
        let image = frame(8, 1, &bytes);
        let areas = [
            FlatArea::new(0, 0, 4, 1, Rgb8::WHITE),
            FlatArea::new(4, 0, 4, 1, Rgb8::WHITE),
        ];
        let config = FlatConfig {
            text_tolerance: 0,
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &areas, &config).expect("analysis");
        assert_eq!(result.areas.len(), 2);

        let valid = result.areas[0].finding;
        assert_eq!(valid.status, Status::Pass);
        assert_eq!(valid.reason, None);
        assert_eq!(valid.text_pixel_count, 1);
        assert_eq!(valid.background_pixel_count, 3);
        assert!((valid.worst_ratio - 21.0).abs() < 1e-9);
        assert!((valid.p05_ratio - 21.0).abs() < 1e-9);
        assert!((valid.median_ratio - 21.0).abs() < 1e-9);
        assert!(valid.failing_pct.abs() < 1e-12);
        assert!(!valid.failed);

        let empty = result.areas[1].finding;
        assert_eq!(empty.status, Status::Unverified);
        assert_eq!(empty.reason, Some(AreaReason::NoTextPixels));
        assert_eq!(empty.text_pixel_count, 0);
        assert_eq!(empty.background_pixel_count, 0);
        assert_eq!(empty.worst_ratio, 0.0);
        assert_eq!(empty.median_ratio, 0.0);
        assert!(!empty.failed);

        assert_eq!(result.status, Status::Unverified);
        assert!(!result.failed);
        assert!(result.warnings.is_empty());
    }

    /// 4x1: one text pixel and three background pixels, measured exactly.
    fn outlined_result(text: Rgb8, background: Rgb8) -> FlatResult {
        let background = Rgba8::opaque(background);
        let pixels = [Rgba8::opaque(text), background, background, background];
        let bytes = buffer(4, 1, &pixels);
        let config = FlatConfig {
            text_tolerance: 0,
            edge_radius: 0,
            ..FlatConfig::default()
        };
        let area = FlatArea::new(0, 0, 4, 1, text).with_outline();
        analyse_flat(&frame(4, 1, &bytes), &[area], &config).expect("analysis")
    }

    #[test]
    fn outlined_text_too_small_to_judge_never_passes() {
        // White on black is exactly 21:1, the best possible contrast.
        let result = outlined_result(Rgb8::WHITE, Rgb8::BLACK);
        let finding = result.areas[0].finding;
        assert!(approx_eq(finding.median_ratio, 21.0));
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::OutlinedFillPasses));
        assert!(!finding.failed);
        assert_eq!(result.status, Status::Unverified);
        assert!(!result.failed);
    }

    #[test]
    fn outlined_text_never_fails_but_says_the_fill_would() {
        // White on white would match as text, so use #eeeeee on white. Its
        // contrast is about 1.16:1, so every background pixel fails 4.5:1.
        let result = outlined_result(Rgb8::new(0xee, 0xee, 0xee), Rgb8::WHITE);
        let finding = result.areas[0].finding;
        assert!(approx_eq(finding.failing_pct, 100.0));
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::OutlinedFillFails));
        assert!(!finding.failed);
        assert_eq!(result.status, Status::Unverified);
        assert!(!result.failed);
    }

    #[test]
    fn outlined_reasons_have_messages() {
        assert_eq!(
            AreaReason::OutlinedFillFails.message(Rgb8::WHITE, 12),
            "On its own, the text colour #ffffff does not have enough contrast with what is around it. The outline, shadow or glow may make the text easier to read, but this tool cannot confirm WCAG colour contrast for text with these effects. Use your own judgement."
        );
        assert_eq!(
            AreaReason::OutlinedFillPasses.message(Rgb8::WHITE, 12),
            "On its own, the text colour #ffffff has enough contrast with what is around it. The outline, shadow or glow changes how the text looks, so this tool cannot confirm WCAG colour contrast for text with these effects. Use your own judgement."
        );
    }

    #[test]
    fn all_empty_areas_are_unverified() {
        let pixels = vec![Rgba8::new(0, 0, 0, 255); 8];
        let bytes = buffer(8, 1, &pixels);
        let image = frame(8, 1, &bytes);
        let areas = [
            FlatArea::new(0, 0, 4, 1, Rgb8::WHITE),
            FlatArea::new(4, 0, 4, 1, Rgb8::WHITE),
        ];
        let config = FlatConfig {
            text_tolerance: 0,
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &areas, &config).expect("analysis");
        assert_eq!(result.areas.len(), 2);
        for area in &result.areas {
            assert_eq!(area.finding.status, Status::Unverified);
            assert_eq!(area.finding.reason, Some(AreaReason::NoTextPixels));
            assert_eq!(area.finding.background_pixel_count, 0);
            assert!(!area.finding.failed);
        }
        assert_eq!(result.status, Status::Unverified);
        assert!(!result.failed);
    }

    #[test]
    fn two_empty_areas_do_not_hide_the_valid_area() {
        // 12x1: the first area has text and background; the other two are all
        // black and have no text.
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 12];
        pixels[0] = Rgba8::new(255, 255, 255, 255);
        let bytes = buffer(12, 1, &pixels);
        let image = frame(12, 1, &bytes);
        let areas = [
            FlatArea::new(0, 0, 4, 1, Rgb8::WHITE),
            FlatArea::new(4, 0, 4, 1, Rgb8::WHITE),
            FlatArea::new(8, 0, 4, 1, Rgb8::WHITE),
        ];
        let config = FlatConfig {
            text_tolerance: 0,
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &areas, &config).expect("analysis");
        assert_eq!(result.areas.len(), 3);
        assert_eq!(result.areas[0].finding.status, Status::Pass);
        assert_eq!(result.areas[0].finding.background_pixel_count, 3);
        assert_eq!(result.areas[1].finding.status, Status::Unverified);
        assert_eq!(result.areas[2].finding.status, Status::Unverified);
        assert_eq!(result.status, Status::Unverified);
        assert!(!result.failed);
    }

    #[test]
    fn area_order_does_not_change_the_results() {
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 8];
        pixels[0] = Rgba8::new(255, 255, 255, 255);
        let bytes = buffer(8, 1, &pixels);
        let image = frame(8, 1, &bytes);
        let valid = FlatArea::new(0, 0, 4, 1, Rgb8::WHITE);
        let empty = FlatArea::new(4, 0, 4, 1, Rgb8::WHITE);
        let config = FlatConfig {
            text_tolerance: 0,
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let forward = analyse_flat(&image, &[valid, empty], &config).expect("analysis");
        let reverse = analyse_flat(&image, &[empty, valid], &config).expect("analysis");

        assert_eq!(forward.status, reverse.status);
        assert_eq!(forward.failed, reverse.failed);
        assert_eq!(forward.areas.len(), reverse.areas.len());

        // Match by box, not by position.
        for area in [valid, empty] {
            let forward_area = forward
                .areas
                .iter()
                .find(|result| result.finding.area == area)
                .expect("area in forward report");
            let reverse_area = reverse
                .areas
                .iter()
                .find(|result| result.finding.area == area)
                .expect("area in reverse report");
            assert_eq!(forward_area.finding.status, reverse_area.finding.status);
            assert_eq!(forward_area.finding.reason, reverse_area.finding.reason);
            assert_eq!(
                forward_area.finding.background_pixel_count,
                reverse_area.finding.background_pixel_count
            );
            assert_eq!(
                forward_area.finding.median_ratio,
                reverse_area.finding.median_ratio
            );
        }
    }

    #[test]
    fn a_pixel_at_exactly_the_tolerance_is_text() {
        // 3x1: white text, a pixel exactly 12 away on the blue channel, and
        // black. At tolerance 12 the near pixel is text; at 11 it is not.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(255, 255, 243, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(3, 1, &pixels);
        let image = frame(3, 1, &bytes);
        let area = FlatArea::new(0, 0, 3, 1, Rgb8::WHITE);

        let at_tolerance = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                text_tolerance: 12,
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");
        assert_eq!(at_tolerance.areas[0].finding.text_pixel_count, 2);
        assert_eq!(at_tolerance.areas[0].finding.background_pixel_count, 1);

        let below_tolerance = analyse_flat(
            &image,
            &[area],
            &FlatConfig {
                text_tolerance: 11,
                edge_radius: 0,
                ..FlatConfig::default()
            },
        )
        .expect("analysis");
        assert_eq!(below_tolerance.areas[0].finding.text_pixel_count, 1);
        assert_eq!(below_tolerance.areas[0].finding.background_pixel_count, 2);
    }

    #[test]
    fn areas_are_independent() {
        // 4x1: white text at x=0 over #777 (fails), white text at x=3 over
        // black (passes), with the two areas adjacent.
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0x77, 0x77, 0x77, 255),
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
        ];
        let bytes = buffer(4, 1, &pixels);
        let image = frame(4, 1, &bytes);
        let areas = [
            FlatArea::new(0, 0, 2, 1, Rgb8::WHITE),
            FlatArea::new(2, 0, 2, 1, Rgb8::WHITE),
        ];
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };
        let result = analyse_flat(&image, &areas, &config).expect("analysis");
        assert!(result.areas[0].finding.failed);
        assert!(!result.areas[1].finding.failed);
        assert!(result.failed);
    }

    #[test]
    fn colour_is_formatted_as_hex() {
        assert_eq!(hex_colour(Rgb8::WHITE), "#ffffff");
        assert_eq!(hex_colour(Rgb8::new(0x12, 0xab, 0x00)), "#12ab00");
    }

    #[test]
    fn large_text_config_uses_the_three_to_one_threshold() {
        let config = FlatConfig::large_text();
        assert!((config.threshold - 3.0).abs() < 1e-12);
        assert!((config.max_failing_pct - 5.0).abs() < 1e-12);
        assert_eq!(config.region_gap, 12);
        assert_eq!(config.text_tolerance, DEFAULT_TEXT_TOLERANCE);
        assert_eq!(config.edge_radius, 2);
        assert!((config.max_text_share - DEFAULT_MAX_TEXT_SHARE).abs() < 1e-12);
    }

    #[test]
    fn band_counts_cover_all_three_bands() {
        // 7x1: a white text pixel, then two black, two #777777 and two #999999
        // background pixels. Against white: black is 21:1 (pass), #777777 is
        // 4.48:1 (fail) and #999999 is 2.85:1 (severe).
        let pixels = [
            Rgba8::new(255, 255, 255, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0, 0, 0, 255),
            Rgba8::new(0x77, 0x77, 0x77, 255),
            Rgba8::new(0x77, 0x77, 0x77, 255),
            Rgba8::new(0x99, 0x99, 0x99, 255),
            Rgba8::new(0x99, 0x99, 0x99, 255),
        ];
        let bytes = buffer(7, 1, &pixels);
        let image = frame(7, 1, &bytes);
        let area = FlatArea::new(0, 0, 7, 1, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            text_tolerance: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        let finding = result.areas[0].finding;
        assert_eq!(finding.text_pixel_count, 1);
        assert_eq!(finding.background_pixel_count, 6);
        assert!((finding.failing_pct - 400.0 / 6.0).abs() < 1e-12);
        assert!(finding.failed);

        let bands = result.areas[0].bands;
        assert_eq!(bands.pass.pixels, 2);
        assert_eq!(bands.fail.pixels, 2);
        assert_eq!(bands.severe.pixels, 2);
        assert!((bands.pass.percent - 100.0 / 3.0).abs() < 1e-12);
        assert!((bands.fail.percent - 100.0 / 3.0).abs() < 1e-12);
        assert!((bands.severe.percent - 100.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn failing_pct_exactly_at_the_limit_passes() {
        // 21x1: one white text pixel, one failing #777777 background pixel and
        // 19 black background pixels. 1/20 = 5%, which is not more than 5%.
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 21];
        pixels[0] = Rgba8::new(255, 255, 255, 255);
        pixels[1] = Rgba8::new(0x77, 0x77, 0x77, 255);
        let bytes = buffer(21, 1, &pixels);
        let image = frame(21, 1, &bytes);
        let area = FlatArea::new(0, 0, 21, 1, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            text_tolerance: 0,
            max_failing_pct: 5.0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        let finding = result.areas[0].finding;
        assert!((finding.failing_pct - 5.0).abs() < 1e-12);
        assert!(!finding.failed);
        assert!(!result.failed);
    }

    #[test]
    fn area_fitting_exactly_to_the_edge_is_valid() {
        // 5x5 with a white pixel at (2,2) and black elsewhere. The area
        // (2,2) 3x3 ends exactly at the right and bottom edges. Using x*w or
        // y*h instead of x+w or y+h would put it out of bounds.
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 25];
        pixels[2 * 5 + 2] = Rgba8::new(255, 255, 255, 255);
        let bytes = buffer(5, 5, &pixels);
        let image = frame(5, 5, &bytes);
        let area = FlatArea::new(2, 2, 3, 3, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("area fits exactly");
        assert_eq!(result.areas[0].finding.text_pixel_count, 1);
        assert_eq!(result.areas[0].finding.background_pixel_count, 8);
    }

    #[test]
    fn touching_areas_do_not_overlap_in_any_direction() {
        // Pairs that share an edge but no pixel. Each pair catches a different
        // off-by-one or arithmetic error in the overlap test.
        let pairs = [
            // b touches a's left edge.
            (
                FlatArea::new(2, 0, 3, 4, Rgb8::WHITE),
                FlatArea::new(0, 0, 2, 4, Rgb8::WHITE),
            ),
            // b touches a's right edge.
            (
                FlatArea::new(2, 0, 3, 4, Rgb8::WHITE),
                FlatArea::new(5, 0, 2, 4, Rgb8::WHITE),
            ),
            // b touches a's top edge.
            (
                FlatArea::new(0, 2, 4, 3, Rgb8::WHITE),
                FlatArea::new(0, 0, 4, 2, Rgb8::WHITE),
            ),
            // b touches a's bottom edge.
            (
                FlatArea::new(0, 0, 4, 2, Rgb8::WHITE),
                FlatArea::new(0, 2, 4, 3, Rgb8::WHITE),
            ),
            // b sits above a with a non-zero offset: a.y == b.y + b.height.
            // This separates y + height from y * height when y > 1.
            (
                FlatArea::new(0, 5, 4, 2, Rgb8::WHITE),
                FlatArea::new(0, 2, 4, 3, Rgb8::WHITE),
            ),
        ];
        for (a, b) in pairs {
            assert!(!areas_overlap(&a, &b), "{a:?} and {b:?} only touch");
            assert!(!areas_overlap(&b, &a), "{b:?} and {a:?} only touch");
        }
        let a = FlatArea::new(2, 2, 3, 3, Rgb8::WHITE);
        let b = FlatArea::new(4, 4, 2, 2, Rgb8::WHITE);
        assert!(areas_overlap(&a, &b));
        assert!(areas_overlap(&b, &a));
    }

    #[test]
    fn every_channel_must_be_within_tolerance() {
        // Both pixels are close to white on two channels but far on the third,
        // so at tolerance 10 neither is text.
        let first = Rgba8::new(255, 200, 255, 255);
        let second = Rgba8::new(255, 255, 200, 255);
        let pixels = [first, second, Rgba8::new(0, 0, 0, 255)];
        let bytes = buffer(3, 1, &pixels);
        let image = frame(3, 1, &bytes);
        let area = FlatArea::new(0, 0, 3, 1, Rgb8::WHITE);
        let config = FlatConfig {
            text_tolerance: 10,
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        let finding = result.areas[0].finding;
        assert_eq!(finding.text_pixel_count, 0);
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::NoTextPixels));
    }

    #[test]
    fn edge_marks_only_non_text_pixels_inside_the_area() {
        // 5x3 all white with a text pixel in the centre of the area.
        let mut pixels = vec![Rgba8::new(255, 255, 255, 255); 15];
        pixels[7] = Rgba8::new(0, 0, 0, 255);
        let bytes = buffer(5, 3, &pixels);
        let image = frame(5, 3, &bytes);
        let area = FlatArea::new(0, 0, 5, 3, Rgb8::new(0, 0, 0));
        let masks = masks(&image, &area, 0, 1);
        // The text pixel at (2,1) is index 7.
        assert!(masks.text[7]);
        assert!(!masks.edge[7]);
        // Its 8 neighbours are edges; all other pixels are background.
        let neighbours = [1, 2, 3, 6, 8, 11, 12, 13];
        for index in neighbours {
            assert!(masks.edge[index], "index {index}");
        }
        assert!(!masks.edge[0] && !masks.edge[4] && !masks.edge[10] && !masks.edge[14]);
    }

    #[test]
    fn reliability_labels_are_stable() {
        assert_eq!(Reliability::Ok.label(), "ok");
        assert_eq!(Reliability::Low.label(), "low");
    }

    #[test]
    fn status_labels_are_stable() {
        assert_eq!(Status::Pass.label(), "pass");
        assert_eq!(Status::Fail.label(), "fail");
        assert_eq!(Status::Unverified.label(), "unverified");
    }

    #[test]
    fn warning_omits_the_text_share_reason_at_the_limit() {
        // share == max_share, so the text-share reason must not appear; the
        // background is near white, so the proximity reason must appear.
        let warning =
            low_reliability_warning(1, 0.40, 0.40, Rgb8::new(0xe8, 0xe8, 0xe8), Rgb8::WHITE);
        assert!(!warning.contains("text share"), "{warning}");
        assert!(warning.contains("within 32"), "{warning}");
    }

    #[test]
    fn the_dominant_background_colour_is_counted() {
        // 4x4: one white text pixel, twelve #E8E8E8 background pixels and
        // three black background pixels. #E8E8E8 is dominant, so the area is
        // low reliability. If the counts were all zero, the tie-break would
        // pick black (the smaller key) and the area would look reliable.
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 16];
        for pixel in pixels.iter_mut().take(13).skip(1) {
            *pixel = Rgba8::new(0xe8, 0xe8, 0xe8, 255);
        }
        pixels[0] = Rgba8::new(255, 255, 255, 255);
        let bytes = buffer(4, 4, &pixels);
        let image = frame(4, 4, &bytes);
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        assert_eq!(result.areas[0].finding.reliability, Reliability::Low);
    }

    #[test]
    fn text_share_is_text_pixels_over_box_pixels() {
        assert!((text_share(0, 100) - 0.0).abs() < 1e-12);
        assert!((text_share(25, 100) - 0.25).abs() < 1e-12);
        assert!((text_share(100, 100) - 1.0).abs() < 1e-12);
        assert!((text_share(5, 0) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn reliability_is_low_when_text_share_exceeds_the_limit() {
        let background = Rgb8::new(0, 0, 0);
        let text = Rgb8::WHITE;
        assert_eq!(reliability(0.40, background, text, 0.40), Reliability::Ok);
        assert_eq!(reliability(0.41, background, text, 0.40), Reliability::Low);
    }

    #[test]
    fn reliability_is_low_when_the_background_is_near_the_text_colour() {
        // #E8E8E8 is 23 away from white, inside NEAR_TEXT_TOLERANCE (32).
        let near = Rgb8::new(0xe8, 0xe8, 0xe8);
        assert_eq!(reliability(0.10, near, Rgb8::WHITE, 0.40), Reliability::Low);
        // #808080 is 127 away, outside the reference tolerance.
        let far = Rgb8::new(0x80, 0x80, 0x80);
        assert_eq!(reliability(0.10, far, Rgb8::WHITE, 0.40), Reliability::Ok);
    }

    #[test]
    fn status_table_covers_pass_fail_and_reliability() {
        assert_eq!(area_status(false, Reliability::Ok), Status::Pass);
        assert_eq!(area_status(false, Reliability::Low), Status::Unverified);
        assert_eq!(area_status(true, Reliability::Ok), Status::Fail);
        assert_eq!(area_status(true, Reliability::Low), Status::Fail);
    }

    #[test]
    fn overall_status_prioritises_fail_then_unverified() {
        assert_eq!(overall_status(std::iter::empty::<Status>()), Status::Pass);
        assert_eq!(overall_status([Status::Pass, Status::Pass]), Status::Pass);
        assert_eq!(
            overall_status([Status::Pass, Status::Unverified]),
            Status::Unverified
        );
        assert_eq!(
            overall_status([Status::Unverified, Status::Fail]),
            Status::Fail
        );
        assert_eq!(
            overall_status([Status::Fail, Status::Unverified]),
            Status::Fail
        );
    }

    #[test]
    fn high_text_share_marks_a_passing_area_unverified() {
        // 4x4: 8 white text pixels on black. The measured background passes at
        // 21:1, but half the box matches the text colour, so the separation is
        // unreliable and the area is unverified.
        let mut pixels = vec![Rgba8::new(0, 0, 0, 255); 16];
        for y in 0..4 {
            for x in 0..2 {
                pixels[y * 4 + x] = Rgba8::new(255, 255, 255, 255);
            }
        }
        let bytes = buffer(4, 4, &pixels);
        let image = frame(4, 4, &bytes);
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        let finding = result.areas[0].finding;
        assert!(!finding.failed);
        assert!((finding.text_share - 0.5).abs() < 1e-12);
        assert_eq!(finding.reliability, Reliability::Low);
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(result.status, Status::Unverified);
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0].contains("area 1"));
        assert!(result.warnings[0].contains("text share"));
    }

    #[test]
    fn a_background_near_the_text_colour_is_low_reliability() {
        // 4x4: one white text pixel, the rest #E8E8E8. The background is
        // measured (23 away from white, outside the default tolerance 12) and
        // fails, so the area stays fail; reliability is low because the
        // measured background is within the reference tolerance.
        let mut pixels = vec![Rgba8::new(0xe8, 0xe8, 0xe8, 255); 16];
        pixels[0] = Rgba8::new(255, 255, 255, 255);
        let bytes = buffer(4, 4, &pixels);
        let image = frame(4, 4, &bytes);
        let area = FlatArea::new(0, 0, 4, 4, Rgb8::WHITE);
        let config = FlatConfig {
            edge_radius: 0,
            ..FlatConfig::default()
        };

        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        let finding = result.areas[0].finding;
        assert!(finding.failed);
        assert_eq!(finding.reliability, Reliability::Low);
        assert_eq!(finding.status, Status::Fail);
        assert_eq!(result.status, Status::Fail);
        assert!(result.warnings[0].contains("within 32"));
    }

    proptest! {
        #[test]
        fn text_share_is_between_zero_and_one(
            box_pixels in 1u64..10_000,
            fraction in 0.0f64..=1.0,
        ) {
            let text_pixels = (fraction * box_pixels as f64) as usize;
            let share = text_share(text_pixels, box_pixels);
            prop_assert!((0.0..=1.0).contains(&share));
        }

        #[test]
        fn a_failing_area_is_always_fail(
            reliability in prop::sample::select(vec![Reliability::Ok, Reliability::Low]),
        ) {
            prop_assert_eq!(area_status(true, reliability), Status::Fail);
        }

        #[test]
        fn every_area_pixel_is_text_edge_or_background(
            width in 1u32..8,
            height in 1u32..8,
            tolerance in 0u8..=64,
            edge_radius in 0u32..6,
            pixels in prop::collection::vec(
                (any::<u8>(), any::<u8>(), any::<u8>()),
                1..64,
            ),
        ) {
            let count = (width * height) as usize;
            let pixels: Vec<Rgba8> = pixels
                .into_iter()
                .cycle()
                .take(count)
                .map(|(r, g, b)| Rgba8::new(r, g, b, 255))
                .collect();
            let bytes = buffer(width, height, &pixels);
            let image = frame(width, height, &bytes);
            let area = FlatArea::new(0, 0, width, height, Rgb8::new(10, 20, 30));
            let masks = masks(&image, &area, tolerance, edge_radius);

            for index in 0..count {
                let is_text = masks.text[index];
                let is_edge = masks.edge[index];
                prop_assert!(!(is_text && is_edge), "pixel {index} is both text and edge");
            }

            let measured = masks
                .text
                .iter()
                .zip(masks.edge.iter())
                .filter(|(text, edge)| !**text && !**edge)
                .count();
            if measured > 0 && masks.text.iter().any(|&text| text) {
                let result = analyse_flat(
                    &image,
                    &[area],
                    &FlatConfig {
                        text_tolerance: tolerance,
                        edge_radius,
                        ..FlatConfig::default()
                    },
                ).expect("analysis");
                let finding = result.areas[0].finding;
                if finding.text_pixel_count == masks.text.iter().filter(|&&text| text).count() {
                    prop_assert_eq!(finding.background_pixel_count, measured);
                } else {
                    // Following a gradual change only ever takes background away.
                    prop_assert!(finding.background_pixel_count < measured);
                }
            }
        }

        #[test]
        fn every_area_gets_one_report_entry(
            area_count in 1usize..8,
            text in prop::array::uniform3(any::<u8>()),
            empty_flags in prop::collection::vec(any::<bool>(), 1..8),
        ) {
            prop_assume!(text != [0, 0, 0]);
            let width = (area_count * 2) as u32;
            let mut pixels = Vec::with_capacity(width as usize);
            let mut areas = Vec::with_capacity(area_count);
            for index in 0..area_count {
                let empty = empty_flags[index % empty_flags.len()];
                let first = if empty { [0, 0, 0] } else { text };
                pixels.push(Rgba8::new(first[0], first[1], first[2], 255));
                pixels.push(Rgba8::new(0, 0, 0, 255));
                areas.push(FlatArea::new(
                    (index * 2) as u32,
                    0,
                    2,
                    1,
                    Rgb8::new(text[0], text[1], text[2]),
                ));
            }
            let bytes = buffer(width, 1, &pixels);
            let image = frame(width, 1, &bytes);
            let config = FlatConfig {
                text_tolerance: 0,
                edge_radius: 0,
                ..FlatConfig::default()
            };

            let result = analyse_flat(&image, &areas, &config)
                .expect("each area has a background pixel");
            prop_assert_eq!(result.areas.len(), areas.len());
            for (area, area_result) in areas.iter().zip(&result.areas) {
                prop_assert_eq!(area_result.finding.area, *area);
            }
        }

        #[test]
        fn regions_only_contain_background_pixels_of_their_area(
            width in 2u32..10,
            height in 2u32..10,
            pixels in prop::collection::vec(
                (any::<u8>(), any::<u8>(), any::<u8>()),
                1..100,
            ),
        ) {
            let count = (width * height) as usize;
            let pixels: Vec<Rgba8> = pixels
                .into_iter()
                .cycle()
                .take(count)
                .map(|(r, g, b)| Rgba8::new(r, g, b, 255))
                .collect();
            // Force at least one white text pixel so the area is analysable.
            let mut pixels = pixels;
            pixels[0] = Rgba8::new(255, 255, 255, 255);
            let bytes = buffer(width, height, &pixels);
            let image = frame(width, height, &bytes);
            let area = FlatArea::new(0, 0, width, height, Rgb8::WHITE);
            let config = FlatConfig {
                edge_radius: 0,
                text_tolerance: 0,
                region_gap: 1,
                ..FlatConfig::default()
            };
            let Ok(result) = analyse_flat(&image, &[area], &config) else {
                return Ok(());
            };
            let masks = masks(&image, &area, config.text_tolerance, config.edge_radius);

            for region in &result.areas[0].regions {
                for y in region.y..region.y + region.height {
                    for x in region.x..region.x + region.width {
                        let in_area = x < area.x + area.width && y < area.y + area.height;
                        prop_assert!(in_area, "region pixel ({x}, {y}) is outside its area");
                        let local = (y as usize) * width as usize + x as usize;
                        let band = result.band_map[y as usize * width as usize + x as usize];
                        // Every failing pixel inside a region's bounding box is
                        // a measured background pixel of this area: never text
                        // and never an excluded edge.
                        if band != 0 {
                            prop_assert!(!masks.text[local], "region contains text pixel ({x}, {y})");
                            prop_assert!(!masks.edge[local], "region contains edge pixel ({x}, {y})");
                        }
                    }
                }
            }
        }
    }

    // Text found from the image. The letters are 8 thick, on a 140x60 picture.

    const LETTERS: (u32, u32) = (140, 60);

    fn picture(ink: impl Fn(usize, usize) -> u8, background: u8) -> Vec<u8> {
        draw(|x, y| if lift(x, y) { ink(x, y) } else { background })
    }

    fn draw(grey: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        (0..LETTERS.1 as usize)
            .flat_map(|y| (0..LETTERS.0 as usize).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let v = grey(x, y);
                [v, v, v, 255]
            })
            .collect()
    }

    fn given(v: u8) -> FlatArea {
        FlatArea::new(4, 4, 132, 52, Rgb8::new(v, v, v))
    }

    fn check(bytes: &[u8], area: FlatArea) -> FlatAreaFinding {
        let image = frame(LETTERS.0, LETTERS.1, bytes);
        let config = FlatConfig::default();
        let result = analyse_flat(&image, &[area], &config).expect("analysis");
        result.areas[0].finding
    }

    fn outcome(bytes: &[u8], area: FlatArea) -> (Status, Option<AreaReason>) {
        let finding = check(bytes, area);
        assert_eq!(finding.failed, finding.status == Status::Fail);
        (finding.status, finding.reason)
    }

    #[test]
    fn gradient_text_is_compared_with_the_background_only() {
        // From 255 at the top to 177 at the bottom, on black: 21 down to 9.79:1.
        // Compared with itself it would be close to 1:1. Near the bottom the
        // text colour is read up to 5 rows up, so at most 187, which is 10.94:1.
        let bytes = picture(|_, y| (255 - 2 * (y - 10)) as u8, 0);
        for area in [given(255), given(177), given(215).with_estimated_colour()] {
            let finding = check(&bytes, area);
            assert_eq!(finding.status, Status::Pass, "{area:?}");
            assert_eq!(finding.reason, None);
            let worst = finding.worst_ratio;
            assert!((9.79..=10.94).contains(&worst), "{worst}");
            let colours = finding.text_colours.expect("a gradient");
            assert_eq!(colours.change, ColourChange::TopToBottom);
            assert!(colours.from.r >= 245 && colours.to.r <= 187, "{colours:?}");
        }
    }

    #[test]
    fn a_gradient_that_is_too_dark_at_one_end_fails() {
        // From 240, 12.9:1 on 40, to 123, 3.48:1.
        let bytes = picture(|_, y| (240 - 3 * (y - 10)) as u8, 40);
        for area in [given(240), given(180).with_estimated_colour()] {
            let finding = check(&bytes, area);
            assert_eq!(finding.status, Status::Fail, "{area:?}");
            assert!(finding.failed);
            assert!((3.48..4.5).contains(&finding.worst_ratio));
            assert!(finding.median_ratio > 4.5);
        }
    }

    #[test]
    fn solid_text_is_measured_the_same_whoever_gives_the_colour() {
        // #fafafa on black is 20.12:1.
        let bytes = picture(|_, _| 250, 0);
        for area in [given(250), given(250).with_estimated_colour()] {
            let finding = check(&bytes, area);
            assert_eq!(finding.status, Status::Pass);
            assert!((finding.worst_ratio - 20.119).abs() < 0.001);
            assert_eq!(finding.text_colours, None);
            // L is 8 x 40 + 18 x 8, I is 8 x 40, F is L's stroke and two bars
            // of 18 x 8, T is 30 x 8 and a stroke of 8 x 32.
            assert_eq!(finding.text_pixel_count, 464 + 320 + 608 + 496);
        }
        // #808080 on white is 3.95:1.
        let bytes = picture(|_, _| 128, 255);
        for area in [given(128), given(128).with_estimated_colour()] {
            assert_eq!(outcome(&bytes, area), (Status::Fail, None));
        }
    }

    #[test]
    fn a_close_pass_is_only_confirmed_for_a_given_colour() {
        // #757575 on white is 4.61:1 and #6e6e6e is 5.10:1. The limit for an
        // estimate is 1.1 x 4.5 = 4.95:1.
        let close = picture(|_, _| 0x75, 255);
        assert_eq!(outcome(&close, given(0x75)), (Status::Pass, None));
        assert_eq!(
            outcome(&close, given(0x75).with_estimated_colour()),
            (Status::Unverified, Some(AreaReason::TooCloseToCall))
        );
        let clear = picture(|_, _| 0x6e, 255);
        assert_eq!(
            outcome(&clear, given(0x6e).with_estimated_colour()),
            (Status::Pass, None)
        );
    }

    #[test]
    fn a_steep_gradient_is_never_confirmed() {
        // Four levels a row, 96 to 252.
        let bytes = picture(|_, y| (96 + 4 * (y - 10)) as u8, 0);
        for area in [given(176), given(176).with_estimated_colour()] {
            let finding = check(&bytes, area);
            assert_eq!(finding.status, Status::Unverified, "{area:?}");
            assert_eq!(finding.reason, Some(AreaReason::SteepGradient));
            assert!(!finding.failed);
            assert!(finding.text_colours.is_some());
        }
    }

    /// The block letters, with a 30x40 patch of `patch` from x = 98 over the last one.
    fn hidden_letter(ink: u8, patch: u8, background: u8) -> Vec<u8> {
        draw(move |x, y| {
            if (98..128).contains(&x) && (10..50).contains(&y) {
                patch
            } else if lift(x, y) {
                ink
            } else {
                background
            }
        })
    }

    /// Two lines of the letters, 50 rows apart, on black.
    fn two_lines(upper: u8, lower: u8, area: FlatArea) -> FlatAreaFinding {
        let (width, height) = (LETTERS.0, 110);
        let bytes: Vec<u8> = (0..height as usize)
            .flat_map(|y| (0..width as usize).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let v = if lift(x, y) {
                    upper
                } else if y >= 50 && lift(x, y - 50) {
                    lower
                } else {
                    0
                };
                [v, v, v, 255]
            })
            .collect();
        let image = frame(width, height, &bytes);
        let area = FlatArea {
            height: 102,
            ..area
        };
        let result = analyse_flat(&image, &[area], &FlatConfig::default()).expect("analysis");
        result.areas[0].finding
    }

    #[test]
    fn two_lines_in_different_colours_are_never_confirmed() {
        // On black, #5a5a5a is 3.0:1 and would fail, and #a0a0a0 is 8.0:1 and
        // would pass. #fafafa is 20.1:1.
        for (lower, worst) in [(0x5a, 3.0), (0xa0, 8.0)] {
            let strong = given(250);
            let faint = given(lower);
            for area in [strong, faint, strong.with_estimated_colour()] {
                let finding = two_lines(250, lower, area);
                assert_eq!(finding.status, Status::Unverified);
                assert_eq!(finding.reason, Some(AreaReason::OtherTextInArea));
                assert!(!finding.failed);
                // Both lines are still measured.
                assert!((finding.worst_ratio - worst).abs() < 0.1);
                assert_eq!(finding.failing_pct > 5.0, worst < 4.5);
            }
        }
    }

    #[test]
    fn two_lines_in_one_colour_are_confirmed() {
        for area in [given(250), given(250).with_estimated_colour()] {
            let finding = two_lines(250, 250, area);
            assert_eq!((finding.status, finding.reason), (Status::Pass, None));
            // #5a5a5a on black is 3.0:1.
            let area = FlatArea {
                colour: Rgb8::new(0x5a, 0x5a, 0x5a),
                ..area
            };
            let finding = two_lines(0x5a, 0x5a, area);
            assert_eq!((finding.status, finding.reason), (Status::Fail, None));
        }
    }

    #[test]
    fn two_lines_do_not_change_another_reason() {
        let outlined = two_lines(250, 0x5a, given(250).with_outline());
        assert_eq!(outlined.reason, Some(AreaReason::OutlinedFillFails));
        // The luminance of #757575 is 0.178, so it is 4.56:1 on black: within a
        // tenth of the limit for an estimate.
        let close = two_lines(250, 0x75, given(250).with_estimated_colour());
        assert_eq!(close.reason, Some(AreaReason::TooCloseToCall));
    }

    #[test]
    fn letters_hidden_by_their_own_colour_do_not_pass() {
        let passes = picture(|_, _| 250, 0);
        assert_eq!(outcome(&passes, given(250)), (Status::Pass, None));
        // The patch is 5 levels off, so it counts as the text's colour.
        let hidden = hidden_letter(250, 245, 0);
        let finding = check(&hidden, given(250));
        assert_eq!(finding.status, Status::Unverified);
        assert_eq!(finding.reason, Some(AreaReason::LettersMayBeHidden));
        assert!(!finding.failed);
        // The rest is still measured: 250 on black is 20.12:1.
        assert!((finding.worst_ratio - 20.12).abs() < 0.01);
    }

    /// One line of script on `background`: a pen `pen` wide goes up and down 7
    /// times, 120 high, so that all of the text is one shape. `bar` wide from the
    /// third stroke is something of `behind`, 100 high.
    fn script_line(
        (pen, pitch): (usize, usize),
        (ink, behind, background): (u8, u8, u8),
        bar: usize,
        area: FlatArea,
    ) -> FlatAreaFinding {
        let (width, height): (usize, usize) = (6 * pitch + pen + 40, 160);
        let bytes: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let (from_left, from_top) = (x.wrapping_sub(20), y.wrapping_sub(20));
                let stroke = from_left < 6 * pitch + pen && from_left % pitch < pen;
                // Two strokes meet at the top, the next two at the bottom.
                let join = from_left < 6 * pitch
                    && if (from_left / pitch).is_multiple_of(2) {
                        from_top < pen
                    } else {
                        from_top >= 120 - pen
                    };
                let bar = (2 * pitch..2 * pitch + bar).contains(&from_left);
                let v = if from_top < 120 && (stroke || join) {
                    ink
                } else if bar && (10..110).contains(&from_top) {
                    behind
                } else {
                    background
                };
                [v, v, v, 255]
            })
            .collect();
        let image = frame(width as u32, height as u32, &bytes);
        let area = FlatArea {
            x: 10,
            y: 10,
            width: width as u32 - 20,
            height: 140,
            ..area
        };
        let result = analyse_flat(&image, &[area], &FlatConfig::default()).expect("analysis");
        result.areas[0].finding
    }

    /// Strokes 8 wide and 24 apart, so 4 deep. The limit is 2.25 * 4 + 1 = 10.
    const PEN: (usize, usize) = (8, 24);
    /// Letters of 248 and a bar 14 levels from the given 250, on black.
    const NEARLY: (u8, u8, u8) = (248, 236, 0);

    #[test]
    fn letters_in_front_of_a_bar_of_nearly_their_colour_do_not_pass() {
        // The bar reaches the next stroke, so it is 32 wide and 16 deep.
        for area in [given(250), given(248).with_estimated_colour()] {
            let finding = script_line(PEN, NEARLY, 32, area);
            assert_eq!(finding.status, Status::Unverified);
            assert_eq!(finding.reason, Some(AreaReason::LettersMayBeHidden));
            assert!(!finding.failed);
            // The rest is still measured. The bar lies between two strokes, and
            // the text colour is read from what stands out most, so black is
            // compared with 248. Its luminance is 0.9387: 19.77:1.
            assert!((finding.worst_ratio - 19.77).abs() < 0.01);
            assert!(finding.failing_pct.abs() < f64::EPSILON);
        }
    }

    #[test]
    fn script_letters_alone_are_confirmed() {
        for area in [given(250), given(248).with_estimated_colour()] {
            let finding = script_line(PEN, NEARLY, 0, area);
            assert_eq!((finding.status, finding.reason), (Status::Pass, None));
        }
    }

    #[test]
    fn a_bar_must_be_far_thicker_than_the_strokes() {
        // 20 wide is 10 deep, which is the limit. 21 wide is 11 deep.
        for (bar, status) in [(20, Status::Pass), (21, Status::Unverified)] {
            for area in [given(250), given(248).with_estimated_colour()] {
                assert_eq!(script_line(PEN, NEARLY, bar, area).status, status, "{bar}");
            }
        }
    }

    #[test]
    fn a_narrow_bar_can_hide_thin_strokes() {
        // Strokes 4 wide are 2 deep, so the limit is 2.25 * 2 + 1 = 5.5: 10 wide
        // is 5 deep and 11 wide is 6 deep.
        for (bar, status) in [
            (0, Status::Pass),
            (10, Status::Pass),
            (11, Status::Unverified),
        ] {
            let finding = script_line((4, 24), NEARLY, bar, given(250));
            assert_eq!(finding.status, status, "{bar}");
        }
    }

    #[test]
    fn the_strokes_of_a_heavy_font_hide_nothing() {
        // Strokes 22 wide are 11 deep, so the limit is 2.25 * 11 + 1 = 25.75.
        // Next to strokes 8 wide they would be over it. The text is 36% of the
        // box, under the 40% from which nothing is confirmed.
        for area in [given(250), given(248).with_estimated_colour()] {
            let finding = script_line((22, 80), NEARLY, 0, area);
            assert_eq!((finding.status, finding.reason), (Status::Pass, None));
        }
    }

    #[test]
    fn a_bar_behind_the_letters_changes_no_fail_and_no_other_reason() {
        // #808080 on white is 3.95:1. The bar is lighter and fails too.
        let faint = (128, 140, 255);
        for area in [given(126), given(128).with_estimated_colour()] {
            let finding = script_line(PEN, faint, 32, area);
            assert_eq!((finding.status, finding.reason), (Status::Fail, None));
        }
        let outlined = script_line(PEN, NEARLY, 32, given(250).with_outline());
        assert_eq!(outlined.reason, Some(AreaReason::OutlinedFillPasses));
    }

    #[test]
    fn a_fail_stands_when_letters_are_hidden() {
        // #808080 on white is 3.95:1.
        let hidden = hidden_letter(128, 128, 255);
        assert_eq!(outcome(&hidden, given(128)), (Status::Fail, None));
    }

    #[test]
    fn without_clear_letters_a_fail_stands_and_a_pass_does_not() {
        // A 40x40 block is far too thick to be a letter.
        let block = |ink: u8, background: u8| {
            draw(move |x, y| {
                if (50..90).contains(&x) && (10..50).contains(&y) {
                    ink
                } else {
                    background
                }
            })
        };
        let pass = block(250, 0);
        assert_eq!(outcome(&pass, given(250)), (Status::Pass, None));
        assert_eq!(
            outcome(&pass, given(250).with_estimated_colour()),
            (Status::Unverified, Some(AreaReason::TextNotSeparated))
        );
        // #808080 on white is 3.95:1.
        let fail = block(128, 255);
        for area in [given(128), given(128).with_estimated_colour()] {
            assert_eq!(outcome(&fail, area), (Status::Fail, None));
        }
    }

    #[test]
    fn something_behind_the_letters_is_measured_as_background() {
        // A 40x40 block beside the letters stands out from the black as well.
        // #fafafa is 20.12:1 on black. The luminance of #fafafa is 0.956, of
        // #5a5a5a 0.102 and of #969696 0.305, so it is 6.6:1 on the first block
        // and 2.8:1 on the second.
        let check = |block: u8| {
            let (width, height) = (200, 60);
            let bytes: Vec<u8> = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    let v = if lift(x, y) {
                        250
                    } else if (145..185).contains(&x) && (10..50).contains(&y) {
                        block
                    } else {
                        0
                    };
                    [v, v, v, 255]
                })
                .collect();
            let image = frame(width as u32, height as u32, &bytes);
            let area =
                FlatArea::new(4, 4, 192, 52, Rgb8::new(250, 250, 250)).with_estimated_colour();
            let result = analyse_flat(&image, &[area], &FlatConfig::default()).expect("analysis");
            result.areas[0].finding
        };
        let readable = check(0x5a);
        assert_eq!((readable.status, readable.reason), (Status::Pass, None));
        assert!((readable.worst_ratio - 6.6).abs() < 0.05);
        let unreadable = check(0x96);
        assert_eq!((unreadable.status, unreadable.reason), (Status::Fail, None));
        assert!((unreadable.worst_ratio - 2.8).abs() < 0.05);
    }

    #[test]
    fn an_estimate_for_text_that_looks_outlined_is_never_confirmed() {
        // White letters with a black line, 2 wide, round them, on mid grey.
        // White on #808080 is 3.95:1, so on its own the fill fails.
        let bytes = draw(|x, y| {
            let near = (x.saturating_sub(2)..=x + 2)
                .any(|x| (y.saturating_sub(2)..=y + 2).any(|y| lift(x, y)));
            match (lift(x, y), near) {
                (true, _) => 255,
                (false, true) => 0,
                (false, false) => 128,
            }
        });
        assert_eq!(
            outcome(&bytes, given(255).with_estimated_colour()),
            (Status::Unverified, Some(AreaReason::LooksOutlined))
        );
    }

    #[test]
    fn saying_the_text_is_outlined_wins_over_every_other_reason() {
        let bytes = picture(|_, _| 250, 0);
        let area = given(250).with_estimated_colour().with_outline();
        assert_eq!(
            outcome(&bytes, area),
            (Status::Unverified, Some(AreaReason::OutlinedFillPasses))
        );
    }

    #[test]
    fn a_result_is_about_the_colour_on_the_area() {
        // A colour that is in the picture but not in its letters: a 3x3 dot.
        let bytes = draw(|x, y| match (x, y) {
            (125..128, 45..48) => 30,
            _ if lift(x, y) => 250,
            _ => 0,
        });
        let finding = check(&bytes, given(30).with_estimated_colour());
        // #1e1e1e on black is nowhere near 4.5:1, and that fail stands.
        assert_eq!(finding.text_pixel_count, 9);
        assert_eq!((finding.status, finding.reason), (Status::Fail, None));
        assert_eq!(check(&bytes, given(30)).text_pixel_count, 9);
    }

    #[test]
    fn a_second_check_of_the_same_area_is_answered_from_memory() {
        let config = FlatConfig::default();
        let mut memory = AreaMemory::default();
        let mut check = |bytes: &[u8], area: FlatArea| {
            let image = frame(LETTERS.0, LETTERS.1, bytes);
            check_flat_again(&image, &[area], &config, &mut memory).expect("analysis")
        };
        let black = picture(|_, _| 250, 0);
        let grey = picture(|_, _| 250, 200);
        let first = check(&black, given(250));
        assert_eq!(first.status, Status::Pass);
        assert_eq!(check(&black, given(250)), first);
        // Memory is for one image. Handing it another shows it was used.
        assert_eq!(check(&grey, given(250)), first);
        // A changed area is a new question.
        let mut moved = given(250);
        moved.width -= 1;
        assert_eq!(check(&grey, moved).status, Status::Fail);
    }

    // The rules for an estimated colour, one by one.

    fn found_text(thin: bool, rejected: bool, steep: bool) -> FoundText {
        FoundText {
            text: vec![true, false, false, false],
            compare_with: vec![None, Some(Rgb8::WHITE), Some(Rgb8::WHITE), None],
            colour: Rgb8::WHITE,
            colours: None,
            thirds: None,
            thin,
            rejected,
            steep,
            faint: None,
            two_lines: false,
            has_patch: false,
        }
    }

    // Bars of text that get lighter, on white: ten bars 4 wide and 100 high with 8
    // between them. Row `y` is grey 2y + 1. On white, grey 117 is 4.61:1 and 119
    // is 4.48:1, so rows 59 to 99 are below 4.5:1.

    fn bar(x: usize) -> bool {
        x % 12 < 4
    }

    fn bars() -> Vec<u8> {
        (0..100)
            .flat_map(|y| (0..112).map(move |x| if bar(x) { 2 * y as u8 + 1 } else { 255 }))
            .flat_map(|v| [v, v, v, 255])
            .collect()
    }

    /// The bars as given text: every row of the background is compared with the
    /// colour of its own row.
    fn given_bars(thirds: impl Fn(usize) -> GradientPlace) -> FoundText {
        let pixels = || (0..100usize).flat_map(|y| (0..112usize).map(move |x| (x, y)));
        FoundText {
            text: pixels().map(|(x, _)| bar(x)).collect(),
            // Two pixels on each side of a bar are its edges.
            compare_with: pixels()
                .map(|(x, y)| {
                    let v = 2 * y as u8 + 1;
                    (6..10).contains(&(x % 12)).then_some(Rgb8::new(v, v, v))
                })
                .collect(),
            colour: Rgb8::new(1, 1, 1),
            colours: None,
            thirds: Some(pixels().map(|(_, y)| thirds(y)).collect()),
            thin: false,
            rejected: false,
            steep: false,
            faint: None,
            two_lines: false,
            has_patch: false,
        }
    }

    fn measure_bars(found: &FoundText) -> FlatAreaFinding {
        let bytes = bars();
        let image = frame(112, 100, &bytes);
        let area = FlatArea::new(0, 0, 112, 100, Rgb8::new(1, 1, 1));
        let mask = mask_of(&image, &area);
        measure_found(&image, &mask, &area, found, &FlatConfig::default())
            .expect("background")
            .result
            .finding
    }

    #[test]
    fn each_third_of_a_gradient_is_measured_on_its_own() {
        let finding = measure_bars(&given_bars(|y| match y {
            0..34 => GradientPlace::Start,
            34..67 => GradientPlace::Middle,
            _ => GradientPlace::End,
        }));
        // 41 of the 100 rows fail, with 9 x 4 background pixels in each.
        assert!((finding.failing_pct - 41.0).abs() < 1e-9);
        // Failing rows: none of 34, 59 to 66 of 33, and all of 33. The middle
        // rows are 16 and 17, 50 and 83: greys 33 and 35, 101 and 167.
        let expected = [
            (GradientPlace::Start, 15.91, 0.0, 34 * 36),
            (GradientPlace::Middle, 5.83, 800.0 / 33.0, 33 * 36),
            (GradientPlace::End, 2.41, 100.0, 33 * 36),
        ];
        for (part, (place, typical, failing, pixels)) in
            finding.gradient_parts.into_iter().zip(expected)
        {
            let part = part.expect("background next to it");
            assert_eq!(part.part, place);
            assert!((part.median_ratio - typical).abs() < 0.005, "{part:?}");
            assert!((part.failing_pct - failing).abs() < 1e-9, "{part:?}");
            assert_eq!(part.background_pixel_count, pixels);
        }
    }

    #[test]
    fn a_third_without_background_is_left_out() {
        let finding = measure_bars(&given_bars(|y| match y {
            0..50 => GradientPlace::Start,
            _ => GradientPlace::End,
        }));
        let [start, middle, end] = finding.gradient_parts;
        assert_eq!(start.expect("start").background_pixel_count, 50 * 36);
        assert_eq!(middle, None);
        assert_eq!(end.expect("end").background_pixel_count, 50 * 36);
        // Text of one colour, or of several without an order, has no thirds.
        let mut found = given_bars(|_| GradientPlace::Start);
        found.thirds = None;
        assert_eq!(measure_bars(&found).gradient_parts, [None; 3]);
    }

    /// The bars are found in the picture. The colour next to the background is
    /// read up to a few rows higher, where it is darker, so a part can only have a
    /// lower failing share than by hand.
    #[test]
    fn the_thirds_of_a_found_gradient() {
        let upright = bars();
        // The same picture turned a quarter clockwise: (x, y) goes to (99 - y, x).
        let mut turned = vec![0; upright.len()];
        for (from, pixel) in upright.chunks(4).enumerate() {
            let (x, y) = (from % 112, from / 112);
            let to = 4 * (x * 100 + 99 - y);
            turned[to..to + 4].copy_from_slice(pixel);
        }
        let check = |image: &Frame, area: FlatArea| {
            let result = analyse_flat(image, &[area], &FlatConfig::default()).expect("analysis");
            result.areas[0].finding
        };
        let black = Rgb8::new(1, 1, 1);
        // The upright box about the same centre would reach past the turned
        // picture, so both leave out the same 12 columns.
        let typed = FlatArea::new(6, 0, 100, 100, black);
        let found = check(&frame(112, 100, &upright), typed);
        assert_eq!(found.status, Status::Fail);
        assert_eq!(
            found.text_colours.expect("a gradient").change,
            ColourChange::TopToBottom
        );
        let [start, middle, end] = found.gradient_parts.map(|part| part.expect("background"));
        assert_eq!(start.failing_pct, 0.0);
        assert!(middle.failing_pct <= 800.0 / 33.0, "{middle:?}");
        assert!(end.failing_pct > 90.0, "{end:?}");
        assert!(start.median_ratio > middle.median_ratio && middle.median_ratio > end.median_ratio);
        let all = [start, middle, end].map(|part| part.background_pixel_count);
        assert_eq!(all.iter().sum::<usize>(), found.background_pixel_count);

        let sideways = FlatArea::new(0, 6, 100, 100, black);
        let on_its_side = check(&frame(100, 112, &turned), sideways.with_angle(90.0));
        assert_eq!(on_its_side.gradient_parts, found.gradient_parts);
    }

    #[test]
    fn the_thirds_of_a_gradient_from_left_to_right() {
        // One level darker on each column, from 250 at x = 10. On grey 60 the
        // limit of 4.5:1 is grey 165, so only columns from 96 on are below it.
        let bytes = picture(|x, _| 250 - (x - 10) as u8, 60);
        for area in [given(250), given(200).with_estimated_colour()] {
            let finding = check(&bytes, area);
            assert_eq!(finding.status, Status::Fail, "{area:?}");
            assert_eq!(
                finding.text_colours.expect("a gradient").change,
                ColourChange::LeftToRight
            );
            let [left, middle, right] = finding.gradient_parts.map(|part| part.expect("part"));
            assert_eq!((left.part, left.failing_pct), (GradientPlace::Start, 0.0));
            assert_eq!(
                (middle.part, middle.failing_pct),
                (GradientPlace::Middle, 0.0)
            );
            assert_eq!(right.part, GradientPlace::End);
            assert!(right.failing_pct > 50.0, "{right:?}");
        }
    }

    #[test]
    fn solid_text_has_no_parts() {
        let solid = picture(|_, _| 250, 0);
        assert_eq!(check(&solid, given(250)).gradient_parts, [None; 3]);
        let estimated = given(250).with_estimated_colour();
        assert_eq!(check(&solid, estimated).gradient_parts, [None; 3]);
    }

    fn measured(failing_pct: f64, close_pct: f64) -> Checked {
        let bytes = [[255; 4], [0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 255]].concat();
        let area = FlatArea::new(0, 0, 4, 1, Rgb8::WHITE);
        let image = frame(4, 1, &bytes);
        let mut checked = measure_found(
            &image,
            &mask_of(&image, &area),
            &area,
            &found_text(false, false, false),
            &FlatConfig::default(),
        )
        .expect("background");
        assert_eq!(checked.result.finding.background_pixel_count, 2);
        checked.result.finding.failing_pct = failing_pct;
        checked.close_pct = close_pct;
        checked
    }

    #[test]
    fn trust_follows_the_stroke_and_the_share_that_fails() {
        // The limit is 5%: thin text fails clearly over 15%, and thick text
        // passes clearly up to 3%.
        let config = FlatConfig::default();
        let is = |thin, failing, close, expected| {
            let found = found_text(thin, false, false);
            let trust = trust(&found, &measured(failing, close), &config);
            assert_eq!(trust, expected, "thin {thin}, {failing}%, {close}%");
        };
        is(true, 15.0, 15.0, Trust::TooClose);
        is(true, 15.1, 15.1, Trust::Clear);
        is(false, 5.1, 5.1, Trust::Clear);
        is(true, 5.0, 5.0, Trust::Clear);
        is(true, 5.0, 5.1, Trust::TooClose);
        is(false, 3.0, 5.0, Trust::Clear);
        is(false, 3.1, 5.0, Trust::TooClose);
        is(false, 0.0, 5.1, Trust::TooClose);
    }

    /// `measured`, with the verdict that its share gives at `limit`.
    fn measured_at(failing_pct: f64, limit: f64) -> Checked {
        let mut checked = measured(failing_pct, failing_pct);
        let finding = &mut checked.result.finding;
        finding.failed = failing_pct > limit;
        finding.status = area_status(finding.failed, Reliability::Ok);
        checked
    }

    #[test]
    fn thin_text_that_fails_up_to_three_times_the_limit_gets_a_note() {
        // 3 x 5 = 15% and 3 x 2 = 6%.
        let is = |thin, limit, failing, status, note| {
            let found = found_text(thin, false, false);
            for threshold in [4.5, 3.0] {
                let config = FlatConfig {
                    threshold,
                    max_failing_pct: limit,
                    ..FlatConfig::default()
                };
                let before = measured_at(failing, limit).result.finding;
                let after = about_given(&found, measured_at(failing, limit), &given(255), &config);
                let finding = after.result.finding;
                assert_eq!(finding.note, note, "thin {thin}, {failing}% of {limit}%");
                assert_eq!((finding.status, finding.reason), (status, None));
                // The note is all that changes.
                assert_eq!(
                    FlatAreaFinding {
                        note: None,
                        ..finding
                    },
                    before
                );
            }
        };
        let note = Some(AreaNote::ThinTextFail);
        is(true, 5.0, 5.0, Status::Pass, None);
        is(true, 5.0, 5.01, Status::Fail, note);
        is(true, 5.0, 15.0, Status::Fail, note);
        is(true, 5.0, 15.01, Status::Fail, None);
        is(true, 2.0, 6.0, Status::Fail, note);
        is(true, 2.0, 6.01, Status::Fail, None);
        is(false, 5.0, 5.01, Status::Fail, None);
    }

    #[test]
    fn a_steep_gradient_in_thin_text_has_a_reason_and_no_note() {
        let found = found_text(true, false, true);
        let config = FlatConfig::default();
        let checked = about_given(&found, measured_at(10.0, 5.0), &given(255), &config);
        let finding = checked.result.finding;
        assert_eq!(finding.reason, Some(AreaReason::SteepGradient));
        assert_eq!(finding.note, None);
    }

    /// The block letters at half their size, so 4 thick and 20 high from row 5,
    /// three levels darker on each row from grey 213, on grey 60.
    ///
    /// The luminance of grey 60 is 0.045, so text needs 4.5 x 0.095 - 0.05 =
    /// 0.378, which is grey 165. Only the last rows of the letters are darker.
    fn thin_gradient() -> Vec<u8> {
        draw(|x, y| {
            if lift(2 * x, 2 * y) {
                (213 - 3 * (y - 5)) as u8
            } else {
                60
            }
        })
    }

    fn round_thin_letters(v: u8) -> FlatArea {
        FlatArea::new(2, 2, 66, 26, Rgb8::new(v, v, v))
    }

    #[test]
    fn a_small_fail_of_thin_text_that_was_followed_gets_a_note() {
        let finding = check(&thin_gradient(), round_thin_letters(213));
        assert!(finding.text_colours.is_some(), "the text was followed");
        let failing = finding.failing_pct;
        assert!(failing > 5.0 && failing <= 15.0, "{failing}");
        assert_eq!((finding.status, finding.reason), (Status::Fail, None));
        assert!(finding.failed);
        assert_eq!(finding.note, Some(AreaNote::ThinTextFail));
    }

    #[test]
    fn thin_text_that_is_outlined_or_estimated_gets_no_note() {
        for (area, reason) in [
            (
                round_thin_letters(213).with_outline(),
                AreaReason::OutlinedFillFails,
            ),
            (
                round_thin_letters(213).with_estimated_colour(),
                AreaReason::TooCloseToCall,
            ),
        ] {
            let finding = check(&thin_gradient(), area);
            assert!(finding.text_colours.is_some(), "the text was followed");
            assert!(finding.failing_pct > 5.0 && finding.failing_pct <= 15.0);
            assert_eq!(finding.status, Status::Unverified);
            assert_eq!(finding.reason, Some(reason));
            assert_eq!(finding.note, None);
        }
    }

    #[test]
    fn a_small_fail_of_thin_text_that_was_not_followed_gets_no_note() {
        // Letters of one colour, so there is nothing to follow. The grey strip
        // is 11 x 10 of the 66 x 26 area, 6.4%, and more of the background alone.
        // #fafafa is 2.8:1 on #969696.
        let bytes = draw(|x, y| {
            if lift(2 * x, 2 * y) {
                250
            } else if (57..68).contains(&x) && (18..28).contains(&y) {
                0x96
            } else {
                0
            }
        });
        let finding = check(&bytes, round_thin_letters(250));
        let failing = finding.failing_pct;
        assert!(failing > 5.0 && failing <= 15.0, "{failing}");
        assert_eq!((finding.status, finding.note), (Status::Fail, None));
    }

    #[test]
    fn trust_needs_clean_letters_for_a_pass_and_no_steep_change() {
        let config = FlatConfig::default();
        let is = |rejected, steep, failing, expected| {
            let found = found_text(false, rejected, steep);
            assert_eq!(
                trust(&found, &measured(failing, failing), &config),
                expected
            );
        };
        is(false, true, 0.0, Trust::Steep);
        is(false, true, 50.0, Trust::Steep);
        is(true, false, 0.0, Trust::NotSeparated);
        is(true, false, 50.0, Trust::Clear);
        is(true, true, 0.0, Trust::NotSeparated);
        is(true, true, 50.0, Trust::Clear);
    }

    #[test]
    fn the_close_share_counts_ratios_up_to_a_tenth_over_the_limit() {
        // White on #767676 is 4.54:1, on #6e6e6e 5.10:1 and on black 21:1.
        let bytes: Vec<u8> = [255u8, 0x76, 0x6e, 0]
            .iter()
            .flat_map(|&v| [v, v, v, 255])
            .collect();
        let area = FlatArea::new(0, 0, 4, 1, Rgb8::WHITE);
        let background = Pixel::Background(Rgb8::WHITE);
        let pixels = [Pixel::Text, background, background, Pixel::Edge];
        let config = FlatConfig::default();
        let image = frame(4, 1, &bytes);
        let mask = mask_of(&image, &area);
        let checked = measure(&image, &mask, &area, &pixels, &config).expect("measured");
        assert!(approx_eq(checked.close_pct, 50.0));
        assert!(approx_eq(checked.result.finding.failing_pct, 0.0));

        // White on white is exactly 1:1. A ratio right on the limit is not close.
        let on_the_limit = FlatConfig {
            threshold: 1.0 / CLOSE_FACTOR,
            ..config
        };
        let white = [255; 16];
        let checked =
            measure(&frame(4, 1, &white), &mask, &area, &pixels, &on_the_limit).expect("measured");
        assert!(approx_eq(checked.close_pct, 0.0));
    }

    #[test]
    fn eight_more_pixels_are_more_text_and_edges_do_not_count() {
        let background = Pixel::Background(Rgb8::WHITE);
        let found = |count: usize| FoundText {
            text: (0..20).map(|index| index < count).collect(),
            compare_with: vec![None; 20],
            ..found_text(false, false, false)
        };
        // Two text pixels and three edges, then background.
        let mut pixels = vec![background; 20];
        pixels[..2].fill(Pixel::Text);
        pixels[2..5].fill(Pixel::Edge);
        assert!(!adds_text(&found(12), &pixels));
        assert!(adds_text(&found(13), &pixels));
        assert!(holds(&found(1), &pixels));
        assert!(!holds(&found(0), &pixels));
        pixels[..2].fill(background);
        assert!(!holds(&found(20), &pixels));
    }

    #[test]
    fn messages_for_a_gradient_name_no_single_colour() {
        let white = Rgb8::new(255, 255, 255);
        let plain = FlatArea::new(0, 0, 1, 1, white);
        let typed = plain.with_gradient(Gradient {
            from: white,
            to: Rgb8::new(255, 204, 0),
            direction: crate::typed_gradient::GradientDirection::TopToBottom,
        });
        for (reason, start) in [
            (
                AreaReason::OutlinedFillFails,
                "On its own, the gradient does not have enough contrast with what is around it. The outline, shadow or glow may make the text easier to read, but this tool cannot confirm WCAG colour contrast",
            ),
            (
                AreaReason::OutlinedFillPasses,
                "On its own, the gradient has enough contrast with what is around it. The outline, shadow or glow changes how the text looks, so this tool cannot confirm WCAG colour contrast",
            ),
            (
                AreaReason::LettersMayBeHidden,
                "Part of the background may have the same colours as the gradient, and could hide some letters.",
            ),
            (
                AreaReason::GradientNotMatched,
                "The text in this area does not match this gradient, so it was not measured.",
            ),
            (
                AreaReason::GradientReversed,
                "The gradient seems to run the other way. Swap the two colours, or change the direction.",
            ),
        ] {
            let message = reason.message_for(&typed, 12);
            assert!(message.starts_with(start), "{message}");
            assert!(!message.contains('#'), "{message}");
            // One colour keeps its own words.
            assert_eq!(reason.message_for(&plain, 12), reason.message(white, 12));
        }
        let steep = AreaReason::SteepGradient;
        assert_eq!(steep.message_for(&typed, 12), steep.message(white, 12));
    }

    #[test]
    fn unconfirmed_reasons_say_what_to_do() {
        let says = |reason: AreaReason, part: &str| {
            let message = reason.message(Rgb8::WHITE, 12);
            assert!(message.contains(part), "{message}");
        };
        says(AreaReason::TooCloseToCall, "too close to call");
        says(AreaReason::TextNotSeparated, "Try a tighter area");
        says(AreaReason::SteepGradient, "changes very quickly");
        says(AreaReason::LooksOutlined, "seems to have an outline");
        says(
            AreaReason::LettersMayBeHidden,
            "same colour as the text, #ffffff",
        );
        says(AreaReason::OtherTextInArea, "Draw one area for each line.");
    }
}
