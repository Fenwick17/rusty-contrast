//! One parity check against the JavaScript prototype.
//!
//! This is deliberately the only test whose expected values come from the
//! prototype rather than independent arithmetic. It checks that the Rust port
//! and `tools/detector-eval/node/paddle_detect.mjs` agree on the same real
//! probability map.
//!
//! It is **not ground truth**. The fixture is a reduced crop of the
//! `photo-contrast-2.jpg` probability map written by the evaluation tool:
//! a 400x120 region around the first line, max-pooled 4x to 100x30 and
//! quantised to 8 bits. The prototype produced the component bbox on the same
//! quantised crop with the default thresholds (0.3 / 0.6 / 1.5). The expected
//! box below re-applies the DBNet unclip formula at the shipped ratio 1.2 to
//! that same component bbox, so it is independent arithmetic rather than the
//! new code's output. The core's only deliberate difference from the prototype
//! is the line-merge rule, and this crop contains a single component, so the
//! two must agree.

use framecheck_core::{DetectorParams, boxes_from_map};

const MAP_WIDTH: u32 = 100;
const MAP_HEIGHT: u32 = 30;
const CROP: &[u8] = include_bytes!("fixtures/parity-photo-contrast-2-crop.gray");

#[test]
fn matches_the_javascript_prototype_on_a_real_crop() {
    assert_eq!(CROP.len(), (MAP_WIDTH * MAP_HEIGHT) as usize);
    // The prototype builds its Float32Array from JavaScript doubles, so divide
    // in f64 and then round to f32.
    let map: Vec<f32> = CROP
        .iter()
        .map(|&value| (f64::from(value) / 255.0) as f32)
        .collect();
    let boxes = boxes_from_map(
        &map,
        MAP_WIDTH,
        MAP_HEIGHT,
        MAP_WIDTH,
        MAP_HEIGHT,
        DetectorParams::default(),
    )
    .expect("valid map");

    assert_eq!(boxes.len(), 1);
    // The prototype's 1.5 box has component bbox 80x10 at (9, 10). At the
    // shipped ratio 1.2 the unclip distance is
    // (80 * 10 * 1.2) / (2 * (80 + 10)) = 16/3, so
    // x = 9 - 16/3 = 11/3, y = 10 - 16/3 = 14/3,
    // width = 80 + 32/3 = 272/3 and height = 10 + 32/3 = 62/3. The score does
    // not depend on the unclip ratio.
    let expected_x = 11.0 / 3.0;
    let expected_y = 14.0 / 3.0;
    let expected_width = 272.0 / 3.0;
    let expected_height = 62.0 / 3.0;
    let expected_score = 0.983_621_324_086_561_8;
    assert!((boxes[0].x - expected_x).abs() < 1e-9);
    assert!((boxes[0].y - expected_y).abs() < 1e-9);
    assert!((boxes[0].width - expected_width).abs() < 1e-9);
    assert!((boxes[0].height - expected_height).abs() < 1e-9);
    assert!((boxes[0].score - expected_score).abs() < 1e-9);
}
