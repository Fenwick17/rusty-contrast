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

The synthetic corpus is regenerated on every run. To generate it alone:

```sh
cargo run --manifest-path tools/detector-eval/Cargo.toml -p detector-eval-corpus --bin gen-synthetic
```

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
- `crates/eval/` — candidates, scoring, report and the orchestrator.
- `node/paddle_detect.mjs` — PP-OCRv6 ONNX inference and DBNet post-process.
- `download-models.sh` — pinned model downloads with SHA-256 checks.
- `models/` — downloaded models (gitignored).
