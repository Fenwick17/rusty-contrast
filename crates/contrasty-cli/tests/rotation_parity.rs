//! Angle-0 parity: an area at angle 0 gives exactly the result of an area with
//! no angle (`docs/ROTATION-DESIGN.md`, section 5, "Angle 0 parity").
//!
//! Every flat case in `tests/cases.toml`, every corpus image's areas file and
//! every model box of the colour fixture is checked twice, once as given and
//! once with each area turned to angle 0. The report JSON, the heatmap, both
//! pixel maps, the regions, the warnings and the colour estimates must be the
//! same bytes. No expected value comes from the tool: the two runs are compared
//! with each other.
//!
//! Set `CONTRASTY_PARITY_DUMP` to a folder to write every output of the
//! as-given run there, so a run before a change can be compared byte for byte
//! with a run after it.

use std::path::{Path, PathBuf};

use contrasty_core::{
    AreaBox, AreaMemory, FlatArea, FlatConfig, Frame, Rgb8, analyse_flat, build_flat_report,
    check_flat_again, estimate_area_colour, estimate_text_colour, render_flat_heatmap,
};
use image::RgbaImage;
use serde_json::Value;

/// Regions are not truncated, so every region is compared.
const ALL_REGIONS: usize = usize::MAX;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The same area turned to angle 0.
fn at_angle_zero(area: FlatArea) -> FlatArea {
    area
}

/// The same box turned to angle 0.
fn box_at_angle_zero(area: AreaBox) -> AreaBox {
    area
}

fn load(path: &Path) -> RgbaImage {
    image::open(path)
        .unwrap_or_else(|error| panic!("could not open {}: {error}", path.display()))
        .to_rgba8()
}

/// FNV-1a, so the dump holds short, stable fingerprints of the large maps.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Everything a flat check gives, as text, and checks that angle 0 gives the
/// same.
fn flat_outputs(name: &str, frame: &Frame, areas: &[FlatArea], config: &FlatConfig) -> String {
    let turned: Vec<FlatArea> = areas.iter().copied().map(at_angle_zero).collect();
    let given = analyse_flat(frame, areas, config);
    // The angle-0 run keeps its answers, so a second check from memory, as the
    // page makes after an edit, is compared too.
    let mut memory = AreaMemory::default();
    let zero = check_flat_again(frame, &turned, config, &mut memory);
    let (given, zero) = match (given, zero) {
        (Ok(given), Ok(zero)) => (given, zero),
        (Err(given), Err(zero)) => {
            assert_eq!(given, zero, "{name}: errors differ at angle 0");
            return format!("{name}: error {given}\n");
        }
        (given, zero) => panic!("{name}: one run failed: {given:?} / {zero:?}"),
    };
    let json = |result| {
        serde_json::to_string(&build_flat_report(result, config, ALL_REGIONS)).expect("JSON")
    };
    let heatmap = |result: &contrasty_core::FlatResult| {
        render_flat_heatmap(frame, &result.band_map).expect("a heatmap")
    };
    assert_eq!(json(&given), json(&zero), "{name}: report JSON differs");
    assert_eq!(heatmap(&given), heatmap(&zero), "{name}: heatmap differs");
    assert_eq!(given.band_map, zero.band_map, "{name}: band map differs");
    assert_eq!(
        given.classification_map, zero.classification_map,
        "{name}: classification map differs"
    );
    assert_eq!(given.warnings, zero.warnings, "{name}: warnings differ");
    for (one, other) in given.areas.iter().zip(&zero.areas) {
        assert_eq!(one.regions, other.regions, "{name}: regions differ");
    }
    assert_eq!(given, zero, "{name}: results differ");
    let again = check_flat_again(frame, &turned, config, &mut memory).expect("a second check");
    assert_eq!(given, again, "{name}: a check from memory differs");

    format!(
        "{name}: {}\n  heatmap {:016x} bands {:016x} classes {:016x}\n",
        json(&given),
        fingerprint(&heatmap(&given)),
        fingerprint(&given.band_map),
        fingerprint(&given.classification_map),
    )
}

/// Both estimators, and checks that angle 0 gives the same.
fn estimate_outputs(name: &str, frame: &Frame, area: AreaBox) -> String {
    let turned = box_at_angle_zero(area);
    let colour = estimate_text_colour(frame, area);
    assert_eq!(
        colour,
        estimate_text_colour(frame, turned),
        "{name}: Method C differs"
    );
    let finder = estimate_area_colour(frame, area, &mut AreaMemory::default());
    assert_eq!(
        finder,
        estimate_area_colour(frame, turned, &mut AreaMemory::default()),
        "{name}: the finder's estimate differs"
    );
    format!("{name}: {colour:?}\n  {finder:?}\n")
}

/// An area as the CLI reads it. `None` for the cases that test the CLI's own
/// errors, which never reach the check.
fn parse_area(value: &str) -> Option<FlatArea> {
    let parts: Vec<&str> = value.split(',').collect();
    let [x, y, width, height, colour] = parts[..] else {
        return None;
    };
    let number = |part: &str| part.parse::<u32>().ok();
    let colour = Rgb8::from_hex(colour).ok()?;
    Some(FlatArea::new(
        number(x)?,
        number(y)?,
        number(width)?,
        number(height)?,
        colour,
    ))
}

fn flat_config(args: &[&str]) -> FlatConfig {
    let mut config = if args.contains(&"--large-text") {
        FlatConfig::large_text()
    } else {
        FlatConfig::default()
    };
    for pair in args.windows(2) {
        let value = pair[1];
        match pair[0] {
            "--threshold" => config.threshold = value.parse().expect("threshold"),
            "--max-failing-pct" => config.max_failing_pct = value.parse().expect("max failing"),
            "--region-gap" => config.region_gap = value.parse().expect("region gap"),
            "--text-tolerance" => config.text_tolerance = value.parse().expect("tolerance"),
            "--edge-radius" => config.edge_radius = value.parse().expect("edge radius"),
            "--max-text-share" => config.max_text_share = value.parse().expect("text share"),
            _ => {}
        }
    }
    config
}

fn manifest_cases(dump: &mut String) -> usize {
    let text = std::fs::read_to_string(root().join("tests/cases.toml")).expect("cases.toml");
    let manifest: toml::Value = toml::from_str(&text).expect("cases.toml parses");
    let mut checked = 0;
    for case in manifest["case"].as_array().expect("cases") {
        let args: Vec<&str> = (case["args"].as_array().expect("args").iter())
            .map(|arg| arg.as_str().expect("a string argument"))
            .collect();
        let Some(image) = (args.windows(2)).find(|pair| pair[0] == "--image") else {
            continue;
        };
        let Some(areas) = (args.windows(2))
            .filter(|pair| pair[0] == "--area")
            .map(|pair| parse_area(pair[1]))
            .collect::<Option<Vec<FlatArea>>>()
        else {
            continue;
        };
        let name = case["name"].as_str().expect("a name");
        let path = root().join("tests/fixtures").join(image[1]);
        let Ok(decoded) = image::open(&path) else {
            // The corrupt-file cases have no image to check.
            continue;
        };
        let pixels = decoded.to_rgba8();
        let frame = Frame::new(pixels.width(), pixels.height(), pixels.as_raw()).expect("frame");
        dump.push_str(&flat_outputs(name, &frame, &areas, &flat_config(&args)));
        checked += 1;
    }
    checked
}

fn corpus_images(dump: &mut String) -> usize {
    let folder = root().join("tests/corpus/real");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .expect("the corpus folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.to_string_lossy().ends_with(".areas.json"))
        .collect();
    files.sort();
    let mut checked = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).expect("an areas file");
        let saved: Value = serde_json::from_str(&text).expect("JSON");
        let image_name = saved["image"]["name"].as_str().expect("an image name");
        let pixels = load(&folder.join(image_name));
        let frame = Frame::new(pixels.width(), pixels.height(), pixels.as_raw()).expect("frame");
        let settings = &saved["settings"];
        let mut config = FlatConfig::default();
        if let Some(value) = settings["threshold"].as_f64() {
            config.threshold = value;
        }
        if let Some(value) = settings["max_failing_pct"].as_f64() {
            config.max_failing_pct = value;
        }
        if let Some(value) = settings["text_tolerance"].as_u64() {
            config.text_tolerance = u8::try_from(value).expect("a tolerance");
        }
        if let Some(value) = settings["edge_radius"].as_u64() {
            config.edge_radius = u32::try_from(value).expect("an edge radius");
        }
        let number = |area: &Value, key: &str| {
            u32::try_from(area[key].as_u64().expect("a whole number")).expect("fits u32")
        };
        let mut areas = Vec::new();
        for (index, area) in saved["areas"].as_array().expect("areas").iter().enumerate() {
            let x = number(area, "x");
            let y = number(area, "y");
            let width = number(area, "width");
            let height = number(area, "height");
            let name = format!("{image_name} area {}", index + 1);
            let bounds = AreaBox {
                x,
                y,
                width,
                height,
                angle: 0.0,
            };
            dump.push_str(&estimate_outputs(&name, &frame, bounds));
            let Some(colour) = area["colour"].as_str() else {
                continue;
            };
            let mut flat = FlatArea::new(x, y, width, height, Rgb8::from_hex(colour).expect("hex"));
            if area["colour_estimated"].as_bool() == Some(true) {
                flat = flat.with_estimated_colour();
            }
            if area["outlined"].as_bool() == Some(true) {
                flat = flat.with_outline();
            }
            areas.push(flat);
        }
        dump.push_str(&flat_outputs(image_name, &frame, &areas, &config));
        // The same areas as estimates, so both paths of the check are covered.
        let estimated: Vec<FlatArea> = (areas.iter())
            .map(|area| area.with_estimated_colour())
            .collect();
        let name = format!("{image_name} estimated");
        dump.push_str(&flat_outputs(&name, &frame, &estimated, &config));
        checked += 1;
    }
    checked
}

fn colour_fixture_boxes(dump: &mut String) -> usize {
    let path = root().join("crates/contrasty-cli/tests/fixtures/colour-method-c-boxes.json");
    let text = std::fs::read_to_string(path).expect("the box fixture");
    let fixture: Value = serde_json::from_str(&text).expect("JSON");
    let mut current: Option<(String, RgbaImage)> = None;
    let mut checked = 0;
    for line in fixture["lines"].as_array().expect("lines") {
        let image_name = line["image"].as_str().expect("an image name");
        if current.as_ref().is_none_or(|(name, _)| name != image_name) {
            let pixels = load(&root().join("tests/corpus/real").join(image_name));
            current = Some((image_name.to_string(), pixels));
        }
        let (_, pixels) = current.as_ref().expect("an image");
        let frame = Frame::new(pixels.width(), pixels.height(), pixels.as_raw()).expect("frame");
        let number = |key: &str| u32::try_from(line[key].as_u64().expect("a number")).expect("u32");
        let bounds = AreaBox {
            x: number("x"),
            y: number("y"),
            width: number("width"),
            height: number("height"),
            angle: 0.0,
        };
        let name = format!("{image_name} model line {}", line["line"]);
        dump.push_str(&estimate_outputs(&name, &frame, bounds));
        checked += 1;
    }
    checked
}

/// Write the dump when `CONTRASTY_PARITY_DUMP` names a folder.
fn write_dump(file: &str, dump: &str) {
    if let Some(folder) = std::env::var_os("CONTRASTY_PARITY_DUMP") {
        std::fs::write(Path::new(&folder).join(file), dump).expect("write the dump");
    }
}

// The counts are those of the fixtures today, so a fixture that stops loading
// cannot shrink a test unnoticed.

#[test]
fn angle_zero_gives_the_same_bytes_for_every_flat_case() {
    let mut dump = String::new();
    assert_eq!(manifest_cases(&mut dump), 35, "flat cases with an image");
    write_dump("cases.txt", &dump);
}

#[test]
fn angle_zero_gives_the_same_bytes_for_every_corpus_image() {
    let mut dump = String::new();
    assert_eq!(corpus_images(&mut dump), 17, "corpus images");
    write_dump("corpus.txt", &dump);
}

#[test]
fn angle_zero_gives_the_same_estimates_for_every_model_box() {
    let mut dump = String::new();
    assert_eq!(colour_fixture_boxes(&mut dump), 40, "model boxes");
    write_dump("boxes.txt", &dump);
}
