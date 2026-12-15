//! Dev-only visual diagnostic for explicit boxes on a local image.
//!
//! Evaluation-only. It does not change `contrasty-core`, the web app or the
//! methods. It writes one self-contained HTML page with embedded PNGs.
//!
//! The page shows, for each supplied box, the 4x crop with the ring and box
//! outlined, the truth mask, the top Method C candidates with their masks and
//! removal decisions, and the final Method A and Method C picks. Boxes with the
//! same truth are shown next to each other, and a difference row outlines the
//! pixels in the first box that are not in the second.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use contrasty_core::report::AreaBox;
use contrasty_core::{Frame, Rgb8, TEXT_COLOUR_TOLERANCE, hex_colour};
use detector_eval_corpus::decode_rgb;
use image::RgbImage;

use crate::colour_estimate::{self, CORRECT_CHANNEL_TOLERANCE, Estimate, is_correct};
use crate::colour_failures::{
    CROP_BITS, CandidateView, MASK_BITS, MAX_CANDIDATES, SCALE, draw_rect, pack, png_data_uri,
    removal_for, render, render_scaled, ring_bounds, swatch,
};
use crate::colour_method_c;
use crate::colour_regions;

/// Masks are shown at this scale to keep the page under 5 MB.
const MASK_SCALE: u32 = 2;
/// Colour used for the second box in the difference crop.
const SECOND_BOX_OUTLINE: [u8; 3] = [0, 255, 0];
/// Colour used for the box-1-minus-box-2 pixels.
const DIFFERENCE_OUTLINE: [u8; 3] = [255, 0, 0];

struct BoxDiagnostic {
    area: AreaBox,
    truth: Rgb8,
    method_a: Estimate,
    method_c: colour_method_c::MethodCEstimate,
    a_correct: bool,
    c_correct: bool,
    candidates: Vec<CandidateView>,
    crop: String,
    truth_mask: String,
}

/// One local image and the boxes to diagnose on it.
pub struct LocalImage {
    pub path: PathBuf,
    pub boxes: Vec<AreaBox>,
    pub truths: Vec<Rgb8>,
}

/// Build the local-box HTML page and return its path.
///
/// # Errors
///
/// Returns an error if an image cannot be decoded, a box is outside its image,
/// the truth list does not match the box list, or the page cannot be written.
pub fn run(repo_root: &Path, images: &[LocalImage]) -> Result<PathBuf> {
    if images.is_empty() {
        bail!("at least one --local-image is required");
    }

    let mut html = String::new();
    write_header(&mut html);
    for image in images {
        if image.boxes.is_empty() {
            bail!("{} has no --box values", image.path.display());
        }
        if image.boxes.len() != image.truths.len() {
            bail!(
                "{} has {} --box values but {} --truth values; they must match",
                image.path.display(),
                image.boxes.len(),
                image.truths.len()
            );
        }

        let rgb = decode_rgb(&image.path)
            .with_context(|| format!("decoding {}", image.path.display()))?;
        let (width, height) = rgb.dimensions();
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in rgb.pixels() {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        let frame = Frame::new(width, height, &rgba).context("building the frame")?;

        let mut diagnostics = Vec::with_capacity(image.boxes.len());
        for (&area, &truth) in image.boxes.iter().zip(&image.truths) {
            check_box(area, width, height)?;
            let method_a = colour_estimate::method_a(&frame, area);
            let method_c = colour_method_c::method_c(&frame, area);
            let a_correct = is_correct(&method_a, truth);
            let c_correct = is_correct(&method_c.estimate, truth);

            let ring = ring_bounds(area, width, height);
            let crop = png_data_uri(&render(&frame, ring, area, None, CROP_BITS))?;
            let truth_mask = png_data_uri(&render_scaled(
                &frame,
                ring,
                area,
                Some((truth, CORRECT_CHANNEL_TOLERANCE)),
                CROP_BITS,
                MASK_SCALE,
            ))?;

            let mut candidates: Vec<CandidateView> =
                colour_regions::method_a_candidates(&frame, area)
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
                candidate.mask = png_data_uri(&render_scaled(
                    &frame,
                    ring,
                    area,
                    Some((candidate.colour, TEXT_COLOUR_TOLERANCE)),
                    MASK_BITS,
                    MASK_SCALE,
                ))?;
            }

            diagnostics.push(BoxDiagnostic {
                area,
                truth,
                method_a,
                method_c,
                a_correct,
                c_correct,
                candidates,
                crop,
                truth_mask,
            });
        }

        let groups = group_by_truth(&diagnostics);
        write_image(&mut html, &frame, &image.path, width, height, &groups)?;
    }
    html.push_str("</body>\n</html>\n");

    let dir = repo_root.join("tools/detector-eval/out");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("local-box-diagnostic.html");
    std::fs::write(&path, html).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

fn check_box(area: AreaBox, width: u32, height: u32) -> Result<()> {
    if area.width == 0 || area.height == 0 {
        bail!(
            "box {}x{} must have positive width and height",
            area.width,
            area.height
        );
    }
    if area.x + area.width > width || area.y + area.height > height {
        bail!(
            "box {},{} {}x{} is outside the {}x{} image",
            area.x,
            area.y,
            area.width,
            area.height,
            width,
            height
        );
    }
    Ok(())
}

fn group_by_truth(diagnostics: &[BoxDiagnostic]) -> Vec<(Rgb8, Vec<&BoxDiagnostic>)> {
    let mut groups: Vec<(Rgb8, Vec<&BoxDiagnostic>)> = Vec::new();
    for diagnostic in diagnostics {
        if let Some((_, group)) = groups
            .iter_mut()
            .find(|(truth, _)| *truth == diagnostic.truth)
        {
            group.push(diagnostic);
        } else {
            groups.push((diagnostic.truth, vec![diagnostic]));
        }
    }
    groups
}

fn write_header(html: &mut String) {
    html.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<title>Local box diagnostic</title>\n");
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
    html.push_str("<h1>Local box diagnostic</h1>\n");
    let _ = writeln!(
        html,
        "<p>Method C and the colour pipeline are unchanged. Crops are 4x; truth and candidate masks are {}x. Crops are posterised to {} bits per channel and masks to {} bits per channel.</p>",
        MASK_SCALE, CROP_BITS, MASK_BITS,
    );
}

fn write_image(
    html: &mut String,
    frame: &Frame,
    image_path: &Path,
    width: u32,
    height: u32,
    groups: &[(Rgb8, Vec<&BoxDiagnostic>)],
) -> Result<()> {
    let _ = writeln!(
        html,
        "<h2>Image: <code>{}</code> ({}x{})</h2>",
        image_path.display(),
        width,
        height,
    );

    for (truth, group) in groups {
        let truth_hex = hex_colour(*truth);
        let _ = writeln!(html, "<section>");
        let _ = writeln!(
            html,
            "<h2>Truth <span class=\"swatch\" style=\"background:{truth_hex}\"></span> {truth_hex}</h2>"
        );
        html.push_str("<table>\n<tr>");
        for (index, diagnostic) in group.iter().enumerate() {
            let _ = writeln!(
                html,
                "<th>Box {}: {},{} {}x{}</th>",
                index + 1,
                diagnostic.area.x,
                diagnostic.area.y,
                diagnostic.area.width,
                diagnostic.area.height
            );
        }
        html.push_str("</tr>\n<tr>");
        for diagnostic in group {
            html.push_str("<td>");
            write_box(html, diagnostic);
            html.push_str("</td>");
        }
        html.push_str("</tr>\n");

        if group.len() >= 2 {
            let first = group[0];
            let second = group[1];
            let difference = difference_rects(first.area, second.area);
            let difference_pixels: u64 = difference
                .iter()
                .map(|rect| u64::from(rect.width) * u64::from(rect.height))
                .sum();
            let difference_crop =
                render_difference(frame, first, second, &difference, width, height)?;
            let _ = writeln!(
                html,
                "<tr><th colspan=\"{}\">Difference: box 1 minus box 2 ({} pixels)</th></tr>",
                group.len(),
                difference_pixels
            );
            let _ = writeln!(
                html,
                "<tr><td colspan=\"{}\"><figure><img src=\"{}\" alt=\"box 1 minus box 2 difference\"><figcaption>Box 1 yellow, box 2 green, box 1 minus box 2 red; ring outer boundary blue</figcaption></figure><p>{}</p></td></tr>",
                group.len(),
                difference_crop,
                difference
                    .iter()
                    .map(|rect| format!("{}x{} at {},{}", rect.width, rect.height, rect.x, rect.y))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
        }
        html.push_str("</table>\n</section>\n");
    }
    Ok(())
}

fn write_box(html: &mut String, diagnostic: &BoxDiagnostic) {
    let truth_hex = hex_colour(diagnostic.truth);
    let _ = writeln!(
        html,
        "<figure><img src=\"{}\" alt=\"box crop\"><figcaption>Crop 4x nearest-neighbour; ring outer boundary blue, box yellow</figcaption></figure>",
        diagnostic.crop
    );
    let _ = writeln!(
        html,
        "<figure><img src=\"{}\" alt=\"truth {truth_hex} mask\"><figcaption>Pixels within {CORRECT_CHANNEL_TOLERANCE} per channel of truth, magenta</figcaption></figure>",
        diagnostic.truth_mask
    );
    html.push_str("<table>\n");
    html.push_str(
        "<tr><th>#</th><th>swatch</th><th>hex</th><th>inside share</th><th>ring share</th><th>score</th><th>stroke</th><th>Method C</th><th>mask</th></tr>\n",
    );
    for (index, candidate) in diagnostic.candidates.iter().enumerate() {
        let hex = hex_colour(candidate.colour);
        let _ = writeln!(
            html,
            "<tr><td>{}</td><td><span class=\"swatch\" style=\"background:{hex}\"></span></td><td>{hex}</td><td>{:.3}</td><td>{:.3}</td><td>{:.3}</td><td>{}</td><td>{}</td><td><img src=\"{}\" alt=\"candidate {hex} mask\"></td></tr>",
            index + 1,
            candidate.inside_share,
            candidate.ring_share,
            candidate.score,
            if candidate.stroke { "yes" } else { "no" },
            candidate.removal.label(),
            candidate.mask,
        );
    }
    html.push_str("</table>\n");

    let a_swatch = swatch(diagnostic.method_a.colour);
    let a_hex = diagnostic
        .method_a
        .colour
        .map_or_else(|| "none".to_string(), hex_colour);
    let _ = writeln!(
        html,
        "<p>Method A: {a_swatch}{a_hex} {} (correct: {})</p>",
        diagnostic.method_a.confidence.label(),
        if diagnostic.a_correct { "yes" } else { "no" },
    );
    let c_swatch = swatch(diagnostic.method_c.estimate.colour);
    let c_hex = diagnostic
        .method_c
        .estimate
        .colour
        .map_or_else(|| "none".to_string(), hex_colour);
    let _ = writeln!(
        html,
        "<p>Method C: {c_swatch}{c_hex} {} (correct: {})</p>",
        diagnostic.method_c.estimate.confidence.label(),
        if diagnostic.c_correct { "yes" } else { "no" },
    );
}

fn render_difference(
    frame: &Frame,
    first: &BoxDiagnostic,
    second: &BoxDiagnostic,
    difference: &[AreaBox],
    width: u32,
    height: u32,
) -> Result<String> {
    let union = union(first.area, second.area);
    let ring = ring_bounds(union, width, height);
    let mut scaled = render(frame, ring, first.area, None, CROP_BITS);
    draw_scaled_rect(&mut scaled, ring, second.area, SECOND_BOX_OUTLINE);
    for rect in difference {
        draw_scaled_rect(&mut scaled, ring, *rect, DIFFERENCE_OUTLINE);
    }
    png_data_uri(&scaled)
}

fn draw_scaled_rect(image: &mut RgbImage, ring: AreaBox, area: AreaBox, colour: [u8; 3]) {
    let x = (area.x - ring.x) * SCALE;
    let y = (area.y - ring.y) * SCALE;
    draw_rect(image, x, y, area.width * SCALE, area.height * SCALE, colour);
}

fn union(a: AreaBox, b: AreaBox) -> AreaBox {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    AreaBox {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
        angle: 0.0,
    }
}

fn difference_rects(a: AreaBox, b: AreaBox) -> Vec<AreaBox> {
    let ax1 = i64::from(a.x);
    let ay1 = i64::from(a.y);
    let ax2 = ax1 + i64::from(a.width);
    let ay2 = ay1 + i64::from(a.height);
    let bx1 = i64::from(b.x);
    let by1 = i64::from(b.y);
    let bx2 = bx1 + i64::from(b.width);
    let by2 = by1 + i64::from(b.height);

    let mut rects = Vec::new();
    let top_end = ay2.min(by1);
    if top_end > ay1 {
        rects.push(AreaBox {
            x: a.x,
            y: a.y,
            width: a.width,
            height: (top_end - ay1) as u32,
            angle: 0.0,
        });
    }
    let bottom_start = ay1.max(by2);
    if ay2 > bottom_start {
        rects.push(AreaBox {
            x: a.x,
            y: bottom_start as u32,
            width: a.width,
            height: (ay2 - bottom_start) as u32,
            angle: 0.0,
        });
    }
    let mid_top = ay1.max(by1);
    let mid_bottom = ay2.min(by2);
    if mid_bottom > mid_top {
        let left_end = ax2.min(bx1);
        if left_end > ax1 {
            rects.push(AreaBox {
                x: a.x,
                y: mid_top as u32,
                width: (left_end - ax1) as u32,
                height: (mid_bottom - mid_top) as u32,
                angle: 0.0,
            });
        }
        let right_start = ax1.max(bx2);
        if ax2 > right_start {
            rects.push(AreaBox {
                x: right_start as u32,
                y: mid_top as u32,
                width: (ax2 - right_start) as u32,
                height: (mid_bottom - mid_top) as u32,
                angle: 0.0,
            });
        }
    }
    rects
}
