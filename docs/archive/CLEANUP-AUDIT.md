# Clean-up audit (2026-12-15, `main` at `96d7789`)

Each item says what, where, the action (delete, keep or ask Adam) and why. Only the items marked
"delete" were acted on, in a separate commit, after the full definition of done passed.

## a) Dependencies and workspace members

No `cargo machete` was installed; every dependency in every `Cargo.toml` was searched for in its
crate's sources instead (`use`, paths and macros).

| What | Where | Action | Why |
|---|---|---|---|
| All Rust dependencies and features | 4 root crates, 2 eval crates | keep | Each is used; `image` features `png` and `jpeg` are both read |
| `onnxruntime-web`, `@playwright/test`, `@axe-core/playwright` | `web/package.json` | keep | Runtime, browser tests, axe checks |
| `onnxruntime-node` | `tools/detector-eval/package.json` | keep | `node/paddle_detect.mjs` runs the model for the evaluation |
| Workspace members | root: core, cli, wasm, xtask; eval: corpus, eval | keep | All built and used |

## b) Dead code

| What | Where | Action | Why |
|---|---|---|---|
| Public core items used nowhere else | `contrasty-core/src/` | none found | The only hits (`BAR`, `BAR_ROWS`, `BAR_BACKGROUND`) are inside `rotated.rs`'s test module |
| WASM exports | `contrasty-wasm/src/lib.rs` | keep | All ten are called from `web/core-worker.js` |
| `export` on `COMPRESSED_ESTIMATE_BYTES`, `areaWarnings`, `clampInt` | `detector-helpers.js:29`, `results.js:46`, `state.js:28` | delete (the `export` word only) | Used inside their own file and imported nowhere, tests included |
| Exports used only by tests: `hitHandle`, `imagePointToCanvas`, `areaName` (and `areaContainsPoint`, `keyToAdjustment`, `DEFAULT_COLOUR`, `wrapAngle`, `areasOverlap`, `AREAS_SCHEMA_VERSION`, which the page also uses inside their own file) | `state.js`, `find-text.js`, `areas-file.js` | ask Adam | The first three are not used by the page at all; removing them means removing tests |
| Text-layer mode (`--bg`, `--text`, `contrast::analyse_contrast`, 660 lines with tests) | `contrasty-core/src/contrast.rs`, CLI | ask Adam | The page never uses it, but it is slice 1, fully tested, and removing it changes core (mutation run) |
| CLI flags | `contrasty-cli/src/args.rs` | keep | All 15 are used by at least two test files |
| CSS selectors | `web/index.html` `<style>` | keep | Every class and id selector is used in the HTML or the JS |

## c) Stale and generated files

| What | Where | Action | Why |
|---|---|---|---|
| `docs/RENAME-PLAN.md` | not in the repo | none | It was never committed |
| `docs/archive/WEB-ONLY-AUDIT.md` (finished 2026-12-14) | `docs/` | ask Adam | Finished, but `docs/DECISIONS.md` links to it; delete only with that link's wording changed, which the history rule forbids |
| `docs/archive/ISSUES-2026-12.md` (first manual pass, 2026-12-12) | `docs/` | ask Adam | Same: linked from `docs/DECISIONS.md`. Its rows are now covered by later decisions |
| `docs/RUN-LOG.md` | `docs/` | keep | Active: the latest entry is rotation slice 1 (2026-12-15) |
| `tests/corpus/synthetic/` (13 tracked files) | `tests/corpus/` | keep | Deterministic, read by the evaluation and by `corpus-classification.spec.js` |
| `.agents/skills/…/baseline.txt`, `skills-lock.json` | root | keep | Agent tooling, referenced by `AGENTS.md` |
| `.gitignore` | root, `web/.gitignore` | keep | `dist/`, `web/pkg/`, `web/vendor/`, `tools/detector-eval/out/` and both `target/` folders are ignored; no generated or log file is tracked |

## d) Tests

| What | Where | Action | Why |
|---|---|---|---|
| Duplicate test names | Rust and Playwright | none found | No repeated titles or function names |
| Tests of removed behaviour (video, timestamp, old wording) | all tests | none found | The only `timestamp` is the CLI's temporary file name |
| Fixtures no test reads | `tests/fixtures/`, `contrasty-cli/tests/fixtures/` | none found | Every file is named in code (the `.md` README is documentation) |
| Hard-coded counts | `rotation_parity.rs:304,310` (35 flat cases, 17 corpus images) | keep | Deliberate and loud: a new corpus image fails the test, as its comment says. `corpus-classification.spec.js` derives its count |

## e) `tools/detector-eval` experiment code

Methods B, D, D1 to D3', E and the unclip experiments were already removed (decision "Rejected
experiments removed"; commit `9ed47cd` has them). What is left builds and passes fmt, clippy and
its tests. No root test uses it; the "Evaluation sets" workflow runs only the gradient, sky,
shadow and neighbour sets, not the code below.

| Code | Size | Tests | Used by |
|---|---|---|---|
| Method H, `method_h` (about 37 lines) and its report fields in `colour_box_robustness.rs` (776 lines, 25 KB) | part of a file | none for H; the file's 4 tests cover the box moves | `--box-robustness`, which CLAUDE.md requires before any change that could add a wrong High |
| Methods J, K and K+J, `colour_box_robustness_jk.rs` | 915 lines, 31 KB | 4 | `--box-robustness-jk` only; J is the open "3x margin" decision |
| "Method A" in `colour_estimate.rs` | 178 lines | none | Not rejected: a thin wrapper over the shipped core estimator, used by every diagnostic |

Options for H, J and K: (1) keep as they are, (2) put them behind a cargo feature such as
`experiments`, so a plain build skips them, (3) delete them after the 3x margin decision and point
to the commit in `docs/DETECTOR-EVAL.md`. Recommended: keep until the margin decision, then (3)
for J and K; H can go with them only if `--box-robustness` keeps its stress-set output.

## f) Licences (direct dependencies)

MIT OR Apache-2.0: `clap`, `image`, `serde`, `serde_json`, `thiserror`, `wasm-bindgen`, `sha2`,
`anyhow`, and dev-only `proptest`, `tempfile`, `toml`. MIT: `onnxruntime-web` (shipped),
`onnxruntime-node`. Apache-2.0: `@playwright/test`, the PP-OCRv6 model.

**Flag:** `@axe-core/playwright` 4.11.0 and its `axe-core` 4.11.4 are **MPL-2.0**, outside the
MIT, Apache-2.0, BSD and ISC list. They are test-only and never shipped, and `docs/DECISIONS.md`
does not record their licence. Ask Adam: record them as a test-only exception, or not.

## g) AGENTS.md and CLAUDE.md against the repo

Fixed in the docs sync commit: the WASM export `propose_areas` (was `propose_text_areas`), the
missing `estimate_area_colour`, core files `rotated.rs`, `frame.rs`, `bands.rs`, `regions.rs`,
the corpus figures for 42 lines, and ROADMAP's `Frame` timestamp. Still open: `AGENTS.md`'s licence
rule against the MPL-2.0 test tools (above), and ISC, which is still Adam's pending decision.
Every command in both files exists.
