# Testing

The project has two layers of tests:

- Unit and integration tests in `crates/*/tests/` and `#[cfg(test)]` modules.
  These are the fast, code-level checks.
- A data-driven manifest suite in `tests/` that runs the real CLI binary against
  committed images and checks hand-derived expectations.

This document covers the data-driven suite and the visual check.

## Supported input formats

Inputs may be PNG or JPEG. JPEG has no alpha channel, so a decoded JPEG is
treated as opaque RGB. Heatmap output is always PNG, whatever the input format.

## Layout

```
tests/
  cases.toml                 manifest: one [[case]] per scenario
  fixtures/
    generated/               small PNGs and one JPEG written by the generator
    real/                    real-world images you add by hand
    formats/                 one picture as WebP and HEIC, made by other tools
crates/contrasty-cli/
  examples/gen_fixtures.rs   deterministic fixture generator
  examples/visual_check.rs   HTML contact sheet
  tests/manifest.rs          the runner
  tests/common/manifest.rs   shared manifest loading and checking
crates/contrasty-heic/      HEIC reader for the page (its own WASM module)
crates/contrasty-wasm/      wasm-bindgen wrapper around core
crates/contrasty-xtask/     cargo web / web-test / mutate / check-fast helper
web/                         browser page, static server, Node unit tests, Playwright tests
```

## Fast test workflow

The full definition of done is unchanged. During a slice, use the faster
commands below; run the full list before merging.

- `cargo check-fast` runs `cargo fmt --check`, clippy and the tests for the
  crates that changed against `main` (committed or not). It is a slice-time
  shortcut, not the definition of done.
- `cargo mutate` tests every mutant in the `contrasty-core` files that changed
  since the branch left `main`, and nothing when none did. A change to the
  mutation settings, the compiler version, the core manifest or the shared test
  letters selects all of core. It is not needed locally: see "Mutation tests on
  GitHub" below. `cargo mutate --full` runs every mutant and
  `cargo mutate --file <path>` runs one file. It runs in the background: two
  workers on a quarter of the cores, at idle priority through a systemd scope
  (or `nice` where there is no systemd). `--fast` uses up to 4 workers on the
  whole machine. `--shard k/n` runs one part of the mutants. Missed mutants
  and errors exit non-zero; timeouts are counted as caught and listed
  separately.
- `cargo test --workspace` uses the optimised test profile (see below), so the
  CLI binary the manifest suite runs is optimised too.

### Test profile

`Cargo.toml` sets `[profile.test] opt-level = 1`. The test harness and the CLI
binary that the manifest suite invokes are optimised, which cuts a warm
`cargo test --workspace` from about 9.7 s to about 1.2 s. The first run after a
profile change rebuilds and is slower.

Mutation testing uses `[profile.mutants]`, which inherits the test profile but
sets `opt-level = 0`. Each mutant rebuilds the crate, and an optimised build
triples that cost; the unoptimised profile keeps the mutation run fast. The
`cargo mutate` command passes `--profile mutants`.

### Browser test profile

`cargo web-test` uses the dev profile, with `opt-level = 1`. It took the
Playwright run from 66 s to 44 s (180 tests, 8 workers, 2026-12-13), as fast as a
release build, and keeps overflow checks and debug assertions. A release build
takes 7 s after each core change; this one takes about 1 s. 14 workers were slower
(84 s) and made a test time out, so the default of 8 stays.

### Mutation tests on GitHub

- **Pull request:** `cargo mutants --in-diff` on the changed `contrasty-core`
  lines, in 4 parts. Advisory: survivors are warnings on the pull request and
  in the job summary, and the job still passes. It fails only if the run itself
  breaks, for example when the tests fail without a mutant. A new push cancels
  the run before it.
- **Weekly (Monday 04:00 UTC) or "Run workflow":** every mutant in the
  workspace, core in 16 parts and the other crates in 3. It fails on a survivor.

A pull request run does not see:

- a test that was deleted or weakened, if the code it tests is unchanged;
- unchanged code that a changed line affects, in the same file or another;
- code outside core, or a change to the exclusions or the compiler version.

Time: one mutant took about 19 s of job time on pull request 102 (1,223 mutants,
392 minutes over 8 jobs). Of seven recent core pull requests, five have 1 to 29
mutants on changed lines and two have 330 and 359. That gives an estimate of
about 5 minutes for a typical pull request and 30 for the largest, against 64
for pull request 102 before. The weekly run is estimated at about an hour.

### Mutation settings

- `--profile mutants`: the unoptimised profile. Without it, the optimised test
  profile triples the per-mutant build (73 s vs 34 s on the 67-mutant
  `color.rs` subset).
- `--minimum-test-timeout 20`: a timeout counts as caught, so a slowed-down
  background run must not time out on a mutant the tests would have missed. The
  core tests take about 0.5 s.
- `debug = false` and `-- --lib --tests`: no debug info, and no doc-test pass
  (core has no doc tests). On one eighth of the mutants with 4 workers this took
  the run from 73 s to 53 s with the same result.
- More than 4 workers: no faster (73 s with 4, 74 s with 8), because each build
  already uses several threads; rejected.
- `PROPTEST_MAX_SHRINK_ITERS=0`: no difference; rejected. Optimised
  dependencies: slower, because every worker builds its own copy; rejected.
- `CARGO_INCREMENTAL: 1` in the workflow: the cache action turns incremental
  builds off, so every mutant was a full build. On 41 mutants with 2 workers
  this took the run from 98 s to 67 s with the same result (2026-12-13).
- 2 workers on GitHub's 4-core runners: 112 s, against 117 s with 3 and 129 s
  with 4, measured on two physical cores (2026-12-13).
- `--sharding round-robin`: the same speed (112 s), but every part gets the same
  mix of files. With the default, the eight parts took between 12 and 21 minutes.
- `--lib` without `--tests`: no difference (66 s against 67 s); rejected.
- `--test-tool nextest`: no faster than the default `cargo` tool (80 s vs 79 s
  on the same subset); rejected.
- `--copy-target false`: no measurable effect (80 s vs 79 s); the default is
  kept.
- `--jobserver-tasks 8`: about 4% faster on the subset (76 s vs 79 s), within
  run-to-run noise; the default (one task per core) is kept.
- `--in-place`: slower (141 s vs 34 s on the subset) and it leaves
  `proptest-regressions/` files in the source tree; rejected.

### Timeouts count as caught

`cargo mutate` exits non-zero only for missed mutants or errors. A mutant that
makes the code hang is detected by the test suite: `cargo mutants` kills it at
the test timeout and records it as a timeout, not a missed mutant. Treating a
timeout as a failure would force an exclusion or a termination guard for a
mutant the suite already catches, so timeouts are counted as caught. The
command prints them by name in a separate list (`N timed out, counted as
caught: ...`) and the summary line reports caught, timed out, unviable and
missed separately.

Two mutants in the `boxes_from_map` flood fill currently time out:

- `crates/contrasty-core/src/text_model.rs:323:38: replace && with || in boxes_from_map`
- `crates/contrasty-core/src/text_model.rs:323:41: delete ! in boxes_from_map`

Both defeat the `!visited[neighbour]` guard that stops a visited pixel from
being pushed again. The loop has no visited check when it pops, so the stack
never empties and the mutant hangs until the test timeout. The unmutated code
visits each pixel once.

### Measured times

Measured on a 16-core machine (16 logical cores, 31 GiB RAM) with the
repository warm. The machine was shared with unrelated desktop processes, so
the absolute times vary; the relative figures are the useful ones.

| Command | Before | After |
| --- | --- | --- |
| `cargo fmt --all -- --check` | 0.21 s | 0.17 s |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0.14 s | 0.13 s |
| `cargo test --workspace` | 9.74 s | 1.21 s |
| `cargo build -p contrasty-core --target wasm32-unknown-unknown` | 0.09 s | 0.05 s |
| `cargo build -p contrasty-wasm --target wasm32-unknown-unknown` | 0.05 s | 0.05 s |
| `cargo web-test` | 22.8 s | 22.2 s |
| `cargo mutants -p contrasty-core` (744 mutants) | 611 s | 205 s |
| `cargo check-fast` | n/a | 1.5 s |
| `cargo mutate` (core unchanged) | n/a | 0.06 s |

The mutation run is 744 mutants: 710 caught, 34 unviable, 0 missed, before and
after. The per-mutant time fell from 0.82 s to 0.28 s (205 s / 744). A 4-job
run peaked at about 3.9 GiB total RSS and 0.58 GiB for the largest process
(about 1 GiB per job); the 2 GiB per-job budget leaves headroom and the machine
did not swap.

`cargo web-test` is dominated by Playwright (about 21 s of the 22 s). The WASM
build is skipped when `web/pkg` is newer than its inputs and was built with the
same profile. Playwright already runs 8 workers and reuses a server when one is
running; raising the worker count to 12 or 16 did not help on this machine.

Slice 5c.2-2b adds 12 Node unit tests and 11 Playwright tests (6 detector, 5
detector accessibility). The 11 Playwright tests take about 5 s in isolation and
the full `cargo web-test` run is about 19 s on this machine. The detector tests
download the real 16.7 MB model over loopback, so they are I/O-bound; the model
inference itself is about 0.25 s per image.

### Slowest tests

The figures below are from `cargo nextest run --workspace`, which reports one
time per test. The optimised test profile is the main reason they fall.

Before (`opt-level = 0`):

| Crate | Test | Time |
| --- | --- | --- |
| contrasty-cli | `manifest_cases` | 8.162 s |
| contrasty-cli | `the_real_image_proposals_fail_in_the_pale_half` | 1.727 s |
| contrasty-cli | `generated_fixtures_match_generator` | 1.219 s |
| contrasty-cli | `the_real_image_has_three_proposals_that_contain_the_text` | 1.189 s |
| contrasty-cli | `the_new_fixtures_are_deterministic_and_do_not_overlap` | 0.794 s |
| contrasty-cli | `a_small_caption_below_the_palette_cut_off_is_still_found` | 0.689 s |
| contrasty-cli | `negative_fixtures_yield_no_proposals` | 0.279 s |
| contrasty-cli | `text_rows_jpeg_matches_the_png_within_tolerance` | 0.190 s |
| contrasty-core | `proposals_stay_inside_the_image_and_do_not_overlap` | 0.323 s |
| contrasty-core | `the_dev_entry_point_ignores_the_flatness_gate` | 0.244 s |
| contrasty-core | `palette_invariants` | 0.222 s |
| contrasty-core | `a_photographic_image_returns_no_proposals_and_a_warning` | 0.117 s |
| contrasty-core | `region_pixel_counts_sum_to_total` | 0.104 s |
| contrasty-core | `every_pixel_belongs_to_exactly_one_region` | 0.103 s |
| contrasty-core | `regions_only_contain_background_pixels_of_their_area` | 0.077 s |
| contrasty-core | `bounding_box_contains_all_region_pixels` | 0.076 s |
| contrasty-core | `proposals_are_deterministic` | 0.058 s |
| contrasty-core | `an_overlapping_padded_box_retries_with_no_padding` | 0.052 s |
| contrasty-wasm | `propose_areas_returns_the_photographic_warning` | 0.112 s |
| contrasty-wasm | `propose_areas_reports_hand_computed_proposals` | 0.041 s |
| contrasty-wasm | `propose_areas_accepts_explicit_options` | 0.041 s |
| contrasty-wasm | `propose_areas_rejects_unknown_fields` | 0.034 s |
| contrasty-wasm | `propose_areas_rejects_zero_max_proposals` | 0.033 s |
| contrasty-wasm | `failing_report_has_fail_status` | 0.011 s |
| contrasty-wasm | `zero_dimensions_are_rejected` | 0.010 s |
| contrasty-wasm | `propose_areas_rejects_a_length_mismatch` | 0.009 s |
| contrasty-wasm | `palette_rejects_zero_dimensions` | 0.009 s |
| contrasty-wasm | `bad_colour_is_rejected` | 0.009 s |
| contrasty-xtask | every test | under 0.01 s |

The CLI has eight tests above 0.1 s; the rest are under 0.1 s.

After (`opt-level = 1`):

| Crate | Test | Time |
| --- | --- | --- |
| contrasty-cli | `manifest_cases` | 0.858 s |
| contrasty-cli | `the_real_image_proposals_fail_in_the_pale_half` | 0.264 s |
| contrasty-cli | `generated_fixtures_match_generator` | 0.191 s |
| contrasty-cli | `the_real_image_has_three_proposals_that_contain_the_text` | 0.166 s |
| contrasty-cli | `the_new_fixtures_are_deterministic_and_do_not_overlap` | 0.157 s |
| contrasty-core | `proposals_stay_inside_the_image_and_do_not_overlap` | 0.057 s |
| contrasty-core | `the_dev_entry_point_ignores_the_flatness_gate` | 0.051 s |
| contrasty-core | `a_photographic_image_returns_no_proposals_and_a_warning` | 0.034 s |
| contrasty-core | `the_blind_spot_yields_no_proposals` | 0.019 s |
| contrasty-core | `solid_opacity_result_is_stable_across_cutoffs` | 0.019 s |
| contrasty-core | `region_pixel_counts_sum_to_total` | 0.018 s |
| contrasty-core | `palette_invariants` | 0.018 s |
| contrasty-core | `bounding_box_contains_all_region_pixels` | 0.017 s |
| contrasty-core | `two_rows_are_two_proposals_sorted_top_to_bottom` | 0.017 s |
| contrasty-core | `a_dense_row_is_rejected_by_the_fill_bound` | 0.017 s |
| contrasty-wasm | `propose_areas_returns_the_photographic_warning` | 0.022 s |
| contrasty-wasm | `propose_areas_rejects_unknown_fields` | 0.010 s |
| contrasty-wasm | `parse_colour_rejects_bad_values` | 0.010 s |
| contrasty-wasm | `palette_rejects_zero_dimensions` | 0.010 s |
| contrasty-wasm | `no_text_pixels_is_unverified_in_the_report` | 0.010 s |
| contrasty-wasm | `propose_areas_reports_hand_computed_proposals` | 0.009 s |
| contrasty-wasm | `propose_areas_rejects_zero_max_proposals` | 0.009 s |
| contrasty-wasm | `propose_areas_rejects_a_length_mismatch` | 0.009 s |
| contrasty-wasm | `propose_areas_accepts_explicit_options` | 0.009 s |
| contrasty-wasm | `parse_colour_returns_normalised_hex` | 0.009 s |
| contrasty-xtask | every test | under 0.01 s |

The CLI has six tests above 0.1 s; the rest are under 0.1 s.

The slow tests were slow because they run the debug-build image analysis over
synthetic images (the manifest suite runs the CLI binary; the proptests build
images up to 100x100). The optimised test profile removes most of that cost
without changing a single assertion, image or expected value.

### Nextest

`cargo-nextest` was evaluated as the test runner for normal runs and for
`cargo mutants --test-tool nextest`. It is not used: with the optimised test
profile, `cargo nextest run -p contrasty-core` takes about 0.26 s against
0.17 s for `cargo test`, and the mutation run was no faster. The results were
identical. Install it with `cargo install cargo-nextest --locked` if you want
per-test timings.

### Do not pipe mutants through `tail`

`cargo mutants` prints progress as it runs. Piping it through `tail` buffers
the output and hides progress, so a long run looks stuck. Let it stream, or
redirect it to a file and read the file afterwards.

## Browser workflow (WASM and Playwright)

The browser page runs the same core analysis as the CLI. It is plain HTML and
ES modules; there is no framework and no bundler. `wasm-pack --target web`
writes the JavaScript glue and the `.wasm` file into `web/pkg/`, and those of the
HEIC reader into `web/pkg-heic/`. Both are gitignored.

### Prerequisites

- The Rust toolchain from `rust-toolchain.toml`, which includes the
  `wasm32-unknown-unknown` target.
- `wasm-pack` 0.15 or newer:

  ```sh
  cargo install wasm-pack --locked
  ```

- Node.js 20 or newer, which provides `node`, `npm` and `npx`:
  <https://nodejs.org/>
- Playwright's Chromium browser for the end-to-end test, and the exact-pinned
  `onnxruntime-web` 1.31.1 dependency:

  ```sh
  cd web
  npm ci
  npx playwright install chromium
  ```

`cargo web` and `cargo web-test` check for `wasm-pack`, `node`, `npm` and `npx`
and print the install command when one is missing. They also require
`web/node_modules/onnxruntime-web`; if `npm ci` has not been run, they stop with
a message that says to run it. The runtime files are copied into the generated
`web/vendor/` folder and are never committed.

### Commands

- `cargo web` builds `crates/contrasty-wasm` with wasm-pack in release mode and
  serves `web/` on localhost. The server prints the URL, normally
  `http://127.0.0.1:8080/`. Stop it with Ctrl-C. It prints the profile it built,
  for example `Built WASM (release)`.
- `cargo web --dev` does the same with a debug WASM build. It compiles faster,
  but the analysis is far slower on full-size images, so release is the default
  for serving.
- `cargo web-test` builds the WASM package in debug mode (the default), copies
  the detector runtime into `web/vendor/` and writes `web/vendor/manifest.json`,
  runs the Node unit tests, and runs the Playwright tests. It writes screenshots
  to `target/web-test/`. Pass `--release` to build the WASM in release mode
  instead. Name test files to run only those, for example
  `cargo web-test palette outlined-text`. It does not install dependencies; run `npm ci` in `web/` first.

Both aliases live in `.cargo/config.toml` and call `contrasty-xtask`.

### Unit tests for the area model

`web/state.js` is pure JavaScript with no DOM access. `node --test` runs
`web/tests/unit/*.test.js`, and `cargo web-test` runs that command before
Playwright. The tests import the module directly and cover:

- clamping areas to the image and enforcing a minimum size of 1x1;
- normalising a drag rectangle in either direction;
- moving and resizing by each of the eight handles, including the image edges;
- canvas-to-image and image-to-canvas mapping, including a 1080x1920 image
  shown 360 px wide, where one CSS pixel is three image pixels;
- hit-testing handles and the topmost area, and hex colour normalisation;
- mapping arrow keys with Shift and Shift+Alt to moves and resizes, and applying
  them to the area geometry with hand-computed values.

`web/tests/unit/errors.test.js` checks the plain-language mapping for overlap,
out-of-bounds, missing text/background pixels and invalid settings. Expected
strings are written by hand, not copied from the implementation.

Expected values are hand-computed from those scales, not taken from the
implementation's output.

`web/tests/unit/areas-file.test.js` covers the pure areas-file helpers in
`web/areas-file.js`: the download name, the exact built object (including
integer rounding and dropping non-finite settings), and every load rejection
(malformed JSON, a non-object, an unknown `schema_version`, a missing or invalid
image block, a different image size, a missing areas list, a non-object area,
non-integer geometry, a zero-size box, a box outside the image and an invalid
colour). It also covers the optional estimated marker: it is written only when
set, a missing field or `false` loads as user-set, `true` restores the marker, a
non-boolean is rejected, and `true` with no colour is rejected. Colour parsing
is injected; the tests pass a hand-written stand-in for the core parser and
assert hand-written messages. The real core parser is used through WASM by the
page and is covered by the Rust tests and the Playwright round trip.

### Areas JSON file

The page can save and load the area boxes and settings as a small, versioned
JSON file. The format is documented in `docs/DECISIONS.md`; in short:

```json
{
  "schema_version": 1,
  "image": { "name": "banner.png", "width": 400, "height": 200 },
  "areas": [
    { "x": 0, "y": 0, "width": 10, "height": 10, "colour": "#rrggbb" }
  ],
  "settings": { "threshold": 4.5 }
}
```

An area whose colour was estimated from the image adds the optional
`"colour_estimated": true`. A missing field loads as a user-set colour, so
older files are unchanged; `schema_version` stays `1`. A present field must be
a boolean, and `true` with `colour: null` is rejected as contradictory.

There is no image data in the file. Saving downloads `<image name>.areas.json`
with a `Blob` and an object URL; loading reads the file input. Neither path makes
a network request.

`web/tests/areas-file.spec.js` covers the browser path on
`text_rows_400x200.png`:

- three areas are added with the padded suggestion boxes (two white, one
  `#f2c400`), saved, and the download is read back and checked against the
  expected `schema_version`, image name and size, areas and `threshold`;
- the page is reloaded, the same image is loaded, the saved file is loaded, the
  confirmation dialog is accepted, and the areas, colours and the full report
  JSON are identical to the pre-save run;
- a file for a different image size, a box outside the image, malformed JSON and
  an unknown `schema_version` are each rejected with the expected `role="alert"`
  message, the dialog does not open, and the current areas, canvas boxes and
  report are unchanged;
- cancelling the confirmation leaves the current areas and report unchanged.

The confirmation is a native `<dialog>`, not `window.confirm`. Focus moves to
its heading, Escape and Cancel close it, and focus returns to the More
button. Saving announces "Saved N areas" and a confirmed load announces "Loaded
N areas" through the existing polite live region.

### Text detection model

The opt-in detector is the PP-OCRv6 tiny model (Apache-2.0) committed at
`web/models/PP-OCRv6_tiny_det.onnx`, 1,780,590 bytes, SHA-256
`193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8`. The
`onnxruntime-web` 1.31.1 runtime files are copied into the generated
`web/vendor/` folder by `cargo web` and `cargo web-test`, and
`web/vendor/manifest.json` is written from the real bytes (role, URL, byte
count, SHA-256, total). Neither the vendor folder nor the manifest is committed.

`web/tests/unit/detector-manifest.test.js` reads the manifest, recomputes every
file's byte count and SHA-256 from the served file, checks the total is
16,707,905 bytes, and pins the committed model's size and checksum. It fails
with a clear message if the manifest is missing, so run `cargo web-test` (or
`cargo web`) first.

`web/tests/unit/detector-helpers.test.js` covers the pure helpers in
`web/detector-helpers.js` with hand-computed values: the progress percentage
(floored and clamped), the 0/25/50/75/100 milestone, decimal-megabyte
formatting, the manifest total, manifest validation (URLs, sizes, checksums,
roles and the total), the support decision for each missing feature, and the
error mapping for network, HTTP, hash, quota and abort failures.

`web/tests/detector.spec.js` runs against the real model served locally:

- no model or runtime file is requested before the download dialog is
  confirmed;
- the download shows the progress element, the status becomes ready, the four
  files are in Cache Storage, and a reload shows ready with no model request;
- cancelling mid-download (the runtime response is delayed) stores nothing and
  returns focus to the download button;
- a tampered model body is rejected with the checksum message and nothing is
  stored;
- removing the model clears the cache and returns to not downloaded;
- with the model ready, `detectText` on
  `tests/corpus/real/photo-contrast-2.jpg` returns at least one box per labelled
  line with IoU at least 0.5 against the hand-drawn `.areas.json`, and every
  request in the test is to the local origin.

`web/tests/detector-accessibility.spec.js` runs axe with the WCAG 2.2 AA tag
set in the idle, dialog-open, downloading, ready and error states and requires
zero violations with no disabled rules.

`web/tests/find-text-model.spec.js` covers the Find text flow. The real model
tests confirm that no model file is requested before the dialog is confirmed,
and that at least one found area on `photo-contrast-2.jpg` overlaps a labelled
line with IoU at least 0.5. On `photo-contrast-4.jpg` and `photo-contrast-2.jpg`
at least one estimated colour must be within 16 per channel of the truth in
`tests/corpus/colours.toml`. They do not require every line to be found. The
remaining tests use a stub of `./detector.js` served through `page.route` (see
`web/tests/detector-stub.js`): the download question, cancel, a second press, a
second search, skipped overlaps, missing text, the question about boxes that are
not text (its words, and that it shows only while a found box is left), no text found, missing files, an
unsupported browser, a worker failure and an image too small.

`web/tests/find-text-model-accessibility.spec.js` runs axe in the download
question, running, found, no-text, missing-files and unsupported states, and
checks that the final message is announced once and that cancel keeps focus.

`web/tests/unit/find-text.test.js` covers the overlap rule, the skip rule, the
result message and the free space for a new area with hand-worked values.

`web/tests/add-area.spec.js` covers the two "Add area" buttons: what a click adds, selects,
focuses and announces, and the message when there is no free space.

The unit tests in `web/tests/unit/areas-file.test.js` cover the `null` colour
round trip and still reject a missing colour. `web/tests/unit/state.test.js`
covers `hasTextColour` and `requestIndexForArea`, the mapping from an area to
its index in the coloured subset sent to the analysis.

### Playwright tests

`web/tests/parity.spec.js` loads
`tests/fixtures/generated/flat_parity_split_400x200.png` in the page, runs the
left and right areas, and asserts:

- the status badge text (`PASS` then `FAIL`);
- the median ratios against the independent values (11.50 and 2.01, tolerance
  0.05);
- the report JSON equals the CLI report for the same image and options, field
  for field;
- the heatmap pixels equal the CLI heatmap PNG pixels;
- an invalid request (overlapping areas) shows an error in the `role="alert"`
  element and keeps the last good report;
- a no-text area shows CAN'T CONFIRM in the page while the measured area still matches
  the CLI, and the CLI exits 2 with the existing message.

`web/tests/interaction.spec.js` covers the interactive areas on the same
fixture. The test pins `#stage` to 200 px, so the 400 px image is displayed at
2 image pixels per CSS pixel, and all mouse expectations are hand-computed
from that scale:

- a mouse drag draws a box with exact image-pixel coordinates;
- moving and resizing with the mouse and with the keyboard (arrows,
  Shift+arrows, Shift+Alt+arrows) land on exact coordinates;
- two areas (left half and right half) give PASS and FAIL with medians 11.50
  and 2.01 within 0.05;
- deleting an area removes its result;
- an overlapping pair shows the alert and keeps the last good result;
- the number inputs and the canvas stay in sync in both directions.

`web/tests/area-box-keyboard.spec.js` covers the focusable area boxes on the
same fixture and scale:

- Tab from the areas list reaches the selected area's box and the box shows a
  visible focus indicator;
- focusing a box selects it and keeps the list and the roving tabindex in sync;
- plain and Ctrl+arrows move by the step size (1, 10 and 50) and clamp to the
  image edges;
- Shift and Shift+Alt arrows resize to hand-computed rectangles, and resizing
  stops at 1x1;
- arrow keys inside a number input keep normal text editing and do not move or
  resize the area;
- a burst of moves announces once after the debounce with the standard "Area X
  changed. Width W, height H, position x X0, y Y0." message, a Shift resize
  and a Shift+Alt resize use the same format, the live region exists before any
  area and is polite, atomic and visually hidden, and a delete announces the
  remaining count with correct singular and plural;
- Delete, Backspace and the list Delete button remove the area and focus the Add
  area button, both when other areas remain and when it was the last one.

`web/tests/palette.spec.js` covers the dominant-colour swatches on the parity
fixture, the real image and a gradient:

- the parity fixture lists `#1e3a5f`, `#b0b7c7` and `#ffffff` with shares
  derived by arithmetic (each half is 38,200 of 80,000 pixels, 47.75 percent;
  the three white rectangles are 3,600 pixels, 4.5 percent), tolerance 0.5
  percentage points, and `flat_graphic` is true;
- the swatches are disabled with the hint "Select an area to use a colour"
  until an area is selected, then enabled;
- clicking the white swatch sets the selected area's colour field, re-runs the
  analysis and announces "Area 1 colour set to #ffffff", keeping focus on the
  swatch;
- on `tests/fixtures/real/colour-contrast-test.jpg` the top colours are within
  12 per channel of `#1e3a5f`, `#b0b7c7` and white, the navy and pale shares are
  each between 40 and 50 percent, and `flat_graphic` is true;
- on `palette_gradient_400x200.png` `flat_graphic` is false, the photographic
  note is shown and the swatches stay visible;
- each swatch's accessible name and visible text carry the hex value and the
  share.

`web/tests/find-text-classical.spec.js` covers the flat graphics search:

- on `text_rows_400x200.png` it adds three areas with the expected colour,
  position and size (the tight line box plus 7 px padding);
- on the mixed fixture the low-confidence colour is offered and not measured;
- on `tests/fixtures/real/colour-contrast-test.jpg` it adds three areas, each
  FAIL, with the overall status FAIL and a failing-regions table;
- on the gradient and photo fixtures the photographic warning is shown and no
  area is added;
- on `detect_blind_spot_400x200.png` the page says no text was found and does
  not call it a pass;
- a keyboard-only run ends with focus on the Result heading.

`web/tests/estimate-areas.spec.js` covers hand-drawn colour estimation on the
real `photo-contrast-4.jpg`. It draws a box around the labelled "Contrast"
line and requires the estimated colour within 16 per channel of
`tests/corpus/colours.toml` with the estimated marker; a box over empty sky
stays not set with the per-area message; a typed colour survives a box move;
the Estimate button replaces a typed colour and announces it; a box moved from
a High line to empty sky clears the old estimate; the estimate is announced
once per settled change and not per drag step; the flow works with the keyboard
only with focus never lost; and axe runs in the estimated, not-set, user-colour
and cleared states.

`web/tests/corpus-classification.spec.js` loads every image in
`tests/corpus/real/` and `tests/corpus/synthetic/` through the page's file input
and calls the same `propose_areas` entry point as "Search without the model". It
prints and writes `target/web-test/corpus-classification.md`, the source of the
table in `docs/DETECTOR-EVAL.md`. It is a measurement, not a pass/fail gate.

`web/tests/blur-analysis.spec.js` changes a setting without dispatching an
event, then blurs an unchanged area field and asserts that the report's
threshold does not change. That proves the immediate analysis on `change` does
no work when the value is unchanged.

`web/tests/accessibility.spec.js` runs `@axe-core/playwright` with the tags
`wcag2a`, `wcag2aa`, `wcag21a`, `wcag21aa` and `wcag22aa` on: the empty state,
two areas with results, a focused area box, the error state, the dark theme,
forced-colors emulation, a 320 CSS px viewport and a 200% zoom emulation. It
also covers the palette states (swatches disabled with the hint, swatches
enabled, and the photographic note), the suggestion states (before searching,
suggestions shown with both High and Low confidence, no suggestions, and the
photographic warning), the areas file controls, and the load confirmation
dialog. Zero violations are required; no rules are disabled. If axe reports
something, the page is fixed. The 320 px and zoom states also assert that the
page does not scroll horizontally.

`web/tests/accessible-interaction.spec.js` adds the checks axe cannot express:

- the whole flow completes with the keyboard only: focus the file input, add an
  area with the Add area button, tab to the number inputs, edit them, wait for
  the debounced result and read it;
- every button, input, disclosure summary and resize handle is at least 24x24
  CSS px via `getBoundingClientRect`;
- every rendered interactive element, including the selected area's box, has a
  visible focus indicator (computed outline or box-shadow);
- the failing-regions table keeps every header and cell word on one line at the
  default width and at 320 CSS px: each word is measured with a Range and must
  return one rect no wider than its cell; the first header's accessible name is
  "Region" and the focusable scroll wrapper is named and shows a focus ring;
- a 320 CSS px viewport has no horizontal overflow.

`web/tests/dogfood.spec.js` screenshots key UI elements in light and dark
themes and runs our own CLI in flat mode over the screenshot, using the computed
CSS text colour as the area colour. It requires a median of 4.5:1 or better for
the overall badge, the pass and fail badges, the Add area button, the selected
area button and the summary text, and records the figures as `contrast pair`
test annotations.

The success-criterion checklist, which checks are automated and which are left
for the manual audit, is `docs/ACCESSIBILITY.md`. No conformance is claimed
there: the target is WCAG 2.2 AA with the manual audit pending.

Every Playwright test writes a screenshot to `target/web-test/` even when it
passes. The axe states are saved as `axe-empty.png`, `axe-two-areas.png`,
`axe-area-box-focused.png`, `axe-error.png`, `axe-dark.png`,
`axe-forced-colors.png`, `axe-320px.png`, `axe-zoom-200.png`,
`axe-swatches-disabled.png`, `axe-swatches-enabled.png`,
`axe-photographic-note.png`, `axe-suggestions-high-low.png`,
`axe-suggestions-none.png`, `axe-suggestions-photographic.png`,
`axe-areas-file-controls.png` and `axe-load-confirm.png`, and the parity test
keeps `finished.png`. The `browser` GitHub Actions job uploads
`target/web-test/*.png`.

PNG parity is exact because both sides decode the same PNG to the same RGBA
bytes. JPEG decoders differ between the browser and the Rust `image` crate, so
exact parity is only guaranteed for PNG.

### Security headers

`web/tests/security-headers.spec.js` runs under the headers in `netlify.toml`, which `web/serve.mjs` sends too
(`web/site-headers.mjs` reads them; restart the server after a change). It checks:

- the headers on the page, a worker script and an unknown path, and the exact policy;
- that nothing is blocked while an image is opened (also HEIC), text is found with the model just downloaded and with it
  stored, and without the model, and while an area is added, estimated, turned, saved and loaded;
- that a block would be seen, by causing one in the page and one in a worker;
- the 404 page (with axe), `robots.txt`, the description and the message without JavaScript.

If something is blocked, change the page, not the policy. Every other browser test runs under the policy too, so a test
adds CSS with `addStyles` from `helpers.js`: Playwright's `addStyleTag` is blocked.

To check the built site, run `cargo site`, then `node web/serve.mjs dist`. Whether Netlify sends the headers can only be
seen on a deployed page.

### Image size limit

`web/tests/unit/image-size.test.js` checks the header reader with headers written
by hand, byte by byte, with the arithmetic beside them. `web/tests/image-size.spec.js`
checks the page. No large file is committed or written to disk; each is built in memory:

- **PNG:** the first 33 bytes only, with a size of 8001x8000 and no pixels.
- **HEIC:** the small photo in `tests/fixtures/formats/`, with its size records changed to 8001x8000.
- **A file only the browser can size:** a one-line SVG of 8001x8000.

A failure to read the image is caused by a changed `core-worker.js` that the test serves.
Real memory use is not tested.

### Request JSON

`analyse_flat` takes this request object and returns one `FlatOutput` with the
report JSON, the heatmap bytes, width and height. The analysis runs once.

```json
{
  "areas": [{ "x": 0, "y": 0, "width": 200, "height": 200, "colour": "#ffffff" }],
  "text_tolerance": 12,
  "edge_radius": 2,
  "threshold": 4.5,
  "max_failing_pct": 5.0,
  "max_text_share": 0.4,
  "region_gap": 12,
  "max_regions": 10
}
```

Only `areas` is required; every other field defaults to the CLI value. An area
may also have `outlined: true` (the user says the text has an outline, shadow or
glow) and `estimated: true` (the page estimated the colour). The
report JSON uses the same `schema_version: 1` schema as the CLI.

In JavaScript, read `output.report_json` for the report and call
`output.take_heatmap_rgba()` once for the heatmap bytes; the buffer is moved out
of the object, so a second call returns an empty array. Call `output.free()`
when done.

The `browser` GitHub Actions job installs Node 20, wasm-pack and the Playwright
Chromium browser, runs `cargo web-test`, and uploads `target/web-test/*.png` as
the `web-test-screenshots` artifact.

## How it works

`cargo test` runs `tests/manifest.rs`. It loads `tests/cases.toml`, runs each
case through `env!("CARGO_BIN_EXE_contrasty")`, and checks every expectation
present in the case.

- Exit 0/1 cases are checked through `--format json`, which the runner adds. The
  text summary is never parsed. This works for both the text-layer and flat
  modes; a case with `--image` is checked against the flat report shape.
- Exit 2 cases are checked for the exit code, a stderr substring, that no output
  files were created, and that the input files are byte-identical afterwards.
- Heatmap probes are checked against the written heatmap and the composited
  frame (text-layer mode) or the original image (flat mode).
- A failure names the case, the field, the expected value and the actual value.

The runner also has two guard tests:

- `generated_fixtures_match_generator` regenerates every fixture in memory and
  compares the decoded pixels (or raw bytes for the corrupt PNG and the JPEG)
  with the committed files, so the fixtures cannot drift from the generator.
- `every_case_has_provenance_and_expectation` requires a provenance and at least
  one expectation beyond the exit code for every case. A text-layer case needs
  `expect.result`; a flat case needs `expect.areas`.

Cases that reference `real/` files which are not present are skipped with a
notice locally, but fail when the `CI` environment variable is set.

## Adding a real image

1. Copy the image into `tests/fixtures/real/`. Keep it small enough to commit
   comfortably (a few hundred kilobytes at most); crop or downscale if needed.
2. Add a `[[case]]` whose `args` use a path starting with `real/`, for example
   `real/colour-contrast-test.jpg`.
3. Add coarse, hand-verified expectations. Look at the image and write down
   what you can defend by eye (which areas fail, roughly how much of an area is
   measured, which band dominates). Use ranges, not exact values, and do not
   copy numbers from the tool's own output. If a case fails on its first run,
   stop and check the arithmetic or the visual judgement; do not change the
   expectation to match the tool.

Real images are committed to the repository. If the repository is public, the
images are public too, so only add images you have the right to publish.

## Adding a case in three steps

1. **Add the images.** Either run `cargo fixtures` to regenerate the generated
   set, or put real images in `tests/fixtures/real/`. Generated fixtures are
   produced by `examples/gen_fixtures.rs`; add a new fixture there and run
   `cargo fixtures` so the committed images match the generator.

2. **Add a manifest entry.** Add a `[[case]]` to `tests/cases.toml` with a
   `name`, `description`, `provenance`, `args`, and `expect`. The provenance
   says where the expected values come from: a WCAG reference, a hand
   calculation, or a manual check in a tool such as WebAIM. Never copy values
   from the tool's own output.

   ```toml
   [[case]]
   name = "my_case"
   description = "What this case demonstrates."
   provenance = "WCAG reference: #777777 on white is about 4.48:1."
   args = ["--bg", "generated/solid_white_400x200.png", "--text", "generated/rect_777777_400x200.png"]

   [case.expect]
   exit_code = 1

   [case.expect.result]
   pass = false
   worst_ratio = { value = 4.48, tolerance = 0.01 }
   median_ratio = { value = 4.48, tolerance = 0.01 }
   failing_pct = { min = 100.0, max = 100.0 }
   solid_opacity = { value = 1.0, tolerance = 0.01 }
   text_pixels = { value = 5000 }

   [case.expect.bands]
   pass = { value = 0 }
   fail = { value = 5000 }
   severe = { value = 0 }

   regions_total = { value = 1 }
   ```

3. **Run the suite.** `cargo test -p contrasty-cli --test manifest`.

If a case fails on its first run, stop and check the arithmetic. Do not change
the expectation to match the tool and do not change production code to match the
expectation; report the discrepancy instead.

### Choosing assertions

Median and p05 are poor assertions on two-valued fixtures: the median of an
even-sized set is the average of the two middle values, so it can describe a
ratio no pixel has. For fixtures with two distinct colours, assert the band
counts, the failing percentage and the regions instead. Keep a dedicated case if
you want to cover the interpolated median on purpose.

## Manifest schema

Each `[[case]]` has:

- `name`, `description`, `provenance` (required).
- `args`: CLI arguments. Fixture paths are relative to `tests/fixtures/`.
- `sweep_tolerances`: optional list of per-channel text tolerances for the
  visual check to compare side by side (see "Tolerance sweep"). The runner
  ignores it.
- `expect.exit_code`: 0, 1 or 2.
- `expect.stderr_contains`: required for most exit 2 cases.
- `expect.no_output_files`: true for error cases.
- `expect.mode`: optional `"text-layer"` or `"flat"` assertion on the report.
- `expect.status`: optional overall `"pass"`, `"fail"` or `"unverified"`
  assertion on a flat report.
- For exit 0/1 text-layer cases:
  - `expect.result`: `pass`, `worst_ratio`, `median_ratio`, `failing_pct`,
    `solid_opacity`, `text_pixels`.
  - `expect.bands`: `pass`, `fail`, `severe` pixel counts or ranges.
  - `expect.regions_total`: a count or range.
  - `expect.regions`: optional list of bounding boxes and severities.
- For exit 0/1 flat-mode cases (args use `--image` and `--area`):
  - `expect.areas`: a list, one entry per `--area`, in the same order. Each
    entry has `x`, `y`, `width`, `height` and `colour` (the box and colour as
    reported), required `text_pixels`, `background_pixels` and `failing_pct`,
    optional `pass`, `reliability` (`"ok"` or `"low"`), `status` (`"pass"`,
    `"fail"` or `"unverified"`), `worst_ratio`, `p05_ratio`, `median_ratio`,
    `bands`, `band_share`, `regions_total` and `regions`.
  - `band_share` asserts each band's percentage of the measured pixels without
    knowing the measured count. It is additive and useful for real images with
    coarse, hand-verified expectations:

    ```toml
    [case.expect.areas.band_share]
    severe = { min = 90.0, max = 100.0 }
    ```
- `expect.heatmap_probes`: optional list of pixel probes. Use
  `unchanged = true` for a pixel that must equal the composited frame (or the
  original image in flat mode), or `rgba = [r, g, b, a]` with an optional
  `tolerance`.

Counts accept either `{ value = N }` or `{ min = A, max = B }`. Ratios accept
`{ value = X, tolerance = T }`. Percentages accept `{ min = A, max = B }`.

A flat case looks like this:

```toml
[[case]]
name = "flat_example"
provenance = "Hand-computed: ..."
args = ["--image", "generated/flat_example.png", "--area", "0,0,400,200,#ffffff"]

[case.expect]
exit_code = 1
mode = "flat"

[[case.expect.areas]]
x = 0
y = 0
width = 400
height = 200
colour = "#ffffff"
pass = false
text_pixels = { value = 5000 }
background_pixels = { value = 74384 }
failing_pct = { min = 100.0, max = 100.0 }

[case.expect.areas.bands]
pass = { value = 0 }
fail = { value = 74384 }
severe = { value = 0 }
```

## Visual check

`cargo visual` reads the same manifest, runs each non-error case through the
core library (not the CLI binary), and writes:

```
target/visual-check/
  index.html
  <case>/bg.png            (text-layer mode)
  <case>/text.png          (text-layer mode)
  <case>/image.png         (flat mode: the untouched original)
  <case>/areas.svg         (flat mode: the original with area boxes as an SVG overlay)
  <case>/heatmap.png
  <case>/area-N-original.png  (flat mode: 2x crop of the original)
  <case>/area-N-heatmap.png   (flat mode: 2x crop of the heatmap)
  <case>/area-N-classes.png   (flat mode: 2x classification map)
  <case>/area-N-tol-T-classes.png  (flat mode with a sweep: map at tolerance T)
  <case>/report.json
```

`index.html` starts with a tolerance-sweep table (see "Tolerance sweep"), then
has one section per case with the description, provenance, background, text
layer, heatmap, result, band counts, top regions, and whether the case met its
expectations. Flat cases show the untouched original with the area boxes drawn
as an inline SVG overlay (the photo and the boxes share one `viewBox`, tall
images are capped at about 70vh, and clicking opens the full-size SVG), the
heatmap beside it, and a block per area with its box, text colour, counts,
result, bands and regions. Each flat area block shows reliability and status
badges, the text share of the box, and a warning when the separation is
unreliable; the section also lists the report's warnings at the top. Each area block also has a 2x
nearest-neighbour crop of the original and the heatmap side by side, and a 2x
classification map that distinguishes text pixels, excluded edge pixels and
measured background pixels. The classification map uses a colour-blind-safe
palette and a text legend with counts, so meaning never relies on colour alone.
If text pixels exceed 40% of an area's box, the block shows a visible note that
the background may be misclassified as text. Each area also lists the three
most common colours in the box (each channel quantised to steps of 8) as
swatches with the hex as text, to help choose the text colour; this listing is
display-only and never feeds the measurement.

It is plain semantic HTML with alt text on every image, no external resources,
and a light/dark colour scheme. The command prints the path and tries
`xdg-open`; failure to open a browser is ignored.

Generated output lives under `target/` and is not committed.

## Ad hoc visual mode

To inspect one image without adding a manifest entry:

```sh
cargo visual -- --image PATH --area "x,y,w,h,#hex" [--area ...] [existing flags]
```

This reuses the CLI's argument parsing and flat-mode analysis, and writes
`target/visual-check/adhoc/index.html` for that one run. It accepts the same
flags as `contrasty contrast --image`, including `--large-text`,
`--region-gap`, `--max-regions`, `--text-tolerance` (alias `--tolerance`),
`--max-text-share`, `--edge-radius`, `--threshold` and `--max-failing-pct`.
The page has the same overlay, heatmap,
crops, classification maps and per-area stats as a manifest flat case, but no
expectations are checked.

## Tolerance sweep

Text/background separation depends on `--text-tolerance`, and the right value
is often a judgement call. A sweep runs the same flat analysis once per
tolerance and shows the results side by side so you can pick one.

The top of the manifest page has a fixed sweep table over the generated JPEG
fixtures at qualities 75, 85 and 95 and the real image. For each fixture and
tolerance it shows the share of true text pixels recovered as text and the
share of true background pixels beyond the edge radius measured as background.
The default tolerance (12) is highlighted. The table is the evidence behind the
default recorded in `docs/DECISIONS.md`; the real-image rows use the known flat
background colours and white text as an approximation of the true sets.

- In the manifest, add `sweep_tolerances = [4, 8, 16, 32]` to a flat case.
- In ad hoc mode, pass `--sweep` for the default `4,8,16,32`, or a comma list
  such as `--sweep 4,8,12`.

For each area, the page shows one row per tolerance with the tolerance value,
a small classification map (1x or 2x depending on the box size, same palette
and legend as the single map), the text share of the box, the measured
background pixel count, the result, the reliability, the band counts, and a
note when the separation is unreliable. If a tolerance finds no text pixels in
an area, that row shows the error the CLI would print instead of a map; rows
are never skipped silently. The sweep reuses `analyse_flat`; it adds no new
measurement logic.

To use it, run one command and open the page it prints:

```sh
cargo visual
# or, for one image without a manifest entry:
cargo visual -- --image PATH --area "x,y,w,h,#hex" --sweep 4,8,16,32
```

The command writes `target/visual-check/index.html` (or
`target/visual-check/adhoc/index.html`) and tries to open it with `xdg-open`.
If no browser opens, open the printed path yourself.

## Fixture generator

`cargo fixtures` runs `examples/gen_fixtures.rs`. The generator is
deterministic: fixed sizes, fixed colours, no randomness and no clock input. It
writes the images in `tests/fixtures/generated/`. The total size is kept well
under 1 MB.

The gradient fixture is 16-bit grayscale. Its 8-bit value is
`(v + 128) / 257`, matching the `image` crate's conversion. The manifest's
gradient case documents the hand calculation for the probe positions.

The flat-mode fixtures are ordinary RGBA images with solid colours. Their
noise fixture uses a fixed arithmetic pattern (no RNG and no clock), so the
committed PNG can be regenerated and compared byte-for-byte in decoded pixels.

The JPEG fixture is encoded by the `image` crate at a fixed quality (90). The
encoder is deterministic, so the drift test compares the committed bytes with
a freshly encoded copy. JPEG is lossy, so the manifest case for it uses ranges
rather than exact counts.

The tolerance-sweep fixtures are flat text on flat backgrounds at qualities 75,
85 and 95: white on black, black on white, white on #1E3A5F, white on #B0B7C7,
white on #D0D0D0 and black on #404040. The text rectangle is (40, 50) 160x60 in
a 240x160 image. The reliability fixtures are a high-text-share white-on-#E8E8E8
panel over black (unverified) and white on #808080 (reliable fail).

The palette fixtures are a flat graphic (the parity content) as PNG and as JPEG
at qualities 75, 85 and 95, a smooth two-dimensional RGB gradient, and a
photo-like image made of layered gradients plus deterministic per-pixel noise.
The noise is a fixed arithmetic hash of the pixel coordinates, so the fixture is
reproducible. `docs/DECISIONS.md` records each fixture's top-16 merged-colour
coverage and the 70 percent flat-graphic threshold chosen from it.

The detection fixtures are `text_rows_400x200.png` (navy with three rows of six
solid 12x24 glyphs, 10 px apart: two white rows and one orange row) and its JPEG
versions at qualities 75 and 85; `detect_mixed_400x200.png` (one six-glyph row
and one two-glyph row, for the High and Low accessibility state);
`mixed_sizes_400x300.png` (one white colour at two sizes: a 48 px headline of
eight 20x48 glyphs with 30 px gaps and a 12 px caption of twelve 6x12 glyphs);
`small_caption_1080x1920.png` (a 1080x1920 navy graphic with one 14-glyph 12 px
white line whose 0.0486 percent share is below the palette's 0.1 percent
cut-off); and the negative fixtures `detect_logo_400x200.png` (a solid panel),
`detect_underline_400x200.png` (a 2 px line), `detect_blob_400x200.png` (a single
glyph) and `detect_blind_spot_400x200.png` (white text on `#F0F0F0`). The
gradient and photo fixtures are reused from the palette set. The 10 px gap is
deliberate: six 12x24 glyphs with 6 px gaps fill 0.706 of the tight line box,
above the 0.65 accept bound, so the fixture uses 10 px gaps and fills 0.590.
`docs/DECISIONS.md` records the arithmetic and the reason.

The `mixed_sizes` test asserts two proposals with padding 14 and 4, computed
from each line's own median height. The `small_caption_1080x1920` test asserts
that the caption colour's share is below 0.001, that the default palette drops
it, that `dominant_colours_with_min_share` keeps it, and that detection returns
one proposal. Both fixtures also run through the determinism, inside-image and
no-overlap checks.

## Detector post-processing tests (Slice 5c.2-2a)

`contrasty-core::text_model` is pure and WASM-safe. Its tests use
hand-computed values only, except for one clearly labelled parity check.

- **Input size.** 1280x720 -> 960x544, 720x1280 -> 544x960, 100x50 -> 96x64,
  960x960, 33x33 -> 32x32, 1x1 -> 32x32, 1280x405 -> 960x320 (rounding),
  cap 640, and zero dimensions.
- **Tensor preparation.** A 1x2 and a 2x2 RGBA image with hand-computed NCHW
  BGR values, alpha ignored, length mismatch and zero-dimension errors.
- **Post-process.** 8x4, 8x8, 10x10, 12x6, 16x6, 20x20 and 10x100 probability
  maps with known blobs: one box, two blobs that merge, two that do not, a blob
  below the box threshold, an all-zero map, all four edges, non-1:1 scaling, a
  strict pixel threshold, an inclusive box threshold, the component and box
  size limits, the area-share and aspect boundaries, 8-connectivity, and the
  error cases.
- **Merge rule.** Direct unit tests for the taller-box vertical tolerance and
  the shorter-box horizontal gap, first-match behaviour, the bounding box, the
  score, and the touching/far-left boundaries.
- **Property test.** Output boxes stay inside the image, have non-negative
  size, and are deterministic.
- **One parity check.** `crates/contrasty-core/tests/text_model_parity.rs`
  reads `crates/contrasty-core/tests/fixtures/parity-photo-contrast-2-crop.gray`,
  a 400x120 crop of the `photo-contrast-2.jpg` probability map max-pooled 4x to
  100x30 and quantised to 8 bits. The expected box comes from the JavaScript
  prototype on the same crop. It is labelled as a parity check against the
  prototype, not ground truth.
- **WASM.** `crates/contrasty-wasm` tests the three exports
  (`detector_input_size`, `prepare_detector_input`, `detector_boxes`) with
  hand-computed values and error cases.

Run them with:

```sh
cargo test -p contrasty-core text_model
cargo test -p contrasty-core --test text_model_parity
cargo test -p contrasty-wasm
```

`cargo mutate --full` tests 1119 mutants: 1075 caught, 42 unviable, 2
timeouts, 0 missed. The `text_model` module alone (`cargo mutate --file
crates/contrasty-core/src/text_model.rs`) is 241 mutants: 236 caught, 3
unviable, 2 timeouts, 0 missed. The text-colour module alone is 111 mutants:
107 caught, 4 unviable, 0 missed. The two timeouts are the `&&`/`!` mutants of
the flood-fill push condition, which make the loop revisit visited pixels
forever. They are not missed mutants, and no exclusion was added. The full
`cargo mutate --full` run is the definition of done.

## Text colour estimation tests (Slice 5c.2-3a)

`contrasty-core::text_colour` is pure and WASM-safe. Its tests use
hand-computed values and one property test.

- **High confidence.** A 40x40 white frame with two black 4x12 glyphs and a
  16x12 box: 96 black pixels of 192, a white ring, so the score is 0.5 and the
  only valid candidate is High.
- **Low confidence.** A 60x40 frame with a black row and a grey row in one
  40x30 box: each colour has an inside share of 96 / 1200 = 0.08 and a ring
  share of 0, so the margin is 1x and the lower packed colour (black) wins.
- **No estimate.** A uniform box and a box with one glyph both fail the reused
  `MIN_LINE_COMPONENTS` test, so the result has no colour and confidence None.
- **Score floor.** A valid 96-pixel line in an 80x80 box scores 0.015, below
  the 0.05 floor, so it is Low.
- **Ring.** A box covering the whole image has an empty ring; a box at the edge
  clips the ring; a black rectangle in the ring lowers the score to 1/3; a
  200x200 frame with a 20x100 box and a 30 px pad has exactly 10,800 ring
  pixels.
- **Candidates.** The rounded bucket mean, the lower-bucket tie-break, and
  hand-computed bucket indices and packed values.
- **Confidence.** The label strings and the inclusive boundaries at exactly
  0.05 and exactly 2x the runner-up, plus just-below and just-above cases.
- **Typed errors.** Zero width and zero height return `EmptyArea`; an area past
  the right or bottom edge, including a `u32` overflow, returns
  `AreaOutsideFrame`; an area touching the right and bottom edges is allowed.
- **Determinism.** The same frame and area return the same estimate.
- **Property tests.** Estimates are deterministic; a returned colour always
  has High or Low confidence; scores are finite; High meets both thresholds and
  Low fails at least one; no colour always means None with zero scores. Area
  validation matches the frame bounds for arbitrary coordinates.
- **WASM.** `crates/contrasty-wasm` tests the `estimate_text_colour` export
  with a hand-computed `{ colour: "#000000", confidence: "high", score: 0.5,
  runner_up: 0 }`, a null colour for a uniform box, and the out-of-bounds,
  zero-size and length-mismatch errors.
- **Evaluation.** The detector evaluation's Method A now calls the core
  function. The label-box figures match the pre-registered prototype (30 / 34
  exact-correct, 24 / 24 High); the model-box figures use the shipped
  post-process (27 / 34 exact-correct, 19 / 19 High, 8 / 15 Low).

Run them with:

```sh
cargo test -p contrasty-core text_colour
cargo test -p contrasty-wasm
```

## Text colour estimate in the interface (Slice 5c.2-3b)

This slice is web-only; `contrasty-core` and `contrasty-wasm` are unchanged,
so no mutation run is required.

- **The page passes the full frame, not a crop.** A crop was tried and matched
  the full frame on 32 of 34 labelled boxes, so it is not equivalent. See
  `docs/DECISIONS.md`.
- **Stubbed UI states.** `web/tests/estimate-ui.spec.js` serves the test-only
  detector stub with boxes over `text_rows_400x200.png` chosen so the estimator
  is deterministic: the first white line is High, a box over the second white
  and orange lines is Low, and a blank navy box is None. It covers a High
  estimate pre-filling the colour with the marker, Low and None leaving the
  colour not set and unverified, one search mixing both, editing with the text
  field or the picker removing the marker, clearing returning to not set, Save
  and Load round-tripping the marker and a user-set colour, the announcement's
  singular and plural forms, axe in the estimated suggestion and area states,
  and a keyboard-only run with focus never lost to the page body.
- **Real end-to-end.** The test in `web/tests/find-text-model.spec.js` downloads
  the model, runs it on `photo-contrast-4.jpg` and `photo-contrast-2.jpg`, reads
  the truth colours from `tests/corpus/colours.toml`, and requires at least one
  High estimate within 16 per channel of the truth. It does not assert that
  every line is found or that every line is High.
- **Areas file.** `web/tests/unit/areas-file.test.js` covers the optional
  `colour_estimated` field: written only when set, missing or `false` loads as
  user-set, `true` restores the marker, a non-boolean is rejected, and `true`
  with no colour is rejected. `web/tests/estimate-ui.spec.js` covers the browser
  save/load round trip of the marker and a user-set colour.

Run the web tests with:

```sh
cargo web-test
```

## No text pixels in one area (Slice 5c.2-3c)

An area with no text pixels is reported as unverified instead of failing the
whole report. The tests are:

- **Core, hand-computed.** `crates/contrasty-core/src/flat.rs` covers one empty
  and one valid area (the valid area has one white text pixel and three black
  background pixels, so its median is exactly 21:1 and it passes; the empty area
  has zero counts and is unverified), all areas empty, two empty and one valid,
  and area order independence (the same results when the areas are reversed).
  The tolerance-boundary test uses a pixel exactly 12 away on one channel: it is
  text at tolerance 12 and background at tolerance 11.
- **Property test.** Every area gets exactly one report entry, whether it is
  empty or valid, and the entry's box matches the input area.
- **Report builder.** `crates/contrasty-core/src/report.rs` checks that the
  unverified area carries `reason: "no_text_pixels"` and the exact message, and
  that a measured area omits both fields.
- **WASM.** `crates/contrasty-wasm` checks that a request whose area has no
  matching text pixels returns a report with an unverified area, the reason and
  the message, instead of an error. Bad colours, out-of-bounds areas and
  overlapping areas still return errors.
- **CLI.** The manifest case `error_flat_text_colour_absent` is unchanged: the
  CLI still prints "no pixels in area 1 match text colour #ff0000" and exits 2.
- **Browser.** `web/tests/hand-drawn-areas.spec.js` draws two areas on
  `photo-contrast-4.jpg` at a 400 px stage. Both are unverified with the message
  at an explicitly typed `#ffffff`; typing `#fe0003` on the red-text area makes
  it fail and leaves the other unverified. `web/tests/parity.spec.js` covers the
  same case against the CLI: the page shows the unverified area and the measured
  area, and the CLI exits 2 with the existing message. The per-area result
  carries the no-text message; the page-level alert is reserved for genuine
  errors (Slice 5c.2-3d).

Run them with:

```sh
cargo test -p contrasty-core flat
cargo test -p contrasty-wasm
cargo web-test
```

`cargo mutate --full` is required because `contrasty-core` changed.

## Hand-drawn areas estimate their colour (Slice 5c.2-3d)

This slice is web-only; `contrasty-core` and `contrasty-wasm` are unchanged,
so no mutation run is required.

- **New areas start not set.** A drawn box or an Add area box starts with
  `colour: null`. The area is unverified with "Set the text colour for Area N to
  check it." and is left out of the analysis request. Loading an areas file
  restores its colours and markers and does not run an estimate.
- **Automatic estimate.** After the box is unchanged for 600 ms, the page runs
  the WASM estimator on the full frame. A High estimate sets the colour and the
  marker; Low or None leaves or returns the colour to not set. A user-entered
  colour is never changed. The timer is per area and resets on every geometry
  change; colour edits, swatch clicks, deletes and loads cancel it.
- **Announcements.** The estimate writes at most once per settled change to
  `#area-announcements`, and only when the colour state changes:
  "Area N: text colour estimated #rrggbb." or "Area N: could not estimate the
  text colour. Set it yourself." A box that stays not set does not announce.
  An automatic estimate is held for 2000 ms after the last user action, so a
  delete or other user announcement is spoken first; a later user action
  reschedules it. The explicit Estimate button announces immediately.
- **Focus.** The areas panel is updated in place and the focusable
  failing-regions wrapper is reused, so an estimate finishing for another area
  does not move focus from the Delete button, colour field, Estimate button,
  regions wrapper or Add area button.
- **Estimate button.** Each area has an "Estimate colour again" button named
  "Estimate colour again for Area N". It runs immediately. A High estimate
  replaces a user colour and announces "Area N: replaced #xxxxxx with estimated
  #yyyyyy."; Low or None changes nothing and announces the failure. The button
  is keyboard operable, has the global focus ring and a 24x24 CSS px target.
- **No-text alert removed.** The per-area result already carries the message, so
  the page-level `role="alert"` no longer copies it. The alert is reserved for
  genuine errors. `#error` sits below the area list and takes no room
  while empty, so a message never shifts the canvas.
- **Tests.** `web/tests/estimate-areas.spec.js` uses the real
  `photo-contrast-4.jpg` and the labelled boxes in
  `tests/corpus/real/photo-contrast-4.jpg.areas.json`, with the truth colour
  from `tests/corpus/colours.toml`. It covers a drawn box around the "Contrast"
  line (colour within 16 per channel and the marker shown), an empty-sky box
  that stays not set with the per-area message, a typed colour surviving a box
  move, the Estimate button replacing a typed colour with the "replaced"
  announcement, a box moved from a High line to empty sky clearing the old
  estimate, one estimate announcement per settled change and none per drag step,
  a keyboard-only run with focus never lost, and axe in the estimated, not-set,
  user-colour and cleared states. Five focus tests put focus on the Delete
  button, colour field, Estimate button, failing-regions scroll wrapper and Add
  area button while another area's estimate finishes and re-renders the panel,
  and require the same element to still be `document.activeElement`. A
  pending-estimate test deletes another area immediately and requires the delete
  announcement to survive past the estimate debounce until the estimate
  announcement is written after the 2000 ms read delay. Existing tests that
  assumed the old `#ffffff` default now type the colour explicitly where the
  default was incidental.

Run the web tests with:

```sh
cargo web-test
```

## Gradient text

- **Unit tests** in `pixel_grid.rs`, `text_finder.rs` and `flat.rs` use pictures
  of a few pixels, or block letters from `test_letters.rs`, so every expected
  contrast, count and ratio is worked out by hand in the test.
- **CLI** (`crates/contrasty-cli/tests/gradient.rs`) and **browser**
  (`web/tests/gradient-text.spec.js`) use the generated fixture
  `gradient_lines_400x300.png`, three lines on `#12343f`:

  | Line | Contrast, top to bottom | Expected |
  | --- | --- | --- |
  | `#ffdd00` to `#ff9e00` | 9.82 to 6.38:1 | Pass |
  | `#e0e8ec` to `#406070` | 10.65 to 1.97:1 | Fail |
  | `#ffffff` to `#c8a000` (steep) | 13.22 to 5.34:1 | Can't confirm |

- **Typed gradients on the page** (`web/tests/gradient-typed.spec.js`) use ten bars
  drawn by the test, with the shares worked out by hand in
  `docs/GRADIENT-TYPED-DESIGN.md`; the wording and state are in
  `web/tests/unit/gradient.test.js`.
- **Larger check.** `cargo eval-detect --gradient` with `--steep`, `--held-out` or
  `--final` runs the shipped core on generated pictures from
  `tools/detector-eval/gradient-cases.py` (draw a set first, for example
  `python3 tools/detector-eval/gradient-cases.py dev target/detector-eval/gradient-dev`;
  steep sets go in `steep-dev` and so on); `--real` runs the corpus. `--neighbour`
  runs two lines close together, drawn by `neighbour-cases.py` into `neighbour-dev`;
  it has known false passes. `--sky` runs text on clouds, drawn by `sky-cases.py`
  into `sky-dev`. `--shadow` runs lines with a shadow, an outline or a glow, drawn by
  `shadow-cases.py` into `shadow-dev`. Run these
  after any change to `text_finder.rs`: there must be no new false pass.
  **On a computer** there is no limit on cores or time (Adam, 2026-12-20): run heavy jobs
  under `nice -n 19`, for example `nice -n 19 cargo eval-detect --gradient --full`. Without
  `--full` the tool still checks a fixed sample of 200 cases (400 boxes) on half of the
  cores, which takes seconds, and stops with an error after two minutes. `--real` is the
  same, without the sample. `--full` checks every case on every core with no time limit.
  **On GitHub** the "Evaluation sets" workflow checks every case, only when started by hand
  with "Run workflow". It shows the results and has no limits to keep up to date: compare
  a branch with `main`, where wrong passes are a known gap for outlined text, close lines and
  some typed colours.
- **Text with an outline, shadow or glow (experiment).** `cargo eval-detect --effect-check` scores the verdicts of `check_effect` on `effect-dev`. The page
  uses its PASS and not its FAIL. Draw it first: `python3 tools/detector-eval/effect-cases.py dev <photo folder> target/detector-eval/effect-dev`.
  With `--held-out` it scores `effect-held-out`, which was drawn and scored once.
- **New sets.** A few hundred boxes are enough to tell a big change from a small one: with 400
  boxes, a 3.5% error rate is known to about 2 points either way. Draw few letters over 150 px
  high, because the work grows with the area, and time a small sample first.

## Hidden letters

`hidden_letter_400x200.png` has the letters L, I, F and T twice in white on `#183540`, which is
12.95:1. In the second line a nearly white block hides the T, so it is never a pass. The CLI
(`tests/hidden_letters.rs`) and the browser (`web/tests/hidden-letters.spec.js`) check both. The
unit tests in `text_finder.rs` use strokes and blocks whose depth is worked out by hand.

## Page performance

`web/tests/performance.spec.js` checks that a visit without an image downloads no
WASM, that the model status moves nothing, that results stay with their own area,
and that a slow or failed load is reported. `web/tests/unit/module-preload.test.js`
keeps the preload list in `index.html` complete.

Checks run in a worker, so a test that says "nothing changed" must first call
`waitForChecks`. A large check can take seconds on a busy machine, so
the longest wait for an expectation is 60 seconds.

## Explaining results

`web/tests/unit/explain.test.js` checks the FAIL reason with hand-written strings: 45.76% at
4.5:1, 18.22% at 3:1, 100%, no reason at 0% or exactly at the limit, rounding at the second
decimal, and limits other than 5. It also checks the confirm wording and when the button shows.

`web/tests/explain-results.spec.js` uses the fixture's right half, which is below 3:1 everywhere,
so its failing share is 100% by hand. It checks the reason on the row, as the row's description
and in the details, the 3:1 wording, and 320 px. With `photo-contrast-small.jpg` and the fill
`#fffdff` loaded as an estimate it checks the confirm message, the button, focus, the
announcement, that confirming gives the same report as typing the hex, and that the ticked
outline keeps its own message and the button. Every new state is checked with axe. Run them with
`cargo web-test explain-results`.

**Text that depends on its effect.** The tests in `effect.rs` draw block letters 40 px high with a halo or outline of known
width, so the rings that pass and fail are known, and use the ratios in section 3 of `docs/OUTLINE-DESIGN.md`.
`crates/contrasty-cli/tests/outlined.rs` checks that marking any of the 42 corpus lines as outlined changes no number.
`web/tests/outlined-text.spec.js` draws bars with a 5 px outline and checks the message, focus, axe, 320 px, that nothing
is announced, and that an estimated colour keeps the old message.

**A pass for text that does not need its effect.** The same drawings give each answer of the check in `effect.rs`: a pass, text
that depends on its effect, text that is not sure, and text that fails everywhere, which stays unverified. They also check an estimated and a suggested
colour, letters of 23 and 24 px and the text-share limit. `outlined-text.spec.js` checks the message for each on the page, with
focus, axe and 320 px. It also checks that a suggested colour never passes, that the larger-box advice shows only when the 40% limit
alone stops the text and that following it gives a pass, and the confirm button with the keyboard. In `outlined.rs` a marked corpus line passes only when it passes unmarked, and none with a real outline does.

`web/tests/cant-confirm-reasons.spec.js` draws white bars on `#767676` (4.54:1, published). It checks the
two messages of `docs/CANT-CONFIRM-WORDING.md`, that a larger box does give the typed colour a result, the
keyboard, axe and 320 px in the wider DejaVu Sans, and that statuses and ratios are as they were
before the wording changed.

`web/tests/thin-fail-note.spec.js` draws thin letters that darken from top to bottom, so only the
last rows fail, and checks the note under the FAIL reason: its words, the row's description, that
it is never announced, when it goes, axe and 320 px.

## Rotated areas

Design: `docs/ROTATION-DESIGN.md`. The page's geometry is pure and tested under
`node --test` in `web/tests/unit/rotation.test.js`: turned corners and bounds,
hit testing, handle positions, resizing in the box's frame, the rotate handle's
place and its flip, angle wrapping and the field's range, the drag and key
turns, and the separating-axis overlap test with the core's rule (0.5 px apart,
touching edges and corners). Every expected value is worked out by hand in a
comment.

`web/tests/rotation.spec.js` covers the handle (24 px, flip, drag, Shift snap),
the Angle field (range, -180 shown as 180, the error, focus), the `[` and `]`
keys, the debounced announcement and the names, a turn into an overlap, the
turned estimate request, a turn past the image edge, the thumbnail, save and
load, 320 px and 200% zoom, axe in every rotation state, and a turned area in a
loaded file whose report and heatmap must equal the CLI's (`cargo run -p
contrasty-cli`, as in `parity.spec.js`). Run them with `cargo web-test rotation`.

The CLI side is in `crates/contrasty-cli/tests/rotation.rs` and the areas file
side in `web/tests/unit/areas-file.test.js` (slice 2).

## Definition of done

The full command list, and when to run each part, lives in the root `AGENTS.md`. During a slice,
`cargo check-fast` covers fmt, clippy and the tests for the crates that
changed. Before merging, run the full list. Mutation tests run on GitHub
(`.github/workflows/mutants.yml`, eight parallel parts) for every pull request
that changes core, on the changed files only, and must pass before merging. All
of core is tested every Monday, or on demand with "Run workflow". Exclusions in
`.cargo/mutants.toml` need a written reason and must never be added to get a
green result without asking.

In addition, a slice that adds detection or downloads must confirm:

- [ ] No paid, metered or hosted service, LLM/AI API call, server-side
      processing, account, API key or analytics was added.
- [ ] No network request carries image data or anything derived from it.
- [ ] Any ML model runs locally, is opt-in, downloads once with a visible size,
      is cached, is clearable, and its weights allow free commercial use; its
      licence and source are recorded in `docs/DECISIONS.md`.
- [ ] A classical baseline was compared before adopting a model, and a classical
      method was preferred where it was good enough.
- [ ] Detection caps the image side length, runs heavy work in a Web Worker,
      supports cancel, never blocks the page, and shows download progress.
- [ ] UI wording states honestly what is downloaded and what runs on the device.
- [ ] Every new dependency uses MIT, Apache-2.0 or BSD, and its licence is
      recorded in `docs/DECISIONS.md`.
