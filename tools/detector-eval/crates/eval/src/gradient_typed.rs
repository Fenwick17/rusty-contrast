//! Typed gradients ("Typed gradients (G1)" in `docs/DETECTOR-EVAL.md`).
//!
//! `run` scores the gradient pictures with the colours they were drawn with
//! (rules 3 and 6) and the wrong way round (rule 4), next to the truth of
//! `gradient-truth.py`. `run_sets` does the drawn sets (rule 5), and with
//! `held_out` the drawn set `gradient-held-out` (rule 6 of round 2).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use contrasty_core::{
    FlatArea, FlatAreaFinding, FlatConfig, Frame, Gradient, GradientDirection, Rgb8, analyse_flat,
};
use serde::{Deserialize, Serialize};

use crate::background_audit::write;
use crate::tally::{Tally, outcome};
use crate::thin_truth::{COPIES, Picture, THRESHOLDS, read, saved_again};

#[derive(Debug, Deserialize)]
struct Case {
    image: String,
    file: String,
    change: String,
    from: String,
    to: String,
    /// The stated gradient runs the other way than the drawn one.
    turned: bool,
    boxes: Vec<CaseBox>,
}

#[derive(Debug, Deserialize)]
struct CaseBox {
    name: String,
    area: [u32; 4],
    truth: Truth,
}

#[derive(Debug, Deserialize)]
struct Truth {
    typical: f64,
    worst: f64,
    #[serde(rename = "4.5")]
    normal: Share,
    #[serde(rename = "3.0")]
    large: Share,
}

#[derive(Debug, Deserialize)]
struct Share {
    failing_pct: f64,
}

#[derive(Debug, Serialize)]
struct Checked {
    image: String,
    quality: Option<u8>,
    name: String,
    threshold: f64,
    /// Typed the other way round than drawn.
    swapped: bool,
    status: &'static str,
    reason: Option<String>,
    outcome: &'static str,
    failing_pct: f64,
    typical: f64,
    worst: f64,
    true_failing_pct: f64,
    true_typical: f64,
    true_worst: f64,
    seen: Option<[String; 2]>,
    /// What is further from the truth than rule 3 allows.
    missed: Vec<&'static str>,
}

/// Differences of floating point numbers are this far off, so a number on a
/// limit of rule 3 is within it.
const ROUNDING: f64 = 1e-9;

/// What rule 3 does not allow, with the failing share, typical and worst ratio.
fn missed(outcome: &str, found: [f64; 3], truth: [f64; 3]) -> Vec<&'static str> {
    let off: [f64; 3] = std::array::from_fn(|i| (found[i] - truth[i]).abs() - ROUNDING);
    [
        (!outcome.starts_with("right"), "verdict"),
        (off[0] > 2.0, "failing share"),
        (off[1] > (0.05 * truth[1]).max(0.05), "typical"),
        (off[2] > 0.05, "worst"),
    ]
    .into_iter()
    .filter_map(|(is_missed, what)| is_missed.then_some(what))
    .collect()
}

fn direction(change: &str) -> Result<GradientDirection> {
    GradientDirection::from_name(change).with_context(|| format!("direction {change}"))
}

fn check(
    frame: &Frame,
    [x, y, width, height]: [u32; 4],
    gradient: Gradient,
    threshold: f64,
) -> Result<FlatAreaFinding> {
    let mut config = FlatConfig::default();
    config.threshold = threshold;
    let area = FlatArea::new(x, y, width, height, gradient.from).with_gradient(gradient);
    Ok(analyse_flat(frame, &[area], &config)?.areas[0].finding)
}

fn picture(seen: &Picture, case: &Case, quality: Option<u8>) -> Result<Vec<Checked>> {
    let frame = Frame::new(seen.width, seen.height, &seen.rgba)?;
    let drawn = Gradient {
        from: Rgb8::from_hex(&case.from)?,
        to: Rgb8::from_hex(&case.to)?,
        direction: direction(&case.change)?,
    };
    let stated = Gradient {
        from: drawn.to,
        to: drawn.from,
        ..drawn
    };
    let typed = [(false, drawn)]
        .into_iter()
        .chain(case.turned.then_some((true, stated)));
    let mut checks = Vec::new();
    for (swapped, gradient) in typed {
        for part in &case.boxes {
            for threshold in THRESHOLDS {
                let f = check(&frame, part.area, gradient, threshold)?;
                let truth = &part.truth;
                let share = if threshold == 3.0 {
                    truth.large.failing_pct
                } else {
                    truth.normal.failing_pct
                };
                let outcome = outcome(f.status.label(), share);
                checks.push(Checked {
                    image: case.image.clone(),
                    quality,
                    name: part.name.clone(),
                    threshold,
                    swapped,
                    status: f.status.label(),
                    reason: f.reason.map(|reason| format!("{reason:?}")),
                    outcome,
                    failing_pct: f.failing_pct,
                    typical: f.median_ratio,
                    worst: f.worst_ratio,
                    true_failing_pct: share,
                    true_typical: truth.typical,
                    true_worst: truth.worst,
                    seen: f
                        .seen_gradient
                        .map(|seen| [seen.from, seen.to].map(contrasty_core::hex_colour)),
                    missed: missed(
                        outcome,
                        [f.failing_pct, f.median_ratio, f.worst_ratio],
                        [share, truth.typical, truth.worst],
                    ),
                });
            }
        }
    }
    Ok(checks)
}

/// Score the pictures in `dir` named in the truth file `truth`, and write
/// `name` with every number.
///
/// # Errors
///
/// Returns an error if the truth or a picture cannot be read.
pub fn run(repo_root: &Path, dir: &Path, truth: &Path, name: &str) -> Result<()> {
    let truth = std::fs::read_to_string(truth).context("run gradient-truth.py first")?;
    let cases: Vec<Case> = serde_json::from_str(&truth)?;
    let jobs: Vec<(&Case, Option<u8>)> = (cases.iter())
        .flat_map(|case| {
            std::iter::once(None)
                .chain(COPIES.map(Some))
                .map(move |quality| (case, quality))
        })
        .collect();
    let checks: Vec<Checked> = std::thread::scope(|scope| {
        let running: Vec<_> = (jobs.iter())
            .map(|&(case, quality)| {
                scope.spawn(move || {
                    let seen = match quality {
                        Some(quality) => saved_again(repo_root, &dir.join(&case.file), quality)?,
                        None => read(dir, &case.file)?,
                    };
                    picture(&seen, case, quality)
                })
            })
            .collect();
        (running.into_iter())
            .map(|one| one.join().expect("a picture was not scored"))
            .collect::<Result<Vec<_>>>()
    })?
    .into_iter()
    .flatten()
    .collect();
    let mut tally = Tally::default();
    for c in &checks {
        let way = if c.swapped {
            "the wrong way round"
        } else {
            "as drawn"
        };
        tally.add(&format!("{way}, {}:1", c.threshold), c.outcome);
        println!(
            "{}{} {} {} {}: {} {} failing {:.2} ({:.2}) typical {:.2} ({:.2}) worst {:.2} ({:.2}) missed {:?}",
            c.image,
            if c.swapped { " swapped" } else { "" },
            c.quality.map_or("as it is".to_string(), |q| q.to_string()),
            c.name,
            c.threshold,
            c.status,
            c.reason.as_deref().unwrap_or("-"),
            c.failing_pct,
            c.true_failing_pct,
            c.typical,
            c.true_typical,
            c.worst,
            c.true_worst,
            c.missed,
        );
    }
    tally.print();
    let drawn = || checks.iter().filter(|c| !c.swapped);
    println!(
        "as drawn: {} of {} within every limit of rule 3",
        drawn().filter(|c| c.missed.is_empty()).count(),
        drawn().count()
    );
    let swapped = || checks.iter().filter(|c| c.swapped);
    println!(
        "the wrong way round: {} of {} are PASS or FAIL",
        swapped().filter(|c| c.status != "unverified").count(),
        swapped().count()
    );
    write(repo_root, name, &checks)
}

type Fill = (&'static str, &'static str, &'static str, GradientDirection);

/// The fills of two colours that run down or across, with the colours that
/// `gradient-cases.py` draws them with.
const FILLS: [Fill; 6] = [
    (
        "subtle",
        "#ffffff",
        "#d2d2d2",
        GradientDirection::LeftToRight,
    ),
    (
        "vertical",
        "#ffdd00",
        "#ff9e00",
        GradientDirection::TopToBottom,
    ),
    (
        "sideways",
        "#ffdd00",
        "#ff9e00",
        GradientDirection::LeftToRight,
    ),
    (
        "vanish",
        "#ffffff",
        "#2b4a55",
        GradientDirection::LeftToRight,
    ),
    (
        "steep",
        "#ffffff",
        "#ff8a5c",
        GradientDirection::TopToBottom,
    ),
    ("sink", "#ffffff", "#2f5563", GradientDirection::TopToBottom),
];

/// The same for its `held-out` set.
const HELD_OUT_FILLS: [Fill; 4] = [
    (
        "subtle",
        "#e8f6ff",
        "#b9d4e6",
        GradientDirection::LeftToRight,
    ),
    (
        "vertical",
        "#7df9c1",
        "#39c5f2",
        GradientDirection::TopToBottom,
    ),
    (
        "sideways",
        "#ffb3c8",
        "#ffe27a",
        GradientDirection::LeftToRight,
    ),
    (
        "vanish",
        "#ffe9b0",
        "#4a3a4a",
        GradientDirection::LeftToRight,
    ),
];

/// The drawn sets, with the fills of each, and the file for the results.
fn drawn_sets(held_out: bool) -> (Vec<(&'static str, &'static [Fill])>, &'static str) {
    if held_out {
        (
            vec![("gradient-held-out", &HELD_OUT_FILLS)],
            "gradient-typed-held-out-sets.json",
        )
    } else {
        (
            vec![("gradient-dev", &FILLS), ("steep-dev", &FILLS)],
            "gradient-typed-sets.json",
        )
    }
}

#[derive(Debug, Deserialize)]
struct DrawnCase {
    name: String,
    group: String,
    fill: String,
    colour: String,
    #[serde(rename = "box")]
    box_kind: String,
    area: [u32; 4],
    truth: DrawnTruth,
}

#[derive(Debug, Deserialize)]
struct DrawnTruth {
    #[serde(rename = "box")]
    whole_box: Share,
}

#[derive(Debug, Serialize)]
struct DrawnCheck {
    set: &'static str,
    name: String,
    extension: &'static str,
    group: String,
    fill: String,
    box_kind: String,
    status: &'static str,
    reason: Option<String>,
    outcome: &'static str,
    failing_pct: f64,
    true_failing_pct: f64,
}

fn drawn_case(
    folder: &Path,
    set: &'static str,
    fills: &[Fill],
    case: &DrawnCase,
) -> Result<Vec<DrawnCheck>> {
    let &(_, from, to, direction) = (fills.iter())
        .find(|(fill, ..)| *fill == case.fill)
        .context("a fill of two colours")?;
    anyhow::ensure!(
        case.colour == from,
        "{} starts with {}",
        case.name,
        case.colour
    );
    let gradient = Gradient {
        from: Rgb8::from_hex(from)?,
        to: Rgb8::from_hex(to)?,
        direction,
    };
    let mut checks = Vec::new();
    for extension in ["png", "jpg"] {
        let seen = read(folder, &format!("{}.{extension}", case.name))?;
        let frame = Frame::new(seen.width, seen.height, &seen.rgba)?;
        let f = check(&frame, case.area, gradient, 4.5)?;
        let share = case.truth.whole_box.failing_pct;
        checks.push(DrawnCheck {
            set,
            name: case.name.clone(),
            extension,
            group: case.group.clone(),
            fill: case.fill.clone(),
            box_kind: case.box_kind.clone(),
            status: f.status.label(),
            reason: f.reason.map(|reason| format!("{reason:?}")),
            outcome: outcome(f.status.label(), share),
            failing_pct: f.failing_pct,
            true_failing_pct: share,
        });
    }
    Ok(checks)
}

/// Type the drawn gradients of `gradient-dev` and `steep-dev`, or with
/// `held_out` those of `gradient-held-out`.
///
/// # Errors
///
/// Returns an error if a set was not drawn or a picture cannot be read.
pub fn run_sets(repo_root: &Path, held_out: bool) -> Result<()> {
    let (sets, name) = drawn_sets(held_out);
    // The rule on readable boxes is for the first set.
    let ruled = sets[0].0;
    let mut all = Vec::new();
    for (set, fills) in sets {
        let folder = repo_root.join("target/detector-eval").join(set);
        let cases = std::fs::read_to_string(folder.join("cases.json"))
            .context("reading cases.json; run gradient-cases.py first")?;
        let cases: Vec<DrawnCase> = serde_json::from_str(&cases)?;
        let cases: Vec<DrawnCase> = (cases.into_iter())
            .filter(|case| fills.iter().any(|(fill, ..)| *fill == case.fill))
            .collect();
        let next = AtomicUsize::new(0);
        let work = || -> Result<Vec<DrawnCheck>> {
            let mut found = Vec::new();
            while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                found.extend(drawn_case(&folder, set, fills, case)?);
            }
            Ok(found)
        };
        let threads = std::thread::available_parallelism()?.get();
        let parts: Vec<Result<Vec<DrawnCheck>>> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            (workers.into_iter())
                .map(|worker| worker.join().expect("a worker panicked"))
                .collect()
        });
        for part in parts {
            all.extend(part?);
        }
    }
    all.sort_by(|a, b| {
        (a.set, &a.name, a.extension, &a.box_kind).cmp(&(b.set, &b.name, b.extension, &b.box_kind))
    });
    let mut rows = Tally::default();
    for c in &all {
        rows.add(&format!("{} {}", c.set, c.group), c.outcome);
        if c.group == "readable" {
            rows.add(
                &format!("{} readable, {} box", c.set, c.box_kind),
                c.outcome,
            );
            rows.add(&format!("{} readable, {}", c.set, c.fill), c.outcome);
        }
    }
    rows.print();
    let mut reasons: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for c in all.iter().filter(|c| c.status == "unverified") {
        *reasons
            .entry((c.set, c.reason.as_deref().unwrap_or("-")))
            .or_default() += 1;
    }
    println!("\nCAN'T CONFIRM: {reasons:?}");
    for c in all
        .iter()
        .filter(|c| c.outcome.starts_with("wrong"))
        .take(40)
    {
        println!(
            "{}: {} {}.{} {} {:.2} (truth {:.2})",
            c.outcome, c.set, c.name, c.extension, c.box_kind, c.failing_pct, c.true_failing_pct
        );
    }
    let readable = |neat: bool| {
        (all.iter()).filter(move |c| {
            c.set == ruled && c.group == "readable" && (!neat || c.box_kind == "neat")
        })
    };
    println!(
        "{ruled} readable: PASS on {} of {} neat boxes, wrong FAIL on {} of {} boxes",
        readable(true).filter(|c| c.status == "pass").count(),
        readable(true).count(),
        readable(false)
            .filter(|c| c.outcome == "wrong FAIL")
            .count(),
        readable(false).count()
    );
    write(repo_root, name, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_3_allows_2_points_5_percent_and_a_twentieth() {
        let truth = [20.0, 4.0, 1.0];
        assert!(missed("right FAIL", [22.0, 4.2, 1.04], truth).is_empty());
        assert_eq!(
            missed("CAN'T CONFIRM", [22.1, 4.21, 1.06], truth),
            ["verdict", "failing share", "typical", "worst"]
        );
        // 5% of 0.9 is less than 0.05.
        assert!(missed("right FAIL", [20.0, 0.95, 1.0], [20.0, 0.9, 1.0]).is_empty());
    }

    #[test]
    fn the_held_out_colours_are_those_it_was_drawn_with() {
        let script = include_str!("../../../gradient-cases.py");
        let held_out = &script[script.find("\"held-out\": {").expect("the set")..];
        let (sets, name) = drawn_sets(true);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].0, "gradient-held-out");
        assert_eq!(name, "gradient-typed-held-out-sets.json");
        for (fill, from, to, _) in sets[0].1 {
            let line = format!("\"{fill}\": (\"{from}\", \"{to}\")");
            let first = held_out.find(&format!("\"{fill}\":")).expect("the fill");
            assert!(held_out[first..].starts_with(&line), "{line}");
        }
    }
}
