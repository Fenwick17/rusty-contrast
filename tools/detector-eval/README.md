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
- `browser/` — the Playwright browser timing harness.
- `download-models.sh` — pinned model downloads with SHA-256 checks.
- `models/` — downloaded models (gitignored).
