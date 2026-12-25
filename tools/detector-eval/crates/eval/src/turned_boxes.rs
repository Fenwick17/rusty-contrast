//! The boxes of "Turned boxes from Find text" in `docs/DETECTOR-EVAL.md`: today's,
//! and turned ones at both registered thresholds, with the colour and the verdict of
//! each. `slant-score.py` writes the list of pictures and judges the result.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use contrasty_core::{
    AreaBox, AreaMemory, DetectorParams, FlatArea, FlatConfig, FlatError, Frame, ModelBox, Rgb8,
    boxes_from_map, check_flat_again, estimate_area_colour,
};
use serde::{Deserialize, Serialize};

use crate::confirm_limit::load_rgba;
use crate::sure_count::on_threads;
use crate::tally::{Estimated, estimated};

/// Today's boxes, then the registered choice for the turning threshold in degrees.
const THRESHOLDS: [Option<f64>; 3] = [None, Some(3.0), Some(5.0)];
/// The box step is timed this many times, and the middle time is kept.
const TIMES: usize = 5;

/// A picture and what the app gave for it in Chromium.
#[derive(Deserialize)]
struct Picture {
    name: String,
    path: PathBuf,
    map: PathBuf,
    /// The size of the map.
    input: (u32, u32),
    /// The app's own boxes.
    boxes: Vec<ModelBox>,
    /// The true text colour, if one is known for the whole picture.
    colour: Option<String>,
}

#[derive(Serialize)]
struct Checked {
    #[serde(rename = "box")]
    found: ModelBox,
    /// The verdict in the true colour, or without one in the best guess.
    typed: Option<&'static str>,
    estimated: Option<Estimated>,
}

#[derive(Serialize)]
struct Answer {
    name: String,
    /// 0 for today's boxes.
    threshold: f64,
    /// The boxes as the app gives them to the page.
    json: String,
    is_app: bool,
    milliseconds: f64,
    boxes: Vec<Checked>,
    /// The boxes in a picture with room on every side, where every turned box fits.
    with_room: Vec<ModelBox>,
}

fn read_map(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    let (values, rest) = bytes.as_chunks::<4>();
    ensure!(rest.is_empty(), "{}: a cut map", path.display());
    Ok(values
        .iter()
        .map(|&value| f32::from_le_bytes(value))
        .collect())
}

/// The page's rounding, `clampArea` in `web/state.js`.
fn page_box(found: &ModelBox, size: (u32, u32)) -> AreaBox {
    let whole =
        |value: f64, least: u32, most: u32| (value.round().max(0.0) as u32).clamp(least, most);
    let width = whole(found.width, 1, size.0);
    let height = whole(found.height, 1, size.1);
    AreaBox {
        x: whole(found.x, 0, size.0 - width),
        y: whole(found.y, 0, size.1 - height),
        width,
        height,
        angle: found.angle,
    }
}

fn check(
    frame: &Frame,
    area: AreaBox,
    truth: Option<Rgb8>,
) -> Result<(Option<&'static str>, Option<Estimated>)> {
    let memory = &mut AreaMemory::default();
    let given = match truth {
        Some(colour) => Some(colour),
        None => {
            let guess = estimate_area_colour(frame, area, memory)?;
            guess
                .colour
                .or_else(|| guess.candidates.first().map(|it| it.colour))
        }
    };
    let Some(colour) = given else {
        return Ok((None, None));
    };
    let config = FlatConfig::default();
    let flat =
        FlatArea::new(area.x, area.y, area.width, area.height, colour).with_angle(area.angle);
    let typed = match check_flat_again(frame, &[flat], &config, memory) {
        Ok(result) => result.areas[0].finding.status.label(),
        Err(FlatError::NoBackgroundPixels { .. }) => "no background",
        Err(error) => return Err(error.into()),
    };
    Ok((
        Some(typed),
        Some(estimated(frame, area, colour, &config, memory)?),
    ))
}

/// The map with an empty copy of itself on every side.
fn add_room(map: &[f32], (width, height): (u32, u32)) -> Vec<f32> {
    let (width, height) = (width as usize, height as usize);
    let mut roomy = vec![0.0; 9 * map.len()];
    for (y, row) in map.chunks_exact(width).enumerate() {
        let start = (height + y) * 3 * width + width;
        roomy[start..start + width].copy_from_slice(row);
    }
    roomy
}

fn answers(picture: &Picture) -> Result<Vec<Answer>> {
    let map = read_map(&picture.map)?;
    let input = picture.input;
    let (width, height, rgba) = load_rgba(&picture.path)?;
    let frame = Frame::new(width, height, &rgba)?;
    let truth = picture.colour.as_deref().map(Rgb8::from_hex).transpose()?;
    let roomy = add_room(&map, input);
    let mut answers = Vec::new();
    for threshold in THRESHOLDS {
        let mut params = DetectorParams::default();
        params.turn_threshold = threshold;
        let mut times = Vec::new();
        let mut boxes = Vec::new();
        for _ in 0..TIMES {
            let start = Instant::now();
            boxes = boxes_from_map(&map, input.0, input.1, width, height, params)?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let with_room = boxes_from_map(
            &roomy,
            3 * input.0,
            3 * input.1,
            3 * width,
            3 * height,
            params,
        )?
        .into_iter()
        .map(|found| ModelBox {
            x: found.x - f64::from(width),
            y: found.y - f64::from(height),
            ..found
        })
        .collect();
        let json = serde_json::to_string(&boxes)?;
        let is_app = boxes == picture.boxes;
        let boxes = (boxes.into_iter())
            .map(|found| {
                let (typed, estimated) = check(&frame, page_box(&found, (width, height)), truth)?;
                Ok(Checked {
                    found,
                    typed,
                    estimated,
                })
            })
            .collect::<Result<_>>()?;
        answers.push(Answer {
            name: picture.name.clone(),
            threshold: threshold.unwrap_or(0.0),
            json,
            is_app,
            milliseconds: times[TIMES / 2],
            boxes,
            with_room,
        });
    }
    Ok(answers)
}

/// Read the list of pictures and write every box, colour and verdict.
///
/// # Errors
///
/// Returns an error if a picture or its map cannot be read.
pub fn run(list: &Path, output: &Path) -> Result<()> {
    let pictures: Vec<Picture> = serde_json::from_str(&std::fs::read_to_string(list)?)?;
    let threads = std::thread::available_parallelism()?.get();
    let all = on_threads(&pictures, threads, answers)?;
    std::fs::write(output, serde_json::to_string(&all)?)?;
    println!("{} pictures", pictures.len());
    Ok(())
}
