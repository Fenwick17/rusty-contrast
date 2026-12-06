//! Copy the converted `.rten` model into `OUT_DIR` so `include_bytes!` can
//! embed it in the wasm binary. The model is gitignored; the build fails with a
//! clear message when it has not been generated yet.

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is always set by Cargo"),
    );
    let model = manifest_dir.join("../../models/paddle-tiny-det.rten");
    println!("cargo:rerun-if-changed={}", model.display());
    if !model.exists() {
        panic!(
            "missing {}; generate it with `rten-convert tools/detector-eval/models/paddle-tiny-det.onnx tools/detector-eval/models/paddle-tiny-det.rten`",
            model.display()
        );
    }
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is always set by Cargo"));
    std::fs::copy(&model, out_dir.join("paddle-tiny-det.rten"))
        .expect("copying the .rten model into OUT_DIR");
}
