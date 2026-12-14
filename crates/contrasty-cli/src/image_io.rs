//! Image loading, PNG writing and output-path validation.

use std::path::{Path, PathBuf};

use crate::error::CliError;

/// Load a PNG or JPEG image into a raw RGBA8 buffer with its dimensions.
///
/// JPEG has no alpha channel, so a decoded JPEG is treated as opaque RGB
/// (`to_rgba8` fills alpha with 255).
pub fn load_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), CliError> {
    let image = image::open(path)?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok((width, height, rgba.into_raw()))
}

/// Validate the heatmap output path before any work is done.
///
/// `inputs` pairs each input path with the flag that supplied it, so the error
/// names the conflicting option.
pub fn validate_heatmap_path(heatmap: &Path, inputs: &[(&str, &Path)]) -> Result<(), CliError> {
    if !is_png_path(heatmap) {
        return Err(CliError::InvalidArgument(format!(
            "heatmap output must be a .png file, got {}",
            heatmap.display()
        )));
    }
    for (flag, input) in inputs {
        if paths_refer_to_same_file(heatmap, input) {
            return Err(CliError::InvalidArgument(format!(
                "heatmap path must not be the same file as {flag}"
            )));
        }
    }
    Ok(())
}

fn is_png_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
}

fn paths_refer_to_same_file(a: &Path, b: &Path) -> bool {
    match (canonical_or_parent(a), canonical_or_parent(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

fn canonical_or_parent(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    let parent = path.parent()?;
    let file_name = path.file_name()?;
    let parent = parent.canonicalize().ok()?;
    Some(parent.join(file_name))
}

/// Encode an RGBA buffer as a PNG and write it atomically via a temporary file.
pub fn write_png(path: &Path, width: u32, height: u32, buffer: Vec<u8>) -> Result<(), CliError> {
    let image = image::RgbaImage::from_raw(width, height, buffer)
        .ok_or_else(|| CliError::InvalidArgument("heatmap buffer size mismatch".into()))?;
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(CliError::WriteImage)?;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp_path = parent.join(format!(".framecheck-heatmap-{timestamp}.png"));
    if let Err(error) = std::fs::write(&temp_path, &bytes) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(CliError::Io(error));
    }
    if let Err(error) = std::fs::rename(&temp_path, path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(CliError::Io(error));
    }
    Ok(())
}
