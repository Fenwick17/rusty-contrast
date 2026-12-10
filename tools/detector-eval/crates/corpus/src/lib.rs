//! Corpus loading, synthetic generation and the common box type.
//!
//! This crate is deliberately light: it depends only on `image`, `serde`,
//! `serde_json`, `toml` and `anyhow`, so the synthetic corpus can be generated
//! without building the heavy OCR runtime.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};

/// An axis-aligned box in image pixels. Detections and labels share this type
/// so the scorer sees one shape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoxRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Detector confidence. Labels use `1.0`.
    #[serde(default = "unit_score")]
    pub score: f64,
}

const fn unit_score() -> f64 {
    1.0
}

impl BoxRect {
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64, score: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
            score,
        }
    }

    #[must_use]
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    #[must_use]
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    #[must_use]
    pub fn area(&self) -> f64 {
        self.width.max(0.0) * self.height.max(0.0)
    }
}

/// Whether an image is one of the author's real photos or a generated fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Real,
    Synthetic,
}

impl Kind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Synthetic => "synthetic",
        }
    }
}

/// One image in the evaluation corpus.
#[derive(Debug, Clone)]
pub struct CorpusImage {
    pub name: String,
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub labels: Vec<BoxRect>,
    pub tags: Vec<String>,
    pub scene_text: bool,
    pub kind: Kind,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    image: Vec<ManifestEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    file: String,
    tags: Vec<String>,
    scene_text: bool,
}

#[derive(Debug, Deserialize)]
struct AreasFile {
    schema_version: u32,
    image: AreasImage,
    areas: Vec<Area>,
}

#[derive(Debug, Deserialize)]
struct AreasImage {
    name: String,
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct Area {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    colour: Option<String>,
}

/// Load the real corpus from `tests/corpus/corpus.toml` and
/// `tests/corpus/real/`.
///
/// The manifest and the areas files are the author's ground truth; this
/// function only reads them.
pub fn load_real_corpus(repo_root: &Path) -> Result<Vec<CorpusImage>> {
    let corpus_dir = repo_root.join("tests/corpus");
    let manifest_path = corpus_dir.join("corpus.toml");
    let text = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("reading {}", manifest_path.display()))?;
    let manifest: Manifest =
        toml::from_str(&text).with_context(|| format!("parsing {}", manifest_path.display()))?;

    let mut images = Vec::with_capacity(manifest.image.len());
    for entry in manifest.image {
        let path = corpus_dir.join("real").join(&entry.file);
        let areas_path = path.with_extension(format!(
            "{}.areas.json",
            path.extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or_default()
        ));
        let (width, height) = image_dimensions(&path)?;
        let labels = load_areas(&areas_path, &entry.file, width, height)?;
        images.push(CorpusImage {
            name: entry.file,
            path,
            width,
            height,
            labels,
            tags: entry.tags,
            scene_text: entry.scene_text,
            kind: Kind::Real,
        });
    }
    Ok(images)
}

/// Load the synthetic corpus from `tests/corpus/synthetic/corpus.toml`.
pub fn load_synthetic_corpus(repo_root: &Path) -> Result<Vec<CorpusImage>> {
    let corpus_dir = repo_root.join("tests/corpus/synthetic");
    let manifest_path = corpus_dir.join("corpus.toml");
    let text = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("reading {}", manifest_path.display()))?;
    let manifest: Manifest =
        toml::from_str(&text).with_context(|| format!("parsing {}", manifest_path.display()))?;

    let mut images = Vec::with_capacity(manifest.image.len());
    for entry in manifest.image {
        let path = corpus_dir.join(&entry.file);
        let areas_path = path.with_extension(format!(
            "{}.areas.json",
            path.extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or_default()
        ));
        let (width, height) = image_dimensions(&path)?;
        let labels = load_areas(&areas_path, &entry.file, width, height)?;
        images.push(CorpusImage {
            name: entry.file,
            path,
            width,
            height,
            labels,
            tags: entry.tags,
            scene_text: entry.scene_text,
            kind: Kind::Synthetic,
        });
    }
    Ok(images)
}

fn image_dimensions(path: &Path) -> Result<(u32, u32)> {
    let reader = image::ImageReader::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("guessing format of {}", path.display()))?;
    let (width, height) = reader
        .into_dimensions()
        .with_context(|| format!("reading dimensions of {}", path.display()))?;
    Ok((width, height))
}

fn load_areas(path: &Path, expected_name: &str, width: u32, height: u32) -> Result<Vec<BoxRect>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let file: AreasFile =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    if file.schema_version != 1 {
        bail!(
            "{}: unsupported schema_version {} (expected 1)",
            path.display(),
            file.schema_version
        );
    }
    if file.image.name != expected_name {
        bail!(
            "{}: image name {:?} does not match manifest entry {:?}",
            path.display(),
            file.image.name,
            expected_name
        );
    }
    if file.image.width != width || file.image.height != height {
        bail!(
            "{}: areas file is {}x{} but the image is {}x{}",
            path.display(),
            file.image.width,
            file.image.height,
            width,
            height
        );
    }
    let mut labels = Vec::with_capacity(file.areas.len());
    for area in file.areas {
        if area.width < 1 || area.height < 1 {
            bail!("{}: area has non-positive size", path.display());
        }
        if area.x < 0
            || area.y < 0
            || area.x + area.width > i64::from(width)
            || area.y + area.height > i64::from(height)
        {
            bail!("{}: area lies outside the image", path.display());
        }
        // The colour is part of the labelling format but the detector
        // evaluation only scores geometry.
        let _ = area.colour;
        labels.push(BoxRect::new(
            area.x as f64,
            area.y as f64,
            area.width as f64,
            area.height as f64,
            1.0,
        ));
    }
    Ok(labels)
}

/// Decode an image to RGB8.
pub fn decode_rgb(path: &Path) -> Result<RgbImage> {
    let image = image::ImageReader::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("guessing format of {}", path.display()))?
        .decode()
        .with_context(|| format!("decoding {}", path.display()))?;
    Ok(image.to_rgb8())
}

/// Resize so the longer side is at most `cap`, preserving aspect ratio.
/// Images already within the cap are returned unchanged.
#[must_use]
pub fn resize_long_side(image: &RgbImage, cap: u32) -> RgbImage {
    let (width, height) = image.dimensions();
    let longer = width.max(height);
    if longer <= cap {
        return image.clone();
    }
    let scale = f64::from(cap) / f64::from(longer);
    let new_width = ((f64::from(width) * scale).round() as u32).max(1);
    let new_height = ((f64::from(height) * scale).round() as u32).max(1);
    image::imageops::resize(
        image,
        new_width,
        new_height,
        image::imageops::FilterType::Lanczos3,
    )
}

/// Resize so the longer side is at most `cap`, then round both dimensions to
/// the nearest multiple of `multiple` (at least `multiple`). The PP-OCRv6
/// ONNX models need dimensions that are multiples of 32.
#[must_use]
pub fn resize_long_side_multiple(image: &RgbImage, cap: u32, multiple: u32) -> RgbImage {
    let (width, height) = image.dimensions();
    let longer = width.max(height);
    let scale = if longer > cap {
        f64::from(cap) / f64::from(longer)
    } else {
        1.0
    };
    let round_to_multiple = |value: u32| {
        let rounded = ((value + multiple / 2) / multiple) * multiple;
        rounded.max(multiple)
    };
    let new_width = round_to_multiple(((f64::from(width) * scale).round() as u32).max(1));
    let new_height = round_to_multiple(((f64::from(height) * scale).round() as u32).max(1));
    image::imageops::resize(
        image,
        new_width,
        new_height,
        image::imageops::FilterType::Lanczos3,
    )
}

/// Scale a box from a resized image back to the original image.
#[must_use]
pub fn scale_box(box_rect: &BoxRect, resized: (u32, u32), original: (u32, u32)) -> BoxRect {
    let sx = f64::from(original.0) / f64::from(resized.0);
    let sy = f64::from(original.1) / f64::from(resized.1);
    BoxRect::new(
        box_rect.x * sx,
        box_rect.y * sy,
        box_rect.width * sx,
        box_rect.height * sy,
        box_rect.score,
    )
}

// ---------------------------------------------------------------------------
// Synthetic corpus
// ---------------------------------------------------------------------------

/// The six synthetic fixtures, in a fixed order.
pub const SYNTHETIC_FILES: [&str; 6] = [
    "synthetic-glyph-row.png",
    "synthetic-two-rows.png",
    "synthetic-gradient.png",
    "synthetic-stripes.png",
    "synthetic-low-contrast.png",
    "synthetic-small-text.png",
];

/// Generate the six deterministic synthetic images, their areas files and the
/// manifest into `tests/corpus/synthetic/`. Running it twice produces the same
/// bytes.
pub fn generate_synthetic(repo_root: &Path) -> Result<()> {
    let dir = repo_root.join("tests/corpus/synthetic");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;

    let mut manifest = String::from(
        "# Generated by `cargo run -p detector-eval-corpus --bin gen-synthetic`.\n\
         # Deterministic fixtures with hand-specified ground truth.\n\n",
    );

    for spec in synthetic_specs() {
        let mut image = (spec.background)(spec.width, spec.height);
        let mut labels = Vec::new();
        for row in &spec.rows {
            let rect = draw_glyph_row(&mut image, row);
            labels.push(rect);
        }
        let path = dir.join(spec.file);
        image
            .save(&path)
            .with_context(|| format!("writing {}", path.display()))?;
        write_areas_file(&dir, spec.file, &image, &labels, spec.text_colour)?;

        manifest.push_str("[[image]]\n");
        manifest.push_str(&format!("file = \"{}\"\n", spec.file));
        let tags = spec
            .tags
            .iter()
            .map(|tag| format!("\"{tag}\""))
            .collect::<Vec<_>>()
            .join(", ");
        manifest.push_str(&format!("tags = [{tags}]\n"));
        manifest.push_str(&format!("scene_text = {}\n\n", spec.scene_text));
    }

    let manifest_path = dir.join("corpus.toml");
    std::fs::write(&manifest_path, manifest)
        .with_context(|| format!("writing {}", manifest_path.display()))?;
    Ok(())
}

struct RowSpec {
    x: u32,
    y: u32,
    glyph_width: u32,
    glyph_height: u32,
    gap: u32,
    count: u32,
    colour: Rgb<u8>,
}

struct SyntheticSpec {
    file: &'static str,
    width: u32,
    height: u32,
    tags: &'static [&'static str],
    scene_text: bool,
    text_colour: &'static str,
    background: fn(u32, u32) -> RgbImage,
    rows: Vec<RowSpec>,
}

fn synthetic_specs() -> Vec<SyntheticSpec> {
    let white = Rgb([255, 255, 255]);
    let low = Rgb([0x80, 0x80, 0x80]);
    vec![
        SyntheticSpec {
            file: SYNTHETIC_FILES[0],
            width: 320,
            height: 200,
            tags: &["photo", "busy"],
            scene_text: false,
            text_colour: "#ffffff",
            background: noise_background,
            rows: vec![RowSpec {
                x: 40,
                y: 60,
                glyph_width: 16,
                glyph_height: 32,
                gap: 12,
                count: 6,
                colour: white,
            }],
        },
        SyntheticSpec {
            file: SYNTHETIC_FILES[1],
            width: 320,
            height: 200,
            tags: &["photo"],
            scene_text: false,
            text_colour: "#ffffff",
            background: noise_background,
            rows: vec![
                RowSpec {
                    x: 40,
                    y: 40,
                    glyph_width: 14,
                    glyph_height: 28,
                    gap: 10,
                    count: 5,
                    colour: white,
                },
                RowSpec {
                    x: 40,
                    y: 120,
                    glyph_width: 14,
                    glyph_height: 28,
                    gap: 10,
                    count: 5,
                    colour: white,
                },
            ],
        },
        SyntheticSpec {
            file: SYNTHETIC_FILES[2],
            width: 320,
            height: 200,
            tags: &["photo"],
            scene_text: false,
            text_colour: "#ffffff",
            background: gradient_background,
            rows: vec![RowSpec {
                x: 40,
                y: 80,
                glyph_width: 16,
                glyph_height: 32,
                gap: 12,
                count: 6,
                colour: white,
            }],
        },
        SyntheticSpec {
            file: SYNTHETIC_FILES[3],
            width: 320,
            height: 200,
            tags: &["photo", "busy"],
            scene_text: false,
            text_colour: "#ff3030",
            background: stripe_background,
            rows: vec![RowSpec {
                x: 40,
                y: 80,
                glyph_width: 16,
                glyph_height: 32,
                gap: 12,
                count: 6,
                colour: Rgb([0xff, 0x30, 0x30]),
            }],
        },
        SyntheticSpec {
            file: SYNTHETIC_FILES[4],
            width: 320,
            height: 200,
            tags: &["flat", "small"],
            scene_text: false,
            text_colour: "#808080",
            background: flat_background,
            rows: vec![RowSpec {
                x: 40,
                y: 80,
                glyph_width: 16,
                glyph_height: 32,
                gap: 12,
                count: 6,
                colour: low,
            }],
        },
        SyntheticSpec {
            file: SYNTHETIC_FILES[5],
            width: 320,
            height: 200,
            tags: &["flat", "small"],
            scene_text: false,
            text_colour: "#ffffff",
            background: navy_background,
            rows: vec![RowSpec {
                x: 40,
                y: 80,
                glyph_width: 6,
                glyph_height: 12,
                gap: 6,
                count: 8,
                colour: white,
            }],
        },
    ]
}

fn draw_glyph_row(image: &mut RgbImage, row: &RowSpec) -> BoxRect {
    for index in 0..row.count {
        let x = row.x + index * (row.glyph_width + row.gap);
        for y in row.y..row.y + row.glyph_height {
            for px in x..x + row.glyph_width {
                if px < image.width() && y < image.height() {
                    image.put_pixel(px, y, row.colour);
                }
            }
        }
    }
    let width = row.count * row.glyph_width + (row.count - 1) * row.gap;
    BoxRect::new(
        f64::from(row.x),
        f64::from(row.y),
        f64::from(width),
        f64::from(row.glyph_height),
        1.0,
    )
}

fn write_areas_file(
    dir: &Path,
    file: &str,
    image: &RgbImage,
    labels: &[BoxRect],
    colour: &str,
) -> Result<()> {
    let areas: Vec<serde_json::Value> = labels
        .iter()
        .map(|label| {
            serde_json::json!({
                "x": label.x as i64,
                "y": label.y as i64,
                "width": label.width as i64,
                "height": label.height as i64,
                "colour": colour,
            })
        })
        .collect();
    let value = serde_json::json!({
        "schema_version": 1,
        "image": {
            "name": file,
            "width": image.width(),
            "height": image.height(),
        },
        "areas": areas,
        "settings": { "threshold": 4.5 },
    });
    let path = dir.join(format!("{file}.areas.json"));
    let text = serde_json::to_string_pretty(&value)?;
    std::fs::write(&path, format!("{text}\n"))
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

/// Deterministic xorshift noise so the fixtures are reproducible.
fn noise_background(width: u32, height: u32) -> RgbImage {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut image = RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let value = 40 + (state % 80) as u8;
            image.put_pixel(x, y, Rgb([value, value, value]));
        }
    }
    image
}

fn gradient_background(width: u32, height: u32) -> RgbImage {
    let mut image = RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let r = (x * 255 / width.saturating_sub(1).max(1)) as u8;
            let g = (y * 255 / height.saturating_sub(1).max(1)) as u8;
            let b = ((x + y) * 255 / (width + height).saturating_sub(2).max(1)) as u8;
            image.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    image
}

fn stripe_background(width: u32, height: u32) -> RgbImage {
    let mut image = RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let value = if (x / 8) % 2 == 0 { 30 } else { 200 };
            image.put_pixel(x, y, Rgb([value, value, value]));
        }
    }
    image
}

fn flat_background(width: u32, height: u32) -> RgbImage {
    RgbImage::from_pixel(width, height, Rgb([0x70, 0x70, 0x70]))
}

fn navy_background(width: u32, height: u32) -> RgbImage {
    RgbImage::from_pixel(width, height, Rgb([0x1e, 0x3a, 0x5f]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_geometry_is_hand_computed() {
        let b = BoxRect::new(10.0, 20.0, 30.0, 40.0, 1.0);
        assert_eq!(b.right(), 40.0);
        assert_eq!(b.bottom(), 60.0);
        assert_eq!(b.area(), 1200.0);
    }

    #[test]
    fn resize_keeps_aspect_ratio_and_caps_the_longer_side() {
        let image = RgbImage::new(1280, 720);
        let resized = resize_long_side(&image, 960);
        assert_eq!(resized.dimensions(), (960, 540));
    }

    #[test]
    fn resize_leaves_small_images_alone() {
        let image = RgbImage::new(320, 200);
        let resized = resize_long_side(&image, 960);
        assert_eq!(resized.dimensions(), (320, 200));
    }

    #[test]
    fn scale_box_maps_back_to_the_original_pixels() {
        let b = BoxRect::new(10.0, 20.0, 30.0, 40.0, 0.5);
        let scaled = scale_box(&b, (960, 540), (1280, 720));
        assert!((scaled.x - 10.0 * 1280.0 / 960.0).abs() < 1e-9);
        assert!((scaled.y - 20.0 * 720.0 / 540.0).abs() < 1e-9);
        assert!((scaled.width - 30.0 * 1280.0 / 960.0).abs() < 1e-9);
        assert!((scaled.height - 40.0 * 720.0 / 540.0).abs() < 1e-9);
        assert_eq!(scaled.score, 0.5);
    }
}
