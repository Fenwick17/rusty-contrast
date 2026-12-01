//! Human-readable and JSON report rendering.

use std::path::Path;

use framecheck_core::{BandCounts, ContrastConfig, ContrastFinding, Region, Report};

use crate::error::CliError;

/// Print the human-readable summary.
///
/// The summary lines from Slice 2 are kept unchanged; the band breakdown and
/// region list are appended after them.
pub fn print_summary(
    finding: &ContrastFinding,
    config: &ContrastConfig,
    band_counts: &BandCounts,
    regions: &[Region],
    regions_total: usize,
    regions_omitted: usize,
    heatmap: Option<&Path>,
) {
    let verdict = if finding.failed { "FAIL" } else { "PASS" };
    let count = finding.text_pixel_count;
    let worst = finding.worst_ratio;
    let p05 = finding.p05_ratio;
    let median = finding.median_ratio;
    let failing = finding.failing_pct;
    let threshold = config.threshold;
    let max = config.max_failing_pct;

    println!("Contrast check: {verdict}");
    println!("  text pixels:  {count}");
    println!("  solid opacity: {:.2}", finding.solid_opacity);
    println!("  worst ratio:  {worst:.2}:1");
    println!("  p05 ratio:    {p05:.2}:1");
    println!("  median:       {median:.2}:1");
    println!("  failing:      {failing:.2}% (threshold {threshold:.2}:1, max {max:.2}%)");
    if let Some(path) = heatmap {
        println!("  heatmap:      {}", path.display());
    }

    println!(
        "  bands:        pass {} ({:.2}%), fail {} ({:.2}%), severe {} ({:.2}%)",
        band_counts.pass.pixels,
        band_counts.pass.percent,
        band_counts.fail.pixels,
        band_counts.fail.percent,
        band_counts.severe.pixels,
        band_counts.severe.percent,
    );
    println!(
        "  regions:      {} of {} shown",
        regions.len(),
        regions_total
    );
    for (index, region) in regions.iter().enumerate() {
        println!(
            "    #{} bbox ({}, {}) {}x{}, worst {:.2}:1, {}, {} pixels",
            index + 1,
            region.x,
            region.y,
            region.width,
            region.height,
            region.worst_ratio,
            region.severity.label(),
            region.failing_pixels,
        );
    }
    if regions_omitted > 0 {
        println!("  ... {regions_omitted} more regions omitted");
    }
}

/// Print the versioned JSON report as one object on stdout.
pub fn print_json(report: &Report) -> Result<(), CliError> {
    let json = serde_json::to_string(report).map_err(CliError::Json)?;
    println!("{json}");
    Ok(())
}
