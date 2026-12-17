//! Ratio audit over the corpus (`docs/RATIO-AUDIT.md`). Read-only.
//!
//! For every labelled corpus line, the shipped measure runs on the labelled box
//! with the truth colour typed in (`estimated: false`, default settings). From
//! the classification map it then counts edge and blend pixels measured as
//! background and what excluding them would change, how much one pixel can
//! move the verdict, and which verdicts flip when the box moves by 1 or 2 px.
//!
//! Definitions, fixed before the run:
//! - near: a measured background pixel 3 or 4 px (Chebyshev) from a text pixel
//!   in the box, just outside the 2 px edge band;
//! - blend: a near pixel within RGB distance 12 of the segment from the truth
//!   colour to the per-channel median of the measured background, at most 0.9
//!   of the way to the background;
//! - one-pixel flip: one background pixel changing between pass and fail flips
//!   the 5% rule, or one pixel changing between text and not text flips the
//!   text-share rule;
//! - shifts: the box moved by 1 or 2 px left, right, up or down (8 moves).

use std::path::Path;

use anyhow::{Context, Result};
use contrasty_core::report::AreaBox;
use contrasty_core::{
    AreaMemory, CLASS_BACKGROUND, CLASS_TEXT, DEFAULT_MAX_TEXT_SHARE, FlatArea, FlatConfig, Frame,
    Rgb8, check_flat_again, contrast_ratio, hex_colour,
};
use detector_eval_corpus::decode_rgb;
use serde::Serialize;

use crate::colour_eval::load_images;

const NEAR_MIN: u32 = 3;
const NEAR_MAX: u32 = 4;
const BLEND_DISTANCE: f64 = 12.0;
const BLEND_MAX_T: f64 = 0.9;
const SHIFTS: [(i64, i64); 8] = [
    (-2, 0),
    (-1, 0),
    (1, 0),
    (2, 0),
    (0, -2),
    (0, -1),
    (0, 1),
    (0, 2),
];

#[derive(Debug, Clone, Copy, Serialize)]
struct Numbers {
    typical: f64,
    worst: f64,
    failing_pct: f64,
    fails: bool,
}

#[derive(Debug, Serialize)]
struct Shift {
    dx: i64,
    dy: i64,
    status: &'static str,
    typical: f64,
    failing_pct: f64,
}

#[derive(Debug, Serialize)]
struct LineAudit {
    image: String,
    line: usize,
    truth: String,
    area: [u32; 4],
    status: &'static str,
    reason: Option<String>,
    core: Numbers,
    /// Whether recomputing from the map with the one truth colour gives the
    /// core's numbers (it may not when the text changes colour).
    reproduced: bool,
    background: usize,
    near: usize,
    blend: usize,
    without_near: Option<Numbers>,
    without_blend: Option<Numbers>,
    worst_count: usize,
    second_worst: f64,
    failing: usize,
    /// Pixels that must change for the 5% rule to flip.
    pixels_to_flip_failing: usize,
    text_pixels: usize,
    box_pixels: u64,
    /// Pixels that must change for the text-share rule to flip.
    pixels_to_flip_text_share: u64,
    shifts: Vec<Shift>,
}

/// Run the audit and write `target/detector-eval/ratio-audit.json`.
///
/// # Errors
///
/// Returns an error if the corpus cannot be loaded or the core rejects a box.
pub fn run(repo_root: &Path) -> Result<()> {
    let config = FlatConfig::default();
    let mut lines = Vec::new();
    for image in load_images(repo_root)? {
        let rgb = decode_rgb(&image.path)?;
        let (width, height) = rgb.dimensions();
        let rgba: Vec<u8> = rgb.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        let frame = Frame::new(width, height, &rgba).context("frame")?;
        let mut memory = AreaMemory::default();
        for (index, label) in image.labels.iter().enumerate() {
            lines.push(audit_line(
                &frame,
                &image.name,
                index + 1,
                label.area,
                label.colour,
                &config,
                &mut memory,
            )?);
        }
    }
    let out_dir = repo_root.join("target/detector-eval");
    std::fs::create_dir_all(&out_dir)?;
    let out = out_dir.join("ratio-audit.json");
    std::fs::write(&out, serde_json::to_string_pretty(&lines)?)?;
    summarise(&lines);
    println!("wrote {}", out.display());
    Ok(())
}

fn audit_line(
    frame: &Frame,
    image: &str,
    line: usize,
    area: AreaBox,
    truth: Rgb8,
    config: &FlatConfig,
    memory: &mut AreaMemory,
) -> Result<LineAudit> {
    let flat = FlatArea::new(area.x, area.y, area.width, area.height, truth);
    let result = check_flat_again(frame, &[flat], config, memory)?;
    let finding = &result.areas[0].finding;
    let core = Numbers {
        typical: finding.median_ratio,
        worst: finding.worst_ratio,
        failing_pct: finding.failing_pct,
        fails: finding.failed,
    };

    // The box's classes, row by row.
    let width = frame.width() as usize;
    let class_at = |x: u32, y: u32| result.classification_map[y as usize * width + x as usize];
    let mut background: Vec<(u32, u32, Rgb8)> = Vec::new();
    let mut text_pixels = 0usize;
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            match class_at(x, y) {
                CLASS_BACKGROUND => {
                    let p = frame.pixel(x, y).context("pixel")?.rgb();
                    background.push((x, y, p));
                }
                CLASS_TEXT => text_pixels += 1,
                _ => {}
            }
        }
    }

    let all: Vec<f64> = background
        .iter()
        .map(|&(_, _, p)| contrast_ratio(truth, p))
        .collect();
    let mine = numbers(&all, config);
    let reproduced = mine.as_ref().is_some_and(|n| {
        (n.typical - core.typical).abs() < 1e-9
            && (n.worst - core.worst).abs() < 1e-9
            && (n.failing_pct - core.failing_pct).abs() < 1e-9
    });

    let median = median_colour(&background);
    let mut near_flags = Vec::with_capacity(background.len());
    let mut blend_flags = Vec::with_capacity(background.len());
    for &(x, y, p) in &background {
        let distance = text_distance(area, x, y, &class_at);
        let near = (NEAR_MIN..=NEAR_MAX).contains(&distance);
        let (d, t) = segment_distance(p, truth, median);
        near_flags.push(near);
        blend_flags.push(near && d <= BLEND_DISTANCE && t <= BLEND_MAX_T);
    }
    let keep = |flags: &[bool]| -> Vec<f64> {
        all.iter()
            .zip(flags)
            .filter(|(_, f)| !**f)
            .map(|(r, _)| *r)
            .collect()
    };
    let without_near = numbers(&keep(&near_flags), config);
    let without_blend = numbers(&keep(&blend_flags), config);

    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let worst = sorted.first().copied().unwrap_or(0.0);
    let worst_count = sorted.iter().take_while(|&&r| r == worst).count();
    let second_worst = sorted.get(worst_count).copied().unwrap_or(worst);
    let failing = sorted.iter().filter(|&&r| r < config.threshold).count();
    let n = background.len();
    // Pass needs failing <= limit, where failing_pct > 5 fails.
    let limit = (config.max_failing_pct / 100.0 * n as f64).floor() as usize;
    let pixels_to_flip_failing = if failing > limit {
        failing - limit
    } else {
        limit + 1 - failing
    };
    let box_pixels = u64::from(area.width) * u64::from(area.height);
    let text_limit = (DEFAULT_MAX_TEXT_SHARE * box_pixels as f64).floor() as u64;
    let text = text_pixels as u64;
    let pixels_to_flip_text_share = if text > text_limit {
        text - text_limit
    } else {
        text_limit + 1 - text
    };

    let mut shifts = Vec::new();
    for (dx, dy) in SHIFTS {
        let x = i64::from(area.x) + dx;
        let y = i64::from(area.y) + dy;
        if x < 0
            || y < 0
            || x + i64::from(area.width) > i64::from(frame.width())
            || y + i64::from(area.height) > i64::from(frame.height())
        {
            continue;
        }
        let moved = FlatArea::new(x as u32, y as u32, area.width, area.height, truth);
        let result = check_flat_again(frame, &[moved], config, memory)?;
        let f = &result.areas[0].finding;
        shifts.push(Shift {
            dx,
            dy,
            status: f.status.label(),
            typical: f.median_ratio,
            failing_pct: f.failing_pct,
        });
    }

    Ok(LineAudit {
        image: image.to_string(),
        line,
        truth: hex_colour(truth),
        area: [area.x, area.y, area.width, area.height],
        status: finding.status.label(),
        reason: finding.reason.map(|r| format!("{r:?}")),
        core,
        reproduced,
        background: n,
        near: near_flags.iter().filter(|f| **f).count(),
        blend: blend_flags.iter().filter(|f| **f).count(),
        without_near,
        without_blend,
        worst_count,
        second_worst,
        failing,
        pixels_to_flip_failing,
        text_pixels,
        box_pixels,
        pixels_to_flip_text_share,
        shifts,
    })
}

/// Typical, worst and failing share as the core computes them.
fn numbers(ratios: &[f64], config: &FlatConfig) -> Option<Numbers> {
    if ratios.is_empty() {
        return None;
    }
    let mut sorted = ratios.to_vec();
    sorted.sort_by(f64::total_cmp);
    let failing = sorted.iter().filter(|&&r| r < config.threshold).count();
    let failing_pct = 100.0 * failing as f64 / sorted.len() as f64;
    Some(Numbers {
        typical: percentile(&sorted, 0.5),
        worst: sorted[0],
        failing_pct,
        fails: failing_pct > config.max_failing_pct,
    })
}

/// Linear-interpolated percentile, the published definition the core uses.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = p * (sorted.len() - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    sorted[lower] + (rank - lower as f64) * (sorted[upper] - sorted[lower])
}

/// Chebyshev distance to the nearest text pixel in the box, capped at
/// `NEAR_MAX + 1`.
fn text_distance(area: AreaBox, x: u32, y: u32, class_at: &impl Fn(u32, u32) -> u8) -> u32 {
    for radius in 1..=NEAR_MAX {
        let x0 = x.saturating_sub(radius).max(area.x);
        let y0 = y.saturating_sub(radius).max(area.y);
        let x1 = (x + radius).min(area.x + area.width - 1);
        let y1 = (y + radius).min(area.y + area.height - 1);
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let on_ring = xx.abs_diff(x) == radius || yy.abs_diff(y) == radius;
                if on_ring && class_at(xx, yy) == CLASS_TEXT {
                    return radius;
                }
            }
        }
    }
    NEAR_MAX + 1
}

fn median_colour(pixels: &[(u32, u32, Rgb8)]) -> Rgb8 {
    let channel = |pick: fn(Rgb8) -> u8| -> u8 {
        let mut values: Vec<u8> = pixels.iter().map(|&(_, _, p)| pick(p)).collect();
        values.sort_unstable();
        values.get(values.len() / 2).copied().unwrap_or(0)
    };
    Rgb8::new(channel(|p| p.r), channel(|p| p.g), channel(|p| p.b))
}

/// Distance from `p` to the segment `a`-`b`, and how far along it (0 at `a`).
fn segment_distance(p: Rgb8, a: Rgb8, b: Rgb8) -> (f64, f64) {
    let v = |c: Rgb8| [f64::from(c.r), f64::from(c.g), f64::from(c.b)];
    let (p, a, b) = (v(p), v(a), v(b));
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let length = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if length == 0.0 {
        0.0
    } else {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / length).clamp(0.0, 1.0)
    };
    let d = [
        p[0] - (a[0] + t * ab[0]),
        p[1] - (a[1] + t * ab[1]),
        p[2] - (a[2] + t * ab[2]),
    ];
    ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), t)
}

fn summarise(lines: &[LineAudit]) {
    let flips = |n: Option<Numbers>, base: bool| n.is_some_and(|n| n.fails != base);
    let reproduced = lines.iter().filter(|l| l.reproduced).count();
    let near_flips = lines
        .iter()
        .filter(|l| flips(l.without_near, l.core.fails))
        .count();
    let blend_flips = lines
        .iter()
        .filter(|l| flips(l.without_blend, l.core.fails))
        .count();
    let unique_worst = lines.iter().filter(|l| l.worst_count == 1).count();
    let one_pixel = lines
        .iter()
        .filter(|l| l.pixels_to_flip_failing == 1)
        .count();
    let shift_flips: usize = lines
        .iter()
        .map(|l| l.shifts.iter().filter(|s| s.status != l.status).count())
        .sum();
    let shifts: usize = lines.iter().map(|l| l.shifts.len()).sum();
    println!(
        "{} lines; reproduced {reproduced}; verdict flips without near {near_flips}, without blend {blend_flips}",
        lines.len()
    );
    println!(
        "worst set by one pixel {unique_worst}; one-pixel failing flips {one_pixel}; shift flips {shift_flips} of {shifts}"
    );
}
