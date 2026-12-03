//! Data-driven manifest runner.
//!
//! Loads `tests/cases.toml`, runs each case through the real CLI binary, and
//! checks the expectations. Also checks that the committed fixtures match the
//! generator and that every case has a provenance and an expectation.

#[path = "common/manifest.rs"]
mod manifest;

#[path = "common/fixtures.rs"]
mod fixtures;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use manifest::{
    Case, arg_value, check_heatmap_probes, check_report, composite_frame, fixtures_dir,
    load_manifest, resolve_fixture,
};

#[test]
fn manifest_cases() {
    let manifest = load_manifest();
    let fixtures = fixtures_dir();
    let mut failures = Vec::new();
    for case in &manifest.case {
        match run_case(case, &fixtures) {
            Ok(()) => println!("ok: {}", case.name),
            Err(failure) => {
                println!("FAIL: {}", case.name);
                failures.push(failure);
            }
        }
    }
    if !failures.is_empty() {
        panic!(
            "{} case(s) failed:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}

fn run_case(case: &Case, fixtures: &Path) -> Result<(), String> {
    // Missing real fixtures: skip locally, fail in CI.
    for arg in &case.args {
        if arg.starts_with("real/") {
            let path = resolve_fixture(fixtures, arg);
            if !path.exists() {
                if std::env::var("CI").is_ok() {
                    return Err(format!(
                        "{}: missing real fixture {}",
                        case.name,
                        path.display()
                    ));
                }
                println!(
                    "SKIP: {} (missing real fixture {})",
                    case.name,
                    path.display()
                );
                return Ok(());
            }
        }
    }

    let temp = tempfile::tempdir().map_err(|error| format!("{}: temp dir: {error}", case.name))?;
    let heatmap_path = temp.path().join("heatmap.png");

    let mut args = vec!["contrast".to_string()];
    args.extend(case.args.iter().cloned());
    if case.expect.exit_code != 2 {
        if !args.iter().any(|arg| arg == "--format") {
            args.push("--format".to_string());
            args.push("json".to_string());
        }
        if case.expect.heatmap_probes.is_some() && !args.iter().any(|arg| arg == "--heatmap") {
            args.push("--heatmap".to_string());
            args.push(heatmap_path.to_string_lossy().into_owned());
        }
    }

    let bg_path = arg_value(&case.args, "--bg").map(|value| resolve_fixture(fixtures, value));
    let text_path = arg_value(&case.args, "--text").map(|value| resolve_fixture(fixtures, value));
    let image_path = arg_value(&case.args, "--image").map(|value| resolve_fixture(fixtures, value));
    let bg_hash = bg_path.as_deref().and_then(hash_if_exists);
    let text_hash = text_path.as_deref().and_then(hash_if_exists);
    let image_hash = image_path.as_deref().and_then(hash_if_exists);

    let output = Command::new(env!("CARGO_BIN_EXE_framecheck"))
        .args(&args)
        .current_dir(fixtures)
        .output()
        .map_err(|error| format!("{}: could not run binary: {error}", case.name))?;

    let code = output
        .status
        .code()
        .ok_or_else(|| format!("{}: process exited without a code", case.name))?;
    if code != case.expect.exit_code {
        return Err(format!(
            "{}: exit code expected {}, got {} (stderr: {})",
            case.name,
            case.expect.exit_code,
            code,
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    if case.expect.exit_code == 2 {
        if let Some(expected) = &case.expect.stderr_contains {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.contains(expected) {
                return Err(format!(
                    "{}: stderr expected to contain {:?}, got {:?}",
                    case.name, expected, stderr
                ));
            }
        }
        if case.expect.no_output_files {
            check_no_output_files(case, fixtures, temp.path(), &case.args)?;
        }
        if let Some(expected) = bg_hash {
            let actual = bg_path
                .as_deref()
                .and_then(hash_if_exists)
                .ok_or_else(|| format!("{}: --bg disappeared", case.name))?;
            if actual != expected {
                return Err(format!("{}: --bg changed", case.name));
            }
        }
        if let Some(expected) = text_hash {
            let actual = text_path
                .as_deref()
                .and_then(hash_if_exists)
                .ok_or_else(|| format!("{}: --text disappeared", case.name))?;
            if actual != expected {
                return Err(format!("{}: --text changed", case.name));
            }
        }
        if let Some(expected) = image_hash {
            let actual = image_path
                .as_deref()
                .and_then(hash_if_exists)
                .ok_or_else(|| format!("{}: --image disappeared", case.name))?;
            if actual != expected {
                return Err(format!("{}: --image changed", case.name));
            }
        }
        return Ok(());
    }

    // Exit 0/1: parse JSON and check expectations.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report: serde_json::Value = serde_json::from_str(&stdout)
        .map_err(|error| format!("{}: stdout is not JSON ({error}): {stdout}", case.name))?;
    let failures = check_report(case, &report);
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }

    if case.expect.heatmap_probes.is_some() {
        let heatmap = image::open(&heatmap_path)
            .map_err(|error| format!("{}: could not open heatmap: {error}", case.name))?
            .to_rgba8();
        let composited =
            if let (Some(bg_path), Some(text_path)) = (bg_path.as_deref(), text_path.as_deref()) {
                let bg = image::open(bg_path)
                    .map_err(|error| format!("{}: could not open bg: {error}", case.name))?
                    .to_rgba8();
                let text = image::open(text_path)
                    .map_err(|error| format!("{}: could not open text: {error}", case.name))?
                    .to_rgba8();
                composite_frame(&bg, &text)
            } else if let Some(image_path) = image_path.as_deref() {
                image::open(image_path)
                    .map_err(|error| format!("{}: could not open image: {error}", case.name))?
                    .to_rgba8()
            } else {
                return Err(format!(
                    "{}: heatmap probes need --bg/--text or --image",
                    case.name
                ));
            };
        let failures = check_heatmap_probes(case, &heatmap, &composited);
        if !failures.is_empty() {
            return Err(failures.join("\n"));
        }
    }

    Ok(())
}

fn check_no_output_files(
    case: &Case,
    fixtures: &Path,
    temp: &Path,
    args: &[String],
) -> Result<(), String> {
    let entries: Vec<_> = std::fs::read_dir(temp)
        .map_err(|error| format!("{}: read temp dir: {error}", case.name))?
        .collect();
    if !entries.is_empty() {
        return Err(format!("{}: temp dir is not empty", case.name));
    }
    if let Some(heatmap) = arg_value(args, "--heatmap") {
        let path = resolve_fixture(fixtures, heatmap);
        if path.exists() && !is_input_path(args, heatmap) {
            return Err(format!(
                "{}: unexpected output file {}",
                case.name,
                path.display()
            ));
        }
    }
    Ok(())
}

fn is_input_path(args: &[String], path: &str) -> bool {
    arg_value(args, "--bg") == Some(path)
        || arg_value(args, "--text") == Some(path)
        || arg_value(args, "--image") == Some(path)
}

fn hash_if_exists(path: &Path) -> Option<u64> {
    let bytes = std::fs::read(path).ok()?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(hash)
}

#[test]
fn generated_fixtures_match_generator() {
    let fixtures = fixtures::generate();
    let dir = fixtures_dir().join("generated");
    let mut expected_names = BTreeSet::new();
    for fixture in &fixtures {
        expected_names.insert(fixture.name.to_string());
        let path = dir.join(fixture.name);
        match &fixture.content {
            fixtures::FixtureContent::Image(image) => {
                let committed = image::open(&path)
                    .unwrap_or_else(|error| panic!("could not open {}: {error}", path.display()))
                    .to_rgba8();
                let generated = image.to_rgba8();
                assert_eq!(
                    committed.dimensions(),
                    generated.dimensions(),
                    "dimensions differ for {}",
                    fixture.name
                );
                assert_eq!(
                    committed.as_raw(),
                    generated.as_raw(),
                    "pixels differ for {}",
                    fixture.name
                );
            }
            fixtures::FixtureContent::Jpeg { image, quality } => {
                let committed = std::fs::read(&path)
                    .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
                let generated = fixtures::encode_jpeg(image, *quality);
                assert_eq!(committed, generated, "bytes differ for {}", fixture.name);
            }
            fixtures::FixtureContent::Raw(bytes) => {
                let committed = std::fs::read(&path)
                    .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
                assert_eq!(&committed, bytes, "bytes differ for {}", fixture.name);
            }
        }
    }
    let mut actual_names = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).expect("read generated dir") {
        let entry = entry.expect("dir entry");
        actual_names.insert(entry.file_name().to_string_lossy().into_owned());
    }
    assert_eq!(
        actual_names, expected_names,
        "generated fixture set differs"
    );
}

#[test]
fn every_case_has_provenance_and_expectation() {
    let manifest = load_manifest();
    let mut names = BTreeSet::new();
    for case in &manifest.case {
        assert!(
            !case.provenance.trim().is_empty(),
            "case {} has no provenance",
            case.name
        );
        assert!(
            names.insert(case.name.clone()),
            "duplicate case name {}",
            case.name
        );
        if case.expect.exit_code == 2 {
            assert!(
                case.expect.stderr_contains.is_some() || case.expect.no_output_files,
                "case {} (exit 2) has no stderr or no_output_files expectation",
                case.name
            );
        } else {
            assert!(
                case.expect.result.is_some() || case.expect.areas.is_some(),
                "case {} (exit {}) has no result or area expectation",
                case.name,
                case.expect.exit_code
            );
        }
    }
}

#[test]
fn runner_reports_a_wrong_expectation_as_failed() {
    // Negative control: a case whose expectation is deliberately wrong must be
    // rejected by the runner, with a message naming the case, field, expected
    // and actual values. This proves the runner cannot silently pass.
    let source = r#"
[[case]]
name = "negative_control_wrong_worst_ratio"
description = "Deliberately wrong expectation: black on white is 21:1, not 5:1."
provenance = "Negative control for the runner; the expectation is intentionally wrong."
args = ["--bg", "generated/solid_white_400x200.png", "--text", "generated/rect_black_400x200.png"]

[case.expect]
exit_code = 0

[case.expect.result]
pass = true
worst_ratio = { value = 5.0, tolerance = 0.01 }
median_ratio = { value = 21.0, tolerance = 0.01 }
failing_pct = { min = 0.0, max = 0.0 }
solid_opacity = { value = 1.0, tolerance = 0.01 }
text_pixels = { value = 5000 }
"#;
    let manifest: manifest::Manifest =
        toml::from_str(source).expect("parse negative-control manifest");
    let case = &manifest.case[0];
    let error = run_case(case, &fixtures_dir())
        .expect_err("a deliberately wrong expectation must be reported as failed");
    assert!(
        error.contains(&case.name),
        "failure must name the case: {error}"
    );
    assert!(
        error.contains("result.worst_ratio"),
        "failure must name the field: {error}"
    );
    assert!(
        error.contains("expected 5"),
        "failure must name the expected value: {error}"
    );
    assert!(
        error.contains("got 21"),
        "failure must name the actual value: {error}"
    );
}

#[test]
fn gradient_fixture_matches_hand_computed_values() {
    let path = fixtures_dir().join("generated/gradient_800x300.png");
    let image = image::open(&path)
        .expect("open gradient fixture")
        .to_rgba8();
    // 16-bit value = floor((799 - x) * 65535 / 799); the image crate converts
    // u16 to u8 with floor((v + 128) / 257). For x=449: 350 * 65535 / 799 =
    // 28,707.4 -> 28,707; (28,707 + 128) / 257 = 112.19 -> 112.
    let expected = [
        (150, 207),
        (400, 127),
        (433, 117),
        (434, 116),
        (445, 113),
        (449, 112),
        (650, 48),
        (699, 32),
    ];
    for (x, grey) in expected {
        let pixel = image.get_pixel(x, 150);
        assert_eq!(pixel.0, [grey, grey, grey, 255], "x={x}");
    }
}
