//! Pure scoring functions for the detector evaluation.
//!
//! Every expectation in the tests below is hand arithmetic, not output copied
//! from the implementation. The metrics are:
//!
//! - recall at IoU >= 0.5 and >= 0.3: the share of labelled boxes with a
//!   detection whose IoU with them reaches the threshold;
//! - coverage recall: the share of labelled boxes whose area is at least 90
//!   percent covered by the union of all detections (detections may be larger);
//! - precision at IoU >= 0.3: the share of detections that reach IoU 0.3 with
//!   some labelled box;
//! - false boxes: detections that reach no labelled box. On a `scene_text`
//!   image these are reported as unlabelled detections instead, because the
//!   photo itself contains real text that was intentionally not labelled.

use detector_eval_corpus::BoxRect;
use serde::Serialize;

/// The area shared by two axis-aligned boxes.
#[must_use]
pub fn intersection_area(a: &BoxRect, b: &BoxRect) -> f64 {
    let width = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0);
    let height = (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
    width * height
}

/// Intersection over union of two boxes.
#[must_use]
pub fn iou(a: &BoxRect, b: &BoxRect) -> f64 {
    let intersection = intersection_area(a, b);
    let union = a.area() + b.area() - intersection;
    if union <= 0.0 {
        0.0
    } else {
        intersection / union
    }
}

/// The area of `target` covered by the union of `detections`.
///
/// Uses coordinate compression, so overlapping detections are counted once and
/// detections larger than the target are clipped to it.
#[must_use]
pub fn covered_area(target: &BoxRect, detections: &[BoxRect]) -> f64 {
    let mut xs = vec![target.x, target.right()];
    let mut ys = vec![target.y, target.bottom()];
    let mut intersections = Vec::new();
    for detection in detections {
        let x0 = target.x.max(detection.x);
        let y0 = target.y.max(detection.y);
        let x1 = target.right().min(detection.right());
        let y1 = target.bottom().min(detection.bottom());
        if x1 > x0 && y1 > y0 {
            intersections.push((x0, y0, x1, y1));
            xs.push(x0);
            xs.push(x1);
            ys.push(y0);
            ys.push(y1);
        }
    }
    if intersections.is_empty() {
        return 0.0;
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    ys.sort_by(f64::total_cmp);
    ys.dedup();

    let mut area = 0.0;
    for x_pair in xs.windows(2) {
        let centre_x = (x_pair[0] + x_pair[1]) / 2.0;
        for y_pair in ys.windows(2) {
            let centre_y = (y_pair[0] + y_pair[1]) / 2.0;
            let inside = intersections.iter().any(|&(x0, y0, x1, y1)| {
                centre_x >= x0 && centre_x < x1 && centre_y >= y0 && centre_y < y1
            });
            if inside {
                area += (x_pair[1] - x_pair[0]) * (y_pair[1] - y_pair[0]);
            }
        }
    }
    area
}

/// The share of `target` covered by the union of `detections`.
#[must_use]
pub fn coverage(target: &BoxRect, detections: &[BoxRect]) -> f64 {
    let area = target.area();
    if area <= 0.0 {
        0.0
    } else {
        covered_area(target, detections) / area
    }
}

/// Per-image metrics for one candidate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ImageScore {
    pub recall_50: f64,
    pub recall_30: f64,
    pub coverage_recall: f64,
    pub precision_30: f64,
    pub false_boxes: usize,
    pub unlabelled_detections: usize,
    pub matched_labels: usize,
    pub labels: usize,
    pub detections: usize,
}

/// Score one image.
///
/// `scene_text` marks an image whose photo contains real text that was not
/// labelled. Unmatched detections there are counted as `unlabelled_detections`
/// and not as false boxes.
#[must_use]
pub fn score_image(labels: &[BoxRect], detections: &[BoxRect], scene_text: bool) -> ImageScore {
    let mut matched_labels_50 = 0;
    let mut matched_labels_30 = 0;
    let mut covered = 0;
    for label in labels {
        let best = detections
            .iter()
            .map(|detection| iou(label, detection))
            .fold(0.0, f64::max);
        if best >= 0.5 {
            matched_labels_50 += 1;
        }
        if best >= 0.3 {
            matched_labels_30 += 1;
        }
        if coverage(label, detections) >= 0.9 {
            covered += 1;
        }
    }

    let mut matched_detections = 0;
    for detection in detections {
        let best = labels
            .iter()
            .map(|label| iou(detection, label))
            .fold(0.0, f64::max);
        if best >= 0.3 {
            matched_detections += 1;
        }
    }
    let unmatched = detections.len() - matched_detections;
    let (false_boxes, unlabelled_detections) = if scene_text {
        (0, unmatched)
    } else {
        (unmatched, 0)
    };

    let label_count = labels.len();
    let detection_count = detections.len();
    let ratio = |count: usize, total: usize| {
        if total == 0 {
            1.0
        } else {
            count as f64 / total as f64
        }
    };

    ImageScore {
        recall_50: ratio(matched_labels_50, label_count),
        recall_30: ratio(matched_labels_30, label_count),
        coverage_recall: ratio(covered, label_count),
        precision_30: ratio(matched_detections, detection_count),
        false_boxes,
        unlabelled_detections,
        matched_labels: matched_labels_50,
        labels: label_count,
        detections: detection_count,
    }
}

/// Aggregated metrics for one candidate over a set of images.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Aggregate {
    pub images: usize,
    pub recall_50: f64,
    pub recall_30: f64,
    pub coverage_recall: f64,
    pub precision_30: f64,
    pub false_boxes: f64,
    pub unlabelled_detections: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
}

/// Average the per-image metrics and take the median and p95 of the times.
///
/// The p95 uses the nearest-rank method: sort ascending and take index
/// `ceil(0.95 * n) - 1`, so with eight images p95 is the slowest image.
#[must_use]
pub fn aggregate(scores: &[ImageScore], times_ms: &[f64]) -> Aggregate {
    let n = scores.len();
    let mean = |values: &[f64]| {
        if values.is_empty() {
            0.0
        } else {
            values.iter().sum::<f64>() / values.len() as f64
        }
    };
    let recall_50 = mean(&scores.iter().map(|s| s.recall_50).collect::<Vec<_>>());
    let recall_30 = mean(&scores.iter().map(|s| s.recall_30).collect::<Vec<_>>());
    let coverage_recall = mean(&scores.iter().map(|s| s.coverage_recall).collect::<Vec<_>>());
    let precision_30 = mean(&scores.iter().map(|s| s.precision_30).collect::<Vec<_>>());
    let false_boxes = mean(
        &scores
            .iter()
            .map(|s| s.false_boxes as f64)
            .collect::<Vec<_>>(),
    );
    let unlabelled_detections = mean(
        &scores
            .iter()
            .map(|s| s.unlabelled_detections as f64)
            .collect::<Vec<_>>(),
    );

    let mut sorted = times_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = if sorted.is_empty() {
        0.0
    } else if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    };
    let p95 = if sorted.is_empty() {
        0.0
    } else {
        let rank = (0.95 * sorted.len() as f64).ceil() as usize;
        sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
    };

    Aggregate {
        images: n,
        recall_50,
        recall_30,
        coverage_recall,
        precision_30,
        false_boxes,
        unlabelled_detections,
        median_ms: median,
        p95_ms: p95,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: f64, y: f64, width: f64, height: f64) -> BoxRect {
        BoxRect::new(x, y, width, height, 1.0)
    }

    #[test]
    fn iou_of_identical_boxes_is_one() {
        let a = b(0.0, 0.0, 10.0, 10.0);
        assert_eq!(iou(&a, &a), 1.0);
    }

    #[test]
    fn iou_of_disjoint_boxes_is_zero() {
        let a = b(0.0, 0.0, 10.0, 10.0);
        let c = b(20.0, 20.0, 10.0, 10.0);
        assert_eq!(iou(&a, &c), 0.0);
    }

    #[test]
    fn iou_of_half_overlap_is_one_third() {
        // A = 10x10 at (0,0), B = 10x10 at (5,0).
        // Intersection = 5x10 = 50. Union = 100 + 100 - 50 = 150.
        // IoU = 50 / 150 = 1/3.
        let a = b(0.0, 0.0, 10.0, 10.0);
        let c = b(5.0, 0.0, 10.0, 10.0);
        assert!((iou(&a, &c) - 1.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn iou_of_a_contained_box_is_the_area_ratio() {
        // A = 10x10, B = 5x5 inside it. Intersection = 25, union = 100.
        let a = b(0.0, 0.0, 10.0, 10.0);
        let c = b(2.0, 2.0, 5.0, 5.0);
        assert!((iou(&a, &c) - 0.25).abs() < 1e-12);
    }

    #[test]
    fn coverage_of_half_the_target_is_one_half() {
        let target = b(0.0, 0.0, 10.0, 10.0);
        let detections = [b(0.0, 0.0, 5.0, 10.0)];
        assert!((coverage(&target, &detections) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn two_halves_cover_the_target_once() {
        let target = b(0.0, 0.0, 10.0, 10.0);
        let detections = [b(0.0, 0.0, 5.0, 10.0), b(5.0, 0.0, 5.0, 10.0)];
        assert!((coverage(&target, &detections) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn overlapping_detections_are_counted_once() {
        // The second detection is entirely inside the first, so the union is
        // still the whole target.
        let target = b(0.0, 0.0, 10.0, 10.0);
        let detections = [b(0.0, 0.0, 10.0, 10.0), b(0.0, 0.0, 5.0, 5.0)];
        assert!((coverage(&target, &detections) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_larger_detection_covers_the_target() {
        let target = b(2.0, 2.0, 6.0, 6.0);
        let detections = [b(0.0, 0.0, 10.0, 10.0)];
        assert!((coverage(&target, &detections) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_perfect_detection_scores_one_everywhere() {
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let detections = [b(0.0, 0.0, 10.0, 10.0)];
        let score = score_image(&labels, &detections, false);
        assert_eq!(score.recall_50, 1.0);
        assert_eq!(score.recall_30, 1.0);
        assert_eq!(score.coverage_recall, 1.0);
        assert_eq!(score.precision_30, 1.0);
        assert_eq!(score.false_boxes, 0);
        assert_eq!(score.unlabelled_detections, 0);
    }

    #[test]
    fn an_extra_detection_is_a_false_box() {
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let detections = [b(0.0, 0.0, 10.0, 10.0), b(20.0, 20.0, 10.0, 10.0)];
        let score = score_image(&labels, &detections, false);
        assert_eq!(score.recall_50, 1.0);
        assert_eq!(score.precision_30, 0.5);
        assert_eq!(score.false_boxes, 1);
        assert_eq!(score.unlabelled_detections, 0);
    }

    #[test]
    fn a_one_third_overlap_passes_recall_30_but_not_recall_50() {
        // IoU = 1/3, so recall@0.3 is 1 and recall@0.5 is 0. Coverage is
        // 50 / 100 = 0.5, below 0.9. Precision is 1 because IoU >= 0.3.
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let detections = [b(5.0, 0.0, 10.0, 10.0)];
        let score = score_image(&labels, &detections, false);
        assert_eq!(score.recall_50, 0.0);
        assert_eq!(score.recall_30, 1.0);
        assert_eq!(score.coverage_recall, 0.0);
        assert_eq!(score.precision_30, 1.0);
        assert_eq!(score.false_boxes, 0);
    }

    #[test]
    fn a_quarter_overlap_fails_every_iou_metric_but_covers_the_label() {
        // A 20x20 detection over a 10x10 label: IoU = 100 / 400 = 0.25, so
        // recall@0.3 and precision@0.3 are 0, but coverage is 1.0.
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let detections = [b(0.0, 0.0, 20.0, 20.0)];
        let score = score_image(&labels, &detections, false);
        assert_eq!(score.recall_50, 0.0);
        assert_eq!(score.recall_30, 0.0);
        assert_eq!(score.coverage_recall, 1.0);
        assert_eq!(score.precision_30, 0.0);
        assert_eq!(score.false_boxes, 1);
    }

    #[test]
    fn scene_text_detections_are_unlabelled_not_false() {
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let detections = [b(0.0, 0.0, 10.0, 10.0), b(20.0, 20.0, 10.0, 10.0)];
        let score = score_image(&labels, &detections, true);
        assert_eq!(score.false_boxes, 0);
        assert_eq!(score.unlabelled_detections, 1);
        assert_eq!(score.precision_30, 0.5);
    }

    #[test]
    fn no_detections_gives_zero_recall_and_vacuous_precision() {
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let score = score_image(&labels, &[], false);
        assert_eq!(score.recall_50, 0.0);
        assert_eq!(score.recall_30, 0.0);
        assert_eq!(score.coverage_recall, 0.0);
        assert_eq!(score.precision_30, 1.0);
        assert_eq!(score.false_boxes, 0);
    }

    #[test]
    fn aggregate_averages_metrics_and_takes_median_and_p95() {
        // Two images: the first scores 1.0 recall, the second 0.0.
        // Mean recall = 0.5. Times [10, 20, 30, 40] give median 25 and
        // p95 = nearest rank ceil(0.95 * 4) - 1 = index 3 = 40.
        let scores = [
            ImageScore {
                recall_50: 1.0,
                recall_30: 1.0,
                coverage_recall: 1.0,
                precision_30: 1.0,
                false_boxes: 0,
                unlabelled_detections: 0,
                matched_labels: 1,
                labels: 1,
                detections: 1,
            },
            ImageScore {
                recall_50: 0.0,
                recall_30: 0.0,
                coverage_recall: 0.0,
                precision_30: 0.0,
                false_boxes: 2,
                unlabelled_detections: 0,
                matched_labels: 0,
                labels: 1,
                detections: 2,
            },
        ];
        let agg = aggregate(&scores, &[10.0, 20.0, 30.0, 40.0]);
        assert_eq!(agg.images, 2);
        assert_eq!(agg.recall_50, 0.5);
        assert_eq!(agg.recall_30, 0.5);
        assert_eq!(agg.coverage_recall, 0.5);
        assert_eq!(agg.precision_30, 0.5);
        assert_eq!(agg.false_boxes, 1.0);
        assert_eq!(agg.median_ms, 25.0);
        assert_eq!(agg.p95_ms, 40.0);
    }
}
