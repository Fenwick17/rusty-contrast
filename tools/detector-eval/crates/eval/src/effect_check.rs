//! Scores option C of "Text with an outline, shadow or glow" in
//! `docs/DETECTOR-EVAL.md` on the sets that `effect-cases.py` draws, against the
//! truth that was committed before.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use contrasty_core::{FlatArea, FlatConfig, Frame, Rgb8, Status, check_effect};

use crate::confirm_limit::load_rgba;
use crate::sure_count::on_threads;

/// The registered choice for the smallest letter height.
const SMALLEST: [u32; 2] = [24, 48];
/// The one that the development set chose.
const CHOSEN: [u32; 1] = [24];

/// One row of the truth: a picture, a format and a box.
struct Case {
    name: String,
    group: String,
    case: String,
    format: String,
    box_kind: String,
    area: FlatArea,
    /// "pass", "fail" or "cant_confirm".
    answer: String,
    /// A solid outline without which the text fails, and with which it passes.
    rescued_by_outline: bool,
}

fn read_cases(path: &Path) -> Result<Vec<Case>> {
    let table = std::fs::read_to_string(path).context("reading the truth")?;
    let mut lines = table.lines();
    let names: Vec<&str> = lines.next().context("an empty truth")?.split(',').collect();
    (lines.map(|line| {
        let row: BTreeMap<&str, &str> = names.iter().copied().zip(line.split(',')).collect();
        ensure!(row.len() == names.len(), "a short row: {line}");
        let number = |name: &str| row[name].parse::<u32>().context(name.to_string());
        let share = |name: &str| row[name].parse::<f64>().context(name.to_string());
        let colour = Rgb8::from_hex(row["colour"])?;
        let area = FlatArea::new(
            number("x")?,
            number("y")?,
            number("w")?,
            number("h")?,
            colour,
        );
        Ok(Case {
            name: row["name"].to_string(),
            group: row["group"].to_string(),
            case: row["case"].to_string(),
            format: row["format"].to_string(),
            box_kind: row["box"].to_string(),
            area: area.with_outline(),
            answer: row["answer"].to_string(),
            rescued_by_outline: row["effect"] == "outline"
                && share("s1")? > 5.0
                && share("s2")? <= 5.0,
        })
    }))
    .collect()
}

/// The answer for one check with one smallest height.
struct Answer<'a> {
    case: &'a Case,
    smallest: u32,
    given: &'static str,
    status: Status,
    reason: String,
}

fn check_one<'a>(folder: &Path, case: &'a Case, heights: &[u32]) -> Result<Vec<Answer<'a>>> {
    let path = folder.join(format!("{}.{}", case.name, case.format));
    let (width, height, rgba) = load_rgba(&path).with_context(|| path.display().to_string())?;
    let frame = Frame::new(width, height, &rgba)?;
    let mut answers = Vec::new();
    for &smallest in heights {
        for (given, area) in [
            ("typed", case.area),
            ("estimated", case.area.with_estimated_colour()),
        ] {
            let checked = check_effect(&frame, &area, &FlatConfig::default(), smallest)?;
            answers.push(Answer {
                case,
                smallest,
                given,
                status: checked.status,
                reason: (checked.reason).map_or(String::new(), |reason| format!("{reason:?}")),
            });
        }
    }
    Ok(answers)
}

fn percent(part: usize, whole: usize) -> f64 {
    100.0 * part as f64 / whole.max(1) as f64
}

/// Print how one smallest height does against the registered rules.
fn judge(answers: &[&Answer], smallest: u32) {
    println!("\nsmallest letter height {smallest} px");
    for group in ["main", "near-limit", "wide"] {
        for answer in ["pass", "fail", "cant_confirm"] {
            let of: Vec<_> = (answers.iter())
                .filter(|it| it.case.group == group && it.case.answer == answer)
                .collect();
            if of.is_empty() {
                continue;
            }
            let got = |status| of.iter().filter(|it| it.status == status).count();
            let (pass, fail) = (got(Status::Pass), got(Status::Fail));
            println!(
                "  {group:10} should be {answer:12} {:5} checks: {pass:4} pass ({:5.1}%) {fail:4} fail ({:5.1}%)",
                of.len(),
                percent(pass, of.len()),
                percent(fail, of.len()),
            );
        }
        let others = answers
            .iter()
            .filter(|it| it.case.group == group && it.case.answer != "fail");
        let fails = others.clone().filter(|it| it.status == Status::Fail);
        let is_rescued = |it: &&&Answer| it.case.rescued_by_outline;
        println!(
            "  {group:10} wrong fail: {} of {} rescued by a solid outline, {} of {} that should not fail",
            fails.clone().filter(is_rescued).count(),
            others.clone().filter(is_rescued).count(),
            fails.count(),
            others.count(),
        );
    }
}

/// Score the development set, or the held-out set with the chosen height, and
/// write every answer to `target/detector-eval/effect-check.csv`, or to
/// `effect-check-held-out.csv`.
///
/// # Errors
///
/// Returns an error if the set was not drawn.
pub fn run(repo_root: &Path, held_out: bool) -> Result<()> {
    let (set, heights, answers_file): (_, &[u32], _) = if held_out {
        ("effect-held-out", &CHOSEN, "effect-check-held-out.csv")
    } else {
        ("effect-dev", &SMALLEST, "effect-check.csv")
    };
    let output = repo_root.join("target/detector-eval");
    let truth = repo_root.join(format!("tools/detector-eval/truth/{set}.csv"));
    let cases = read_cases(&truth)?;
    let folder = output.join(set);
    let threads = std::thread::available_parallelism()?.get();
    let jobs: Vec<&Case> = cases.iter().collect();
    let answers = on_threads(&jobs, threads, |&case| check_one(&folder, case, heights))?;

    let mut table =
        "smallest,given,name,group,case,format,box,rescued_by_outline,answer,status,reason\n"
            .to_string();
    for it in &answers {
        let Case {
            name,
            group,
            case,
            format,
            box_kind,
            rescued_by_outline,
            answer,
            ..
        } = it.case;
        writeln!(
            table,
            "{},{},{name},{group},{case},{format},{box_kind},{rescued_by_outline},{answer},{},{}",
            it.smallest,
            it.given,
            it.status.label(),
            it.reason,
        )?;
    }
    std::fs::write(output.join(answers_file), table)?;

    println!("{} checks of {set}", cases.len());
    for &smallest in heights {
        let (typed, estimated): (Vec<&Answer>, Vec<&Answer>) = (answers.iter())
            .filter(|it| it.smallest == smallest)
            .partition(|it| it.given == "typed");
        judge(&typed, smallest);
        let sure = (estimated.iter())
            .filter(|it| it.status != Status::Unverified)
            .count();
        println!(
            "  estimated colours with a verdict: {sure} of {}",
            estimated.len()
        );
    }
    Ok(())
}
