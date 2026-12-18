//! Edge band diagnosis (`docs/EDGE-BAND-DIAGNOSIS.md`). Read-only.
//!
//! [`run`] checks every corpus line and the H1/H2 lines with edge bands of 2 px
//! (shipped) to 6 px and stores each box with its classes, for `edge-band.py`.
//! [`run_sets`] checks the drawn pictures of the background audit with 2, 3 and
//! 4 px. The band is the public setting `edge_radius`; the core is not changed.

use std::path::Path;

use anyhow::{Context, Result};
use contrasty_core::{
    AreaMemory, CLASS_BACKGROUND, FlatArea, FlatConfig, FlatError, FlatResult, Frame, Rgb8,
    check_flat_again, hex_colour,
};
use serde::Serialize;

use crate::background_audit::{Drawn, Photo, load_photos, share_out, write};
use crate::confirm_limit::load_rgba;

const BANDS: [u32; 5] = [2, 3, 4, 5, 6];
const SET_BANDS: [u32; 3] = [2, 3, 4];
/// Pixels stored round each box.
const MARGIN: u32 = 16;

#[derive(Debug, Clone, Serialize)]
struct Band {
    band: u32,
    status: &'static str,
    reason: Option<String>,
    typical: f64,
    worst: f64,
    failing_pct: f64,
    background: usize,
}

#[derive(Debug, Serialize)]
struct Line {
    image: String,
    line: u32,
    image_size: [u32; 2],
    truth: String,
    threshold: f64,
    area: [u32; 4],
    /// The stored crop: x, y, width, height.
    crop: [u32; 4],
    bands: Vec<Band>,
}

/// Check with one band. `None` when no background is left to measure. The
/// `memory` may be shared by the bands: what it keeps of the text does not
/// depend on the band, and whole answers are kept by their settings.
fn check(
    frame: &Frame,
    area: FlatArea,
    config: &FlatConfig,
    band: u32,
    memory: &mut AreaMemory,
) -> Result<Option<FlatResult>> {
    let mut config = *config;
    config.edge_radius = band;
    match check_flat_again(frame, &[area], &config, memory) {
        Err(FlatError::NoBackgroundPixels { .. }) => Ok(None),
        result => Ok(Some(result?)),
    }
}

fn summary(result: Option<&FlatResult>, band: u32) -> Band {
    let Some(result) = result else {
        return Band {
            band,
            status: "no background",
            reason: None,
            typical: 0.0,
            worst: 0.0,
            failing_pct: 0.0,
            background: 0,
        };
    };
    let f = &result.areas[0].finding;
    Band {
        band,
        status: f.status.label(),
        reason: f.reason.map(|r| format!("{r:?}")),
        typical: f.median_ratio,
        worst: f.worst_ratio,
        failing_pct: f.failing_pct,
        background: f.background_pixel_count,
    }
}

fn check_line(photo: &Photo, index: usize, out: &Path) -> Result<Line> {
    let frame = Frame::new(photo.width, photo.height, &photo.rgba)?;
    let (line, a, truth) = photo.lines[index];
    let area = FlatArea::new(a.x, a.y, a.width, a.height, truth);
    let (x0, y0) = (a.x.saturating_sub(MARGIN), a.y.saturating_sub(MARGIN));
    let x1 = (a.x + a.width + MARGIN).min(photo.width);
    let y1 = (a.y + a.height + MARGIN).min(photo.height);
    let mut memory = AreaMemory::default();
    let mut bands = Vec::new();
    for band in BANDS {
        let result = check(&frame, area, &photo.config, band, &mut memory)?;
        if let (Some(result), true) = (&result, band == BANDS[0]) {
            // Five bytes a pixel: red, green, blue, class, band.
            let mut bytes = Vec::new();
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = y as usize * photo.width as usize + x as usize;
                    bytes.extend_from_slice(&photo.rgba[i * 4..i * 4 + 3]);
                    bytes.push(result.classification_map[i]);
                    bytes.push(result.band_map[i]);
                }
            }
            std::fs::write(out.join(format!("{}-{line}.bin", photo.name)), bytes)?;
        }
        bands.push(summary(result.as_ref(), band));
    }
    Ok(Line {
        image: photo.name.clone(),
        line,
        image_size: [photo.width, photo.height],
        truth: hex_colour(truth),
        threshold: photo.config.threshold,
        area: [a.x, a.y, a.width, a.height],
        crop: [x0, y0, x1 - x0, y1 - y0],
        bands,
    })
}

/// Check every line with every band and write `edge-band.json` and the crops.
///
/// # Errors
///
/// Returns an error if an input cannot be read or the core rejects a box.
pub fn run(repo_root: &Path, dir: &Path) -> Result<()> {
    let out = repo_root.join("target/detector-eval/edge-band");
    std::fs::create_dir_all(&out)?;
    let photos = load_photos(repo_root, dir)?;
    let jobs: Vec<(&Photo, usize)> = (photos.iter())
        .flat_map(|photo| (0..photo.lines.len()).map(move |line| (photo, line)))
        .collect();
    let lines = share_out(&jobs, |&(photo, line)| check_line(photo, line, &out))?;
    write(repo_root, "edge-band.json", &lines)
}

#[derive(Debug, Serialize)]
struct DrawnBands {
    case: Drawn,
    extension: &'static str,
    /// True background pixels (more than 2 px from a letter) left out, by band.
    background_left_out: Vec<usize>,
    true_background: usize,
    bands: Vec<Band>,
}

/// Check the drawn cases with every band and write `edge-band-sets.json`.
///
/// # Errors
///
/// Returns an error if `background-truth.py` was not run or a picture cannot be
/// read.
pub fn run_sets(repo_root: &Path) -> Result<()> {
    let out = repo_root.join("target/detector-eval");
    let maps = out.join("background-audit");
    let cases: Vec<Drawn> = serde_json::from_str(
        &std::fs::read_to_string(maps.join("truth.json"))
            .context("reading truth.json; run background-truth.py first")?,
    )?;
    let mut jobs: Vec<(&Drawn, &'static str)> = (cases.iter())
        .flat_map(|case| [(case, "png"), (case, "jpg")])
        .collect();
    // The largest boxes first, so that no thread ends with a long one.
    jobs.sort_by_key(|(case, _)| std::cmp::Reverse(case.area[2] * case.area[3]));
    let results = share_out(&jobs, |&(case, extension)| {
        let picture = out
            .join(&case.set)
            .join(format!("{}.{extension}", case.name));
        let (width, height, rgba) = load_rgba(&picture)?;
        let frame = Frame::new(width, height, &rgba)?;
        let [x, y, w, h] = case.area;
        let area = FlatArea::new(x, y, w, h, Rgb8::from_hex(&case.colour)?);
        let kinds = match &case.kinds {
            Some(name) => Some(load_rgba(&maps.join(name))?.2),
            None => None,
        };
        let inside = |i: usize| {
            let (px, py) = ((i % width as usize) as u32, (i / width as usize) as u32);
            px >= x && px < x + w && py >= y && py < y + h
        };
        let is_background: Vec<bool> = (kinds.iter().flat_map(|k| k.chunks(4)).enumerate())
            .map(|(i, kind)| kind[0] == 255 && inside(i))
            .collect();
        let mut memory = AreaMemory::default();
        let mut bands = Vec::new();
        let mut background_left_out = Vec::new();
        for band in SET_BANDS {
            let result = check(&frame, area, &FlatConfig::default(), band, &mut memory)?;
            bands.push(summary(result.as_ref(), band));
            background_left_out.push(result.map_or(0, |result| {
                (is_background.iter().zip(&result.classification_map))
                    .filter(|&(&background, &class)| background && class != CLASS_BACKGROUND)
                    .count()
            }));
        }
        Ok(DrawnBands {
            case: case.clone(),
            extension,
            background_left_out,
            true_background: is_background.iter().filter(|&&b| b).count(),
            bands,
        })
    })?;
    write(repo_root, "edge-band-sets.json", &results)
}
