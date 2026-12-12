//! Parity test for the shipped Method C text-colour estimator.
//!
//! The expectations below are copied from the 1.20 per-line Method C table in
//! `docs/DETECTOR-EVAL.md` ("Unclip ratio, corrected metric", pre-registered
//! 2026-12-11), which covers 37 model-box lines, plus the three
//! `photo-text-black.jpg` lines added by the 40-line low-confidence follow-up.
//! They are not generated from `framecheck-core`'s own output.
//!
//! Four lines are Low instead of High because the High margin is 3x. They are
//! the four in the "Wrong High fixes: follow-up" table of the same document.
//!
//! The model boxes are checked in at
//! `crates/framecheck-cli/tests/fixtures/colour-method-c-boxes.json` so this
//! test runs without the paddle-tiny model. They are the boxes the evaluation
//! tool used: the shipped `boxes_from_map` post-process at the default unclip
//! ratio 1.2 on the model's probability maps.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use framecheck_core::{AreaBox, Frame, Rgb8, TextColourConfidence, estimate_text_colour};
use image::RgbaImage;

#[derive(serde::Deserialize)]
struct BoxesFile {
    lines: Vec<BoxLine>,
}

#[derive(serde::Deserialize)]
struct BoxLine {
    image: String,
    line: usize,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(serde::Deserialize)]
struct ColoursFile {
    image: Vec<ColourEntry>,
}

#[derive(serde::Deserialize)]
struct ColourEntry {
    file: String,
    fill: String,
}

/// One expected estimate: image, line, colour (or `None`), confidence.
type Expectation = (
    &'static str,
    usize,
    Option<&'static str>,
    TextColourConfidence,
);

/// The 1.20 per-line Method C table from `docs/DETECTOR-EVAL.md`.
const EXPECTATIONS: &[Expectation] = &[
    // Plain images.
    (
        "flat-contrast-1.jpg",
        1,
        Some("0208fc"),
        TextColourConfidence::High,
    ),
    (
        "flat-contrast-1.jpg",
        2,
        Some("0107fc"),
        TextColourConfidence::High,
    ),
    (
        "flat-contrast-2.jpg",
        1,
        Some("0208fd"),
        TextColourConfidence::High,
    ),
    (
        "flat-contrast-2.jpg",
        2,
        Some("0107fc"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-1.jpg",
        1,
        Some("f0f0f0"),
        TextColourConfidence::High,
    ),
    ("photo-contrast-1.jpg", 2, None, TextColourConfidence::None),
    (
        "photo-contrast-2.jpg",
        1,
        Some("1b1b1b"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-2.jpg",
        2,
        Some("1b1c1b"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-3.jpg",
        1,
        Some("0107fc"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-3.jpg",
        2,
        Some("0107fc"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-4.jpg",
        1,
        Some("fc0202"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-4.jpg",
        2,
        Some("fc0202"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-4.jpg",
        3,
        Some("fb0102"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-5.jpg",
        1,
        Some("f6f7f8"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-5.jpg",
        2,
        Some("fafafb"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-5.jpg",
        3,
        Some("fefefd"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-6.jpg",
        1,
        Some("fcfdfd"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-6.jpg",
        2,
        Some("fdfdfd"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-6.jpg",
        3,
        Some("eff0f4"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-7.jpg",
        1,
        Some("cbfe02"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-7.jpg",
        2,
        Some("cbfe02"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-7.jpg",
        3,
        Some("cbfe02"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-people.jpg",
        1,
        Some("fc0202"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-people.jpg",
        2,
        Some("fc0202"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-people.jpg",
        3,
        Some("fc0202"),
        TextColourConfidence::High,
    ),
    // Outline images.
    (
        "flat-contrast-outline-1.jpg",
        1,
        Some("0107fc"),
        TextColourConfidence::Low,
    ),
    (
        "flat-contrast-outline-1.jpg",
        2,
        Some("0107fc"),
        TextColourConfidence::High,
    ),
    (
        "photo-contrast-outline.jpg",
        1,
        Some("0107fc"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-outline.jpg",
        2,
        Some("0107fc"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-people-outline.jpg",
        1,
        Some("fc0102"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-people-outline.jpg",
        2,
        Some("fc0202"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-people-outline.jpg",
        3,
        Some("fc0202"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-small.jpg",
        1,
        Some("030305"),
        TextColourConfidence::Low,
    ),
    (
        "photo-contrast-small.jpg",
        2,
        Some("030305"),
        TextColourConfidence::Low,
    ),
    // The 40-line low-confidence follow-up adds the `photo-text-black.jpg` lines.
    (
        "photo-text-black.jpg",
        1,
        Some("0a0a0a"),
        TextColourConfidence::Low,
    ),
    (
        "photo-text-black.jpg",
        2,
        Some("0a0a0a"),
        TextColourConfidence::High,
    ),
    (
        "photo-text-black.jpg",
        3,
        Some("0a0a0a"),
        TextColourConfidence::High,
    ),
    // The 1.20 table covers the `photo-text-cyan.jpg` lines too.
    (
        "photo-text-cyan.jpg",
        1,
        Some("c8d1da"),
        TextColourConfidence::Low,
    ),
    (
        "photo-text-cyan.jpg",
        2,
        Some("02d6fd"),
        TextColourConfidence::High,
    ),
    (
        "photo-text-cyan.jpg",
        3,
        Some("02d5fd"),
        TextColourConfidence::High,
    ),
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load_boxes() -> BoxesFile {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/colour-method-c-boxes.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("parsing {}: {error}", path.display()))
}

fn load_image(path: &Path) -> RgbaImage {
    image::open(path)
        .unwrap_or_else(|error| panic!("opening {}: {error}", path.display()))
        .to_rgba8()
}

/// The sampled truth colours from `tests/corpus/colours.toml`, keyed by file.
fn load_truth() -> BTreeMap<String, Rgb8> {
    let path = repo_root().join("tests/corpus/colours.toml");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    let colours: ColoursFile =
        toml::from_str(&text).unwrap_or_else(|error| panic!("parsing {}: {error}", path.display()));
    colours
        .image
        .into_iter()
        .map(|entry| {
            let colour = Rgb8::from_hex(&entry.fill)
                .unwrap_or_else(|error| panic!("bad truth {}: {error}", entry.fill));
            (entry.file, colour)
        })
        .collect()
}

#[test]
fn core_estimator_matches_method_c_on_every_model_box() {
    let boxes = load_boxes();
    assert_eq!(
        boxes.lines.len(),
        EXPECTATIONS.len(),
        "the checked-in boxes and the expectation table must cover the same lines"
    );

    let by_line: BTreeMap<(&str, usize), &BoxLine> = boxes
        .lines
        .iter()
        .map(|line| ((line.image.as_str(), line.line), line))
        .collect();
    assert_eq!(
        by_line.len(),
        boxes.lines.len(),
        "the checked-in boxes must not repeat an image and line"
    );

    let root = repo_root();
    let mut images: BTreeMap<&str, RgbaImage> = BTreeMap::new();
    let mut failures = Vec::new();

    for &(image, line, expected_colour, expected_confidence) in EXPECTATIONS {
        let Some(box_line) = by_line.get(&(image, line)) else {
            failures.push(format!("{image} line {line}: no checked-in model box"));
            continue;
        };
        let rgba = images
            .entry(image)
            .or_insert_with(|| load_image(&root.join("tests/corpus/real").join(image)));
        let frame = Frame::new(rgba.width(), rgba.height(), rgba.as_raw(), 0.0)
            .unwrap_or_else(|error| panic!("{image}: building the frame: {error}"));
        let area = AreaBox {
            x: box_line.x,
            y: box_line.y,
            width: box_line.width,
            height: box_line.height,
        };
        let estimate = estimate_text_colour(&frame, area)
            .unwrap_or_else(|error| panic!("{image} line {line}: {error}"));
        let expected_colour = expected_colour.map(|hex| {
            Rgb8::from_hex(hex).unwrap_or_else(|error| panic!("bad expectation {hex}: {error}"))
        });
        if estimate.colour != expected_colour || estimate.confidence != expected_confidence {
            failures.push(format!(
                "{image} line {line}: expected {:?} {:?}, got {:?} {:?}",
                expected_colour, expected_confidence, estimate.colour, estimate.confidence
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "Method C parity failures:\n{}",
        failures.join("\n")
    );
}

/// The rank of the truth colour among the kept candidates on the Low/None
/// lines, hand-written from the rank table in `docs/DETECTOR-EVAL.md`
/// ("Low-confidence suggestions") and the 3x margin follow-up table. The None line is not listed because it has
/// no candidates.
const TRUTH_RANKS: &[(&str, usize, usize)] = &[
    ("photo-contrast-people.jpg", 1, 1),
    ("photo-contrast-people-outline.jpg", 2, 1),
    ("photo-contrast-outline.jpg", 2, 1),
    ("flat-contrast-outline-1.jpg", 1, 1),
    ("photo-text-black.jpg", 1, 1),
    ("photo-contrast-6.jpg", 2, 1),
    ("photo-contrast-outline.jpg", 1, 1),
    ("photo-contrast-people-outline.jpg", 1, 1),
    ("photo-contrast-people-outline.jpg", 3, 1),
    ("photo-contrast-small.jpg", 1, 2),
    ("photo-contrast-small.jpg", 2, 2),
    ("photo-text-cyan.jpg", 1, 2),
];

/// The truth colour is the first kept candidate on nine Low lines and the
/// second on three more. The expectations are the rank table in
/// `docs/DETECTOR-EVAL.md`, not this code's output.
#[test]
fn truth_is_in_the_top_two_candidates_on_the_low_lines() {
    let boxes = load_boxes();
    let truth = load_truth();
    let root = repo_root();
    let by_line: BTreeMap<(&str, usize), &BoxLine> = boxes
        .lines
        .iter()
        .map(|line| ((line.image.as_str(), line.line), line))
        .collect();
    let mut images: BTreeMap<&str, RgbaImage> = BTreeMap::new();
    let mut failures = Vec::new();

    for &(image, line, rank) in TRUTH_RANKS {
        let Some(box_line) = by_line.get(&(image, line)) else {
            failures.push(format!("{image} line {line}: no checked-in model box"));
            continue;
        };
        let Some(expected) = truth.get(image) else {
            failures.push(format!("{image}: no fill colour in colours.toml"));
            continue;
        };
        let rgba = images
            .entry(image)
            .or_insert_with(|| load_image(&root.join("tests/corpus/real").join(image)));
        let frame = Frame::new(rgba.width(), rgba.height(), rgba.as_raw(), 0.0)
            .unwrap_or_else(|error| panic!("{image}: building the frame: {error}"));
        let area = AreaBox {
            x: box_line.x,
            y: box_line.y,
            width: box_line.width,
            height: box_line.height,
        };
        let estimate = estimate_text_colour(&frame, area)
            .unwrap_or_else(|error| panic!("{image} line {line}: {error}"));
        let Some(candidate) = estimate.candidates.get(rank - 1) else {
            failures.push(format!(
                "{image} line {line}: expected at least {rank} candidates, got {}",
                estimate.candidates.len()
            ));
            continue;
        };
        let distance = candidate
            .colour
            .r
            .abs_diff(expected.r)
            .max(candidate.colour.g.abs_diff(expected.g))
            .max(candidate.colour.b.abs_diff(expected.b));
        if distance > 16 {
            failures.push(format!(
                "{image} line {line}: candidate {rank} {:?} is {distance} from truth {expected:?}",
                candidate.colour
            ));
        }
        if rank == 2 {
            let first = &estimate.candidates[0];
            let first_distance = first
                .colour
                .r
                .abs_diff(expected.r)
                .max(first.colour.g.abs_diff(expected.g))
                .max(first.colour.b.abs_diff(expected.b));
            if first_distance <= 16 {
                failures.push(format!(
                    "{image} line {line}: truth is also the first candidate {:?}",
                    first.colour
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "truth rank failures:\n{}",
        failures.join("\n")
    );
}

/// The corpus correctness rule: every High estimate is within 16 per channel
/// of the sampled truth in `tests/corpus/colours.toml`. A Low or None estimate
/// is never a failure here; only a High that is wrong is.
#[test]
fn every_high_estimate_is_within_sixteen_of_the_corpus_truth() {
    let boxes = load_boxes();
    let truth = load_truth();
    let root = repo_root();
    let mut images: BTreeMap<&str, RgbaImage> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut high = 0usize;

    for line in &boxes.lines {
        let Some(expected) = truth.get(&line.image) else {
            failures.push(format!("{}: no fill colour in colours.toml", line.image));
            continue;
        };
        let rgba = images
            .entry(line.image.as_str())
            .or_insert_with(|| load_image(&root.join("tests/corpus/real").join(&line.image)));
        let frame = Frame::new(rgba.width(), rgba.height(), rgba.as_raw(), 0.0)
            .unwrap_or_else(|error| panic!("{}: building the frame: {error}", line.image));
        let area = AreaBox {
            x: line.x,
            y: line.y,
            width: line.width,
            height: line.height,
        };
        let estimate = estimate_text_colour(&frame, area)
            .unwrap_or_else(|error| panic!("{} line {}: {error}", line.image, line.line));
        if estimate.confidence != TextColourConfidence::High {
            continue;
        }
        high += 1;
        let Some(colour) = estimate.colour else {
            failures.push(format!(
                "{} line {}: High with no colour",
                line.image, line.line
            ));
            continue;
        };
        let distance = colour
            .r
            .abs_diff(expected.r)
            .max(colour.g.abs_diff(expected.g))
            .max(colour.b.abs_diff(expected.b));
        if distance > 16 {
            failures.push(format!(
                "{} line {}: High {colour:?} is {distance} from truth {expected:?}",
                line.image, line.line
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "High estimates outside the 16-per-channel rule:\n{}",
        failures.join("\n")
    );
    assert!(
        high > 0,
        "no High estimate was checked, so the rule was not exercised"
    );
}
