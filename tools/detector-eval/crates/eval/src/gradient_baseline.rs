//! Gradient text on photos, next to the truth of `gradient-truth.py`
//! (`docs/GRADIENT-BASELINE.md`). Read-only. Only the estimated route is scored.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use contrasty_core::report::{AreaBox, TextColoursReport};
use contrasty_core::{
    AreaMemory, FlatArea, FlatConfig, Frame, GradientPart, Rgb8, TextColourConfidence,
    check_flat_again, estimate_area_colour, hex_colour,
};
use serde::{Deserialize, Serialize};

use crate::background_audit::write;
use crate::confirm_limit::load_areas;
use crate::tally::{Tally, answer, gradient_answer, outcome};
use crate::thin_truth::{COPIES, Picture, THRESHOLDS, read, saved_again};

#[derive(Debug, Deserialize)]
struct Case {
    image: String,
    file: String,
    change: String,
    from: String,
    to: String,
    /// The colours of the first and last eighth of the letters.
    ends: [String; 2],
    text_box: [u32; 4],
    boxes: Vec<CaseBox>,
}

#[derive(Debug, Deserialize)]
struct CaseBox {
    name: String,
    area: [u32; 4],
    truth: CaseTruth,
}

#[derive(Debug, Deserialize)]
struct CaseTruth {
    #[serde(rename = "4.5")]
    normal: Share,
    #[serde(rename = "3.0")]
    large: Share,
}

#[derive(Debug, Deserialize)]
struct Share {
    failing_pct: f64,
}

/// The two colours the page shows, next to the true ones.
#[derive(Debug, Serialize)]
struct Colours {
    found: TextColoursReport,
    right_direction: bool,
    /// Levels above (or below) the very ends of the gradient: red, green, blue.
    off_ends: [[i32; 3]; 2],
    /// The same for the first and last eighth of the letters.
    off_eighths: [[i32; 3]; 2],
}

#[derive(Debug, Serialize)]
struct Check {
    threshold: f64,
    status: &'static str,
    outcome: &'static str,
    /// "right High" is High with a right verdict.
    answer: &'static str,
    reason: Option<String>,
    typical: f64,
    worst: f64,
    failing_pct: f64,
    /// `None` when the page shows one colour only.
    colours: Option<Colours>,
    /// The background next to each third of the gradient.
    gradient_parts: Vec<GradientPart>,
}

#[derive(Debug, Serialize)]
struct Scored {
    image: String,
    quality: Option<u8>,
    name: String,
    area: [u32; 4],
    /// The box next to the text: pixels left, above, right and below it. Less than 0 cuts it.
    room: [i64; 4],
    confidence: &'static str,
    /// The one colour the page fills in when it is High.
    colour: Option<String>,
    suggestions: Vec<String>,
    /// The colours of a gradient that come with the estimate.
    text_colours: Option<TextColoursReport>,
    /// Empty when the colour is not High: the page then has nothing to measure.
    checks: Vec<Check>,
}

/// How much further the box reaches than the text: left, top, right, bottom.
fn room([x, y, w, h]: [u32; 4], [tx, ty, tw, th]: [u32; 4]) -> [i64; 4] {
    let [x, y, w, h, tx, ty, tw, th] = [x, y, w, h, tx, ty, tw, th].map(i64::from);
    [tx - x, ty - y, x + w - tx - tw, y + h - ty - th]
}

fn above(found: &str, truth: &str) -> Result<[i32; 3]> {
    let (found, truth) = (Rgb8::from_hex(found)?, Rgb8::from_hex(truth)?);
    Ok([(found.r, truth.r), (found.g, truth.g), (found.b, truth.b)]
        .map(|(found, truth)| i32::from(found) - i32::from(truth)))
}

fn compare(found: TextColoursReport, case: &Case) -> Result<Colours> {
    let change = serde_json::to_value(found.change)?;
    Ok(Colours {
        right_direction: change == case.change.as_str(),
        off_ends: [above(&found.from, &case.from)?, above(&found.to, &case.to)?],
        off_eighths: [
            above(&found.from, &case.ends[0])?,
            above(&found.to, &case.ends[1])?,
        ],
        found,
    })
}

fn score(
    seen: &Picture,
    case: &Case,
    part: &CaseBox,
    config: &FlatConfig,
    quality: Option<u8>,
) -> Result<Scored> {
    let frame = Frame::new(seen.width, seen.height, &seen.rgba)?;
    let [x, y, width, height] = part.area;
    let area = AreaBox {
        x,
        y,
        width,
        height,
        angle: 0.0,
    };
    let mut memory = AreaMemory::default();
    let found = estimate_area_colour(&frame, area, &mut memory)?;
    // The page only fills in a High colour, and measures nothing without one.
    let high = (found.colour).filter(|_| found.confidence == TextColourConfidence::High);
    let mut checks = Vec::new();
    for threshold in THRESHOLDS {
        let Some(colour) = high else { break };
        let mut config = *config;
        config.threshold = threshold;
        let flat = FlatArea::new(x, y, width, height, colour).with_estimated_colour();
        let result = check_flat_again(&frame, &[flat], &config, &mut memory)?;
        let f = &result.areas[0].finding;
        let truth = if threshold == 3.0 {
            &part.truth.large
        } else {
            &part.truth.normal
        };
        let outcome = outcome(f.status.label(), truth.failing_pct);
        checks.push(Check {
            threshold,
            status: f.status.label(),
            outcome,
            answer: gradient_answer(answer(found.confidence, high, colour), Some(outcome)),
            reason: f.reason.map(|reason| format!("{reason:?}")),
            typical: f.median_ratio,
            worst: f.worst_ratio,
            failing_pct: f.failing_pct,
            colours: (f.text_colours)
                .map(|colours| compare(colours.into(), case))
                .transpose()?,
            gradient_parts: f.gradient_parts.into_iter().flatten().collect(),
        });
    }
    Ok(Scored {
        image: case.image.clone(),
        quality,
        name: part.name.clone(),
        area: part.area,
        room: room(part.area, case.text_box),
        confidence: found.confidence.label(),
        colour: found.colour.map(hex_colour),
        suggestions: (found.candidates.iter())
            .map(|c| hex_colour(c.colour))
            .collect(),
        text_colours: found.text_colours.map(TextColoursReport::from),
        checks,
    })
}

fn picture(repo_root: &Path, dir: &Path, case: &Case) -> Result<Vec<Scored>> {
    let (config, areas) = load_areas(&dir.join(format!("{}.areas.json", case.file)))?;
    for part in case.boxes.iter().filter(|part| part.name == "model") {
        ensure!(
            areas
                .iter()
                .any(|a| [a.x, a.y, a.width, a.height] == part.area),
            "the model box of {} is not in its areas file",
            case.image
        );
    }
    let mut scored = Vec::new();
    for quality in std::iter::once(None).chain(COPIES.map(Some)) {
        let seen = match quality {
            Some(quality) => saved_again(repo_root, &dir.join(&case.file), quality)?,
            None => read(dir, &case.file)?,
        };
        for part in &case.boxes {
            scored.push(score(&seen, case, part, &config, quality)?);
        }
    }
    Ok(scored)
}

/// Score the pictures in `dir` and write `gradient-baseline.json`, or with
/// `held_out` those of `truth-held-out.json` and `gradient-baseline-held-out.json`.
///
/// # Errors
///
/// Returns an error if the truth, a picture or an areas file cannot be read.
pub fn run(repo_root: &Path, dir: &Path, held_out: bool) -> Result<()> {
    let (truth, name) = if held_out {
        ("truth-held-out.json", "gradient-baseline-held-out.json")
    } else {
        ("truth.json", "gradient-baseline.json")
    };
    let truth = repo_root
        .join("target/detector-eval/gradient-baseline")
        .join(truth);
    let truth = std::fs::read_to_string(truth).context("run gradient-truth.py first")?;
    let cases: Vec<Case> = serde_json::from_str(&truth)?;
    let scored = std::thread::scope(|scope| {
        let running: Vec<_> = (cases.iter())
            .map(|case| scope.spawn(move || picture(repo_root, dir, case)))
            .collect();
        (running.into_iter())
            .map(|one| one.join().expect("a picture was not scored"))
            .collect::<Result<Vec<_>>>()
    })?;
    let scored: Vec<Scored> = scored.into_iter().flatten().collect();
    let mut tally = Tally::default();
    for one in &scored {
        let copy = one
            .quality
            .map_or("as it is".to_string(), |q| format!("quality {q}"));
        for threshold in THRESHOLDS {
            let row = format!("{copy}, {} box, {threshold}:1", one.name);
            match one.checks.iter().find(|c| c.threshold == threshold) {
                Some(check) => {
                    tally.add(&row, check.outcome);
                    tally.add(&row, check.answer);
                }
                None => tally.add(
                    &row,
                    if one.colour.is_some() {
                        crate::tally::LOW
                    } else {
                        crate::tally::NO_COLOUR
                    },
                ),
            }
        }
    }
    tally.print();
    write(repo_root, name, &scored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_counted_on_each_side() {
        // Text from 10 to 30 and 20 to 25; box from 7 to 28 and 20 to 29.
        assert_eq!(room([7, 20, 21, 9], [10, 20, 20, 5]), [3, 0, -2, 4]);
    }

    #[test]
    fn colour_errors_have_a_sign() {
        assert_eq!(above("#ff0a00", "#f00c00").unwrap(), [15, -2, 0]);
        assert!(above("red", "#000000").is_err());
    }
}
