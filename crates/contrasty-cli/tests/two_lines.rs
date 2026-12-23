//! Two lines of text in different colours need an area each.
//!
//! White bars over #5a5a5a bars, 8 wide and 40 high, on black: 21:1 and 3.0:1 by
//! the WCAG formula.

mod common;

use common::run_cli;
use image::{Rgb, RgbImage};
use serde_json::Value;

fn check(area: &str) -> (i32, Value) {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("two-lines.png");
    let picture = RgbImage::from_fn(150, 110, |x, y| {
        let is_bar = (10..140).contains(&x) && (x - 10) % 30 < 8;
        Rgb(match y {
            10..50 if is_bar => [255; 3],
            60..100 if is_bar => [0x5a; 3],
            _ => [0; 3],
        })
    });
    picture.save(&path).expect("a picture");
    let output = run_cli(&[
        "contrast",
        "--image",
        path.to_str().expect("utf-8 path"),
        "--area",
        area,
        "--format",
        "json",
    ]);
    let report: Value = serde_json::from_str(&output.stdout)
        .unwrap_or_else(|error| panic!("not JSON ({error}): {}", output.stderr));
    (output.code, report["areas"][0].clone())
}

#[test]
fn two_lines_in_one_area_are_not_confirmed() {
    for colour in ["#ffffff", "#5a5a5a"] {
        let (code, area) = check(&format!("4,4,142,102,{colour}"));
        assert_eq!(code, 1);
        assert_eq!(area["status"], "unverified");
        assert_eq!(area["reason"], "other_text_in_area");
        assert_eq!(area["failed"], false);
    }
}

#[test]
fn each_line_has_a_result_in_an_area_of_its_own() {
    let (code, upper) = check("4,4,142,50,#ffffff");
    assert_eq!((code, &upper["status"]), (0, &Value::from("pass")));
    let (code, lower) = check("4,56,142,50,#5a5a5a");
    assert_eq!((code, &lower["status"]), (1, &Value::from("fail")));
}
