//! Dev-only visual diagnostic of the colour estimator failures.
//!
//! Evaluation-only. It does not change `framecheck-core`, the web app or the
//! methods. It writes one self-contained HTML page with embedded PNGs.
//!
//! The page shows every line Method C gets wrong or leaves Low. Each line has
//! the 4x nearest-neighbour crop with the ring region outlined, the truth mask,
//! the top Method C candidates with their masks and removal decisions, and the
//! final Method A and Method C picks.

use std::fmt::Write as _;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use detector_eval_corpus::decode_rgb;
use framecheck_core::report::AreaBox;
use framecheck_core::{Frame, Rgb8, TEXT_COLOUR_TOLERANCE, hex_colour};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, imageops::FilterType as ResizeFilter};

use crate::candidates::CandidateOutput;
use crate::colour_estimate::{
    self, CORRECT_CHANNEL_TOLERANCE, Confidence, Estimate, RING_FRACTION, RING_MIN, is_correct,
};
use crate::colour_eval;
use crate::colour_method_b;
use crate::colour_method_c;

/// Nearest-neighbour enlargement factor for every crop.
pub(crate) const SCALE: u32 = 4;
/// Bits kept per channel for the crop and truth mask.
pub(crate) const CROP_BITS: u32 = 3;
/// Bits kept per channel for the candidate masks.
pub(crate) const MASK_BITS: u32 = 2;
/// How many Method C candidates to show per line.
pub(crate) const MAX_CANDIDATES: usize = 5;
/// The page shows at most this many lines.
const MAX_LINES: usize = 20;
/// Every line of these images is shown, even when Method C is correct and High,
/// so the box can be compared with the letters.
const ALWAYS_SHOW_IMAGES: &[&str] = &["photo-text-black.jpg"];
/// Magenta used for every mask overlay.
pub(crate) const MAGENTA: [u8; 3] = [255, 0, 255];
/// Ring outer boundary colour.
pub(crate) const RING_OUTLINE: [u8; 3] = [0, 0, 255];
/// Line box boundary colour.
pub(crate) const BOX_OUTLINE: [u8; 3] = [255, 255, 0];
/// Outline thickness in scaled pixels.
pub(crate) const OUTLINE_THICKNESS: u32 = 2;

struct LineDiagnostic {
    image: String,
    line: usize,
    truth: Rgb8,
    method_a: Estimate,
    method_c: colour_method_c::MethodCEstimate,
    a_correct: bool,
    c_correct: bool,
    candidates: Vec<CandidateView>,
    crop: String,
    truth_mask: String,
}

pub(crate) struct CandidateView {
    pub(crate) colour: Rgb8,
    pub(crate) inside_share: f64,
    pub(crate) ring_share: f64,
    pub(crate) score: f64,
    pub(crate) stroke: bool,
    pub(crate) removal: RemovalStatus,
    pub(crate) mask: String,
}

#[derive(Clone, Copy)]
pub(crate) enum RemovalStatus {
    NotConsidered,
    BackgroundLike,
    Blend,
    Kept,
}

impl RemovalStatus {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::NotConsidered => "not considered (stroke failed)",
            Self::BackgroundLike => "removed (background-like)",
            Self::Blend => "removed (blend)",
            Self::Kept => "kept",
        }
    }
}

/// Build the HTML page and return its path.
///
/// # Errors
///
/// Returns an error if the corpus cannot be read or decoded, the model boxes
/// are unavailable, or the page cannot be written.
pub fn run(repo_root: &Path, model: Option<&CandidateOutput>) -> Result<PathBuf> {
    let images = colour_eval::load_images(repo_root)?;
    let Some(output) = model else {
        bail!("the colour-failure diagnostic needs the paddle-tiny model boxes");
    };

    let mut diagnostics = Vec::new();
    for image in &images {
        let Some(boxes) = colour_eval::model_boxes(image, output)? else {
            continue;
        };
        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba, 0.0).context("building the frame")?;

        for (index, label) in image.labels.iter().enumerate() {
            let (_, _, area) = colour_eval::best_model_match(&boxes, label.area, width, height);
            let Some(area) = area else {
                continue;
            };
            let method_a = colour_estimate::method_a(&frame, area);
            let method_c = colour_method_c::method_c(&frame, area);
            let a_correct = is_correct(&method_a, label.colour);
            let c_correct = is_correct(&method_c.estimate, label.colour);
            let always_show = ALWAYS_SHOW_IMAGES.contains(&image.name.as_str());
            if c_correct && method_c.estimate.confidence != Confidence::Low && !always_show {
                continue;
            }

            let ring = ring_bounds(area, width, height);
            let crop = png_data_uri(&render(&frame, ring, area, None, CROP_BITS))?;
            let truth_mask = png_data_uri(&render(
                &frame,
                ring,
                area,
                Some((label.colour, CORRECT_CHANNEL_TOLERANCE)),
                CROP_BITS,
            ))?;

            // The palette candidates Method C starts from, ranked by score.
            // `method_a_candidates` reports the same colours, shares and stroke
            // result, so a candidate that failed the stroke test is marked as
            // not considered by Method C.
            let mut candidates: Vec<CandidateView> =
                colour_method_b::method_a_candidates(&frame, area, label.colour)
                    .into_iter()
                    .map(|candidate| CandidateView {
                        colour: candidate.colour,
                        inside_share: candidate.inside_share,
                        ring_share: candidate.ring_share,
                        score: candidate.score,
                        stroke: candidate.stroke_accepted,
                        removal: removal_for(&method_c, candidate.colour),
                        mask: String::new(),
                    })
                    .collect();
            candidates.sort_by(|a, b| {
                b.score
                    .total_cmp(&a.score)
                    .then_with(|| pack(a.colour).cmp(&pack(b.colour)))
            });
            candidates.truncate(MAX_CANDIDATES);
            for candidate in &mut candidates {
                candidate.mask = png_data_uri(&render(
                    &frame,
                    ring,
                    area,
                    Some((candidate.colour, TEXT_COLOUR_TOLERANCE)),
                    MASK_BITS,
                ))?;
            }

            diagnostics.push(LineDiagnostic {
                image: image.name.clone(),
                line: index + 1,
                truth: label.colour,
                method_a,
                method_c,
                a_correct,
                c_correct,
                candidates,
                crop,
                truth_mask,
            });
        }
    }

    // Wrong lines first, then Low; stable within each group.
    diagnostics.sort_by(|a, b| {
        a.c_correct
            .cmp(&b.c_correct)
            .then_with(|| a.image.cmp(&b.image))
            .then_with(|| a.line.cmp(&b.line))
    });
    let total = diagnostics.len();
    diagnostics.truncate(MAX_LINES);
    let omitted = total - diagnostics.len();

    let html = build_html(&diagnostics, omitted);
    let dir = repo_root.join("tools/detector-eval/out");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("colour-failures.html");
    std::fs::write(&path, html).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

pub(crate) fn removal_for(
    method_c: &colour_method_c::MethodCEstimate,
    colour: Rgb8,
) -> RemovalStatus {
    match method_c
        .candidates
        .iter()
        .find(|removal| removal.colour == colour)
    {
        None => RemovalStatus::NotConsidered,
        Some(removal) if removal.background_like => RemovalStatus::BackgroundLike,
        Some(removal) if removal.blend => RemovalStatus::Blend,
        Some(_) => RemovalStatus::Kept,
    }
}

pub(crate) fn ring_bounds(area: AreaBox, width: u32, height: u32) -> AreaBox {
    let pad = ((RING_FRACTION * f64::from(area.height)).round() as u32).max(RING_MIN);
    let left = area.x.saturating_sub(pad);
    let top = area.y.saturating_sub(pad);
    let right = (area.x + area.width + pad).min(width);
    let bottom = (area.y + area.height + pad).min(height);
    AreaBox {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

pub(crate) fn render(
    frame: &Frame,
    ring: AreaBox,
    area: AreaBox,
    mask: Option<(Rgb8, u8)>,
    bits: u32,
) -> RgbImage {
    render_scaled(frame, ring, area, mask, bits, SCALE)
}

pub(crate) fn render_scaled(
    frame: &Frame,
    ring: AreaBox,
    area: AreaBox,
    mask: Option<(Rgb8, u8)>,
    bits: u32,
    scale: u32,
) -> RgbImage {
    let mut crop = RgbImage::new(ring.width, ring.height);
    for y in 0..ring.height {
        for x in 0..ring.width {
            let pixel = frame
                .pixel(ring.x + x, ring.y + y)
                .expect("the ring is inside the frame");
            let original = [pixel.r, pixel.g, pixel.b];
            let mut rgb = posterize(original, bits);
            if let Some((colour, tolerance)) = mask
                && within(original, colour, tolerance)
            {
                rgb = MAGENTA;
            }
            crop.put_pixel(x, y, Rgb(rgb));
        }
    }

    let mut scaled = image::imageops::resize(
        &crop,
        ring.width * scale,
        ring.height * scale,
        ResizeFilter::Nearest,
    );
    draw_rect(
        &mut scaled,
        scale,
        scale,
        ring.width * scale - 2 * scale,
        ring.height * scale - 2 * scale,
        RING_OUTLINE,
    );
    draw_rect(
        &mut scaled,
        (area.x - ring.x) * scale,
        (area.y - ring.y) * scale,
        area.width * scale,
        area.height * scale,
        BOX_OUTLINE,
    );
    scaled
}

pub(crate) fn posterize(rgb: [u8; 3], bits: u32) -> [u8; 3] {
    let mask = 0xFFu8 << (8 - bits);
    [rgb[0] & mask, rgb[1] & mask, rgb[2] & mask]
}

pub(crate) fn within(pixel: [u8; 3], colour: Rgb8, tolerance: u8) -> bool {
    pixel[0].abs_diff(colour.r) <= tolerance
        && pixel[1].abs_diff(colour.g) <= tolerance
        && pixel[2].abs_diff(colour.b) <= tolerance
}

pub(crate) fn draw_rect(
    image: &mut RgbImage,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    colour: [u8; 3],
) {
    for offset in 0..OUTLINE_THICKNESS {
        if width <= 2 * offset || height <= 2 * offset {
            break;
        }
        let left = x + offset;
        let top = y + offset;
        let right = x + width - 1 - offset;
        let bottom = y + height - 1 - offset;
        for px in left..=right {
            put(image, px, top, colour);
            put(image, px, bottom, colour);
        }
        for py in top..=bottom {
            put(image, left, py, colour);
            put(image, right, py, colour);
        }
    }
}

pub(crate) fn put(image: &mut RgbImage, x: u32, y: u32, colour: [u8; 3]) {
    if x < image.width() && y < image.height() {
        image.put_pixel(x, y, Rgb(colour));
    }
}

pub(crate) fn png_data_uri(image: &RgbImage) -> Result<String> {
    let mut bytes = Vec::new();
    let encoder = PngEncoder::new_with_quality(
        Cursor::new(&mut bytes),
        CompressionType::Best,
        FilterType::Adaptive,
    );
    encoder
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .context("encoding a PNG")?;
    Ok(format!("data:image/png;base64,{}", base64(&bytes)))
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[usize::from(b0 >> 2)] as char);
        out.push(TABLE[usize::from(((b0 & 0x03) << 4) | (b1 >> 4))] as char);
        if chunk.len() > 1 {
            out.push(TABLE[usize::from(((b1 & 0x0F) << 2) | (b2 >> 6))] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[usize::from(b2 & 0x3F)] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) const fn pack(colour: Rgb8) -> u32 {
    (colour.r as u32) * 0x1_0000 + (colour.g as u32) * 0x100 + colour.b as u32
}

fn build_html(lines: &[LineDiagnostic], omitted: usize) -> String {
    let mut html = String::new();
    html.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<title>Colour estimator failures</title>\n");
    html.push_str("<style>\n");
    html.push_str(
        "body{font-family:system-ui,sans-serif;margin:1rem;color:#111;background:#fff}\n\
         h1{font-size:1.4rem}\n\
         h2{font-size:1.1rem;margin-top:2rem;border-top:1px solid #ccc;padding-top:1rem}\n\
         table{border-collapse:collapse;margin:.5rem 0}\n\
         th,td{border:1px solid #ccc;padding:.25rem .4rem;vertical-align:top;font-size:.85rem}\n\
         .swatch{display:inline-block;width:1.2rem;height:1.2rem;border:1px solid #333;vertical-align:middle}\n\
         img{image-rendering:pixelated;max-width:100%;height:auto;border:1px solid #999}\n\
         figure{margin:.5rem 0}\n\
         figcaption{font-size:.8rem;color:#444}\n",
    );
    html.push_str("</style>\n</head>\n<body>\n");
    html.push_str("<h1>Colour estimator failures</h1>\n");
    let _ = writeln!(
        html,
        "<p>Method C wrong or Low, plus every line of the listed images: {} lines shown; {} omitted. Images are posterised to {} bits per channel (crop, truth mask) and {} bits per channel (candidate masks) to keep the page under 5 MB.</p>",
        lines.len(),
        omitted,
        CROP_BITS,
        MASK_BITS,
    );
    for line in lines {
        write_line(&mut html, line);
    }
    html.push_str("</body>\n</html>\n");
    html
}

fn write_line(html: &mut String, line: &LineDiagnostic) {
    let truth_hex = hex_colour(line.truth);
    let name = format!("{} line {}", line.image, line.line);
    let _ = writeln!(html, "<section>");
    let _ = writeln!(html, "<h2>{name}</h2>");
    let _ = writeln!(
        html,
        "<figure><img src=\"{}\" alt=\"{name} crop\"><figcaption>Crop 4x nearest-neighbour; ring outer boundary blue, line box yellow</figcaption></figure>",
        line.crop
    );
    let _ = writeln!(
        html,
        "<p><span class=\"swatch\" style=\"background:{truth_hex}\"></span> truth {truth_hex}</p>"
    );
    let _ = writeln!(
        html,
        "<figure><img src=\"{}\" alt=\"{name} truth {truth_hex} mask\"><figcaption>Pixels within 16 per channel of truth, magenta</figcaption></figure>",
        line.truth_mask
    );
    let _ = writeln!(html, "<table>");
    let _ = writeln!(
        html,
        "<tr><th>#</th><th>swatch</th><th>hex</th><th>inside share</th><th>ring share</th><th>score</th><th>stroke</th><th>Method C</th><th>mask</th></tr>"
    );
    for (index, candidate) in line.candidates.iter().enumerate() {
        let hex = hex_colour(candidate.colour);
        let _ = writeln!(
            html,
            "<tr><td>{}</td><td><span class=\"swatch\" style=\"background:{hex}\"></span></td><td>{hex}</td><td>{:.3}</td><td>{:.3}</td><td>{:.3}</td><td>{}</td><td>{}</td><td><img src=\"{}\" alt=\"{name} candidate {hex} mask\"></td></tr>",
            index + 1,
            candidate.inside_share,
            candidate.ring_share,
            candidate.score,
            if candidate.stroke { "yes" } else { "no" },
            candidate.removal.label(),
            candidate.mask,
        );
    }
    let _ = writeln!(html, "</table>");

    let a_swatch = swatch(line.method_a.colour);
    let a_hex = line
        .method_a
        .colour
        .map_or_else(|| "none".to_string(), hex_colour);
    let _ = writeln!(
        html,
        "<p>Method A: {a_swatch}{a_hex} {} (correct: {})</p>",
        line.method_a.confidence.label(),
        if line.a_correct { "yes" } else { "no" },
    );
    let c_swatch = swatch(line.method_c.estimate.colour);
    let c_hex = line
        .method_c
        .estimate
        .colour
        .map_or_else(|| "none".to_string(), hex_colour);
    let _ = writeln!(
        html,
        "<p>Method C: {c_swatch}{c_hex} {} (correct: {})</p>",
        line.method_c.estimate.confidence.label(),
        if line.c_correct { "yes" } else { "no" },
    );
    let _ = writeln!(html, "</section>");
}

pub(crate) fn swatch(colour: Option<Rgb8>) -> String {
    colour.map_or_else(String::new, |colour| {
        format!(
            "<span class=\"swatch\" style=\"background:{}\"></span> ",
            hex_colour(colour)
        )
    })
}
