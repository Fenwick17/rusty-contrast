# Detector evaluation

Development tooling only. This workspace is **not** a member of the root
workspace, so `cargo test --workspace` and CI never build it.

It scores the text detector and the colour estimate on the labelled corpus in
`tests/corpus/`. `docs/DETECTOR-EVAL.md` has the commands, the method and every
result, including the rejected experiments whose code has been removed.

```sh
tools/detector-eval/download-models.sh
(cd tools/detector-eval && npm install)
cargo eval-detect
```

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

## Counting sure verdicts

Stage 1 of `docs/SURE-VERDICT-DESIGN.md`; the result is `docs/SURE-VERDICT-COUNT.md`. The sets must be
drawn first. From the root: `cargo eval-detect --sure-count <set ...>` (a drawn set, `audit`, `corpus`,
`first-words` or `jpeg-check`), `cargo eval-detect --sure-time`, then
`python3 tools/detector-eval/sure-verdict-count.py <table>`. `crates/core-probe` compiles the source of
`contrasty-core` again with read-only probes in it, so the core is not changed.

## Layout

- `crates/corpus/`: corpus loading, synthetic generation, resizing and the
  common box type.
- `crates/eval/`: candidates, scoring, reports and the colour diagnostics.
- `node/paddle_detect.mjs`: PP-OCRv6 ONNX inference and DBNet post-process.
- `download-models.sh`: the pinned model download with a SHA-256 check.
- `models/`: the downloaded model (gitignored).
- `out/`: generated diagnostic pages (gitignored).
