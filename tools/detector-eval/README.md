# Detector evaluation spike (Slice 5c.2-1)

Development tooling only. This workspace is **not** a member of the root
workspace, so `cargo test --workspace` and CI never build it. Nothing here is
integrated into the app.

It compares candidate text detectors on the labelled corpus in
`tests/corpus/` and writes a visual report. See `docs/DETECTOR-EVAL.md` for the
method, the measured results and the recommendation.

## Run

From the repository root:

```sh
tools/detector-eval/download-models.sh   # optional; missing models are reported
cargo eval-detect
```

The first run also needs the Node dependencies:

```sh
cd tools/detector-eval
npm install
```

Output:

- `target/detector-eval/index.html`
- `target/detector-eval/results.json`
- `target/detector-eval/experiments/prob/` (raw probability maps)

The evaluation also runs the threshold comparison, the `photo-contrast-1.jpg`
diagnosis, the box-padding sweep and the unlabelled-detection listing. These
are development measurements; no detector is integrated into the app.

The synthetic corpus is regenerated on every run. To generate it alone:

```sh
cargo run --manifest-path tools/detector-eval/Cargo.toml -p detector-eval-corpus --bin gen-synthetic
```

## Browser timing

The browser cost is measured separately because it needs Playwright and a
headless Chromium download. Run `cargo eval-detect` first so the 960 px input
exists; otherwise the harness falls back to a deterministic gradient.

```sh
cd tools/detector-eval
npm install
npx playwright install chromium
node browser/run.mjs
```

It serves local files over loopback and writes
`target/detector-eval/browser-runtime.json`. No image data leaves the machine.

## RTen spike

Slice 5c.2-1c adds a second runtime option. It needs `rten-convert` (MIT, a
Python tool) and a Python 3.12 environment with `onnx`. The system Python 3.14
has no compatible `onnx` wheel, so use a virtual environment.

```sh
cd tools/detector-eval
# A Python 3.12 interpreter is needed; the system Python 3.14 has no
# compatible onnx wheel. With uv: uv venv --python 3.12 .venv
#                         uv pip install --python .venv/bin/python rten-convert
.venv/bin/rten-convert models/paddle-tiny-det.onnx models/paddle-tiny-det.rten
./build-rten-wasm.sh
node browser/rten.mjs
```

The native comparison with onnxruntime runs from the repository root after
`cargo eval-detect` and a raw probability dump:

```sh
cargo run --manifest-path tools/detector-eval/Cargo.toml --release \
  -p detector-eval --bin rten_compare
```

`rten-convert` and the generated `.rten` file are development-only; the model
file is gitignored with the other models. See `docs/DETECTOR-EVAL.md` for the
measured sizes, timings and the comparison.

## Checks

```sh
cd tools/detector-eval
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Layout

- `crates/corpus/` — corpus loading, synthetic generation, resize helpers and
  the common box type.
- `crates/eval/` — candidates, scoring, experiments, report and the
  orchestrator.
- `node/paddle_detect.mjs` — PP-OCRv6 ONNX inference and DBNet post-process.
- `browser/` — the Playwright browser timing harnesses (`run.mjs` for
  onnxruntime-web, `rten.mjs` for the RTen wasm).
- `crates/rten-wasm/` — the minimal wasm32 binary with the `.rten` model
  embedded, used by the RTen spike.
- `crates/eval/src/refine.rs` — the pure large-text refinement prototype.
- `crates/eval/src/bin/rten_compare.rs` — native RTen vs onnxruntime comparison.
- `download-models.sh` — pinned model downloads with SHA-256 checks.
- `build-rten-wasm.sh` — builds the SIMD RTen wasm binary.
- `models/` — downloaded and converted models (gitignored).
