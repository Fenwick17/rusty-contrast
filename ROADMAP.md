# Contrasty: Roadmap

A web app that checks colour contrast of text placed over images, and shows **where** it fails and **how badly**. The checks are a pure Rust library that runs in the browser as WASM. A CLI exists as a development and test tool.

Settled decisions live in `docs/DECISIONS.md`. If this roadmap and that file disagree, DECISIONS.md wins.

## Core use case

Text over images: thumbnails, banners, overlays, screenshots. The user wants to know:

1. Does the text meet WCAG contrast (WCAG 2.x first)?
2. If it partly fails: which regions, and how severely?

Images only: video, animated text and flash detection are out of scope. APCA comes after WCAG is solid and the GUI exists.

## Status

- [x] Slice 0: workspace, CI, colour maths, Frame type
- [x] Slice 1: still-image contrast check (separate text layer)
- [x] Slice 2: heatmap output
- [x] Test hardening: CLI integration tests, property tests, mutation testing (0 missed), pinned toolchain
- [x] Slice 3: severity bands, region findings, graded heatmap, JSON output
- [x] Slice 4: flattened-image mode (area plus text colour) — done
- [x] Slice 4c: flat-mode reliability and tolerance — lower default tolerance (12), text-share and background-proximity reliability signals, unverified status, warnings and JSON fields
- [x] Slice 5a: WASM bindings and a minimal browser page (one flat-mode area, CLI parity)
- [x] Slice 5a.1: WASM API tidy: one call for report plus heatmap, shared colour parsing and config validation, browser CI job, release build option
- [x] Slice 5b.1: interactive areas — draw, select, move, resize, delete, per-area results and heatmap overlay
- [x] Slice 5b.1 accessibility addendum: targets WCAG 2.2 AA in light, dark and forced-colors themes; automated checks pass, manual audit pending (see `docs/ACCESSIBILITY.md`)
- [x] Slice 5b.2: dominant-colour palette and swatches
- [x] Slice 5c.1: flat-graphic text proposals — suggestions, never silent results; "no text found" is never a pass; the palette blind spot is documented
- [x] Slice 5c.2-0: areas JSON — save and load the area boxes, colours and settings for labelling a test set
- [x] Slice 5c.2: photos with a detector: 5c.2-1 detector evaluation spike, 5c.2-2 opt-in local model, 5c.2-3 colour estimation on photos, 5c.2-4 outline and shadow policy; then a better colour method (5c.2-5), better boxes (5c.2-6) and low-confidence suggestions (5c.2-7)
- [ ] Slice 5c.2-2d: fix the flat-versus-photo check, which calls every real photo in the corpus a flat graphic
- [x] Gradient text: text whose colour changes is found as a whole and compared only with the background next to it; steep gradients are measured but not confirmed
- [x] A found gradient is shown as two colours with its weakest part ([result](docs/GRADIENT-G2-RESULT.md))
- [x] Text on a sky, text with a drop shadow, and letters hidden by their own colour
- [x] Page performance: the checks run in a worker, so the page never freezes
- [x] Rotated areas, slices 1 to 3: core and WASM take an angle, the areas file and CLI carry it, and the page turns a box with a handle, an angle field or the `[` and `]` keys (see `docs/ROTATION-DESIGN.md`). The keys still need the manual NVDA and Orca test
- [x] Contrast ratios are cut down to two decimals, never rounded up, so a failing 4.4985 never reads 4.50 ([ratio audit](docs/RATIO-AUDIT.md))
- [x] Results explain themselves: why an area fails, and why a typed colour that covers more than 40% of its box is CAN'T CONFIRM ([confirm limit](docs/CONFIRM-LIMIT-NOTE.md))
- [x] Thin text, fix 1: the colour of hairline text is a suggestion unless its strokes reach that colour ([result](docs/THIN-FIX-1-RESULT.md))
- [x] Thin text, fix 2a: a dot no longer counts as a patch that may hide letters ([result](docs/THIN-FIX-2A-RESULT.md))
- [x] Thin text: a small FAIL with a typed colour has a note asking the user to check by eye. The verdict stays FAIL ([result](docs/THIN-FAIL-NOTE-RESULT.md))
- [x] Overlay check: the page never measures its own drawings, and a browser test guards it ([check](docs/OVERLAY-MEASURE-CHECK.md)). Finding: "Worst point" is one single pixel, often of the photo away from the letters. It does not decide the result. Whether to reword it waits for Adam
- [x] Typed gradients for large letters (at least 64 px tall in the image): [result](docs/GRADIENT-TYPED-LARGE-RESULT.md), [page](docs/GRADIENT-TYPED-LARGE-PAGE.md); the NVDA and Orca check is still to do
- [x] Two CAN'T CONFIRM messages reworded to say what was measured: too close to call, and a colour that covers too much of its box (PR 121, [wording](docs/CANT-CONFIRM-WORDING.md)); the NVDA and Orca check is still to do
- [x] "Is any box not text?" prompt after a search, asking the user to delete false boxes (PR 123, [diagnosis](docs/FALSE-BOXES-DIAGNOSIS.md)); the NVDA and Orca check is still to do
- [x] Clearer CAN'T CONFIRM message for ticked text that depends on its outline, shadow or glow ([design](docs/OUTLINE-DESIGN.md), option A); no verdict changes; the NVDA and Orca check is still to do
- [x] PASS for ticked text that does not need its outline, shadow or glow, in a typed or confirmed colour ([design](docs/OUTLINE-DESIGN.md), option C); FAIL is not shipped; the NVDA and Orca check is still to do
- [x] Calmer page layout: one filled button, a More menu, one prompt box, one open area and a quiet footer (`docs/DECISIONS.md`, "Calmer layout"); the NVDA and Orca check is still to do
- [ ] **Outline and shadow (reopened).** Text marked as outlined, shadowed or glowing is never a FAIL, and a PASS only when it does not need the effect, and the page cannot detect these effects itself. Most real thumbnails have outlines or shadows, so the tool gives no verdict on much of its core use case. Today's rules ("Outlined text" and "A pass for text that does not need its effect" in `docs/DECISIONS.md`) stand until new ones are decided; options are in `docs/RUN-LOG.md`, "2026-12-17: three local web images"
- [ ] Known wrong PASS: a neighbouring line in another colour can turn a FAIL into a PASS (178 of 800 drawn boxes; "Text from a neighbouring line" in `docs/DETECTOR-EVAL.md`)
- [ ] Known wrong PASS: bars of nearly the text's colour behind the letters, when they count as the usual stroke (4 of 14 known boxes, one picture; [decision](docs/DECISIONS.md), "Letters hidden behind bars that the finder took for text")
- [ ] Detector draws turned boxes for slanted text (rotation slice 4). Added 2026-12-25: Adam reported from real use that Find text finds slanted text but draws an upright box, which has to be turned by hand. This meets the condition in `docs/ROTATION-DESIGN.md` for starting slice 4. [Design and experiment plan](docs/ROTATED-BOXES-DESIGN.md). **Stopped 2026-12-25:** both registered rounds failed the angle rule ("Turned boxes from Find text, round 2" in `docs/DETECTOR-EVAL.md`), so boxes stay upright
- [ ] Overlapping areas
- [ ] Slice 6: web polish, hosting and the manual accessibility audit (the Netlify build is done)
- [ ] Slice 7: APCA toggle

### Tried and rejected since 2026-12-15

None of this is in the shipped code. Do not run it again without a new decision.

| Work | Why it stopped |
|---|---|
| [Rule S](docs/CONFIRM-LIMIT-NOTE.md), relaxing the 40% text-share limit | 4 false PASS results |
| 2A, one colour comparison, and 1B, blurred strokes ([design and results](docs/BACKGROUND-FIX-DESIGN.md)) | Removed too few wrong FAILs. The three defects in the [background audit](docs/BACKGROUND-AUDIT.md) are still open |
| [Thin fix 2, first round](docs/THIN-FIX-2-RESULT.md) (2b and 2c) | 2 new wrong High colours; only 2a was kept |
| [Thin fix 4c](docs/THIN-FIX-4C-RESULT.md) | 1 new wrong FAIL and a worst point 0.68 off; fix 4 stopped |
| [Thin fix 3](docs/THIN-FIX-3-RESULT.md) | Lost 2 right FAILs on unseen pictures; replaced by the note |
| Typed gradients at every size, [round 1](docs/GRADIENT-G1-RESULT.md) and [round 2](docs/GRADIENT-G1B-RESULT.md) | Too few right PASS results on small letters; replaced by large letters only |

### Ready to publish

Open before the app is announced or any conformance claim is made:

- [ ] A reliability standard for PASS and FAIL: how sure the app must be before it gives a verdict (to be set out in `docs/SURE-VERDICT-DESIGN.md`, not written yet)
- [ ] The manual NVDA and Orca audit, including the `[` and `]` rotate keys (`docs/ACCESSIBILITY.md`)
- [ ] Licence notes: decide on ISC (the transitive `semver`), and record `axe-core` and `@axe-core/playwright` (MPL-2.0, test-only, never shipped) as an exception or replace them (`docs/CLEANUP-AUDIT.md`, section f)
- [ ] Trademark and domain check for the name "Contrasty"
- [ ] `.wasm` compression on the live site (expected sizes in `docs/PERF-REPORT.md`)
- [ ] A licence statement for the lake photo behind three corpus images (`photo-text-cyan.jpg`, `photo-text-black.jpg`, `cursive-overlap.jpg`)

Optional later (not scheduled)
- [ ] Eyedropper for picking a text colour from the image
- [ ] Zoom controls for precise placement
- [ ] Frontend design, performance and size of the model download

---

## Architecture

Cargo workspace. The core must stay WASM-safe so the browser version can reuse it.

```
rusty-contrast/
  Cargo.toml                (workspace)
  rust-toolchain.toml       pinned toolchain
  clippy.toml               disallowed types/methods (WASM safety)
  crates/
    contrasty-core/        library: pure logic, no IO
      src/
        lib.rs
        color.rs            sRGB -> linear, relative luminance, contrast ratio, compositing
        frame.rs            Frame<'a> (borrowed RGBA, width, height)
        contrast.rs         analysis, thresholds, text mask, solid opacity
        flat.rs             flattened-image mode: areas, text/edge/background masks (Slice 4)
        palette.rs          dominant-colour palette and flat-graphic check (Slice 5b.2)
        bands.rs            severity bands (Slice 3)
        regions.rs          failing-region grouping (Slice 3)
        heatmap.rs          pure buffer-to-buffer heatmap rendering
        report.rs           serialisable result structs (Slice 3)
        detect.rs           classical text proposals on flat graphics (Slice 5c.1)
        text_model.rs       boxes from the detection model's output (Slice 5c.2)
        text_colour.rs      text colour estimate, Method C (Slice 5c.2-5)
        text_finder.rs      finds all of the text, including gradients
        pixel_grid.rs       helpers for the finder
        rotated.rs          turned areas
        memory.rs           answers kept between checks
        apca.rs             (Slice 7, not yet)
    contrasty-cli/         development and test tool: clap, PNG/file IO, JSON output, exit codes
    contrasty-heic/        reads HEIC photos for the page, as its own WASM module
    contrasty-wasm/        (Slice 5) wasm-bindgen wrapper around core
    contrasty-xtask/       cargo web, site, web-test, mutate and check-fast
  web/                      (Slice 5) browser UI, real DOM for accessibility
  tools/detector-eval/      separate dev-only evaluation workspace (cargo eval-detect)
  docs/DECISIONS.md
```

Rules for `contrasty-core`:

- Raw RGBA buffers in; findings, reports and buffers out
- No filesystem, no `std::process`, no threads, no `Instant`/`SystemTime`
- No `image` crate (PNG decode/encode happens in the CLI or browser)
- `serde` derives are allowed on report structs (WASM-safe); `serde_json` lives in the CLI
- All colour maths in f64
- Keep the contrast calculation in one place so another model (APCA) can be added later
- Must build with `cargo build -p contrasty-core --target wasm32-unknown-unknown`

---

## Done so far

**Slice 0:** workspace, CI (fmt, clippy -D warnings, tests, wasm build of core), colour maths, `Frame<'a>` (the timestamp went with the video code).

**Slice 1:** `contrasty contrast --bg photo.png --text overlay.png`. Text layer is text only. Solid-opacity method (see DECISIONS.md) so anti-aliased edges don't cause false failures. Pass/fail by `--max-failing-pct`; exit 0/1/2.

**Slice 2:** `--heatmap out.png`, `--threshold`, `--large-text`. Heatmap rendering is a pure function in core.

**Test hardening:** generated-fixture CLI tests with hardcoded WCAG expectations, property tests, `cargo mutants` with zero missed mutants in core.

**Slice 3:** severity bands (pass/fail/severe relative to the active threshold), region findings (grid-bucket grouping, `--region-gap`, `--max-regions`), graded heatmap (fail and severe tints), and `--format json` with a versioned report. Core stays WASM-safe; `serde` derives live in core and `serde_json` in the CLI.

**Slice 4:** flattened-image mode. `contrasty contrast --image banner.png --area "x,y,w,h,#ffffff" [--area ...]` finds text pixels by colour tolerance, excludes blended edges within `--edge-radius`, and measures only the remaining background pixels against the supplied solid text colour. Same bands, regions, heatmap and JSON as the text-layer mode, with a new `"mode"` field; flat reports carry a per-area array. Overlapping areas are rejected. Solid opaque text only; alpha is ignored. JPEG input is supported (treated as opaque RGB); heatmap output stays PNG.

**Slice 4c:** flat-mode reliability. The default text tolerance is 12, chosen from a JPEG tolerance sweep recorded in `docs/DECISIONS.md`. Each area reports its text share and a reliability signal (`ok` or `low`); a low-reliability area whose measured result would pass is `unverified` instead of `pass`, and the check exits 1 with a warning. The JSON report gains `text_share`, `reliability` and `status` per area plus a top-level `status` and `warnings`; the schema version stays 1. The visual page shows the sweep table and reliability/status badges.

**Slice 5a:** WASM bindings and a minimal browser page. The `FlatResult` to `FlatReport` builder moved into `contrasty-core` so the CLI and WASM share one schema. `contrasty-wasm` exposes `analyse_flat` to JavaScript. `web/` is plain HTML and ES modules: load a PNG or JPEG, enter one area box and a text colour, press Run, and see the status badge, key numbers, warnings, the box on the image and the heatmap. `cargo web` builds and serves the page; `cargo web-test` runs a Playwright parity test against the CLI. PNG parity is exact; JPEG decoders differ, so exact parity is only guaranteed for PNG.

**Slice 5a.1:** WASM API tidy before 5b. `analyse_flat` returns one `FlatOutput` with the report JSON, the heatmap bytes, width and height, so the analysis runs once. Hex colour parsing (`Rgb8::from_hex`) and `FlatConfig::validate` live in core and are shared by the CLI and WASM. A GitHub Actions job runs the browser parity test and uploads the screenshots. `cargo web` builds the WASM in release mode by default; `cargo web --dev` opts into a debug build.

**Slice 5b.1:** interactive areas in the browser. Draw a box on the image, add several areas, select, move, resize with eight handles or the keyboard, and delete. Each area has its own text colour and shows its own status, median and worst ratio, failing percentage, text share, reliability and warnings. Overall status is announced through a `role="status"` element. A debounced live re-run keeps results current; invalid requests keep the last good result visible and put the message in a `role="alert"` element. The heatmap is an overlay with an opacity slider and a show/hide toggle, and area outlines use solid/dashed/dotted lines as well as colour for status. The geometry model lives in `web/state.js` and is unit-tested with `node --test`; Playwright covers mouse and keyboard interaction, multi-area results, deletion, overlap errors, number-input sync and axe accessibility checks.

**Slice 5b.1 accessibility addendum:** the web UI targets WCAG 2.2 AA in light, dark and forced-colors themes. Dragging has non-drag alternatives (Add area, number inputs, keyboard resizing); resize handles and controls are at least 24x24 CSS px; box outlines, handles and focus rings are two-tone; the canvas role and label state the image size, area count and overall result; each area renders a failing-regions table as the text alternative to the heatmap; results use `role="status"` and errors `role="alert"` with actionable messages; reflow is checked at 320 px and 200% zoom. axe runs the WCAG 2.2 AA tag set with zero violations and no disabled rules, plus keyboard-only, target-size, focus-indicator, overflow and dogfood contrast tests. The checklist and the **pending manual audit** are in `docs/ACCESSIBILITY.md`; no conformance is claimed.

**Slice 5b.2:** dominant-colour palette and swatches. `contrasty_core::palette::dominant_colours` quantises pixels to 4 bits per channel (4096 buckets), picks each bucket's most common exact colour, merges Chebyshev-neighbour buckets into the heavier one and returns up to `max_colours` colours with shares of at least 0.1 percent, sorted deterministically. It also reports `top_share` and a `flat_graphic` flag based on the top 16 merged colours covering at least 70 percent of the image; the threshold comes from a fixture table in `docs/DECISIONS.md`. The WASM wrapper exports `dominant_colours` as JSON. The page computes the palette once when an image loads from the stored RGBA buffer and shows a "Colours in this image" group of swatch buttons, each with a chip, the hex value and the share. Clicking a swatch sets the selected area's colour, re-runs the analysis and announces the change; swatches are disabled until an area is selected, and a photographic note appears when `flat_graphic` is false. Eyedropper and zoom moved to the optional-later list.

**Slice 5c.2-0:** areas JSON. The page saves the current areas and analysis settings as a small, versioned JSON file (`schema_version: 1`, image name and size, integer boxes with `#rrggbb` colours, and the settings) and loads it back. The file never contains image pixels and never leaves the device. Loading validates the JSON, the schema version, the image size, every box's bounds and every colour (through the core parser exported as WASM `parse_colour`), shows a clear `role="alert"` message and changes nothing on a rejection, and asks for one confirmation in a native `<dialog>` before replacing the areas. Saving announces "Saved N areas" and a confirmed load announces "Loaded N areas" through the existing polite live region. The pure build/parse helpers live in `web/areas-file.js` with `node --test` unit tests; Playwright covers the round trip, the rejections and the dialog. This is the labelling format for the 5c.2-1 corpus.

**Slice 5c.2-3b:** use the colour estimate in the interface. After the model returns its boxes, the page calls the WASM `estimate_text_colour` for each box. A High estimate pre-fills the area's colour and marks it as estimated and editable; Low and None leave the colour not set and unverified. The suggestion shows the hex as text and the permanent note gains a sentence about wrong estimates. The area shows a visible text marker and its result says the colour was estimated; editing or clearing the colour removes the marker. The marker is saved as the optional additive `colour_estimated` field, and older files load as user-set. The page passes the full frame, not a crop: the equivalence test found the crop changes the runner-up and one confidence because the estimator's component-height cap is relative to the frame height. Web only; core unchanged.

---

## Slice 3: Severity bands, regions, graded heatmap, JSON

Answers "where and how badly".

- **Severity bands**, relative to the active threshold: pass (ratio >= threshold), fail (threshold x 2/3 <= ratio < threshold), severe (ratio < threshold x 2/3). At the default 4.5 that is 3.0 and 4.5; for large text, 2.0 and 3.0.
- **Region findings:** group failing text pixels into regions (grid-bucket grouping with `--region-gap`, default 12 px). Each region reports bounding box, failing pixel count, worst ratio, median ratio and severity. Sorted worst first. Text output shows the top N (`--max-regions`, default 10).
- **Graded heatmap:** two failure tints (fail, severe) on the composited frame; passing pixels unchanged.
- **JSON output:** `--format json` prints a versioned, structured report to stdout (includes `"model": "wcag2"`).
- Pass/fail rule and exit codes unchanged.

**Done when:** you can look at the heatmap and the region list for a real banner and say "the subtitle fails badly in the bottom-left, the headline is fine".

## Slice 4: Flattened-image mode

Most people only have the flattened image, not a separate text layer.

- `contrasty contrast --image banner.png --area "x,y,w,h,#ffffff" [--area ...]` measures the text colour against the background pixels in each area
- Text pixels are found within `--text-tolerance`; blended edges within `--edge-radius` are excluded; only background pixels are measured
- Same bands, regions, heatmap and JSON as Slice 3, with `"mode": "flat"` and a per-area report
- Several areas allowed; areas must not overlap
- Solid opaque text only; alpha is ignored. Automatic text detection (OCR) stays a later experiment
- Known limitation: text/background separation is colour-based, so a background close to the text colour is misclassified as text and never measured. The verdict can still be correct while the measured numbers understate the problem. A fix is planned as Slice 4c, before merging

## Slice 5: WASM crate and browser UI

Split into three slices so the pipeline is proven before UI work.

### Slice 5a: pipeline and parity (done)

- `contrasty-wasm` exposes `analyse_flat(rgba, width, height, request_json)` returning one `FlatOutput` with the report JSON and heatmap bytes
- The `FlatResult` to `FlatReport` builder lives in core and is shared by the CLI and WASM
- `web/` is plain HTML and ES modules: file picker, text colour, one area box, Run, status badge, key numbers, warnings, box overlay and heatmap
- `cargo web` builds and serves; `cargo web-test` runs the Playwright parity test
- PNG parity with the CLI is exact; JPEG decoders differ, so exact parity is only guaranteed for PNG

### Slice 5b: interactive box drawing and multi-area UI

#### Slice 5b.1 (done)

- Draw the area box directly on the image and support several areas
- Select, move, resize and delete; pointer events and keyboard/non-pointer controls
- Per-area results, live debounced updates, heatmap overlay and status outlines
- Keep the same core API and report schema

#### Slice 5b.2 (done)

- Dominant-colour palette in core: 4-bit buckets, neighbour merging, deterministic ordering, a 0.1 percent cut-off and a flat-graphic check
- "Colours in this image" swatches: chip, hex and share; click to set the selected area's colour; disabled until an area is selected; photographic note
- Eyedropper and zoom are optional later work (see below)

### Slice 5c: automatic text detection and styling

#### Slice 5c.1: flat-graphic text proposals (done)

- `contrasty_core::detect::propose_text_areas` proposes likely text lines on flat graphics from the dominant-colour palette: candidate colours, 8-connected components, line grouping, fill-ratio and component-count checks, padding, non-overlap resolution and a deterministic order
- Suggestions are never silent results: nothing is measured or added until the user accepts. "No text found" is never a pass. The palette's 4-bit merge blind spot (for example white on `#F0F0F0`) is documented and tested
- WASM `propose_areas(rgba, width, height, options_json)` returns the proposals as JSON
- The page has a "Find text automatically" button, a Suggestions list with Add as area, Dismiss, Add all and Dismiss all, a polite live region, focus management and a distinct dotted `S` outline on the canvas; axe states cover High and Low confidence, no suggestions and the photographic warning
- Release WASM detection on a 1080x1920 flat graphic takes about 18 ms, so it stays on the main thread

#### Slice 5c.2: photos with a detector (done, except 5c.2-2d)

These notes are the original plan. Later decisions changed parts of it; for example, there is now one "Find text" button and found lines become areas at once. See `docs/DECISIONS.md`.

Photos are out of scope for 5c.1. The work is split so the detector is chosen on evidence before any model ships.

- **5c.2-0: areas JSON (done).** Save and load the area boxes, colours and settings as a small, versioned JSON file. This is the labelling format for the test corpus; it contains no image data and makes no network request. See `docs/DECISIONS.md`.
- **5c.2-1: detector evaluation spike (done).** Build a labelled corpus of real images using the 5c.2-0 format. Compare a classical baseline, `ocrs` and a small PaddleOCR detector on the same corpus. Record each candidate's licence, download size and speed (cold and warm, per image and per megapixel), and the detection quality (recall and precision against the labels). Prefer a classical method when it is close enough. No model is integrated in this step.
- **5c.2-2: integrate the chosen detector as an opt-in local model (done).** The model runs locally in the browser, is opt-in, downloads once with a visible size, is cached, is clearable, and has weights licensed for free commercial use. Record the licence and source in `docs/DECISIONS.md` before use. Keep the detection limits from `AGENTS.md`: cap the image side length, run heavy work in a Web Worker, support cancel, never block the page, and show download progress. Suggestions remain suggestions: nothing is measured or added until the user accepts.
- **5c.2-2c: find text on photos (done).** "Find text automatically" runs the classical detector first; on a photo it offers or runs the local model, lists its boxes in the existing Suggestions list with a permanent note and no confidence number, and marks an area added from a model suggestion as "text colour not set" and unverified until the user sets a colour. A second button, "Find text with the text detection model", always runs the model, so a real photo the classical check calls a flat graphic can still reach it; classical suggestions carry a short note pointing to that button. Cancel, the specific errors, the automatic run after a download, the explicit button, and the areas JSON round-trip are covered by tests. See `docs/DECISIONS.md` and the corpus classification table in `docs/DETECTOR-EVAL.md`.
- **5c.2-3: colour estimation on photos (3a, 3b and 3d done).** 3a added the estimator in core and the WASM export; 3b uses it in the interface: a High estimate pre-fills the area's colour and is marked as estimated and editable, while Low and None leave the colour not set. The page passes the full frame because the crop is not equivalent (the component-height cap is frame-relative). 3d makes hand-drawn and Add area boxes start with no colour and estimate it automatically after the box settles, with an explicit "Estimate text colour" button per area; a user-entered colour is never overwritten by the automatic run. See `docs/DECISIONS.md`.
- **5c.2-4: outline and shadow policy (done).** The user marks text with an outline, shadow or glow, and its result was then never a pass or a fail; since 2026-12-25 it can pass when the effect is not needed. See "Outlined text" in `docs/DECISIONS.md`.

Keep accessibility: real DOM, labels, keyboard navigation, zoom.

## Slice 6: Web polish and hosting

- README with screenshots and documented limitations (sRGB only)
- Hosting: the site builds for Netlify (done; see "Publishing on Netlify" in `docs/DECISIONS.md`). After the first deploy, check that the server compresses `.wasm`, `.mjs` and `.onnx`
- Choose the final web address
- A cache update path for the model, so a new model version replaces the stored one
- Favicon: an inline SVG is in place. Decide on the final design, and add icon files if the PWA needs them
- Optional: a PWA, so the page opens offline
- Complete the manual accessibility audit described in `docs/ACCESSIBILITY.md` (keyboard-only, NVDA/Orca, 200% zoom, 320 px reflow, forced colors, reduced motion) before making any conformance statement

## Slice 7: APCA toggle

Only after WCAG is verified on real images and the GUI exists.

- A `ContrastModel` selection (WCAG 2.x or APCA) in core, UI and CLI
- APCA lightness contrast (Lc) is polarity-aware (text lighter or darker than background) and its requirements depend on font size and weight, so the tool needs size/weight inputs for APCA mode
- APCA thresholds and severity bands are defined separately from the WCAG ones
- Check the APCA licence terms before shipping; keep it in its own module with attribution
- Reference values come from the published APCA test cases, not from our own code

## Public launch and search (later)

**Blocked until Adam has a domain.** Nothing here is started. "Ready to publish" above still applies.

Decisions for Adam, not made here:

- Domain, and a name check for "Contrasty" (existing products, trademark)
- Project licence
- Whether Search Console is acceptable given "no analytics" (it reads Google's own data and adds no code to the page)
- Hosting (Netlify today)

Checklist:

1. **Crawlable content.** The app is one interactive page, so add static pages with real text. Semantic headings, one `h1` per page, real links.
   - [ ] What it does, and how it works
   - [ ] Privacy, stated honestly: no analytics, images never leave the device, what the model download is
   - [ ] A short guide on WCAG contrast for text over images, thumbnails and banners
   - [ ] FAQ
2. **Page basics**
   - [ ] On every page: unique title and meta description, canonical URL, language, favicon
   - [ ] For the site: web manifest (the 404 page is done, 2026-12-30)
3. **Sharing**
   - [ ] Open Graph and Twitter card tags, with a made-up sample image (never a user's picture; stock is labelled stock)
4. **Structured data**
   - [ ] `WebApplication` JSON-LD that describes the app truthfully: free, works in the browser, no sign-up
5. **Crawling**
   - [ ] `sitemap.xml` and its line in `robots.txt` (`robots.txt` and the security headers are done, 2026-12-30), HTTPS, and a redirect between www and non-www
   - [ ] Search Console (if Adam accepts it) and Bing Webmaster ownership by DNS record
6. **Performance (Core Web Vitals)**
   - [ ] The 16.7 MB model download (runtime and model) stays out of the first load, and the page works before it is downloaded
   - [ ] Check `.wasm` compression once deployed, font size, and that the layout does not shift
7. **Accessibility** stays the first quality signal: the NVDA and Orca audit is done before launch.
8. **Constraints that stay:** no analytics, no third-party scripts or fonts, no tracking, no accounts. Nothing added for SEO may break these.
9. **After launch**
   - [ ] Submit the sitemap, check indexing, fix what Search Console reports

## Optional later

Not scheduled. Revisit after Slice 5c.

- Eyedropper for picking a text colour from the image
- Zoom controls for precise placement
- Leaner image pipeline (fewer full-size copies, decode in the worker) to raise the 64 MP cap
- Frontend design, performance and size of the model download: Adam wants to improve all three

---

## Testing approach

- Colour maths: published WCAG reference values (black on white = 21:1, `#777` about 4.48, `#767676` about 4.54, `#949494` about 3.03, `#999` about 2.85), never values the code computed itself
- Fixtures generated in code (anti-aliased glyph, translucent layer, grayscale and RGB inputs)
- CLI integration tests for exit codes 0, 1, 2; error cases leave no output files and leave inputs untouched
- Property tests: ratio always in [1, 21]; swapping foreground and background gives the same ratio; results stable across `--alpha-cutoff` on anti-aliased input
- Palette property tests: shares in [0, 1], shares sum to at most 1, pixel counts sum to at most width x height, output length at most `max_colours`, and the order is non-increasing
- Mutation testing: the "Mutation tests" workflow on GitHub tests the core lines a pull request changes (advisory), and the whole workspace every week, where surviving mutants are reviewed
- Real-world golden fixture checked by hand against WebAIM

## Risks to keep in mind

- `Instant`, `SystemTime` and thread spawning compile for wasm but panic at runtime; clippy.toml guards against them
- Newer clippy versions add lints; the toolchain is pinned and upgraded deliberately
- The text-layer input is unrealistic for most users, which is why Slice 4 matters
- Never weaken lints, tests or CI config to make a check pass
