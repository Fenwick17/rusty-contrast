//! Marking text as outlined changes its verdict and nothing that was measured.
//!
//! Every labelled line of the corpus is checked in its true colour, marked and
//! not marked. The picture and the colour are the same, so every number must be.

use std::path::{Path, PathBuf};

use contrasty_core::{
    AreaNote, AreaReason, FlatArea, FlatConfig, Frame, Rgb8, Status, analyse_flat,
};

#[derive(serde::Deserialize)]
struct Colours {
    image: Vec<Picture>,
}

#[derive(serde::Deserialize)]
struct Picture {
    file: String,
    fill: String,
    /// Set when the text has an outline.
    outline: Option<String>,
}

#[derive(serde::Deserialize)]
struct Lines {
    areas: Vec<Line>,
}

#[derive(serde::Deserialize)]
struct Line {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

fn corpus_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(name)
}

fn read(name: &str) -> String {
    std::fs::read_to_string(corpus_file(name)).expect("a corpus file")
}

/// Check every line of one picture and give the reasons of the marked ones, or
/// `None` for a pass.
fn check_picture(
    Picture {
        file,
        fill,
        outline,
    }: &Picture,
) -> Vec<Option<AreaReason>> {
    let image = image::open(corpus_file(&format!("real/{file}")))
        .expect("the corpus image")
        .to_rgba8();
    let frame = Frame::new(image.width(), image.height(), image.as_raw()).expect("a valid frame");
    let fill = Rgb8::from_hex(fill).expect("a colour");
    let config = FlatConfig::default();
    let check = |area| {
        let result = analyse_flat(&frame, &[area], &config).expect("a result");
        result.areas[0].clone()
    };
    let lines: Lines =
        serde_json::from_str(&read(&format!("real/{file}.areas.json"))).expect("the lines");
    let check_line = |line: &Line| {
        let area = FlatArea::new(line.x, line.y, line.width, line.height, fill);
        let plain = check(area);
        let marked = check(area.with_outline());
        assert_eq!(marked.regions, plain.regions, "{file}");
        assert_eq!(marked.bands, plain.bands, "{file}");
        let (marked, plain) = (marked.finding, plain.finding);
        assert_eq!(marked.worst_ratio, plain.worst_ratio, "{file}");
        assert_eq!(marked.p05_ratio, plain.p05_ratio, "{file}");
        assert_eq!(marked.median_ratio, plain.median_ratio, "{file}");
        assert_eq!(marked.failing_pct, plain.failing_pct, "{file}");
        assert_eq!(marked.text_pixel_count, plain.text_pixel_count, "{file}");
        // Never a fail.
        assert!(!marked.failed, "{file}");
        if marked.status == Status::Pass {
            // Only a line that passes without the mark. None with a real outline
            // does: their letters are too small, or the picture fails somewhere
            // near them (rule 5 in docs/DETECTOR-EVAL.md).
            assert_eq!(plain.status, Status::Pass, "{file}");
            assert_eq!(marked.reason, None, "{file}");
            assert_eq!(marked.note, Some(AreaNote::EffectNotNeeded), "{file}");
            assert_eq!(*outline, None, "{file}");
            return None;
        }
        // Otherwise it has the reason that the share calls for.
        assert_eq!(marked.status, Status::Unverified, "{file}");
        let reason = if marked.failing_pct > config.max_failing_pct {
            AreaReason::OutlinedFillFails
        } else {
            AreaReason::OutlinedFillPasses
        };
        assert_eq!(marked.reason, Some(reason), "{file}");
        assert!(!plain.depends_on_effect, "{file}");
        Some(reason)
    };
    lines.areas.iter().map(check_line).collect()
}

#[test]
fn marking_text_as_outlined_changes_no_number() {
    let colours: Colours = toml::from_str(&read("colours.toml")).expect("the colours");
    let reasons: Vec<Option<AreaReason>> = std::thread::scope(|scope| {
        let pictures: Vec<_> = (colours.image.iter())
            .map(|picture| scope.spawn(|| check_picture(picture)))
            .collect();
        (pictures.into_iter())
            .flat_map(|picture| picture.join().expect("a checked picture"))
            .collect()
    });
    // All 42 labelled lines were checked, and every answer came up.
    assert_eq!(reasons.len(), 42);
    assert!(reasons.contains(&None));
    assert!(reasons.contains(&Some(AreaReason::OutlinedFillPasses)));
    assert!(reasons.contains(&Some(AreaReason::OutlinedFillFails)));
}
