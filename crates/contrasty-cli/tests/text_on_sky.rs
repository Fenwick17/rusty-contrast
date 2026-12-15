//! Thin black script on a real sky: the clouds are not the text.
//!
//! The picture is `cursive-overlap.jpg`, whose text Adam drew in `#000000`. The
//! boxes are the ones the shipped model gives.

use std::path::Path;

use contrasty_core::{
    AreaBox, AreaMemory, FlatArea, FlatConfig, Frame, Status, TextColourConfidence, analyse_flat,
    estimate_area_colour,
};

#[test]
fn script_on_clouds_is_read_and_passes() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/real/cursive-overlap.jpg");
    let image = image::open(&path).expect("the corpus image").to_rgba8();
    let frame = Frame::new(image.width(), image.height(), image.as_raw()).expect("a valid frame");
    for (x, y, width, height) in [(348, 173, 628, 196), (357, 369, 624, 95)] {
        let area = AreaBox {
            x,
            y,
            width,
            height,
            angle: 0.0,
        };
        let estimate = estimate_area_colour(&frame, area, &mut AreaMemory::default())
            .expect("the box is in the image");
        assert_eq!(estimate.confidence, TextColourConfidence::High, "{area:?}");
        let colour = estimate.colour.expect("a colour");
        // The corpus rule: within 16 of the true colour in every channel.
        assert!(colour.r.max(colour.g).max(colour.b) <= 16, "{colour:?}");

        let checked = FlatArea::new(x, y, width, height, colour).with_estimated_colour();
        let result = analyse_flat(&frame, &[checked], &FlatConfig::default()).expect("a result");
        assert_eq!(result.areas[0].finding.status, Status::Pass, "{area:?}");
    }
}
