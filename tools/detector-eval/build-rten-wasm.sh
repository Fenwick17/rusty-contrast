#!/bin/sh
# Build the minimal RTen wasm binary used by the Slice 5c.2-1c runtime spike.
#
# The `.rten` model must exist first:
#   .venv/bin/rten-convert models/paddle-tiny-det.onnx models/paddle-tiny-det.rten
#
# SIMD is enabled because it roughly halves the inference time (see
# docs/DETECTOR-EVAL.md). Without the flag the same binary still runs.
set -eu

cd "$(dirname "$0")"

RUSTFLAGS='-C target-feature=+simd128' \
    cargo build --release -p rten-wasm --target wasm32-unknown-unknown

printf 'built %s\n' "target/wasm32-unknown-unknown/release/rten_wasm.wasm"
