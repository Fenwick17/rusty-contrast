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

use std::collections::BTreeMap;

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

/// The mean over labels of the best IoU with any detection.
///
/// An image with no labels scores 1.0, matching the convention used by the
/// other ratios in this module.
#[must_use]
pub fn mean_label_iou(labels: &[BoxRect], detections: &[BoxRect]) -> f64 {
    if labels.is_empty() {
        return 1.0;
    }
    let total: f64 = labels
        .iter()
        .map(|label| {
            detections
                .iter()
                .map(|detection| iou(label, detection))
                .fold(0.0, f64::max)
        })
        .sum();
    total / labels.len() as f64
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
    /// Precision over every detection, including unlabelled detections on a
    /// `scene_text` image.
    pub precision_30: f64,
    /// Precision after removing unlabelled detections from the denominator.
    /// This is the flattering figure; it is reported beside `precision_30`.
    pub precision_30_labelled: f64,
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
    // Matched plus false boxes: every detection that is treated as a
    // prediction. Unlabelled scene-text detections are excluded.
    let labelled_detections = matched_detections + false_boxes;

    ImageScore {
        recall_50: ratio(matched_labels_50, label_count),
        recall_30: ratio(matched_labels_30, label_count),
        coverage_recall: ratio(covered, label_count),
        precision_30: ratio(matched_detections, detection_count),
        precision_30_labelled: ratio(matched_detections, labelled_detections),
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
    pub precision_30_labelled: f64,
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
    let precision_30_labelled = mean(
        &scores
            .iter()
            .map(|s| s.precision_30_labelled)
            .collect::<Vec<_>>(),
    );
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
        precision_30_labelled,
        false_boxes,
        unlabelled_detections,
        median_ms: median,
        p95_ms: p95,
    }
}

/// One image's tags, score and optional time, used for per-tag aggregates.
#[derive(Debug, Clone)]
pub struct TaggedImage {
    pub tags: Vec<String>,
    pub score: ImageScore,
    pub time_ms: Option<f64>,
}

/// Aggregate each tag over the images that carry it.
///
/// The caller controls which images are in `images`, so real and synthetic
/// images can be aggregated separately. An image with several tags counts in
/// each of them, which is why the tag columns overlap.
#[must_use]
pub fn aggregate_by_tag(images: &[TaggedImage]) -> BTreeMap<String, Aggregate> {
    let mut tags: Vec<&str> = images
        .iter()
        .flat_map(|image| image.tags.iter().map(String::as_str))
        .collect();
    tags.sort_unstable();
    tags.dedup();

    let mut aggregates = BTreeMap::new();
    for tag in tags {
        let selected: Vec<&TaggedImage> = images
            .iter()
            .filter(|image| image.tags.iter().any(|candidate| candidate == tag))
            .collect();
        let scores: Vec<ImageScore> = selected.iter().map(|image| image.score).collect();
        let times: Vec<f64> = selected.iter().filter_map(|image| image.time_ms).collect();
        aggregates.insert(tag.to_string(), aggregate(&scores, &times));
    }
    aggregates
}

/// Expand a box outward by `fraction` of its height on every side.
///
/// The height is measured before padding, so a fraction of `0.1` moves each
/// edge by 10 percent of the detected line height. Coordinates are not clamped
/// to the image; the scorer clips them when it intersects with a label.
#[must_use]
pub fn pad_box(box_rect: &BoxRect, fraction: f64) -> BoxRect {
    let padding = fraction * box_rect.height;
    BoxRect::new(
        box_rect.x - padding,
        box_rect.y - padding,
        box_rect.width + 2.0 * padding,
        box_rect.height + 2.0 * padding,
        box_rect.score,
    )
}

/// Pad every box in `boxes` by `fraction` of its own height.
#[must_use]
pub fn pad_boxes(boxes: &[BoxRect], fraction: f64) -> Vec<BoxRect> {
    boxes
        .iter()
        .map(|box_rect| pad_box(box_rect, fraction))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: f64, y: f64, width: f64, height: f64) -> BoxRect {
        BoxRect::new(x, y, width, height, 1.0)
    }

    #[test]
    fn mean_label_iou_averages_the_best_match_per_label() {
        let labels = [b(0.0, 0.0, 10.0, 10.0), b(20.0, 0.0, 10.0, 10.0)];
        // The first detection is the first label exactly (IoU 1.0); the second
        // label has no detection (IoU 0.0), so the mean is (1.0 + 0.0) / 2.
        let detections = [b(0.0, 0.0, 10.0, 10.0)];
        assert!((mean_label_iou(&labels, &detections) - 0.5).abs() < 1e-12);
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
                precision_30_labelled: 1.0,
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
                precision_30_labelled: 0.0,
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

    #[test]
    fn per_tag_aggregates_average_only_the_images_with_that_tag() {
        // Two images, two tags. Image A has both tags and scores perfectly.
        // Image B has only "photo" and scores recall 0.0, recall@0.3 0.5,
        // coverage 0.0 and precision 0.5.
        //
        // Hand arithmetic:
        //   busy  = A alone            -> recall@0.5 1.0, recall@0.3 1.0,
        //                                 coverage 1.0, precision 1.0,
        //                                 false 0.0, median 10, p95 10
        //   photo = (A + B) / 2        -> recall@0.5 (1.0+0.0)/2 = 0.5,
        //                                 recall@0.3 (1.0+0.5)/2 = 0.75,
        //                                 coverage (1.0+0.0)/2 = 0.5,
        //                                 precision (1.0+0.5)/2 = 0.75,
        //                                 false (0+1)/2 = 0.5,
        //                                 median of [10,20] = 15, p95 = 20
        let perfect = ImageScore {
            recall_50: 1.0,
            recall_30: 1.0,
            coverage_recall: 1.0,
            precision_30: 1.0,
            precision_30_labelled: 1.0,
            false_boxes: 0,
            unlabelled_detections: 0,
            matched_labels: 1,
            labels: 1,
            detections: 1,
        };
        let partial = ImageScore {
            recall_50: 0.0,
            recall_30: 0.5,
            coverage_recall: 0.0,
            precision_30: 0.5,
            precision_30_labelled: 0.5,
            false_boxes: 1,
            unlabelled_detections: 0,
            matched_labels: 0,
            labels: 2,
            detections: 2,
        };
        let images = [
            TaggedImage {
                tags: vec!["busy".to_string(), "photo".to_string()],
                score: perfect,
                time_ms: Some(10.0),
            },
            TaggedImage {
                tags: vec!["photo".to_string()],
                score: partial,
                time_ms: Some(20.0),
            },
        ];

        let by_tag = aggregate_by_tag(&images);
        assert_eq!(by_tag.len(), 2);

        let busy = by_tag.get("busy").expect("busy tag");
        assert_eq!(busy.images, 1);
        assert_eq!(busy.recall_50, 1.0);
        assert_eq!(busy.recall_30, 1.0);
        assert_eq!(busy.coverage_recall, 1.0);
        assert_eq!(busy.precision_30, 1.0);
        assert_eq!(busy.false_boxes, 0.0);
        assert_eq!(busy.median_ms, 10.0);
        assert_eq!(busy.p95_ms, 10.0);

        let photo = by_tag.get("photo").expect("photo tag");
        assert_eq!(photo.images, 2);
        assert_eq!(photo.recall_50, 0.5);
        assert_eq!(photo.recall_30, 0.75);
        assert_eq!(photo.coverage_recall, 0.5);
        assert_eq!(photo.precision_30, 0.75);
        assert_eq!(photo.false_boxes, 0.5);
        assert_eq!(photo.median_ms, 15.0);
        assert_eq!(photo.p95_ms, 20.0);
    }

    #[test]
    fn padding_expands_each_side_by_a_fraction_of_height() {
        // A 100x40 box at (10,20). Ten percent of the height is 4 px, so each
        // side moves out by 4 px: x 10-4=6, y 20-4=16, width 100+8=108,
        // height 40+8=48.
        let original = b(10.0, 20.0, 100.0, 40.0);
        let padded = pad_box(&original, 0.1);
        assert_eq!(padded.x, 6.0);
        assert_eq!(padded.y, 16.0);
        assert_eq!(padded.width, 108.0);
        assert_eq!(padded.height, 48.0);

        // Zero padding is the identity.
        let unchanged = pad_box(&original, 0.0);
        assert_eq!(unchanged, original);

        // A quarter of the height is 10 px: x 0, y 10, width 120, height 60.
        let quarter = pad_box(&original, 0.25);
        assert_eq!(quarter.x, 0.0);
        assert_eq!(quarter.y, 10.0);
        assert_eq!(quarter.width, 120.0);
        assert_eq!(quarter.height, 60.0);
    }

    #[test]
    fn precision_without_unlabelled_detections_is_higher_on_scene_text() {
        // One exact match and one unmatched detection. On a scene_text image
        // the unmatched one is unlabelled, not a false box:
        //   with unlabelled    = 1 / 2 = 0.5
        //   without unlabelled = 1 / (1 + 0) = 1.0
        let labels = [b(0.0, 0.0, 10.0, 10.0)];
        let detections = [b(0.0, 0.0, 10.0, 10.0), b(20.0, 20.0, 10.0, 10.0)];
        let scene = score_image(&labels, &detections, true);
        assert_eq!(scene.precision_30, 0.5);
        assert_eq!(scene.precision_30_labelled, 1.0);
        assert_eq!(scene.unlabelled_detections, 1);

        // On an ordinary image the unmatched detection is a false box, so the
        // two precisions agree: 1 / (1 + 1) = 0.5.
        let ordinary = score_image(&labels, &detections, false);
        assert_eq!(ordinary.precision_30, 0.5);
        assert_eq!(ordinary.precision_30_labelled, 0.5);
        assert_eq!(ordinary.false_boxes, 1);
    }
}
