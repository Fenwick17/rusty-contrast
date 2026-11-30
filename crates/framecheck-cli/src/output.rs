//! Human-readable summary rendering.

use std::path::Path;

use framecheck_core::{ContrastConfig, ContrastFinding};

pub fn print_summary(finding: &ContrastFinding, config: &ContrastConfig, heatmap: Option<&Path>) {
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
}
