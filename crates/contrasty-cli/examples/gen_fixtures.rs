//! Deterministic fixture generator for the data-driven test suite.
//!
//! Run with `cargo fixtures` (alias for `cargo run -p framecheck-cli --example
//! gen_fixtures`). Writes PNGs to `tests/fixtures/generated/`.
//!
//! The fixture definitions live in `tests/common/fixtures.rs` so the drift test
//! in `tests/manifest.rs` can regenerate them in memory and compare the decoded
//! pixels with the committed files.

#[path = "../tests/common/fixtures.rs"]
mod fixtures;

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/generated");
    std::fs::create_dir_all(&dir).expect("create generated fixture directory");
    for fixture in fixtures::generate() {
        let path = dir.join(fixture.name);
        match fixture.content {
            fixtures::FixtureContent::Image(image) => image.save(&path).expect("write fixture png"),
            fixtures::FixtureContent::Jpeg { image, quality } => {
                let bytes = fixtures::encode_jpeg(&image, quality);
                std::fs::write(&path, bytes).expect("write fixture jpeg");
            }
            fixtures::FixtureContent::Raw(bytes) => {
                std::fs::write(&path, bytes).expect("write raw fixture");
            }
        }
        println!("wrote {}", path.display());
    }
}
