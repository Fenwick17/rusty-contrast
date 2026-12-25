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

## Comparing two cores on whole sets

`cargo eval-detect --two-lines <run> <set ...>` writes every verdict of the sets, or of `corpus`, under
the run's name. Run it once with the core of `main` (run `main`) and once with the changed core (run
`round-2`), then `python3 tools/detector-eval/two-lines.py <opened|held-out>` judges the rules of "Two
lines in one box, round 2" in `docs/DETECTOR-EVAL.md`.

`bars-cases.py` draws `bars-held-out` (letters in front of bars; it needs Lobster, SIL OFL, in
`target/detector-eval/fonts/`), and `hidden-found.py <opened|held-out|truth|adopt>` judges the runs `round-2`
and `hidden-found` by the rules of "Letters hidden behind bars". `adopt` judges the runs `adopt-main` and
`adopt` by its "adoption check". That set was scored once, on 2026-12-24.

## Layout

- `crates/corpus/`: corpus loading, synthetic generation, resizing and the
  common box type.
- `crates/eval/`: candidates, scoring, reports and the colour diagnostics.
- `node/paddle_detect.mjs`: PP-OCRv6 ONNX inference and DBNet post-process.
- `download-models.sh`: the pinned model download with a SHA-256 check.
- `models/`: the downloaded model (gitignored).
- `out/`: generated diagnostic pages (gitignored).

`effect-cases.py dev <photo folder> target/detector-eval/effect-dev tools/detector-eval/truth/effect-dev.csv` draws `effect-dev`
(text with an outline, shadow or glow) and writes its truth; `held-out` instead of `dev` draws `effect-held-out`. The stock photos and the pictures are never committed.
`slant-cases.py dev target/detector-eval/slant-dev tools/detector-eval/truth/slant-dev.csv` draws `slant-dev` (text at known angles, for turned boxes)
and writes its truth; `slant-check.py target/detector-eval/slant-dev tools/detector-eval/truth/slant-dev.csv` checks that truth from the saved pictures.
`slant-look.py` reports what today's code gives on it: `--jobs` writes the job files for `node/thin_text.mjs`, then a second call reads the results.
The pictures are never committed.
