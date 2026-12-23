//! Every verdict of the drawn sets and the corpus, for "Two lines in one box" in
//! `docs/DETECTOR-EVAL.md`. `two-lines.py` compares two runs, one with the core of
//! `main` and one with the change, and judges the registered rules.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use anyhow::{Context, Result};
use core_probe::flat::probe::empty_band;
use core_probe::{
    AreaBox, AreaMemory, FlatConfig, FlatError, Frame, Rgb8, Status, check_flat_again,
};
use serde::Serialize;

use crate::colour_box_robustness::{Perturbation, cached_model_output, perturb};
use crate::colour_eval::{best_model_match, load_images, model_boxes};
use crate::confirm_limit::load_rgba;
use crate::sure_count::{Case, Given, Way, flat_area, on_threads, read_cases, ways_for};

#[derive(Debug, Serialize)]
struct Row {
    name: String,
    file: &'static str,
    #[serde(rename = "box")]
    box_kind: String,
    group: String,
    font: String,
    size: String,
    given: &'static str,
    hidden: bool,
    truth_fails: Option<bool>,
    status: &'static str,
    reason: Option<String>,
    failing_pct: f64,
    /// Everything measured, without the verdict, its reason and its note.
    numbers: u64,
    /// Where the check for two lines fired: a row between them has no text.
    empty_band: Option<bool>,
}

fn check_one(
    frame: &Frame,
    file: &'static str,
    case: &Case,
    (given, given_name): Way,
    truth_fails: Option<bool>,
    memory: &mut AreaMemory,
) -> Result<Row> {
    let [x, y, width, height] = case.area;
    let bounds = AreaBox {
        x,
        y,
        width,
        height,
        angle: 0.0,
    };
    let mut row = Row {
        name: case.name.clone(),
        file,
        box_kind: case.box_kind.clone(),
        group: case.group.clone(),
        font: case.font.clone(),
        size: case.size.clone(),
        given: given_name,
        hidden: case.is_hidden(),
        truth_fails,
        status: "no High colour",
        reason: None,
        failing_pct: 0.0,
        numbers: 0,
        empty_band: None,
    };
    let Some(flat) = flat_area(frame, bounds, given, memory)? else {
        return Ok(row);
    };
    let mut result = match check_flat_again(frame, &[flat], &FlatConfig::default(), memory) {
        Ok(result) => result,
        Err(FlatError::NoBackgroundPixels { .. }) => {
            row.status = "no background";
            return Ok(row);
        }
        Err(error) => return Err(error.into()),
    };
    let finding = &mut result.areas[0].finding;
    row.status = finding.status.label();
    row.reason = finding.reason.map(|reason| format!("{reason:?}"));
    row.failing_pct = finding.failing_pct;
    finding.status = Status::Unverified;
    finding.failed = false;
    finding.reason = None;
    finding.note = None;
    let mut hasher = DefaultHasher::new();
    // Debug prints every digit of a number.
    format!("{:?} {:?}", result.areas, result.warnings).hash(&mut hasher);
    result.band_map.hash(&mut hasher);
    result.classification_map.hash(&mut hasher);
    row.numbers = hasher.finish();
    if row.reason.as_deref() == Some("OtherTextInArea") {
        row.empty_band = empty_band(frame, &flat, &FlatConfig::default(), memory);
    }
    Ok(row)
}

fn check_picture(
    folder: &Path,
    set: &str,
    file: &'static str,
    cases: &[&Case],
) -> Result<Vec<Row>> {
    let path = folder.join(set).join(format!("{}.{file}", cases[0].name));
    let (width, height, rgba) = load_rgba(&path).with_context(|| path.display().to_string())?;
    let frame = Frame::new(width, height, &rgba)?;
    let mut rows = Vec::new();
    for case in cases {
        let memory = &mut AreaMemory::default();
        for way in ways_for(set, case)? {
            let truth = Some(case.truth()?.1);
            rows.push(check_one(&frame, file, case, way, truth, memory)?);
        }
    }
    Ok(rows)
}

fn drawn(output: &Path, set: &str, threads: usize) -> Result<Vec<Row>> {
    let cases = read_cases(output, set)?;
    let mut pictures: BTreeMap<&str, Vec<&Case>> = BTreeMap::new();
    for case in &cases {
        pictures.entry(&case.name).or_default().push(case);
    }
    let mut jobs: Vec<(&Vec<&Case>, &'static str)> = (pictures.values())
        .flat_map(|cases| [(cases, "png"), (cases, "jpg")])
        .collect();
    // The largest first, so that no thread ends with a long one.
    jobs.sort_by_key(|(cases, _)| {
        let size = |case: &&Case| u64::from(case.area[2]) * u64::from(case.area[3]);
        std::cmp::Reverse(cases.iter().map(size).sum::<u64>())
    });
    on_threads(&jobs, threads, |&(cases, file)| {
        check_picture(output, set, file, cases)
    })
}

/// The 42 labelled boxes, and the model box of each line in its nine sizes.
fn corpus(repo_root: &Path, threads: usize) -> Result<Vec<Row>> {
    let images = load_images(repo_root)?;
    let output = cached_model_output(repo_root, &images)?;
    let mut jobs = Vec::new();
    for image in &images {
        let boxes = model_boxes(image, &output)?.context("no cached boxes")?;
        for (index, label) in image.labels.iter().enumerate() {
            let (width, height) = (image.width, image.height);
            let (_, _, area) = best_model_match(&boxes, label.area, width, height);
            let area = area.context("a labelled line has no model box")?;
            let mut areas = vec![("labelled", label.area)];
            areas.extend(
                Perturbation::ALL.map(|kind| (kind.label(), perturb(area, kind, width, height))),
            );
            jobs.push((image, index + 1, label.colour, areas));
        }
    }
    on_threads(&jobs, threads, |(image, line, colour, areas)| {
        let (width, height, rgba) = load_rgba(&image.path)?;
        let frame = Frame::new(width, height, &rgba)?;
        let colour = Rgb8::new(colour.r, colour.g, colour.b);
        let mut rows = Vec::new();
        for (kind, a) in areas {
            let case = Case::unknown(
                format!("{} line {line}", image.name),
                kind,
                [a.x, a.y, a.width, a.height],
            );
            let memory = &mut AreaMemory::default();
            for way in [
                (Given::Colour(colour), "typed"),
                (Given::Nothing, "estimated"),
            ] {
                rows.push(check_one(&frame, "", &case, way, None, memory)?);
            }
        }
        Ok(rows)
    })
}

/// Check whole sets, or `corpus`, and write the verdicts to the folder `run`.
///
/// # Errors
///
/// Returns an error for a set that was not drawn.
pub fn run(repo_root: &Path, run: &str, names: &[String]) -> Result<()> {
    let output = repo_root.join("target/detector-eval");
    let threads = std::thread::available_parallelism()?.get();
    let folder = output.join("two-lines").join(run);
    std::fs::create_dir_all(&folder)?;
    for name in names {
        let rows = if name == "corpus" {
            corpus(repo_root, threads)?
        } else {
            drawn(&output, name, threads)?
        };
        std::fs::write(
            folder.join(format!("{name}.json")),
            serde_json::to_string(&rows)?,
        )?;
        println!("{name}: {} checks", rows.len());
    }
    Ok(())
}
