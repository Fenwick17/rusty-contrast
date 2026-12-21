//! Human-readable and JSON report rendering.

use std::path::Path;

use contrasty_core::{
    BandCounts, ContrastConfig, ContrastFinding, FlatArea, FlatAreaResult, FlatConfig, FlatResult,
    GradientDirection, Region, Status, hex_colour,
};
use serde::Serialize;

use crate::error::CliError;

/// Print the human-readable summary.
///
/// The summary lines from Slice 2 are kept unchanged; the band breakdown and
/// region list are appended after them.
/// A contrast ratio cut down (floored) to two decimals, never rounded up:
/// WCAG 2.x ratios are not rounded, so 4.4985 prints as 4.49, not 4.50. The
/// floor is checked against the value, because 4.29 x 100 is just under 429.
fn ratio(value: f64) -> String {
    let mut hundredths = (value * 100.0).floor();
    if (hundredths + 1.0) / 100.0 <= value {
        hundredths += 1.0;
    } else if hundredths / 100.0 > value {
        hundredths -= 1.0;
    }
    let whole = (hundredths / 100.0).floor();
    format!("{whole}.{:02}", hundredths - whole * 100.0)
}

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
    println!("  worst ratio:  {}:1", ratio(worst));
    println!("  p05 ratio:    {}:1", ratio(p05));
    println!("  median:       {}:1", ratio(median));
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
            "    #{} bbox ({}, {}) {}x{}, worst {}:1, {}, {} pixels",
            index + 1,
            region.x,
            region.y,
            region.width,
            region.height,
            ratio(region.worst_ratio),
            region.severity.label(),
            region.failing_pixels,
        );
    }
    if regions_omitted > 0 {
        println!("  ... {regions_omitted} more regions omitted");
    }
}

/// Print the human-readable summary for a flattened-image check.
///
/// One block per user-supplied area, each with its own verdict, then an overall
/// result line. The note about tinted pixels is always printed: in this mode
/// only background pixels are measured, so a tint marks a background pixel that
/// fights the text colour.
pub fn print_flat_summary(
    result: &FlatResult,
    config: &FlatConfig,
    max_regions: usize,
    heatmap: Option<&Path>,
) {
    let verdict = status_verdict(result.status);
    println!("Flat contrast check: {verdict}");
    println!(
        "  {} area(s); text pixels are found by colour and only background pixels are measured",
        result.areas.len()
    );
    if let Some(path) = heatmap {
        println!("  heatmap:      {}", path.display());
    }
    for warning in &result.warnings {
        println!("  warning:      {warning}");
    }

    for (index, area_result) in result.areas.iter().enumerate() {
        print_area_summary(index + 1, area_result, config, max_regions);
    }

    let failed = result
        .areas
        .iter()
        .filter(|area| area.finding.status == Status::Fail)
        .count();
    let unverified = result
        .areas
        .iter()
        .filter(|area| area.finding.status == Status::Unverified)
        .count();
    println!(
        "Overall: {verdict} ({failed} failed, {unverified} can't confirm, {} areas)",
        result.areas.len()
    );
    if result.status == Status::Unverified {
        println!(
            "CAN'T CONFIRM: the measured result would pass, but the text/background separation is unreliable, so the result cannot be confirmed."
        );
    }
    println!("Tinted pixels are background pixels that fight the text colour.");
}

fn status_verdict(status: Status) -> &'static str {
    match status {
        Status::Pass => "PASS",
        Status::Fail => "FAIL",
        _ => "CAN'T CONFIRM",
    }
}

/// The text colour of an area, or its gradient.
fn fill(area: &FlatArea) -> String {
    let Some(gradient) = area.gradient else {
        return format!("text colour {}", hex_colour(area.colour));
    };
    let direction = match gradient.direction {
        GradientDirection::TopToBottom => "top to bottom",
        GradientDirection::LeftToRight => "left to right",
        GradientDirection::BottomToTop => "bottom to top",
        GradientDirection::RightToLeft => "right to left",
    };
    format!(
        "text gradient {} to {}, {direction}",
        hex_colour(gradient.from),
        hex_colour(gradient.to)
    )
}

fn print_area_summary(
    number: usize,
    area_result: &FlatAreaResult,
    config: &FlatConfig,
    max_regions: usize,
) {
    let finding = &area_result.finding;
    let area = finding.area;
    let verdict = status_verdict(finding.status);
    // An upright area prints exactly as before; a turned one names its angle.
    let turned = if area.angle == 0.0 {
        String::new()
    } else {
        format!(", turned {} degrees", area.angle)
    };
    println!(
        "  area {number}: box ({}, {}) {}x{}{turned}, {}",
        area.x,
        area.y,
        area.width,
        area.height,
        fill(&area)
    );
    println!("    text pixels:       {}", finding.text_pixel_count);
    println!("    background pixels: {}", finding.background_pixel_count);
    println!("    text share:        {:.2}%", finding.text_share * 100.0);
    println!("    reliability:       {}", finding.reliability.label());
    println!("    worst ratio:  {}:1", ratio(finding.worst_ratio));
    println!("    p05 ratio:    {}:1", ratio(finding.p05_ratio));
    println!("    median:       {}:1", ratio(finding.median_ratio));
    println!(
        "    failing:      {:.2}% (threshold {:.2}:1, max {:.2}%)",
        finding.failing_pct, config.threshold, config.max_failing_pct
    );
    println!(
        "    bands:        pass {} ({:.2}%), fail {} ({:.2}%), severe {} ({:.2}%)",
        area_result.bands.pass.pixels,
        area_result.bands.pass.percent,
        area_result.bands.fail.pixels,
        area_result.bands.fail.percent,
        area_result.bands.severe.pixels,
        area_result.bands.severe.percent,
    );
    let regions_total = area_result.regions.len();
    let shown = regions_total.min(max_regions);
    println!("    regions:      {shown} of {regions_total} shown");
    for (index, region) in area_result.regions[..shown].iter().enumerate() {
        println!(
            "      #{} bbox ({}, {}) {}x{}, worst {}:1, {}, {} pixels",
            index + 1,
            region.x,
            region.y,
            region.width,
            region.height,
            ratio(region.worst_ratio),
            region.severity.label(),
            region.failing_pixels,
        );
    }
    if regions_total > shown {
        println!("    ... {} more regions omitted", regions_total - shown);
    }
    println!("    status:       {}", finding.status.label());
    println!("    result:       {verdict}");
    if let Some(reason) = finding.reason {
        println!(
            "    note:         {}",
            reason.message_for(&area, config.text_tolerance)
        );
    } else if finding.status == Status::Unverified {
        println!(
            "    note:         the measured result would pass, but the separation is unreliable; this area cannot be confirmed"
        );
    }
}

/// Print a versioned JSON report as one object on stdout.
///
/// # Errors
///
/// Returns [`CliError::Json`] if the report cannot be serialised.
pub fn print_json<T: Serialize>(report: &T) -> Result<(), CliError> {
    let json = serde_json::to_string(report).map_err(CliError::Json)?;
    println!("{json}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ratio;

    // Expected strings are the hand-cut values: never rounded up.
    #[test]
    fn ratios_are_cut_down_to_two_decimals() {
        assert_eq!(ratio(4.4985), "4.49");
        assert_eq!(ratio(4.4999), "4.49");
        assert_eq!(ratio(4.542), "4.54");
        assert_eq!(ratio(4.5), "4.50");
        assert_eq!(ratio(3.0), "3.00");
        assert_eq!(ratio(2.9999), "2.99");
        assert_eq!(ratio(21.0), "21.00");
    }

    // 4.29 x 100 is 428.99999999999994 in floating point.
    #[test]
    fn floating_point_products_do_not_lose_a_hundredth() {
        assert_eq!(ratio(4.29), "4.29");
        assert_eq!(ratio(4.5 - 4.0 * f64::EPSILON), "4.49");
    }
}
