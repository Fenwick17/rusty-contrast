//! Typed gradients on large letters ("Typed gradients on large letters" in
//! `docs/DETECTOR-EVAL.md`).
//!
//! `run` scores the 11 gradient photos with the colours they were drawn with
//! (rule 3) and with the two colours swapped (rule 4), next to the truth of
//! `gradient-truth.py`: each picture as it is, and each copy saved again
//! against the truth of its own pixels. `run_sets` does the drawn design sets
//! (rule 5), and with `held_out` the new set `gradient-large-held-out` (rule 6).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, ensure};
use contrasty_core::{
    FlatArea, FlatAreaFinding, FlatConfig, Frame, Gradient, GradientDirection, Rgb8, analyse_flat,
};
use serde::{Deserialize, Serialize};

use crate::background_audit::write;
use crate::rule_limits::{SizeClass, at_least, at_most, missed, size_class};
use crate::tally::{Tally, outcome};
use crate::thin_truth::{COPIES, Picture, THRESHOLDS, read, saved_again};

#[derive(Debug, Deserialize)]
struct Case {
    image: String,
    file: String,
    change: String,
    from: String,
    to: String,
    boxes: Vec<CaseBox>,
}

#[derive(Debug, Deserialize)]
struct CaseBox {
    name: String,
    area: [u32; 4],
    truth: Truth,
    /// The truth of the copies saved again, by quality, from their own pixels.
    #[serde(default)]
    copies: BTreeMap<String, Truth>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct Truth {
    typical: f64,
    worst: f64,
    #[serde(rename = "4.5")]
    normal: Share,
    #[serde(rename = "3.0")]
    large: Share,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct Share {
    failing_pct: f64,
}

#[derive(Debug, Serialize)]
struct Checked {
    image: String,
    quality: Option<u8>,
    name: String,
    threshold: f64,
    /// Typed with the two colours the other way round than drawn.
    swapped: bool,
    status: &'static str,
    reason: Option<String>,
    outcome: &'static str,
    failing_pct: f64,
    typical: f64,
    worst: f64,
    tallest_letter_px: Option<u32>,
    true_failing_pct: f64,
    true_typical: f64,
    true_worst: f64,
    seen: Option<[String; 2]>,
    /// What is further from the truth than rule 3 allows.
    missed: Vec<&'static str>,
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

/// The same gradient with its two colours the other way round.
fn swapped(gradient: Gradient) -> Gradient {
    Gradient {
        from: gradient.to,
        to: gradient.from,
        ..gradient
    }
}

/// The truth of a box for the picture as it is or for a copy.
fn truth_of(part: &CaseBox, quality: Option<u8>) -> Result<Truth> {
    match quality {
        None => Ok(part.truth),
        Some(quality) => (part.copies.get(&quality.to_string()).copied())
            .with_context(|| format!("no truth for the copy at {quality}")),
    }
}

fn picture(seen: &Picture, case: &Case, quality: Option<u8>) -> Result<Vec<Checked>> {
    let frame = Frame::new(seen.width, seen.height, &seen.rgba)?;
    let drawn = Gradient {
        from: Rgb8::from_hex(&case.from)?,
        to: Rgb8::from_hex(&case.to)?,
        direction: direction(&case.change)?,
    };
    let mut checks = Vec::new();
    for (is_swapped, gradient) in [(false, drawn), (true, swapped(drawn))] {
        for part in &case.boxes {
            let truth = truth_of(part, quality)?;
            for threshold in THRESHOLDS {
                let f = check(&frame, part.area, gradient, threshold)?;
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
                    swapped: is_swapped,
                    status: f.status.label(),
                    reason: f.reason.map(|reason| format!("{reason:?}")),
                    outcome,
                    failing_pct: f.failing_pct,
                    typical: f.median_ratio,
                    worst: f.worst_ratio,
                    tallest_letter_px: f.tallest_letter_px,
                    true_failing_pct: share,
                    true_typical: truth.typical,
                    true_worst: truth.worst,
                    seen: f
                        .seen_gradient
                        .map(|seen| [seen.from, seen.to].map(contrasty_core::hex_colour)),
                    missed: missed(
                        outcome.starts_with("right"),
                        [f.failing_pct, f.median_ratio, f.worst_ratio],
                        [share, truth.typical, truth.worst],
                    ),
                });
            }
        }
    }
    Ok(checks)
}

/// The truth files of `gradient-truth.py`: the pictures as they are, and the
/// same with the truth of the copies.
const TRUTH: [(&str, &str); 2] = [
    ("truth.json", "truth-copies.json"),
    ("truth-held-out.json", "truth-held-out-copies.json"),
];

/// The photos, with the truth of the pictures as they are from the committed
/// files and that of the copies from the copies' files.
fn photo_cases(repo_root: &Path) -> Result<Vec<Case>> {
    let folder = repo_root.join("target/detector-eval/gradient-baseline");
    let load = |name: &str| -> Result<Vec<Case>> {
        let text = std::fs::read_to_string(folder.join(name))
            .with_context(|| format!("{name}: run gradient-truth.py first"))?;
        Ok(serde_json::from_str(&text)?)
    };
    let mut all = Vec::new();
    for (as_it_is, copies) in TRUTH {
        let copies = load(copies)?;
        for mut case in load(as_it_is)? {
            let theirs = (copies.iter())
                .find(|other| other.image == case.image)
                .with_context(|| format!("no copies for {}", case.image))?;
            for part in &mut case.boxes {
                let other = (theirs.boxes.iter())
                    .find(|other| other.name == part.name)
                    .with_context(|| format!("no copies for {} {}", case.image, part.name))?;
                ensure!(
                    other.area == part.area,
                    "{} {}: boxes differ",
                    case.image,
                    part.name
                );
                part.copies.clone_from(&other.copies);
            }
            all.push(case);
        }
    }
    Ok(all)
}

/// Score the 11 photos in `dir`, as drawn and swapped, as they are and saved
/// again, and write `gradient-typed.json` with every number.
///
/// # Errors
///
/// Returns an error if the truth or a picture cannot be read.
pub fn run(repo_root: &Path, dir: &Path) -> Result<()> {
    let cases = photo_cases(repo_root)?;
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
        let way = if c.swapped { "swapped" } else { "as drawn" };
        tally.add(&format!("{way}, {}:1", c.threshold), c.outcome);
        if (!c.swapped && !c.missed.is_empty()) || (c.swapped && c.status != "unverified") {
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
    }
    tally.print();
    let drawn = || checks.iter().filter(|c| !c.swapped);
    let swapped = || checks.iter().filter(|c| c.swapped);
    let within = drawn().filter(|c| c.missed.is_empty()).count();
    let judged = swapped().filter(|c| c.status != "unverified").count();
    let wrong_pass = checks.iter().filter(|c| c.outcome == "wrong PASS");
    println!("wrong PASS: {}", wrong_pass.count());
    println!(
        "rule 3: {within} of {} within every limit; rule 4: {judged} of {} are PASS or FAIL",
        drawn().count(),
        swapped().count()
    );
    write(repo_root, "gradient-typed.json", &checks)
}

type Fill = (&'static str, &'static str, &'static str, GradientDirection);

/// The fills of two colours that run down or across in `gradient-dev` and
/// `steep-dev`, with the colours that `gradient-cases.py` draws them with.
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

/// The same for its `large-held-out` set.
const LARGE_FILLS: [Fill; 4] = [
    (
        "subtle",
        "#fff7ec",
        "#d9cbbd",
        GradientDirection::LeftToRight,
    ),
    (
        "vertical",
        "#ffd166",
        "#ff5d8f",
        GradientDirection::TopToBottom,
    ),
    (
        "sideways",
        "#9bf6ff",
        "#ffc6ff",
        GradientDirection::LeftToRight,
    ),
    (
        "vanish",
        "#fdffe0",
        "#4b3a2e",
        GradientDirection::LeftToRight,
    ),
];

/// The two colours of a fill in a drawn set, and whether it runs across.
pub(crate) fn fill_colours(set: &str, fill: &str) -> Option<(&'static str, &'static str, bool)> {
    let fills: &[Fill] = match set {
        "gradient-dev" | "steep-dev" => &FILLS,
        "gradient-held-out" => &HELD_OUT_FILLS,
        "gradient-large-held-out" => &LARGE_FILLS,
        _ => return None,
    };
    (fills.iter())
        .find(|(name, ..)| *name == fill)
        .map(|&(_, from, to, way)| (from, to, way == GradientDirection::LeftToRight))
}

/// One drawn set: its folder, its fills, whether readable neat boxes are also
/// typed backwards, and whether rule 5's limits apply to it.
struct DrawnSet {
    name: &'static str,
    fills: &'static [Fill],
    backwards: bool,
    ruled: bool,
}

/// The drawn sets, and the file for the results.
fn drawn_sets(held_out: bool) -> (Vec<DrawnSet>, &'static str) {
    let set = |name, fills, backwards, ruled| DrawnSet {
        name,
        fills,
        backwards,
        ruled,
    };
    if held_out {
        (
            vec![set("gradient-large-held-out", &LARGE_FILLS, true, true)],
            "gradient-typed-held-out-sets.json",
        )
    } else {
        (
            vec![
                set("gradient-dev", &FILLS, false, true),
                set("gradient-held-out", &HELD_OUT_FILLS, false, true),
                set("steep-dev", &FILLS, false, false),
            ],
            "gradient-typed-sets.json",
        )
    }
}

#[derive(Debug, Deserialize)]
struct DrawnCase {
    name: String,
    group: String,
    size: String,
    fill: String,
    colour: String,
    #[serde(rename = "box")]
    box_kind: String,
    area: [u32; 4],
    truth: DrawnTruth,
    /// The true tallest letter and its class, in the sets that record them.
    tallest_px: Option<u32>,
    size_class: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DrawnTruth {
    #[serde(rename = "box")]
    whole_box: Share,
}

/// The size class of a drawn case: from its true tallest letter where the set
/// records it, otherwise 80 px capitals are large and 20 px ones small.
fn class_of(case: &DrawnCase) -> Result<SizeClass> {
    match (case.tallest_px, case.size_class.as_deref()) {
        (Some(px), Some(written)) => {
            let class = size_class(px);
            ensure!(
                class_name(class) == written,
                "{}: {px} px is not {written}",
                case.name
            );
            Ok(class)
        }
        _ => match case.size.as_str() {
            "large" => Ok(SizeClass::Large),
            "small" => Ok(SizeClass::Small),
            other => anyhow::bail!("{}: size {other} has no class", case.name),
        },
    }
}

fn class_name(class: SizeClass) -> &'static str {
    match class {
        SizeClass::Small => "small",
        SizeClass::Near => "near",
        SizeClass::Large => "large",
    }
}

#[derive(Debug, Serialize)]
struct DrawnCheck {
    set: &'static str,
    name: String,
    extension: &'static str,
    group: String,
    size: &'static str,
    fill: String,
    box_kind: String,
    swapped: bool,
    status: &'static str,
    reason: Option<String>,
    outcome: &'static str,
    failing_pct: f64,
    tallest_letter_px: Option<u32>,
    true_failing_pct: f64,
}

fn drawn_case(folder: &Path, set: &DrawnSet, case: &DrawnCase) -> Result<Vec<DrawnCheck>> {
    let &(_, from, to, direction) = (set.fills.iter())
        .find(|(fill, ..)| *fill == case.fill)
        .context("a fill of two colours")?;
    ensure!(
        case.colour == from,
        "{} starts with {}",
        case.name,
        case.colour
    );
    let class = class_of(case)?;
    let drawn = Gradient {
        from: Rgb8::from_hex(from)?,
        to: Rgb8::from_hex(to)?,
        direction,
    };
    let backwards = set.backwards && case.group == "readable" && case.box_kind == "neat";
    let typed = [(false, drawn)]
        .into_iter()
        .chain(backwards.then_some((true, swapped(drawn))));
    let mut checks = Vec::new();
    for (is_swapped, gradient) in typed {
        for extension in ["png", "jpg"] {
            let seen = read(folder, &format!("{}.{extension}", case.name))?;
            let frame = Frame::new(seen.width, seen.height, &seen.rgba)?;
            let f = check(&frame, case.area, gradient, 4.5)?;
            let share = case.truth.whole_box.failing_pct;
            checks.push(DrawnCheck {
                set: set.name,
                name: case.name.clone(),
                extension,
                group: case.group.clone(),
                size: class_name(class),
                fill: case.fill.clone(),
                box_kind: case.box_kind.clone(),
                swapped: is_swapped,
                status: f.status.label(),
                reason: f.reason.map(|reason| format!("{reason:?}")),
                outcome: outcome(f.status.label(), share),
                failing_pct: f.failing_pct,
                tallest_letter_px: f.tallest_letter_px,
                true_failing_pct: share,
            });
        }
    }
    Ok(checks)
}

/// The numbers of rules 5 and 6 for one set.
#[derive(Debug, Default, PartialEq, Eq)]
struct Summary {
    wrong_pass: usize,
    neat_pass: usize,
    neat: usize,
    wrong_fail: usize,
    judged: usize,
    small_judged: usize,
    small: usize,
    backwards_judged: usize,
    backwards: usize,
}

impl Summary {
    /// Large readable neat boxes for PASS; for wrong FAIL the readable boxes
    /// of the classes in `judged_classes`.
    fn of<'a>(
        checks: impl Iterator<Item = &'a DrawnCheck> + Clone,
        judged_classes: &[&str],
    ) -> Self {
        let drawn = checks.clone().filter(|c| !c.swapped);
        let readable = drawn.clone().filter(|c| c.group == "readable");
        let neat = || (readable.clone()).filter(|c| c.size == "large" && c.box_kind == "neat");
        let judged = || {
            readable
                .clone()
                .filter(|c| judged_classes.contains(&c.size))
        };
        let small = || checks.clone().filter(|c| c.size == "small");
        let backwards = || checks.clone().filter(|c| c.swapped);
        let is_judged = |c: &&DrawnCheck| c.status != "unverified";
        Self {
            wrong_pass: checks.clone().filter(|c| c.outcome == "wrong PASS").count(),
            neat_pass: neat().filter(|c| c.status == "pass").count(),
            neat: neat().count(),
            wrong_fail: judged().filter(|c| c.outcome == "wrong FAIL").count(),
            judged: judged().count(),
            small_judged: small().filter(is_judged).count(),
            small: small().count(),
            backwards_judged: backwards().filter(is_judged).count(),
            backwards: backwards().count(),
        }
    }

    /// Whether the limits of rule 5 (or 6, with backwards checks) hold.
    fn holds(&self, with_backwards: bool) -> bool {
        self.wrong_pass == 0
            && at_least(self.neat_pass, self.neat, 90)
            && at_most(self.wrong_fail, self.judged, 2)
            && self.small_judged == 0
            && (!with_backwards || self.backwards > 0 && self.backwards_judged == 0)
    }
}

/// Type the drawn gradients of the design sets (rule 5), or with `held_out`
/// those of `gradient-large-held-out` (rule 6).
///
/// # Errors
///
/// Returns an error if a set was not drawn or a picture cannot be read.
pub fn run_sets(repo_root: &Path, held_out: bool) -> Result<()> {
    let (sets, name) = drawn_sets(held_out);
    let mut all = Vec::new();
    for set in &sets {
        let folder = repo_root.join("target/detector-eval").join(set.name);
        let cases = std::fs::read_to_string(folder.join("cases.json"))
            .context("reading cases.json; run gradient-cases.py first")?;
        let cases: Vec<DrawnCase> = serde_json::from_str(&cases)?;
        let cases: Vec<DrawnCase> = (cases.into_iter())
            .filter(|case| set.fills.iter().any(|(fill, ..)| *fill == case.fill))
            .collect();
        let next = AtomicUsize::new(0);
        let work = || -> Result<Vec<DrawnCheck>> {
            let mut found = Vec::new();
            while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                found.extend(drawn_case(&folder, set, case)?);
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
        (a.set, &a.name, a.extension, &a.box_kind, a.swapped).cmp(&(
            b.set,
            &b.name,
            b.extension,
            &b.box_kind,
            b.swapped,
        ))
    });
    let mut rows = Tally::default();
    for c in all.iter().filter(|c| !c.swapped) {
        rows.add(&format!("{} {} {}", c.set, c.size, c.group), c.outcome);
    }
    rows.print();
    let mut reasons: BTreeMap<(&str, &str, &str), usize> = BTreeMap::new();
    for c in all.iter().filter(|c| c.status == "unverified") {
        *reasons
            .entry((c.set, c.size, c.reason.as_deref().unwrap_or("-")))
            .or_default() += 1;
    }
    println!("\nCAN'T CONFIRM: {reasons:?}");
    for c in all
        .iter()
        .filter(|c| c.outcome.starts_with("wrong"))
        .take(20)
    {
        println!(
            "{}: {} {}.{} {}{} {:.2} (truth {:.2})",
            c.outcome,
            c.set,
            c.name,
            c.extension,
            c.box_kind,
            if c.swapped { " swapped" } else { "" },
            c.failing_pct,
            c.true_failing_pct
        );
    }
    // Rule 6 counts wrong FAIL on large and near readable boxes; rule 5 on large.
    let judged_classes: &[&str] = if held_out {
        &["large", "near"]
    } else {
        &["large"]
    };
    let mut every_rule = true;
    for set in &sets {
        let summary = Summary::of(all.iter().filter(|c| c.set == set.name), judged_classes);
        let holds = summary.holds(held_out);
        if set.ruled {
            every_rule &= holds;
        }
        println!(
            "{}: {summary:?}{}",
            set.name,
            if set.ruled {
                if holds { " HOLDS" } else { " MISSES" }
            } else {
                " (reported only)"
            }
        );
    }
    // No wrong PASS in any set, the reported one included.
    let wrong_pass = all.iter().filter(|c| c.outcome == "wrong PASS").count();
    every_rule &= wrong_pass == 0;
    println!(
        "rule {}: {} (wrong PASS in all sets: {wrong_pass})",
        if held_out { 6 } else { 5 },
        if every_rule { "holds" } else { "misses" }
    );
    write(repo_root, name, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fills_of(set: &str) -> &'static [Fill] {
        let (sets, _) = drawn_sets(set == "large-held-out");
        let wanted = if set == "large-held-out" {
            "gradient-large-held-out"
        } else {
            "gradient-held-out"
        };
        sets.into_iter()
            .find(|s| s.name == wanted)
            .expect("the set")
            .fills
    }

    fn assert_drawn_with(set: &str) {
        let script = include_str!("../../../gradient-cases.py");
        let start = &script[script.find(&format!("\"{set}\"")).expect("the set")..];
        for (fill, from, to, _) in fills_of(set) {
            let line = format!("\"{fill}\": (\"{from}\", \"{to}\")");
            let first = start.find(&format!("\"{fill}\":")).expect("the fill");
            assert!(start[first..].starts_with(&line), "{line}");
        }
    }

    #[test]
    fn the_held_out_colours_are_those_they_were_drawn_with() {
        assert_drawn_with("held-out");
        assert_drawn_with("large-held-out");
    }

    fn drawn(
        size: &str,
        group: &str,
        box_kind: &str,
        swapped: bool,
        status: &'static str,
        outcome: &'static str,
    ) -> DrawnCheck {
        DrawnCheck {
            set: "s",
            name: String::new(),
            extension: "png",
            group: group.to_string(),
            size: match size {
                "small" => "small",
                "near" => "near",
                _ => "large",
            },
            fill: String::new(),
            box_kind: box_kind.to_string(),
            swapped,
            status,
            reason: None,
            outcome,
            failing_pct: 0.0,
            tallest_letter_px: None,
            true_failing_pct: 0.0,
        }
    }

    #[test]
    fn the_summary_counts_each_limit_on_its_own_checks() {
        let checks = [
            drawn("large", "readable", "neat", false, "pass", "right PASS"),
            drawn(
                "large",
                "readable",
                "neat",
                false,
                "unverified",
                "CAN'T CONFIRM",
            ),
            drawn("large", "readable", "loose", false, "fail", "wrong FAIL"),
            drawn("near", "readable", "neat", false, "fail", "wrong FAIL"),
            drawn("large", "low", "neat", false, "pass", "wrong PASS"),
            drawn(
                "small",
                "readable",
                "neat",
                false,
                "unverified",
                "CAN'T CONFIRM",
            ),
            drawn("small", "trap", "cut", false, "fail", "right FAIL"),
            drawn(
                "large",
                "readable",
                "neat",
                true,
                "unverified",
                "CAN'T CONFIRM",
            ),
            drawn("small", "readable", "neat", true, "pass", "right PASS"),
        ];
        let large = Summary::of(checks.iter(), &["large"]);
        assert_eq!(
            large,
            Summary {
                wrong_pass: 1,
                neat_pass: 1,
                neat: 2,
                wrong_fail: 1,
                judged: 3,
                small_judged: 2,
                small: 3,
                backwards_judged: 1,
                backwards: 2,
            }
        );
        assert!(!large.holds(false));
        let with_near = Summary::of(checks.iter(), &["large", "near"]);
        assert_eq!((with_near.wrong_fail, with_near.judged), (2, 4));
        // Nothing wrong, 9 of 10 neat boxes pass, 7 wrong FAIL of 360.
        let mut good = Summary {
            neat_pass: 9,
            neat: 10,
            wrong_fail: 7,
            judged: 360,
            small: 5,
            backwards: 4,
            ..Summary::default()
        };
        assert!(good.holds(true));
        good.wrong_fail = 8;
        assert!(!good.holds(true));
        good.wrong_fail = 7;
        good.backwards_judged = 1;
        assert!(good.holds(false) && !good.holds(true));
        // No neat box at all proves nothing.
        assert!(!Summary::default().holds(false));
    }

    #[test]
    fn a_class_comes_from_the_tallest_letter_where_it_was_recorded() {
        let case = |size: &str, tallest_px, class: Option<&str>| DrawnCase {
            name: String::new(),
            group: String::new(),
            size: size.to_string(),
            fill: String::new(),
            colour: String::new(),
            box_kind: String::new(),
            area: [0; 4],
            truth: DrawnTruth {
                whole_box: Share { failing_pct: 0.0 },
            },
            tallest_px,
            size_class: class.map(str::to_string),
        };
        assert_eq!(
            class_of(&case("large", None, None)).ok(),
            Some(SizeClass::Large)
        );
        assert_eq!(
            class_of(&case("small", None, None)).ok(),
            Some(SizeClass::Small)
        );
        assert_eq!(
            class_of(&case("60", Some(61), Some("near"))).ok(),
            Some(SizeClass::Near)
        );
        assert!(class_of(&case("60", Some(61), Some("small"))).is_err());
        assert!(class_of(&case("60", None, None)).is_err());
    }
}
