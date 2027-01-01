# CLAUDE.md: Contrasty (`rusty-contrast`)

Project context for Claude Code. It is written to stand alone: the planning
chat that produced the current state is not available to you. Where this file
and the repo docs disagree, `docs/DECISIONS.md` wins, then `AGENTS.md`.

@AGENTS.md

`AGENTS.md` holds the product constraints, standing rules, the definition of
done and the Rust style pointer. Follow it. The most important points are
repeated under "Working agreements" below because they have been broken before.

## What this is

Contrasty is a personal (not work) Rust project by Adam. It is a web app
only: no desktop or native build is planned. It checks the WCAG 2.x colour
contrast of text placed over images (thumbnails, banners, overlays, screenshots)
and shows **where** the text fails and **how badly**.

The GitHub repository is `rusty-contrast`; it was not renamed with the app.

- A Cargo workspace: `contrasty-core` (pure, WASM-safe logic), `contrasty-heic`
  (the HEIC reader, its own WASM module), `contrasty-cli`
  (a development and test tool, not a product),
  `contrasty-wasm` (wasm-bindgen), `contrasty-xtask` (`cargo web`,
  `cargo web-test`, `cargo mutate`, `cargo check-fast`).
- A plain ES-module web UI in `web/` (no bundler), tested with Playwright, axe
  and `node --test`.
- A dev-only evaluation workspace in `tools/detector-eval/`.
- Later and optional: an APCA toggle, a PWA for offline use. Video, animation
  and flash detection are out of scope.

**The most important feature is the photo flow, and it must be automated:**
upload a photo, the app finds the text, estimates each line's colour and measures
the contrast. A person typing hex values defeats the point. The corpus colour
labels are only a one-time answer key used for evaluation.

Adam is a web developer and digital accessibility specialist. The web UI must be
fully accessible (WCAG 2.2 AA target; he will do the manual NVDA and Orca audit
himself). He wants a low-cost, robust workflow with automated and visual
testing, and dislikes terminal loops. Plain, direct explanations and short
PR descriptions.

## Product constraints (from AGENTS.md, do not weaken)

No paid, metered or hosted services; no LLM or AI API; no accounts, keys or
analytics. User images never leave the device. Any ML model runs locally, is
opt-in, downloads once with a visible size, is cached, is clearable and has
weights licensed for free commercial use. Prefer classical methods. UI wording
must be honest about what is downloaded and what runs on the device. Dependencies
are permissive-licence only (MIT, Apache-2.0, BSD; ISC for a transitive
dependency is recorded, and adding ISC and similar permissive licences to the
rule is Adam's pending decision).

## Where things are

| Path | What |
|---|---|
| `crates/contrasty-core/src/` | `color.rs`, `frame.rs`, `contrast.rs`, `flat.rs`, `bands.rs`, `regions.rs`, `palette.rs`, `detect.rs` (classical text proposals), `text_model.rs` (DBNet post-process), `text_colour.rs` (colour estimator), `text_finder.rs` (finds all of the text, including gradients), `pixel_grid.rs` (its helpers), `rotated.rs` (turned areas), `memory.rs` (answers kept between checks), `report.rs`, `heatmap.rs`, `test_letters.rs` (test-only glyphs) |
| `crates/contrasty-wasm/` | JS exports: `analyse_flat`, `propose_areas`, `detector_input_size`, `prepare_detector_input`, `detector_boxes`, `estimate_text_colour`, `estimate_area_colour` (used for turned areas), `parse_colour` |
| `crates/contrasty-cli/` | binary and integration tests, including the colour parity and truth tests in `tests/colour_method_c.rs`, the angle-0 parity tests in `tests/rotation_parity.rs` and the model-box fixture `tests/fixtures/colour-method-c-boxes.json`; `examples/` holds `cargo fixtures` and `cargo visual` |
| `web/` | `index.html`, `main.js`, `state.js`, `results.js`, `gradient.js` (typed gradients: wording and state), `canvas.js`, `areas-file.js`, `image-file.js` (opens the chosen image; `heic-worker.js` reads HEIC), `find-text.js`, `more-menu.js` (the More button), `errors.js`, `core-worker.js` and `core-client.js` (all WASM calls run in this worker), `detector*.js`, `serve.mjs` (dev and `dist/` server), `models/` (committed PP-OCRv6 tiny model and licence), `fonts/` (Lexend, served from this site), `vendor/` (gitignored, copied by xtask), `third-party/` (runtime and font licences), `tests/` (Playwright specs and `tests/unit/` for `node --test`) |
| `tests/corpus/real/` | 17 of Adam's own images with `.areas.json` boxes; 42 labelled text lines |
| `tests/corpus/colours.toml` | truth text fill colours (eyedropper-sampled, a few units off) |
| `tests/corpus/corpus.toml` | tags per image and `scene_text` (true only if the photo itself contains real text such as signs) |
| `tools/detector-eval/` | separate workspace; run from the root with `cargo eval-detect <flag>` or from `tools/detector-eval` with `cargo run --release -p detector-eval -- <flag>` |
| `docs/` | `DECISIONS.md` (sources of truth), `TESTING.md`, `ACCESSIBILITY.md`, `DETECTOR-EVAL.md` (long; every experiment, method and result), `ROTATION-DESIGN.md`, `RUN-LOG.md` (investigations and stops), `PHOTO-FLOW.md` (state of the photo flow, measured performance, rejected experiments, next candidates), `archive/` (finished results and designs, kept as evidence) |

`ROADMAP.md` has the slice status. The details are in `docs/PHOTO-FLOW.md`.

## Priorities (Adam)

What to get right, in order:

1. The ratio maths.
2. The right background and the right text colour.
3. Text detection.

A missing colour is mild, because the user can type one.

How bad a mistake is, worst first:

1. A wrong PASS.
2. A wrong FAIL, or a wrong ratio, with a typed colour.
3. A wrong colour shown as High.
4. No colour, or CAN'T CONFIRM (mildest).

## The photo flow

Read `docs/PHOTO-FLOW.md` before changing text detection, colour estimation, verdicts or their wording, and before proposing an experiment. Do not re-run an experiment it lists as rejected.

## Standing rules

These apply to every task, including small chores:

- Never loosen a test, tolerance, lint or CI setting, never change an expected value
  to match the output, never add `#[allow]`, never disable an axe rule. Ask first.
- Pre-register every experiment in `docs/DETECTOR-EVAL.md` before running it (see
  below).
- One slice or topic per branch, one-line commit messages, a short PR.
- Never merge a pull request and never push to `main`. Adam merges.
- Keep output short: at most 40 lines shown; redirect long logs to a file.

## Working agreements (lessons from this project)

- **Reproduce first.** Fix a real, reproduced failure. Do not invent a new
  estimator method to chase a handful of corpus lines: six experiments in a row
  fitted four lines and all failed.
- **Pre-register experiments.** Write the method, the thresholds, the choices
  from a fixed small set, and the success rule in `docs/DETECTOR-EVAL.md` before
  running. Never change a threshold or the rule after seeing results. If the
  rule itself was badly specified, say so, keep the old result, and run a new,
  newly pre-registered experiment. At most two rounds per problem, then stop and
  change approach (often the interface, not the estimator).
- **Honest results.** If an experiment fails its rule, report it and stop. Do not
  ship it. A wrong confident colour is worse than none: it gives a false pass or
  fail. Any change that could add one needs the corpus truth test and the
  box-robustness sweep.
- **Tests.** Expected values come from hand calculations or published tables,
  never from the code's own output. Never loosen an assertion, never add
  `#[allow]`, never disable an axe rule. Update a test only when the behaviour it
  describes changed on purpose, and say so. When a corpus image is added, run
  `cargo web-test` before merging; a hard-coded line count once broke the web
  suite silently.
- **Accessibility.** New UI is checked with axe and the keyboard. Colour is never
  the only cue. Announcements for automatic estimates are delayed and aggregated;
  announcements for a direct user action are immediate. Focus must not be lost
  when content re-renders.
- **Definition of done** is in `AGENTS.md`. The mutation
  run on a pull request is advisory; survivors are reviewed in the weekly full
  run. No new exclusions without asking. Use
  `cargo check-fast` during a slice.
- **Branches and PRs.** One slice per branch. Commit messages are one line. PR
  descriptions are two or three sentences. Check `git status` before and after
  `git add`.
- **Output size.** Never print a whole file or a whole command log; redirect long
  output to a file and show at most 40 lines. Never open binary files (`.onnx`,
  `.wasm`, images). An 8 MB request limit has been hit before.
- **Never commit** generated pages (`tools/detector-eval/out/*.html` is
  gitignored; they embed image crops), stock or downloaded images, or Adam's
  local-only test images.
- **Do not search the filesystem for inputs.** If a path, box or colour you need
  is missing, stop and ask. An agent once substituted a different image for an
  empty placeholder and produced a meaningless report.

## Local-only test images

These live on Adam's machine only and must never be copied into the repo, added
to the corpus, or described in committed docs beyond numbers:

- A stock lake photo with five lines of script and headline text
  (`how-to-add-text-to-picture.jpg`, 1080x720).
- The original black, cyan and yellow three-line lake image.

When a diagnostic needs one, Adam supplies the path, the box (x, y, w, h) and the
eyedropper truth colour. The eval tool has `--local-image <path>`, repeatable
`--box x,y,w,h` and matching `--truth <hex>` for this.

The lake background in `photo-text-cyan.jpg`, `photo-text-black.jpg` and
`cursive-overlap.jpg` is Adam's own photo (confirmed 2026-12-13).

## Eval tool quick reference

Run from the repo root as `cargo eval-detect <flag>` (release build):
no flag (detection scores for the shipped model and the classical search),
`--colour-method-c` (the shipped colour method), `--colour-failures` (writes a
single-file HTML page of failing lines with candidate masks), `--local-image` with `--box` and `--truth`,
`--box-robustness` and `--box-robustness-jk`, and `--gradient` (generated gradient
sets and, with `--real`, the corpus; see `docs/TESTING.md` "Gradient text"; it checks a sample with a two-minute limit, and the full
sets run on GitHub). The code for the rejected
experiments was removed; commit `9ed47cd` is the last one that has it. Write
results into `docs/DETECTOR-EVAL.md` by hand; JSON goes to
`target/detector-eval/`. The eval
workspace is separate, so `cargo test --workspace` at the root never builds it:
run `cargo fmt`, `clippy` and `cargo test` inside `tools/detector-eval` too when
you change it.

## Commands

```
cargo web                  # build WASM (release) and serve the page
cargo site                 # build the site for a static host into dist/
cargo web-test             # node unit tests, then Playwright incl. axe
cargo check-fast           # fmt, clippy, tests for crates changed vs main
cargo mutate               # mutants in changed core files; GitHub tests the
                           # changed lines, so run it locally only when asked
cargo fixtures | cargo visual
```

Dev server note: after a core change, hard refresh the page (Ctrl+Shift+R) so the
browser does not serve an old `.wasm`.
