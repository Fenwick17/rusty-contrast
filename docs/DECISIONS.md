# Decisions

Settled design decisions for Contrasty. Read this before starting a slice. If a decision needs to change, ask first and then update this file.

## Scope and priorities

- Core use case: text over images. Show whether contrast passes, and where and how badly it fails
- Order: WCAG checks on images in the web app first, then APCA as a toggle
- **Images only (2026-12-14).** Video, animated text and flash detection are out of scope. The earlier "Phase 2" plan for them was dropped: it relied on running `ffmpeg` from the CLI, which a web page cannot do
- WCAG 2.x contrast comes first and must be solid before APCA is added
- Cargo workspace: `contrasty-core` (pure library), `contrasty-cli` (development and test tool), `contrasty-wasm` (WASM wrapper) and `contrasty-xtask` (workspace automation); `web/` is the browser UI
- Colour space: sRGB only. HDR and wide-gamut are out of scope

## Name and web address (2026-12-14)

- **The app is called Contrasty.** It was called Frame Check.
- **`framecheck-*` is now `contrasty-*`.** The crates, the binary (`contrasty`) and the WASM files (`contrasty_wasm`) were renamed too. Older decisions below keep the old names, because they record past work.
- **The GitHub repository is still `rusty-contrast`.**
- **The crates have `publish = false`**, so none can be released to crates.io by accident.
- **The model cache name `framecheck-detector-v1` is kept on purpose.** Renaming it would make everyone download the 16.7 MB again and leave the old copy on their device.
- **Web address:** `contrasty.io` and `contrasty.co.uk` are registered or available. One of them will be the main address; which one is not decided yet.
- **Choose the main address before sharing the site.** Browsers keep storage per address, so changing it later forces everyone to download the model again, and the page cannot move the stored copy.

## Web app only (2026-12-14)

- **The product is the web app.** No desktop or native build is planned, with Tauri or anything else.
- **Images stay on the device**, in the browser. Nothing about the privacy rules below changes.
- **The CLI stays as a development and test tool.** The parity, truth and fixture tests use it. It is not packaged or published for users.
- **`contrasty-core` stays pure and WASM-safe**, because the browser runs it.
- **Optional later:** a PWA, so the page opens offline.
- `docs/WEB-ONLY-AUDIT.md` records what was removed, rewritten and kept.

## Product constraints

These are standing product constraints. They apply to every slice, not only the one that introduces them. A slice that cannot meet them must stop and ask before proceeding.

- **No paid, metered or hosted services.** No LLM or AI API calls, no server-side processing, no accounts, no API keys and no analytics. The tool must stay free to use and free to run: a user must be able to build and run it without paying anyone or handing over data. Hosted inference, telemetry and account systems would each turn a free local tool into a metered or surveilled one, and would make the project's cost and privacy depend on a third party.
- **User images never leave the device.** No network request may carry image data or anything derived from it (pixels, crops, embeddings, hashes, filenames or reports). The value of the tool is that it can be pointed at unreleased designs, private screenshots and client work without that material being uploaded. This also keeps the tool usable offline and removes a whole class of data-handling obligations.
- **Any machine-learning model must run locally.** A model may run in the browser (WASM/WebGPU), never on a server. It must be opt-in: nothing downloads or runs until the user asks. It must be a one-time cached download with a visible size, and it must be clearable so the user can reclaim the space. Its weights must be licensed for free commercial use. Record each model's licence and source in this file before it is used. Prefer classical (non-ML) methods whenever they are good enough, and compare any model against a classical baseline before adopting it, so a model has to earn its download, licence and maintenance cost.
- **Resource limits for any detection.** Cap the image side length before processing so a huge upload cannot exhaust memory or freeze the tab. Run heavy work in a Web Worker so the page stays responsive. Support cancel so a long run can be stopped. Never block the page, and show progress for downloads. These keep the tool usable on ordinary hardware and slow connections.
- **Honest UI wording.** The interface must say plainly what is downloaded and what runs on the user's device. A user should never have to guess whether an image was uploaded or a model was fetched. This follows from the privacy and opt-in constraints: the promises are only real if the UI states them.
- **Permissive dependencies only.** New dependencies must use MIT, Apache-2.0 or BSD licences. List any new dependency's licence in this file. Copyleft or unclear licences would restrict how the tool can be redistributed and used commercially, which conflicts with keeping it free to use and free to run. One exception, for fonts only: the SIL Open Font License 1.1 (see "Font and type scale").

## Toolchain and CI

- Toolchain is pinned in `rust-toolchain.toml` (currently 1.100.1, with rustfmt, clippy and the wasm32-unknown-unknown target); CI reads the same file, with no floating `stable`
- Upgrades are a deliberate, separate commit that also fixes any new lints
- Use `as_chunks::<4>()` for RGBA pixel iteration with an explicit empty-remainder assertion (clippy `chunks_exact_to_as_chunks`)
- Never use `#[allow]` or change lint config to make a check pass; ask first

## contrasty-core boundary

- Raw RGBA buffers in; findings, reports and buffers out
- No filesystem, no `std::process`, no threads, no `Instant`/`SystemTime`
- No `image` crate; PNG/JPEG decoding and PNG encoding live in the CLI and the browser
- `std::time::Duration` is fine; `Instant` and `SystemTime` are not
- `serde` derives on report structs are allowed in core (WASM-safe); `serde_json` is CLI-only
- Enforced with `clippy.toml` (disallowed types and methods), denied in core and allowed in the CLI
- CI builds core for `wasm32-unknown-unknown`
- Region grouping, severity bands, heatmap rendering and report structures live in core so the browser can reuse them
- The flat report builder (`report::build_flat_report`) lives in core and is the only builder; the CLI and WASM both call it so the JSON schema cannot drift
- Parallelism (rayon, threads) lives in the CLI driver only
- The contrast calculation lives in one place, so another contrast model can be added later without touching callers

## Types

- `Frame<'a>` borrows `&'a [u8]` RGBA, validated with checked arithmetic. It is one still image
- All colour maths in f64; compare unrounded values, display to 2 decimal places
- Use concrete analyser types; add `dyn` only if a heterogeneous collection is genuinely needed

## Contrast method (separate text layer)

- The text layer contains text only (no panels or boxes behind the text)
- Solid opacity of the layer = 95th percentile of alpha among pixels with alpha > 0 (fully opaque text gives 1.0; a layer exported at 80% opacity gives 0.8)
- A pixel is a text pixel if alpha >= `alpha_cutoff` x solid opacity (default cutoff 0.5, `--alpha-cutoff`)
- Every text pixel is composited at the solid opacity (not its own edge alpha), then compared against the background pixel underneath it
- Reason: compositing at edge alpha made anti-aliased glyph edges score low ratios and caused false failures, with results that depended on the cutoff
- The "background underneath" is a proxy for the surrounding background the viewer compares against
- Reported stats: worst ratio, 5th-percentile ratio, median, % failing, text pixel count, solid opacity
- Percentile and median use `total_cmp` (or `select_nth_unstable_by`); luminance maths cannot produce NaN, asserted in a test
- Loading: grayscale and RGB PNG inputs are converted correctly in the CLI; JPEG inputs are decoded as opaque RGB (no alpha channel)

## Pass/fail and exit codes

- Threshold: 4.5 by default, 3.0 with `--large-text`, or `--threshold <ratio>` (1.0 to 21.0, conflicts with `--large-text`)
- A ratio exactly at the threshold passes
- Fail (exit 1) if the % of text pixels below the threshold is strictly greater than `--max-failing-pct` (default 5)
- The 5th-percentile ratio is reported as information; it does not decide pass/fail separately
- Exit codes: 0 pass, 1 findings, 2 usage or IO error
- A check that examines nothing must not pass: zero text pixels is exit 2 with a clear message
- Dimension mismatch between background and text layer is exit 2 with both sizes in the message; no offset support yet
- Output: human-readable summary to stdout, errors to stderr

## Heatmap

- Pure function in core: composited frame plus failure data in, RGBA buffer out
- Passing pixels stay byte-identical to the composited frame
- CLI encodes to PNG only; the format comes from the file extension, other extensions are exit 2
- Refuse to write if the output path is the same file as an input
- Written on both pass and fail; never written on an exit 2 error, and no partial file is left behind
- Slice 3 replaces the single red tint with graded tints (fail and severe)
- Fail tint: blend toward pure red `(255, 0, 0)` at `HEATMAP_STRENGTH = 0.65`; this is the Slice 2 tint, kept byte-identical
- Severe tint: blend toward pure red `(255, 0, 0)` at `SEVERE_HEATMAP_STRENGTH = 0.9`, deliberately stronger so severe pixels read as a deeper red
- Both strengths are named constants in `heatmap.rs`; the fail tint must not change without updating the Slice 2 pixel tests

## Severity bands, regions and JSON (Slice 3)

- Bands are relative to the active threshold: pass (ratio >= threshold), fail (threshold x 2/3 <= ratio < threshold), severe (ratio < threshold x 2/3)
- Band-map bytes are stable: `0` non-text, `1` pass, `2` fail, `3` severe; a zero-filled map is a valid no-text map
- The band map replaces the Slice 2 failure mask; per-pixel f64 ratios are not retained (memory), only the band map and the failing-pixel list `(x, y, ratio)`
- Region findings: failing text pixels grouped with a grid-bucket method (cell size = `--region-gap`, default 12 px, 8-neighbour connection of non-empty cells); the bounding box comes from the actual pixels
- Each region reports bounding box, failing pixel count, worst ratio, median ratio and severity; sorted worst first (ties break on bounding box, then pixel count)
- Core returns all regions; `--max-regions` (default 10) is a CLI truncation only, not a core setting
- JSON output (`--format json`) is versioned (`schema_version: 1`) and includes the contrast model (`"model": "wcag2"`) and the mode (`"mode": "text-layer"`)
- JSON shape: `schema_version`, `model`, `mode`, `settings` (threshold, alpha_cutoff, max_failing_pct, region_gap, max_regions), `result` (failed, worst_ratio, p05_ratio, median_ratio, failing_pct, text_pixel_count, width, height), `solid_opacity`, `bands` (pass/fail/severe with pixels and percent), `regions` (truncated to `--max-regions`), `regions_total`, `regions_omitted`
- In JSON mode stdout contains only the JSON object; human-readable text goes to stderr or is omitted
- Pass/fail rule and exit codes are unchanged by bands and regions

## Flattened-image mode (Slice 4)

- Use this mode when only the finished image exists. The user supplies one or more areas and the solid colour of the text inside each: `framecheck contrast --image banner.png --area "x,y,w,h,#ffffff" [--area ...]`
- `--area` is repeatable. `x,y,w,h` are pixels; the colour is 3 or 6 hex digits with or without a leading `#`. Width and height must be positive, the area must lie fully inside the image, and the hex must be valid, otherwise exit 2
- `--image` conflicts with `--bg` and `--text` (exit 2). `--area` requires `--image`; `--image` requires at least one `--area`
- Text pixels are pixels within `--text-tolerance` (per-channel maximum, 0-255, default 32) of the area's text colour
- Edge pixels are non-text pixels within `--edge-radius` (Chebyshev distance, default 2) of a text pixel. They are blended glyph edges and are excluded from measurement, so a soft outline does not cause false failures. With radius 0 the soft edge is measured and reports false failures
- Only background pixels are measured: everything in the area that is neither text nor edge. Each is scored with the same WCAG contrast function as the text-layer mode, against the user-supplied text colour. There is no compositing and no alpha handling
- Solid opaque text only: the image is treated as opaque RGB and its alpha channel is ignored (no compositing onto white). Text that changes colour is measured since 2026-12-12, see "Gradient text" below. Outlines, shadows and glows are never confirmed, see "Outlined text"
- Bands are the same, relative to the active threshold. The band map covers the whole frame; pixels outside an area, text pixels and excluded edges are band 0 (not measured)
- Failing regions are groups of failing **background** pixels (the background fights the text), grouped with the same grid-bucket method and `--region-gap`. The word "area" is reserved for the user-supplied input boxes
- Areas must not overlap; overlapping areas are exit 2 because the band map would be ambiguous
- Per area, fail if the percentage of measured background pixels below the threshold is strictly greater than `--max-failing-pct`. Overall, exit 1 if any area fails, 0 if all pass
- Exit 2, never a silent pass: no pixel in an area matches the text colour (the message suggests checking the colour or raising `--text-tolerance`), no background pixels remain after exclusions, an area is out of bounds or zero-sized, bad colour syntax, overlapping areas, or conflicting flags
- Heatmap: the original image with the fail and severe tints on failing background pixels; the same safety rules apply (PNG only, never overwrite an input, no partial file on error). Text output states that tinted pixels are background pixels that fight the text colour
- JSON is additive: every report gains `"mode"` (`"text-layer"` or `"flat"`), so the text-layer shape is unchanged apart from that field. In flat mode the report has `schema_version`, `model`, `mode`, `settings` (threshold, max_failing_pct, region_gap, max_regions, text_tolerance, edge_radius), `width`, `height`, `failed`, and an `areas` array. Each area has its box, `colour`, text and background pixel counts, worst/p05/median ratio, failing percentage, result, bands, and regions (truncated to `--max-regions`) with `regions_total` and `regions_omitted`
- In JSON mode stdout contains only the JSON object
- JPEG input is supported in the CLI and treated as opaque RGB; heatmap output stays PNG only
- Known limitation (addressed by Slice 4c): text/background separation is colour-based, so a background close to the text colour is misclassified as text and never measured. The verdict can still be correct while the measured numbers understate the problem
- Automatic text detection (OCR) is out of scope for now

## Flat-mode reliability and tolerance (Slice 4c)

- The default per-channel text tolerance is **12**, down from 32. `--text-tolerance` (alias `--tolerance`) still overrides it
- Evidence: generated JPEG fixtures with flat text on flat backgrounds at qualities 75, 85 and 95. Well-separated pairs are white on black, black on white and white on #1E3A5F; close pairs are white on #B0B7C7, white on #D0D0D0 and black on #404040. The text rectangle is (40, 50) 160x60 in a 240x160 image, so the true text set is 9600 pixels and the true background set is 28800 pixels. For each tolerance the table records the worst well-separated fixture's share of true text pixels recovered as text and share of true background pixels beyond the edge radius measured as background

| Tolerance | Text recovered | Background measured | Both >= 98% |
| --- | --- | --- | --- |
| 2 | 86.67% | 100.00% | no |
| 4 | 93.33% | 100.00% | no |
| 6 | 96.67% | 100.00% | no |
| 8 | 96.67% | 100.00% | no |
| 10 | 96.67% | 100.00% | no |
| 12 | 100.00% | 100.00% | yes |
| 16 | 100.00% | 100.00% | yes |
| 32 | 100.00% | 100.00% | yes |

- The limiting fixture below 12 is white on #1E3A5F at quality 85: 86.67% at tolerance 2, 93.33% at 4, 96.67% at 6-10 and 100% at 12. The full per-fixture table is on the `cargo visual` page
- The real image `tests/fixtures/real/colour-contrast-test.jpg` is also in the sweep. Its true text set is approximated by white-ish pixels (all channels >= 200) and its true background by the known flat colour within 8, so the text-recovery figures are a lower bound. At tolerance 12 the six half-line areas recover 97.61%, 95.00%, 98.08%, 94.65%, 98.33% and 95.75% of the approximate text set, and 100% of the background in every area
- The real-image regression cases now exist in two forms. The default-tolerance cases are the primary ones: they do not pin `--text-tolerance`, so they assert the behaviour users actually get at the default 12. The pinned `--text-tolerance 32` cases test the old wide-tolerance behaviour and keep their hand-derived ranges unchanged; at the new default 12 the `colour_right` text count is 7975, just below the pinned case's 8000 minimum. In both forms the `text_pixels` and `background_pixels` ranges are empirical regression bounds (measured ±5%), not independent arithmetic, while the median ratios (11.50 and 2.01) and the pass/fail results are independently derived

### Reliability signals

- `text_share` per area = text pixels / box pixels, as a fraction
- `--max-text-share` (default 0.40) is the share above which the separation is unreliable
- `reliability` per area is `ok` or `low`. It is `low` when `text_share > max-text-share`, or when the dominant measured background colour is within `NEAR_TEXT_TOLERANCE` (32) of the text colour. The proximity reference is deliberately independent of `--text-tolerance`: a background pixel within the active tolerance is classified as text and never measured, so the reliability check needs a wider reference to catch backgrounds that are close enough to be confused with the text
- `status` per area is `pass`, `fail` or `unverified`. `unverified` means reliability is low and the measured result would otherwise pass. A failing area stays `fail` regardless of reliability
- Overall status: `fail` if any area fails; else `unverified` if any area is unverified; else `pass`
- Exit codes: 0 pass, 1 fail. Unverified also exits 1 and prints a clear message saying the result could not be verified and why
- The CLI prints one warning line per low-reliability area, naming the area and the reason, and never prints PASS for an unverified area

### JSON report (schema_version stays 1, additive only)

- Per area: `text_share` (fraction), `reliability` (`ok` or `low`) and `status` (`pass`, `fail` or `unverified`)
- Top level: `status` and `warnings` (an array of strings, one per low-reliability area)
- `settings` also carries `max_text_share` (added 2026-12-18, additive), so the page can name the limit
- Existing fields keep their names and meanings. `failed` still means an area's measured result failed; an unverified area has `failed: false` and `status: "unverified"`

## WASM and browser (Slice 5a)

- The `FlatResult` to `FlatReport` conversion lives in `framecheck_core::report::build_flat_report` and is the only report builder. The CLI and the WASM wrapper both call it, so the JSON schema cannot drift.
- `FlatConfig` stays `#[non_exhaustive]`. The WASM crate starts from `FlatConfig::default()` and assigns fields on a mutable value; no new constructor was added to core.
- `framecheck-wasm` is a thin wrapper: request parsing, buffer validation, and calls into core. No analysis logic lives there.
- `wasm-bindgen` is pinned to `=0.2.130`; `serde` and `serde_json` are pinned to `=1.0.229` and `=1.0.154`. New dependencies use exact versions.
- Public WASM API: `analyse_flat(rgba, width, height, request_json) -> Result<FlatOutput, JsError>`. `FlatOutput` exposes `report_json` (the same JSON the CLI prints), `take_heatmap_rgba()` (the RGBA heatmap bytes, moved out once to avoid a copy), `width` and `height`. Analysis runs once per call. The earlier two-function API (`analyse_flat` plus `render_flat_heatmap`) is superseded because it ran the analysis twice.
- Hex colour parsing lives in `framecheck_core::Rgb8::from_hex` and returns `HexColourError`. The CLI and WASM both call it; accepted forms are 3 or 6 hex digits with an optional leading `#`, matching the CLI's existing `--area` parser.
- `FlatConfig::validate` in core checks `threshold` in `1..=21`, `max_failing_pct` in `0..=100`, `max_text_share` in `0..=1` and `region_gap >= 1`. The CLI and WASM both call it. Its messages keep the CLI flag names, so the CLI's existing error text and exit code 2 are unchanged.
- Request JSON uses the CLI option names and defaults: `areas`, `text_tolerance`, `edge_radius`, `threshold`, `max_failing_pct`, `max_text_share`, `region_gap`, `max_regions`. Only `areas` is required. Unknown fields are rejected.
- Errors from request parsing, buffer validation and core analysis are returned as `JsError` with the core message; the page shows them in a `role="alert"` element. No panics.
- Status handling matches the CLI: the report carries `status` (`pass`/`fail`/`unverified`) and `warnings`; the page shows them as-is. The CLI's exit-code rule (Fail or Unverified is "failed") is unchanged.
- The page is plain HTML and ES modules; no framework and no bundler. `wasm-pack --target web` writes `web/pkg/` (gitignored). A small Node static server (`web/serve.mjs`) serves the page; `framecheck-xtask` orchestrates the build and the server.
- `cargo web` builds the WASM in release mode by default; `cargo web --dev` opts into a debug build. Debug WASM compiles faster but the analysis is far slower on full-size images, because the per-pixel work dominates and the optimiser is off, so release is the default for serving. `cargo web-test` keeps its debug default and still accepts `--release`, so existing scripts are unchanged.
- The page decodes with `createImageBitmap` and `getImageData`, using `{ colorSpaceConversion: 'none' }` where supported. PNG parity with the CLI is exact. JPEG decoders differ between the browser and the Rust `image` crate, so exact parity is only guaranteed for PNG.
- Slice 5a supports one area box. Slice 5b.1 adds interactive multi-area editing; automatic detection and styling are Slice 5c.
- The browser test writes screenshots to `target/web-test/` (gitignored via `target/`).

## Interactive areas (Slice 5b.1)

- The area model and geometry are pure functions in `web/state.js`; they do not touch the DOM and run unchanged under `node --test`. Coordinates are integers in image pixels. Every mutation clamps to the image and keeps a minimum size of 1x1: `clampArea`, `rectFromPoints`, `moveArea` and `resizeArea` (eight named handles).
- The interactive canvas backing store is the image size in pixels. CSS scales the element to the available width, and pointer input is mapped through the displayed rectangle, using width and height independently. There is no device-pixel-ratio multiplication in the mapping. The unit tests pin a 1080x1920 image shown 360 px wide, where one CSS pixel is three image pixels.
- Pointer input uses `pointerdown`/`pointermove`/`pointerup` with `setPointerCapture`, so mouse, pen and touch share one path. A drag must move at least 2 CSS pixels before it counts as drawing; otherwise it is a click. Clicking an area selects it; dragging an area moves it; dragging a handle resizes it. Pointer-down blurs a focused list input so the input cannot keep showing the pre-drag value.
- Keyboard and non-pointer access are first-class: the areas list contains a real `<button>` per area, number inputs for x, y, width and height, a text hex input and a native colour picker. The focusable area boxes and the key scheme are described in "Area box keyboard access" below. The canvas is exposed as an image; the controls carry the interaction.
- Live updates use a 150 ms debounce and skip when the JSON request is unchanged. Analysis does not run during a drag; it runs on pointer release. This was measured on a 1080x1920 image with a full-image area over synthetic text: the dev WASM build took 1145.4 ms minimum, 1162.4 ms median and 1381.5 ms maximum per analysis; the release build took 320.8 ms minimum, 325.3 ms median and 412.8 ms maximum. Neither is smooth at a throttled drag rate, so there is no during-drag analysis.
- An invalid request (overlap, out of bounds, bad settings) puts the message in the `role="alert"` element. The image is never cleared. It used to keep the last good report on screen, marked as stale; since 2026-12-26 the report is dropped ("Results that are out of date").
- Settings: the large-text checkbox sets the threshold to 3.0, otherwise 4.5. After the first successful run, the advanced text tolerance, edge radius and max failing percentage inputs are filled from `report.settings`. `max_text_share` is not part of `FlatReportSettings` and is deliberately left blank and omitted from the request, which means the core default; this avoids duplicating the constant in JavaScript. Threshold 3.0/4.5 is duplicated because it is the UI's WCAG large-text choice, not a core default.
- The heatmap is drawn over the image with a show/hide toggle and an opacity slider. A hidden `<canvas id="heatmap">` keeps the raw heatmap pixels for the CLI parity test. Area outlines use status colour plus a line style: solid for pass, dashed for fail, dotted for unverified, and a neutral dash for unknown. Box labels show the area number.
- Accessibility is tested with `@axe-core/playwright` (pinned to 4.11.0, which supports the CI's Node 20) in three states: empty, two areas with results, and an error. Zero violations are required and no rules are disabled. Status badges always have the word, never colour alone (the icon beside it was removed on 2026-12-26).
- `cargo web-test` now runs `node --test` over `web/tests/unit/*.test.js` before Playwright. Playwright writes screenshots of the tested states to `target/web-test/` even when the tests pass; CI uploads that directory.
- No `framecheck-core` code changed in this slice.

## Area box keyboard access (Slice 5b.1 addendum)

- Each area box is a focusable element over the canvas with a roving tabindex: only the selected area's box has `tabindex="0"`, the others are `-1` and are reached by selecting them in the areas list or by clicking them. Focusing a box selects it, and selecting in the list or clicking a box keeps the list and canvas in sync.
- The box is a `role="group"` with `aria-roledescription="adjustable area"`, an accessible name that states the area number and current geometry, and `aria-describedby` pointing at the visible keyboard help. `role="application"` is deliberately not used; screen-reader browse modes may still swallow arrow keys, which is a manual-audit item.
- Key scheme: plain arrows and Ctrl+arrows move by the step size; Shift+arrows resize from the top-left corner (`e` and `s` handles); Shift+Alt+arrows resize from the bottom-right corner (`w` and `n` handles); Delete or Backspace deletes. `preventDefault` is called only for these keys and only while a box has focus, so page scrolling and browser shortcuts elsewhere are unaffected.
- Plain arrows remain a move shortcut because Ctrl+arrow is reserved by some operating systems (for example macOS Spaces). Ctrl+arrow is also accepted for moving, so the documented shortcut still works where the OS does not intercept it.
- The step size is a labelled select (1, 10 or 50 image pixels, default 1) rather than another modifier. The old "Shift = 10 px" and "Alt = resize" scheme is gone: Shift and Shift+Alt now select the resize anchor, and a modifier cannot express three step sizes without overloading keys further. The select is also usable by pointer and by screen-reader users.
- After a delete, focus always moves to the Add area button, whether or not other areas remain. This is a fixed, predictable rule: the deleted box no longer exists, and moving focus to another box would make the next action depend on which area happened to remain. The list's Delete button follows the same rule.
- Keyboard moves and resizes are announced once after a 400 ms debounce through a visually hidden polite live region (`#area-announcements`, `role="status"`, `aria-live="polite"`, `aria-atomic="true"`, rendered in the initial HTML and hidden with the clip technique). Every adjustment uses one message format: "Area X changed. Width W, height H, position x X0, y Y0." with the current image-pixel values, whichever key was used. The focused box's `aria-label` is updated on the same debounce, not on every key press, so it does not double-announce, and it states the current geometry whenever the box receives focus. A delete is announced immediately with the remaining count ("Area 2 deleted. 1 area remaining.").
- Resize handles stay out of the tab order (`tabindex="-1"`) and keep their 24x24 CSS px pointer targets. Pointer resizing is unchanged; the keyboard path is the box plus Shift/Shift+Alt arrows.

## Dominant-colour palette (Slice 5b.2)

- `framecheck_core::palette::dominant_colours(frame, max_colours) -> Palette` is pure and WASM-safe. `Palette` holds `colours: Vec<DominantColour>` (`colour`, `pixel_count`, `share`), `top_share` (the combined share of the returned colours) and `flat_graphic`.
- Alpha is ignored: every pixel is treated as opaque RGB. This matches flat mode, where the image is already a flattened graphic and transparency has been composited by the producer.
- Each pixel is quantised to **4 bits per channel**, giving 4096 buckets. The representative colour of a bucket is the most common exact colour inside it; ties keep the lowest colour value. Four bits is small enough to count in fixed arrays and fine enough that a solid colour and its JPEG noise land in the same or an adjacent bucket. More bits would split a noisy flat colour across many buckets; fewer bits would merge genuinely different colours.
- Buckets that are neighbours (Chebyshev distance 1 in bucket space) are merged into the heavier bucket, greedily in descending count order. This counts a colour split by JPEG noise across adjacent buckets once. Ties in the merge order are broken by bucket index, so the result is deterministic.
- Merged colours are sorted by pixel count descending, with ties broken by colour value ascending. Up to `max_colours` colours are returned, each covering at least the requested minimum share; smaller colours are dropped. `top_share` is the sum of the returned shares. `dominant_colours(frame, max_colours)` uses the swatches' 0.1 percent minimum (`MIN_SHARE`); `dominant_colours_with_min_share(frame, max_colours, min_share)` lets text detection ask for smaller colours. The flat-graphic check is computed the same way for both.
- `flat_graphic` is true when the top 16 merged colours cover at least **70 percent** of the pixels. The threshold comes from the generated fixtures below; the closest non-flat fixture is 27.95 percentage points below it and the lowest flat fixture is 29.98 points above it.

| Fixture | Top-16 coverage | Flat graphic |
| --- | --- | --- |
| `palette_flat_400x200.png` | 100.00% | yes |
| `palette_flat_q75_400x200.jpg` | 99.98% | yes |
| `palette_flat_q85_400x200.jpg` | 100.00% | yes |
| `palette_flat_q95_400x200.jpg` | 100.00% | yes |
| `palette_gradient_400x200.png` | 42.05% | no |
| `palette_photo_400x200.png` | 10.53% | no |

- The flat fixtures are the parity graphic (navy left half, pale right half, three white rectangles) saved as PNG and as JPEG at qualities 75, 85 and 95. The gradient is a smooth two-dimensional RGB gradient. The photo-like fixture is layered gradients plus deterministic per-pixel noise. All are generated by `cargo fixtures` with no RNG and no clock input.
- The WASM wrapper exports `dominant_colours(rgba, width, height, max_colours)` returning `{ colours: [{ colour: "#rrggbb", pixel_count, share }], top_share, flat_graphic }`. It uses the same buffer validation and readable errors as `analyse_flat`.
- The page computes the palette once when an image loads, from the RGBA buffer already stored for the analysis (the image is not decoded twice). Each swatch is a button with a colour chip, the hex value as visible text and the share as a percentage, so colour is never the only cue. Swatches are disabled until an area is selected; clicking one sets the selected area's colour through the same path as the colour field, re-runs the analysis and announces "Area N colour set to #xxxxxx" through the polite live region. When `flat_graphic` is false the page shows a note that the image looks photographic; the swatches stay visible.

## Automatic text suggestions (Slice 5c.1)

- **Suggestions, never silent results.** (Superseded by "One Find text button", 2026-12-12.) `framecheck_core::detect::propose_text_areas` only proposes. Nothing is measured and no area is added until the user accepts a suggestion. The page never adds an area on load or on search; the user presses "Add as area", "Add all", or dismisses.
- **"No suggestions found" is never a pass.** The page says "No text found. This is not a pass. You can still add areas yourself." A search that finds nothing is not evidence that the contrast is fine.
- **Honest about limits.** The palette merges neighbouring 4-bit colour buckets, so text that is almost the same colour as its background (for example white on `#F0F0F0`) lands in the same bucket as the background. The background's share then hides the text and no proposal is made. The `detect_blind_spot_400x200.png` fixture and its test document this limit; the module does not try to hide it. The per-colour median is gone: grouping and padding are scale-free, so one colour at two sizes is handled as two lines. The remaining size limit is the palette's minimum share, now `MIN_CANDIDATE_SHARE` (0.01 percent) for detection; a colour below that is still dropped. Photos are out of scope for this slice; when the palette says the image looks photographic the module returns no proposals and the warning "This image looks photographic; automatic suggestions only work on flat graphics with solid-colour text."
- **Pure and WASM-safe.** The module reads a `Frame` and returns a `Detection`; it uses no filesystem, process, thread, `Instant`/`SystemTime` or `image` crate. It reuses `palette::dominant_colours_with_min_share`, the `regions::UnionFind` helper and the palette's exact-colour packing.

### Algorithm

1. Take the dominant colours with the detection minimum share (`MIN_CANDIDATE_SHARE`, 0.01 percent). If the image is not a flat graphic, stop with the photographic warning.
2. Candidate colours are the top 12 palette colours whose share is at most 0.35. A colour covering more than a third of the image is a background, not text.
3. For each candidate, build a mask of pixels within `text_tolerance` (per channel, default 12) and label 8-connected components. Keep components with height >= 6 px, area >= 8 px and height <= 60 percent of the image height. A candidate with more than 20 000 components is treated as noise and skipped with a warning.
4. Group components into lines by expanding each component's box by a margin from its **own** height, horizontally `max(2, round(0.8 x own height))` and vertically `round(0.3 x own height)`, and unioning components whose expanded boxes touch. A pair's reach is the sum of the two margins, so the larger margin dominates; there is no colour-wide median. This attaches i-dots and joins letters and words at any size.
5. Accept a line with at least 2 components, a fill ratio in `0.05..=0.65` and a height of at least 6 px. High confidence needs at least 3 components and a fill ratio in `0.10..=0.60`; everything else is low confidence with a reason.
6. Pad each accepted line by `max(4, round(0.3 x median component height))` on every side, where the median is over **that line's own** components, clamped to the image.
7. Resolve overlaps: sort by confidence (high first), then area descending. If a padded box overlaps an accepted box, retry with zero padding; if it still overlaps, drop it with a warning naming its position.
8. The proposal colour is the most common exact colour inside the line's mask pixels (ties keep the lowest colour value), not the bucket representative.
9. Output is sorted top to bottom, then left to right, and truncated to `max_proposals` (default 20). The result is fully deterministic.

### Constants and evidence

| Constant | Value | Evidence |
| --- | --- | --- |
| `MAX_CANDIDATE_COLOURS` | 12 | The real image and the fixtures have at most three meaningful colours; 12 leaves room for JPEG noise without scanning the whole palette. |
| `MAX_CANDIDATE_SHARE` | 0.35 | Navy and pale backgrounds cover about 46 percent each and are filtered; white text covers 4-7 percent and is kept. |
| `MIN_CANDIDATE_SHARE` | 0.0001 (0.01%) | The `small_caption_1080x1920` fixture's white line covers 1008 / 2,073,600 = 0.0486 percent, below the swatches' 0.1 percent cut-off. The next smallest detection fixture colour is the `detect_blob` white at 288 / 80,000 = 0.36 percent, so 0.01 percent is below every fixture that must be found and still above a single stray pixel (1 / 2,073,600 = 0.000048 percent). |
| `MIN_COMPONENT_HEIGHT` | 6 | The 2 px underline fixture is rejected. |
| `MIN_COMPONENT_AREA` | 8 | A single 12x24 blob is kept as a component but rejected later by the component count; the area bound removes JPEG specks. |
| `MAX_COMPONENT_HEIGHT_PERCENT` | 60 | Two 10x150 rectangles in a 200 px image are rejected. |
| `MAX_COMPONENTS_PER_COLOUR` | 20 000 | A noisy candidate is skipped with a warning instead of spending time grouping it. |
| `MIN_LINE_COMPONENTS` | 2 | A solid panel, an underline and a single blob are single components and are rejected. |
| `MIN_FILL_RATIO` | 0.05 | Thin outlines and sparse noise fall below it. |
| `MAX_FILL_RATIO` | 0.65 | A row of six 12x24 glyphs with 6 px gaps fills 1728 / (102 x 24) = 0.706 and is rejected; the accepted fixture uses 10 px gaps and fills 0.590. Real text fills about 0.2-0.4. |
| `HIGH_MIN_COMPONENTS` | 3 | A two-glyph row is low confidence; a six-glyph row is high confidence. |
| `HIGH_MIN_FILL_RATIO` | 0.10 | A line of three 2x24 glyphs with 27 px gaps fills exactly 0.10 and is high confidence; one pixel less is low. |
| `HIGH_MAX_FILL_RATIO` | 0.60 | A line of three 12x24 glyphs with 12 px gaps fills exactly 0.60 and is high confidence; more is low. |
| `PADDING_MIN` / `PADDING_FRACTION` | 4 / 0.3 | The real image's proposals extend 33-34 px beyond the measured tight text boxes, inside the 40 px bound. Padding uses the line's own median, so the `mixed_sizes` headline (48 px) pads by 14 and its caption (12 px) by 4. |
| `HORIZONTAL_EXPAND_MIN` / `HORIZONTAL_EXPAND_FRACTION` | 2 / 0.8 | A 10 px gap groups (margin 19); a 38 px gap does not. The `mixed_sizes` headline's 30 px gaps group because its own margin is 38. |
| `VERTICAL_EXPAND_FRACTION` | 0.3 | A 5 px row gap groups (margin 7); the 60 px row spacing in `text_rows` does not. |

- **Fixture gap mismatch, reported not hidden.** The slice description asked for 6 px gaps between the 12x24 glyphs, but six such glyphs fill 0.706 of the tight line box, above the specified 0.65 accept bound and the 0.60 high-confidence bound. Rather than weaken the algorithm bounds (which match real text at 0.2-0.4), the `text_rows` fixture uses 10 px gaps and fills 0.590. The arithmetic is in the test.
- **Padding basis.** The slice description says "line height". The real image's measured tight text boxes are 200, 150 and 143 px tall, so 0.3 x line height would be 60, 45 and 43 px, above the 40 px bound in the real-image test. The padding therefore uses the line's **median component height** (the typical glyph height, about 110 px on the real image), which gives 33 px and keeps every proposal inside the 40 px bound. The median is over the line's own components, not the whole colour, so a headline and a caption in one colour pad independently.
- **Scale-free grouping.** Grouping and padding no longer use one median per colour. Each component's margin comes from its own height, and a pair's reach is the sum of the two margins (each box expanded by its own margin). Expanding both boxes by the larger margin instead (2 x max) was rejected: on the real image a 153 px descender and the 107 px glyph below it are 87 px apart, and 2 x round(0.3 x 153) - 1 = 91 would merge the first two lines into one proposal (2 instead of 3). The own-margin sum keeps all existing figures. The `mixed_sizes` fixture (one white colour at 48 px and 12 px) is two proposals with padding 14 and 4; the old colour-wide median (12 px) would have split the headline and padded both lines by 4.
- **Small text.** Detection asks the palette for colours down to `MIN_CANDIDATE_SHARE` (0.01 percent) instead of the swatches' 0.1 percent. The `small_caption_1080x1920` fixture's white line is 1008 pixels, a share of 0.000486; the default palette drops it and the detection palette keeps it, so the fixture proves the old cut-off would have missed it. The swatches still use `dominant_colours` and their results are unchanged.
- **Real image.** `tests/fixtures/real/colour-contrast-test.jpg` gives exactly three proposals, all white within 12 per channel. Each box contains the measured tight text box and extends at most 34 px beyond it. Feeding the proposals to `analyse_flat` with the default config makes every area fail with a failing percentage between 5 and 100, reliability `ok`, and every failing region starting at x >= 540 (the pale half).
- **Timing.** On a 1080x1920 flat graphic (ten rows of eight 40x80 white glyphs on navy) the release WASM build took 18.3 ms minimum, 18.4 ms median and 18.8 ms maximum over seven runs after a warm-up, measured in Node 24 with the `wasm-pack --release` package. This is well under 300 ms, so detection stays on the main thread; a Web Worker is not needed.
- **Mutation testing.** `cargo mutants -p framecheck-core` reports 0 missed. The two `boxes_from_map` flood-fill mutants time out and are counted as caught (see Testing and quality). The symmetric `+`/`-` neighbour visit in `flood_fill` is excluded in `.cargo/mutants.toml` for the same reason as the existing `group_indices` and `dominant_colours` exclusions: it visits the same neighbour set in a different order, and flood fill is order-independent. One scale-free-grouping mutant is also excluded with a comment: the sweep prune's second `+` to `*` only loosens a conservative performance bound. The `touch` `a_max_x` `+` to `*` and `b_min_x` `-` to `/` mutants are killed by direct unit tests that call `touch` in both argument orders, so they are no longer excluded.

## Areas JSON file (Slice 5c.2-0)

- **Purpose.** The file is the labelling format for a test set of real images. It records the area boxes, their text colours and the analysis settings so a run can be reproduced exactly. It is groundwork for the detector evaluation in 5c.2-1; it is not a report and it is not a substitute for one.
- **No image data, no network.** The file contains no pixels and nothing derived from pixels beyond the user's boxes and colours. Saving uses a `Blob` and an object URL in the page; loading uses the file input. Neither path makes a network request.
- **Versioned shape.** `schema_version` is `1`. The shape is:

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

  `x`, `y`, `width` and `height` are integers in image pixels; `width` and `height` are at least 1. `colour` is a hex colour, normalised to `#rrggbb` on load. `settings` holds `threshold` and any of the optional analysis options the page uses (`text_tolerance`, `edge_radius`, `max_failing_pct`, `max_text_share`); a missing option means the core default. The schema is additive: a future version may add fields, and a reader must reject a version it does not know rather than guess.
- **Download name.** Saving writes `<image name>.areas.json`, keeping the image's extension, for example `banner.png.areas.json`. The name is not used for validation; the image width and height are.
- **Load validation.** Loading checks, in order: the text is valid JSON and an object; `schema_version` is exactly `1`; the image block has positive integer width and height; the file's width and height equal the loaded image's; `areas` is an array; every box has integer geometry, is at least 1x1 and lies fully inside the image; and every colour parses with the core parser. The page calls the new WASM export `parse_colour`, which wraps `Rgb8::from_hex` and returns the normalised `#rrggbb`, so the browser uses the same parser as the CLI and the analysis. A failure shows a clear message in the existing `role="alert"` element and changes nothing.
- **One confirmation.** A valid file opens a native `<dialog>` (never `window.confirm`) that states how many areas the file has and how many it will replace. Focus moves to the dialog heading; Escape or Cancel closes it; Replace applies the file. Focus returns to the Load areas input when the dialog closes. The dialog is labelled and described, and its buttons are ordinary buttons, so it works with the keyboard and a screen reader.
- **Announcements.** Saving announces "Saved N areas" and a confirmed load announces "Loaded N areas" through the existing polite live region (`#area-announcements`). Rejections use the existing `role="alert"` element.
- **Settings restore.** `threshold` maps to the Large text checkbox: `3.0` checks it and `4.5` clears it. The advanced inputs are set to the saved values, or cleared when the file omits them so the core default applies. This is what makes the analysis results identical after a round trip.
- **Pure helpers.** `web/areas-file.js` builds and parses the file with no DOM access. Colour parsing is injected: the page passes the WASM-backed core parser, and the `node --test` unit tests pass a hand-written stand-in with the same documented rules. The unit tests use hand-written expectations, not the implementation's output.

## Detector evaluation (Slice 5c.2-1 / 5c.2-1b)

- **Development-only.** The evaluation in `tools/detector-eval/` is a separate Cargo workspace and Node folder. No detector is integrated into the app. The full report and the open questions live in `docs/DETECTOR-EVAL.md`.
- **Corpus.** Fourteen of the author's real 1280x720 images are labelled. The detector evaluation in `tests/corpus/corpus.toml` now uses all fourteen of them, including the two people images (`photo-contrast-people.jpg` and `photo-contrast-people-outline.jpg`); the colour evaluation uses the same fourteen. Four images are held out for the large-text refinement (`photo-contrast-4.jpg` to `photo-contrast-7.jpg`), three are the same photo with different text treatments, and six generated fixtures complete the detector corpus. The per-tag figures are means over a few images and are indicative, not statistically strong.
- **Per-tag figures are split by kind.** Slice 5c.2-1 computed the by-tag table over all images, real and synthetic, so the figures could not be reproduced from `tests/corpus/corpus.toml` alone. Slice 5c.2-1b aggregates real and synthetic images separately and reports the images behind each tag. A hand-computed two-image, two-tag unit test pins the rule.
- **Thresholds.** PP-OCRv6 uses the PaddleOCR reference defaults (`THRESH 0.3`, `BOX_THRESH 0.6`, `UNCLIP_RATIO 1.5`). The earlier settings (`0.2`, `0.4`, `1.4`) gave the same real and synthetic recall and precision but lower real coverage (0.69 vs 0.75). The choice is recorded with before and after figures in `docs/DETECTOR-EVAL.md`.
- **`photo-contrast-1.jpg` remains a failure.** The model marks only the left part of each very large line. Caps of 640, 960 and 1280 px, merging scales, and lowering the pixel threshold were tested; none recovers both lines. This is an open risk, not a fixed issue.
- **No default box padding.** Padding by 0-30 percent of line height raises real coverage from 0.75 to 0.88 but never to 0.90, and it collapses synthetic recall@0.5. The missing coverage is a region the model never saw.
- **Browser runtime.** `onnxruntime-web` 1.31.1 is MIT and its WASM binary is 14.85 MB raw; the JS glue is 78 KB. The honest uncompressed total is 16.71 MB with `paddle-tiny` (model 1.78 MB) and 24.81 MB with `paddle-small` (model 9.88 MB). With gzip the totals are 5.42 MB and 11.36 MB; with brotli they are 3.96 MB and 9.72 MB. Headless Chromium, one WASM thread, 960x544: `paddle-tiny` warm median 223 ms, `paddle-small` 566 ms. The UI must show the total download and the server must compress `.wasm`.
- **No smaller `onnxruntime-web` build.** Version 1.31.1 ships four WASM binaries, all `simd-threaded` variants. The base `ort-wasm-simd-threaded.wasm` (14.85 MB raw, 2.39 MB brotli) is the smallest and is already the one used; the JSPI, Asyncify and WebGPU/JSEP builds are larger. There is no non-threaded or non-SIMD build to switch to.
- **Model licences and sources (evaluation only).** `paddle-tiny` and `paddle-small` are PP-OCRv6 detection models from <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx> and <https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx>, Apache-2.0. The `ocrs` detection model is <https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx>, CC-BY-SA-4.0, so it is not adoptable under the permissive-only rule. The classical candidates are MIT OR Apache-2.0.
- **Node dependencies.** `onnxruntime-node` 1.31.1 and `onnxruntime-web` 1.31.1 are MIT; `playwright` 1.65.2 is Apache-2.0; the `semver` transitive dependency is ISC (recorded in `docs/DETECTOR-EVAL.md`). These are development-only and are not shipped.

## Detector runtime and large-text spike (Slice 5c.2-1c)

- **RTen conversion is viable.** `rten-convert` 0.22.0 is MIT (PyPI classifiers; the RTen repository is MIT OR Apache-2.0). It converted PP-OCRv6 tiny to `.rten` (1,804,288 bytes) with no unsupported operators. The `rten` 0.28 crate matched onnxruntime's raw probability map over all 18 corpus images: mean absolute difference 6.72e-8, maximum 4.24e-4, 426 of 6,635,520 pixels over 1e-4. The model uses only standard ONNX operators.
- **RTen wasm is smaller but slower.** The minimal `wasm32-unknown-unknown` binary with the model embedded is 5,703,491 bytes raw, 2,448,547 gzip and 2,154,263 brotli with SIMD. In headless Chromium, one thread, 960x544: init 21.3 ms, cold 378.5 ms, warm median 338.6 ms. `onnxruntime-web` plus the model is 16.71 MB raw / 3.96 MB brotli and warms at 223.4 ms. RTen is 1.8x smaller compressed but 1.5x slower; without SIMD it is 763.8 ms warm.
- **Large-text colour hybrid rejected.** The pre-registered method (seed boxes, ring-relative text colour, band-limited colour mask, component growth, 1.5x height cap) fixes `photo-contrast-1.jpg` (recall@0.5 0.00 -> 0.50) and the synthetic fixtures (mean IoU 0.41 -> 0.83), but it breaks `photo-contrast-small.jpg` (recall@0.5 1.00 -> 0.00), over-extends to the full width on `flat-contrast-2.jpg` and `flat-contrast-outline-1.jpg`, and lowers the held-out aggregate (mean IoU 0.637 -> 0.515, recall@0.5 0.75 -> 0.58). It cannot split the merged box on `photo-contrast-7.jpg`. Do not adopt it. The method, parameters, before/after figures and the seen/held-out split are in `docs/DETECTOR-EVAL.md`.
- **Held-out set is four images.** `photo-contrast-4.jpg` to `photo-contrast-7.jpg`. `paddle-tiny` is exact on 4, 5 and 6 and fails on 7 (one merged box over three lines). The figures are indicative, not statistically strong.
- **Recommendation for 5c.2-2.** Use `paddle-tiny` (PP-OCRv6 tiny, Apache-2.0) with the PaddleOCR defaults and `onnxruntime-web` (MIT) as the browser runtime. The visible download must state the compressed total (3.96 MB brotli, 5.42 MB gzip, 16.71 MB uncompressed), not the 1.78 MB model. RTen is a fallback if 3.96 MB is unacceptable and the 1.5x slower inference is acceptable. Keep `classical-5c1` for flat graphics. Do not add the large-text hybrid. Re-check on a larger corpus before shipping.
- **New development-only dependencies.** `rten-convert` 0.22.0 (MIT) and its Python transitive dependencies (`onnx`, `numpy`, `flatbuffers`, `protobuf`, `ml-dtypes`, `typing-extensions`) are used only to generate the `.rten` file. The `rten` crate and `rten-model-file` are MIT OR Apache-2.0. None of this is shipped.

## Detector post-processing (Slice 5c.2-2a)

- **Runtime decision.** The browser runs PP-OCRv6 tiny detection (Apache-2.0, <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx>) with `onnxruntime-web` 1.31.1 (MIT) in a Web Worker. JavaScript only runs the model; the browser canvas supplies the resized RGBA buffer. The pure Rust `framecheck-core::text_model` computes the target size, prepares the NCHW tensor, and runs the DBNet post-process. The model file and runtime are not added to the app in this slice; the core part is testable and mutation-tested without them.
- **Input sizing.** `detector_input_size` caps the longer side at 960 px, never upscales, and rounds both sides to the nearest multiple of 32 (minimum 32). This matches the evaluation tool: 1280x720 becomes 960x544. The cap is a parameter so the same rule can be reused if the model changes.
- **Tensor preparation.** `prepare_input` takes RGBA8 pixels already resized to the detector input size and returns planar NCHW float32 in BGR order. Alpha is ignored. Each channel is divided by 255 and normalised with the ImageNet mean `[0.485, 0.456, 0.406]` and standard deviation `[0.229, 0.224, 0.225]`, in the same arithmetic order as `tools/detector-eval/node/paddle_detect.mjs`.
- **Post-process parameters.** `boxes_from_map` defaults to the PaddleOCR values chosen in `docs/DETECTOR-EVAL.md`: pixel threshold 0.3, box threshold 0.6, unclip ratio 1.2 (Slice 5c.2-6a; see the unclip-ratio entry below). The other filters are named constants with comments: minimum component side 2 map pixels, minimum box side 3 original pixels, maximum box area 0.9 of the image, maximum aspect 50. Boxes are clamped to the original image and sorted by `y` then `x`; the result is deterministic. Invalid lengths, zero dimensions, NaN and infinities return a `TextModelError` instead of panicking.
- **Line-merge finding.** The old rule measured both the vertical centre tolerance and the horizontal gap against the taller box. On `photo-contrast-7.jpg` the model emits three line boxes plus a 92.7 x 340.9 tall vertical box at x 264, y 69. The tall box's half-height (170 px) and 1.5x height (511 px) let it absorb all three line boxes, producing the single 920 x 361 box. The core now measures the horizontal gap against the **shorter** box and keeps the vertical tolerance based on the taller box. That still merges the small 23 x 18 fragment into its line on `photo-contrast-6.jpg`, but it refuses the 390 px reach of the tall vertical box on `photo-contrast-7.jpg`. The rule is general, not tuned to one image: it is a single conservative reference change, it only ever removes merges, and it leaves every other real image and every synthetic fixture unchanged. Real-image means move from recall@0.5 0.833 / recall@0.3 0.875 / precision@0.3 0.875 to 0.917 / 0.958 / 0.938. The tall vertical box remains a false box on that image (precision 0.75); the fix does not invent the missing detections. The per-image before/after table is in `docs/DETECTOR-EVAL.md`.
- **Prototype vs core.** The evaluation prototype `tools/detector-eval/node/paddle_detect.mjs` keeps the old taller-box rule so the reported evaluation figures stay reproducible. The shipped core uses the shorter-box rule. The only parity fixture in the core (`crates/framecheck-core/tests/fixtures/parity-photo-contrast-2-crop.gray`) contains a single component, so the two rules cannot differ there; it is a parity check against the prototype, not ground truth.

## Detector model hosting and runtime (Slice 5c.2-2b)

- **The model is committed and served from this origin.** `web/models/PP-OCRv6_tiny_det.onnx` is the PP-OCRv6 tiny DBNet detector (Apache-2.0, <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx>), 1,780,590 bytes, SHA-256 `193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8`. `web/models/README.md` records the source, licence, checksum and size; `web/models/LICENSE-APACHE-2.0.txt` and `web/models/NOTICE` carry the licence and attribution. The checksum is pinned in `web/tests/unit/detector-manifest.test.js` and in the build-time manifest. No third-party request is made at runtime.
- **Runtime: `onnxruntime-web` 1.31.1 (MIT), exact-pinned.** It is a `dependencies` entry in `web/package.json` and the lockfile is committed. The app uses the base `ort-wasm-simd-threaded.wasm` (14,848,852 bytes), the smallest of the four WASM builds in the package, with `numThreads = 1` and `proxy = false`. Single-threaded WASM needs no cross-origin isolation and no `SharedArrayBuffer`; the base build is the one measured in `docs/DETECTOR-EVAL.md`.
- **Generated vendor folder, never committed.** `cargo web` and `cargo web-test` copy `ort.wasm.min.mjs`, `ort-wasm-simd-threaded.mjs`, `ort-wasm-simd-threaded.wasm` and the MIT licence into `web/vendor/`, then write `web/vendor/manifest.json` from the real bytes (role, URL, byte count, SHA-256, total). `web/vendor/` is gitignored. If `npm ci` has not been run, the copy fails with a message that says to run it. The manifest is the single source for the download list and the visible size; a unit test recomputes every byte count and checksum from the files.
- **Cache Storage, versioned.** The model and runtime are stored in the cache `framecheck-detector-v1`, together with the manifest. `modelStatus` reads the manifest from the cache, so a reload shows "ready" without a network request. `downloadModel` verifies every SHA-256 before it stores anything; an abort leaves nothing stored; a storage quota failure deletes the partial cache and reports it. `removeModel` deletes the cache. If Cache Storage is missing, the model still runs but is only held in memory for the session, and the UI says so. The `-v1` suffix is deliberate: shipping a new model or runtime version needs a new cache name and an explicit clean-up of the old cache. That clean-up is not built yet.
- **Compression is the server's job.** The raw total is 16,707,905 bytes (16.7 MB): 14,927,315 bytes of runtime plus the 1,780,590-byte model. `docs/DETECTOR-EVAL.md` measured 3,962,807 bytes with brotli and 5,415,445 with gzip. The app must be served with compression for `.wasm`, `.mjs` and `.onnx` (brotli preferred, gzip acceptable). The UI shows the raw total computed from the manifest and says "usually about 4 MB with compression"; it never claims a compressed size it cannot know.
- **Detection runs off the page.** The page caps the longer side at 960 px with `detector_input_size`, resizes with a canvas, and gets the prepared input from the core worker (see "Page performance"). A module Worker (`web/detector-worker.js`) loads the two onnxruntime-web scripts from this site and gives them the cached WASM and model bytes (object URLs until 2026-12-30; see "Security headers and the policy"), runs the model, and returns the probability map. The core worker turns it into boxes in original image pixels. The Worker is created lazily, only after the model is ready. Cancel terminates the Worker (a run cannot be interrupted) and the next call recreates it. No image data or derived data is sent anywhere; every request is to this origin.
- **New build-only dependencies.** `sha2` 0.10 (MIT OR Apache-2.0) is used by `framecheck-xtask` to compute the manifest checksums, with its transitive `digest`, `block-buffer`, `crypto-common`, `cpufeatures`, `generic-array` (MIT), `typenum` and `version_check` (all MIT OR Apache-2.0). `onnxruntime-web` 1.31.1 (MIT) is the runtime; its transitive dependencies are `onnxruntime-common` (MIT), `flatbuffers` and `long` (Apache-2.0), `protobufjs` and its `@protobufjs/*` packages (BSD-3-Clause), `platform` (MIT) and `guid-typescript` (ISC). ISC is permissive and OSI-approved but outside the literal MIT/Apache-2.0/BSD list; it is recorded here rather than hidden. None of this touches `framecheck-core`; the runtime is shipped, the Rust crates are build-only.

## Find text on photos (Slice 5c.2-2c)

- **Two buttons, an explicit choice.** (Superseded by "One Find text button", 2026-12-12.) "Find text automatically" is unchanged: it runs `propose_text_areas` first, keeps the Slice 5c.1 behaviour on a flat graphic, and only offers or runs the local model when the classical pass returns the photographic outcome (`flat_graphic: false`, no proposals). A second button, "Find text with the text detection model", always runs the model and never runs the classical detector. It works on any image, including one the check calls a flat graphic. This is an explicit user choice, not a new heuristic: the classical check calls every real photo in the corpus a flat graphic (see `docs/DETECTOR-EVAL.md`), so routing on that check alone would strand the main use case. The explicit button shares the inline prompt, consent dialog, download-then-run-once, status messages, cancel, second-press handling, suggestions wording, permanent note and colour-not-set behaviour with the automatic flow.
- **Opt-in download from either flow.** (Superseded by "One Find text button", 2026-12-12.) When the model is not downloaded, the inline message under the buttons says what is needed: the automatic flow says the image looks like a photo and that finding text on photos needs the text detection model; the explicit flow says finding text with the text detection model needs the model. Both use the same inline region and the same consent dialog with the same wording and sizes; no model file is requested before the user confirms. If `detectorSupport()` says the browser cannot run the model, the inline message gives the reason and says the user can still draw areas themselves; no download button is shown.
- **Automatic run when ready.** When the model is stored, either flow runs detection automatically. The inline polite live region says "Preparing image", then "Looking for text on this device". A Cancel detection button is available while it runs; cancelling announces "Detection cancelled. Nothing changed." and leaves the suggestions and areas untouched. A second press while a run is in progress is ignored: both find buttons are disabled and `aria-describedby` points at the run status.
- **Download then run once.** A successful download started from this flow runs detection once automatically and announces the result. A download started from the model panel does not start a detection.
- **Errors are specific.** Unsupported browsers get the support reason and the manual fallback. A `missing` error from `detectText` resets the model panel to "not downloaded" and says the files are missing. Worker failures and an image too small get their own messages. The page never blocks: detection runs in the existing module Worker, and the main thread only resizes the image and prepares the tensor.
- **Suggestions, not results.** (Superseded by "One Find text button", 2026-12-12.) Model boxes go into the existing Suggestions list and behave like the classical ones: Add as area, Dismiss, Add all, Dismiss all, keyboard use and the same focus moves. Each item says "from the text detection model". No probability or confidence number is shown, and the score is not used for anything. Boxes are used as returned (the evaluation found no benefit from padding) and clamped to the image.
- **Permanent note.** (Superseded by "One Find text button", 2026-12-12.) Whenever model suggestions are shown, the list carries: "These suggestions are a starting point. They can miss text or cover only part of a long line, especially very large text. Check each one before relying on it." The no-text message is "No text found. That does not mean the image passes: add areas yourself where there is text." Neither message claims accuracy or completeness.
- **Classical suggestions point to the model.** (Superseded by "One Find text button", 2026-12-12.) When "Find text automatically" shows classical suggestions, a short note under the list says: "If this image is a photo, try Find text with the text detection model." It is shown only when there is at least one classical suggestion, and it is hidden for model suggestions and for the no-text state. It does not call the suggestions results and does not claim the model is accurate.
- **Text colour not set.** A model box carries no text colour. The web area model now allows `colour: null`, meaning "text colour not set". An area added from a model suggestion starts in that state: the area result shows UNVERIFIED and "Set the text colour for Area N to check it.", the colour field is empty with the placeholder "Not set", and the area is left out of the analysis request. No colour is guessed and no contrast is measured for it. The overall status is fail if any measured area fails, otherwise unverified if any area has no colour, otherwise pass. Setting a colour (typing a hex value or using the picker) puts the area into the request and the normal analysis runs. Clearing the colour field returns the area to the not-set state. The core report still covers only the coloured areas; the page maps report indices back to the coloured subset and shows the uncoloured areas as unverified.
- **Areas JSON round-trips the state.** `buildAreasFile` writes `"colour": null` for an area whose colour is not set, and `parseAreasFile` accepts `null` as that state. `schema_version` stays `1`: the change is additive, old files with hex colours still load, and a missing `colour` is still rejected. The file still contains no pixels and makes no network request.
- **`detectText` accepts the canvas.** `detectText(source, width, height, options)` accepts the canvas or `ImageBitmap` the page already holds, plus its image-pixel size. It draws that source straight to the small detector canvas, so a large photo is not copied into a full-size `ImageData` first. The older `detectText(imageData, options)` form still works. The `detector_input_size` cap is unchanged.
- **No core change.** This slice changes only the web modules and tests. `framecheck-core` and `framecheck-wasm` are unchanged, so no mutation run is required. The model, runtime, cache name, manifest and licences from 5c.2-2b are unchanged. The corpus classification table is a measurement of the existing core check, not a core change.

## Immediate analysis on blur (Slice 5c.2-2c)

- **The `change` event commits on blur.** The area number and colour inputs listen for `change` as well as `input`. The browser fires `change` when the value is committed, which for these inputs is on blur (or Enter). The handler now calls `scheduleAnalysis({ immediate: true })` instead of waiting for the 150 ms debounce. The user has finished editing and moved focus, so the extra delay has no benefit.
- **No double analysis.** `scheduleAnalysis` clears any pending timer before it sets a new one, so an `input` event that already scheduled a debounced run is replaced by the immediate run. `runAnalysis` also returns early when the serialised request equals `state.lastRequestJson`, so even a repeated commit with the same values does not call the core again.
- **No extra work when the value is unchanged.** The browser does not fire `change` when the value is the same as it was when the control gained focus. Blurring an unchanged field therefore schedules nothing. If a `change` did fire with identical values, the request comparison above would still return before `analyse_flat`. `web/tests/blur-analysis.spec.js` proves the unchanged case by changing a setting without dispatching an event and asserting that an unchanged blur leaves the report's threshold unchanged.

## Text colour estimation (Slice 5c.2-3a)

- **Pre-registration, written before any estimator code or corpus measurement.** A model suggestion carries no text colour, so it stays UNVERIFIED until the user types one. This slice asks whether the colour inside a detected box can be estimated. The estimate must be right when it answers and silent when it is unsure: a wrong confident colour is worse than no colour. The estimator is an estimate shown to the user, never a silent pass, and the corpus is only a small labelled set. No `*.areas.json` file is modified; the truth colours live in a separate `tests/corpus/colours.toml`, and the only manifest change at pre-registration was the `outline` tag on `photo-contrast-small.jpg`. The two people images were added to `corpus.toml` after the pre-registration, so the model-box figures now cover all fourteen images.
- **Truth and correctness.** The `fill` colour in each `tests/corpus/colours.toml` entry is the real text fill colour and the truth used by the evaluation; the `outline` colour, where present, is recorded for grouping and documentation but is not truth. The values were sampled with an eyedropper from the exported JPEGs, so a value can be a few units off the colour originally chosen; the **16**-per-channel correctness rule already allows for that, but the values are not exact and must not be treated as such. For gradient, outlined or multi-colour text only the fill colour is truth; those images are expected to be harder and are not special-cased. An estimate is **exact-correct** when every RGB channel is within **16** of the truth. **Coverage** is the share of labelled lines that received any colour. The selection figures use every labelled line in `tests/corpus/real/`; all fourteen images are listed in `corpus.toml`, so there is no `untagged` group.
- **Outlined images are their own group.** The four images with an `outline` colour in `colours.toml` (`flat-contrast-outline-1.jpg`, `photo-contrast-outline.jpg`, `photo-contrast-small.jpg` and `photo-contrast-people-outline.jpg`) are reported only under the `outline` group and are excluded from the `photo`, `flat`, `busy` and `small` groups, so the outline treatment cannot hide the plain-text result. The overall totals and the selection rule still include every labelled line. Adding the `outline` tag to `photo-contrast-small.jpg` and adding the two people images to `corpus.toml` also change the detector evaluation's per-tag grouping from earlier reports; the earlier by-tag tables in `docs/DETECTOR-EVAL.md` predate those changes.
- **Box, ring and shares.** `area` is the box `(x, y, width, height)`. The **ring** is the box expanded by `max(4, round(0.3 x box height))` on every side, clipped to the image, excluding the box. A pixel matches a colour when every channel is within **12** of it (the existing `DEFAULT_TEXT_TOLERANCE`). A **share** is matching pixels divided by the pixels in that region (box area or ring area); an empty ring has share 0.
- **Method A (palette and stroke).** Candidates are the top **8** colours in the box on a **5-bit-per-channel** grid (`32 x 32 x 32` buckets) with **no neighbour merging**; the representative of a bucket is the rounded mean of its pixels, and ties in bucket rank go to the lower bucket index. A candidate is valid only when the mask of pixels within tolerance 12 of it, **inside the box**, passes the existing `detect.rs` component and fill-ratio tests: the same `MIN_COMPONENT_HEIGHT` (6), `MIN_COMPONENT_AREA` (8), `MAX_COMPONENT_HEIGHT_PERCENT` (60, against the full image height, as `detect.rs` already does), `MIN_LINE_COMPONENTS` (2), `MIN_LINE_HEIGHT` (6) and `MIN_FILL_RATIO..=MAX_FILL_RATIO` (0.05..=0.65). The code is reused, not copied. A candidate is valid when at least one line is accepted. Valid candidates are ranked by `inside share - ring share`. **High** when the best score is at least **2x** the runner-up (the second-best valid score, or 0 when there is only one valid candidate) **and** at least **0.05**; **Low** when a candidate is valid but the margin is smaller; **None** when no candidate is valid.
- **Method B (two clusters).** The box's pixels are split by a fixed deterministic two-means: seed 0 is the most common exact colour in the box (ties keep the lowest colour); seed 1 is the colour among the same top-8 5-bit bucket representatives that is farthest from seed 0 by squared RGB distance (ties keep the lowest colour). Run exactly **10** iterations of assign-to-nearest-mean (ties to cluster 0) then replace each mean with the rounded component-wise mean of its pixels; an empty cluster keeps its previous mean, and if either cluster is empty after the last iteration there is no split. Text is the cluster whose mean is farther from the ring's dominant colour (the most common exact colour in the ring, ties keep the lowest colour; an empty ring uses the box's most common exact colour). The score is the normalised distance `d(text mean, ring dominant) / (sqrt(3) x 255)`, and the runner-up is the same normalised distance for the other cluster. **High** when the score is at least **2x** the runner-up and at least **0.05**; **Low** when the two means differ but the margin is smaller; **None** when the two means are identical (no split).
- **Selection rule.** Evaluate both methods on every labelled line in `tests/corpus/real/`, using the corpus labels as the boxes and also the model boxes where the evaluation tool already produces them (a model box is matched to the labelled line with the highest IoU, and only matches above 0.5 are scored). Choose the method with the higher **exact-correct rate among returned colours**, provided it returns a colour for at least **70 percent** of labelled lines. If the rates tie, the simpler method wins: Method A, because it reuses the already-tested detector component and fill-ratio code and has no iterative clustering. If both methods fail the 70 percent coverage floor, ship neither and report that. **No constant above may be changed after seeing the results.**
- **Downstream check.** For each returned estimate, run the existing `analyse_flat` with the estimated colour and with the true colour on the same area and the areas-file settings, and report agreement of status (`pass`/`fail`/`unverified`) and the difference in median ratio. Errors from `analyse_flat` are reported, not hidden.
- **Outcome and implementation.** Method A is selected and no constant or rule changed after the truth colours were added. It is implemented in `framecheck-core::text_colour` as `estimate_text_colour(frame, area) -> Result<TextColourEstimate, TextColourError>`, with `TextColourConfidence::{High, Low, None}` and typed `EmptyArea` and `AreaOutsideFrame` errors. It is pure, deterministic and WASM-safe. It reuses `detect::region_has_accepted_line`, which calls the same component and fill-ratio code as `propose_text_areas`, so the estimator and the flat-graphic proposer cannot drift apart. The evaluation's Method A now calls the core function, so the reported figures measure the shipped code. `framecheck-wasm` exports `estimate_text_colour(rgba, width, height, x, y, area_width, area_height)`, returning `{ colour, confidence, score, runner_up }`; a `null` colour means no candidate was valid. The label-box result is 30 / 34 exact-correct, 24 / 24 High and 6 / 10 Low. On the model's own boxes with the shipped post-process, it is 27 / 34 exact-correct, 19 / 19 High and 8 / 15 Low, with two partial lines on `photo-contrast-1.jpg` and none missing on the fourteen detector images. Before the two people images were added to `corpus.toml`, the model-box result was 21 / 28 exact-correct, 16 / 16 High and 5 / 12 Low over twelve images. The 24 label-box High answers and the 19 model-box High answers over 14 images are small samples. The full results are in `docs/DETECTOR-EVAL.md`.
- **Honesty about the corpus.** The real corpus is small, and the truth colours are now the sampled fill colours in `colours.toml` rather than the all-white `colour` fields in the areas files. It still cannot show whether every non-white text colour is estimated correctly, because the set is small and several images share a treatment. The results and this limit are recorded in `docs/DETECTOR-EVAL.md`.

## Using the colour estimate in the interface (Slice 5c.2-3b)

- **High pre-fills, Low and None do not.** After the model returns its boxes, the page calls the WASM `estimate_text_colour` for each box. A **High** estimate pre-fills the area's text colour and marks it as estimated and editable. **Low** and **None** leave the colour "not set" (UNVERIFIED), exactly as before. An estimate is never presented as certain: the suggestion says "Estimated text colour #rrggbb", the area carries a visible "Estimated from the image. Check it." marker, and the area result says "Colour estimated from the image." The user can edit or clear the colour; any edit removes the marker and makes the colour the user's, and clearing returns the area to "not set".
- **The crop is not equivalent, so the page uses the full frame.** The slice asked for a crop of the image (the box expanded by the ring width `max(4, round(0.3 x box height))` on every side, clipped to the image, with the area offset adjusted) to avoid a full-size copy. The ring is clipped identically in the crop, but the estimator's `MAX_COMPONENT_HEIGHT_PERCENT` cap is relative to the **frame height**. A crop with a smaller height can reject a component the full frame keeps, which changes the runner-up and, on one labelled box, the confidence. The equivalence test (`web/tests/estimate-crop.spec.js`) runs the full frame and the crop on every labelled box in `tests/corpus/real/`: 32 of 34 match, and the two that differ are `photo-contrast-1.jpg` line 1 (same colour and confidence, different runner-up) and `photo-contrast-6.jpg` line 2 (same colour, High in the full frame and Low in the crop). The page therefore passes the full frame. The crop helper (`web/estimate-crop.js`) is pure, unit-tested with hand-computed rectangles (middle, each edge and corner, ring clipped, tiny images) and used by the equivalence test. This is a deliberate fallback, not a hidden difference.
- **Suggestions list.** A High suggestion shows a colour chip plus the hex as text ("Estimated text colour #rrggbb"), never colour alone. Low and None show "Text colour not estimated." No score or percentage is shown. Add as area and Add all give a High suggestion the estimated colour and the marker; Low and None become `colour: null` as before. The permanent model note gains one sentence when any estimate is shown: "Estimated colours can be wrong, especially for outlined, shadowed or gradient text. Check them." (since 2026-12-12 without "or gradient", because gradients are read). The status message is "Found N possible text line(s). M has/have an estimated text colour." and is written once to the existing polite live region.
- **Areas file, additive.** The marker is saved as the optional `"colour_estimated": true` on an area. A missing field loads as a user-set colour, so older files are unchanged. `schema_version` stays `1`. A present field must be a boolean; a non-boolean is rejected, and `true` with `colour: null` is rejected as contradictory. Loading restores the marker. The file still contains no pixels and makes no network request.
- **No core change.** This slice changes only the web modules, tests and docs. `framecheck-core` and `framecheck-wasm` are unchanged, so no mutation run is required. The estimator, its constants and the analysis are unchanged; the classical (flat-graphic) suggestions keep their colour and are not marked as estimated.

## No text pixels in one area (Slice 5c.2-3c)

- **One empty area must not blank the report.** An area whose text mask is empty (no pixel within `--text-tolerance` of its text colour) is not an error for the whole report. It gets a normal report entry with `status: "unverified"`, a machine-readable `reason: "no_text_pixels"`, and the message "No pixels in this area match the text colour #xxxxxx within tolerance N. Check the colour, or raise the text tolerance." Every other area is measured exactly as before. The empty area is never measured, so it can never produce a pass or a fail: its counts, ratios, failing percentage and bands are zero, `failed` is false, and it contributes no regions or warnings.
- **Overall status.** Fail if any area fails, otherwise unverified if any area is unverified, otherwise pass. This is the existing `overall_status` rule; the empty area simply enters it as unverified. `failed` keeps its meaning, "an area's measured result failed", so an empty area does not set it.
- **Additive report fields.** Per area, `reason` and `message` are added. Both are omitted when absent, so a measured area's JSON is unchanged. `schema_version` stays `1`: the change is additive, existing fields keep their names and meanings, and a reader that does not know the new fields still sees a valid report. The reason is the machine-readable value; the message is the exact user-facing text, built from the reason, the area's colour and the active tolerance so the CLI, the WASM report and the page cannot drift.
- **CLI behaviour is unchanged.** Zero text pixels in any area still prints the existing message ("no pixels in area N match text colour #xxxxxx within tolerance N; check the colour or raise --text-tolerance") and exits 2. The CLI inspects the new reason after `analyse_flat` and returns the existing `FlatError::NoTextPixels` for the first such area in input order, before writing a heatmap or a report. The core no longer returns that error; the variant is kept for the CLI and the visual check. Every existing CLI test and manifest case is unchanged.
- **WASM.** `analyse_flat` returns the report with the unverified area. Genuine input errors (bad colour, area outside the image, overlapping areas, no background pixels) keep their current `JsError` behaviour.
- **Page.** The area's result shows CAN'T CONFIRM (UNVERIFIED before 2026-12-18) and the report message; the other areas show their measured results; `#report-json` contains the full report. The per-area result is the primary place. Slice 5c.2-3d removed the page-level copy of the no-text message from the `role="alert"` element, which is now reserved for genuine errors; see the next section.
- **Tests.** Core unit tests cover one empty and one valid area (the valid one measured exactly), all areas empty, two empty and one valid, area order independence, the tolerance boundary (a pixel exactly at the tolerance matches), and a property test that every area gets exactly one report entry. The WASM test now expects the unverified report instead of an error. The restored `web/tests/hand-drawn-areas.spec.js` draws two areas on `photo-contrast-4.jpg`: both are unverified with the message at an explicitly typed `#ffffff`, and typing `#fe0003` on the red-text area makes it fail while the other stays unverified. The parity test covers the same case: the page shows the unverified area and the measured area, and the CLI exits 2 with the existing message.

## Hand-drawn areas estimate their colour (Slice 5c.2-3d)

- **New areas start with no colour.** A box drawn on the canvas or added with "Add area" starts with `colour: null`, the same "text colour not set" state a model suggestion uses. It is shown as UNVERIFIED with "Set the text colour for Area N to check it." and is left out of the analysis request until a colour is set. Loading an areas file is unchanged: a file's colours and estimated markers are restored exactly, and no estimate runs on load.
- **Automatic estimate after the box settles.** When an area's box has been unchanged for 600 ms after a drag, resize, keyboard move or number edit, the page runs `estimate_text_colour` on the full frame. The timer is per area and is reset on every geometry change, so a drag or a burst of key presses estimates the final box once. Editing the colour field, applying a swatch, deleting the area or loading a file cancels a pending run.
- **Same rules as a model suggestion.** A High estimate sets the colour and the visible "Estimated from the image. Check it." marker. Low or None leaves the colour not set; an old estimate that is no longer High after the box changed is cleared. A colour the user entered is never changed by the automatic run.
- **Announcements.** The estimate announces at most once per settled change, through the existing `#area-announcements` polite live region, and only when the colour state changes: "Area N: text colour estimated #rrggbb." or "Area N: could not estimate the text colour. Set it yourself." A box that starts not set and stays not set does not announce, because nothing changed. The geometry announcement is unchanged and separate.
- **Announcement order.** An automatic estimate can finish just after a delete or another user action. The estimate announcement is held for 2000 ms after the last user action, so the user-action announcement is spoken first; a later user action reschedules the pending estimate, so the user action always wins. Two seconds is a conservative read time for a short announcement such as "Area 1 deleted. 2 areas remaining." at a typical screen-reader rate. The explicit Estimate button is a user action and announces immediately.
- **Focus is not moved by a re-render.** The areas panel is updated in place. The focusable failing-regions wrapper is reused across renders and only its table is replaced, so an estimate finishing for another area does not move focus from the Delete button, colour field, Estimate button, regions wrapper or Add area button. The result panel's other nodes are reconciled in order; a node that stays a child is not detached.
- **A focused colour field is still filled.** A re-render skips the focused colour field or picker only while it holds an edit the user has made since it was last rendered. An estimate that arrives after the user tabs in therefore appears in the field, with its text selected so typing replaces it, and a half-typed colour is never overwritten. Focus does not move.
- **Explicit button.** Each area has an "Estimate text colour" button, named "Estimate text colour for Area N". It runs the estimate immediately. A High estimate sets the colour and marker even over a user-entered colour, and the announcement says "Area N: replaced #xxxxxx with estimated #yyyyyy." Low or None changes nothing and announces "Area N: could not estimate the text colour. Set it yourself." The button is a real button with the global focus ring and a 24x24 CSS px target.
- **No-text page-level alert removed.** The per-area result already carries the exact no-text-pixels message, so the page no longer copies it into the page-level `role="alert"` element. That element is reserved for genuine errors (overlap, out-of-bounds, invalid settings, load and decode failures). Removing the copy means the message appearing or clearing no longer shifts the canvas. The per-area message stays in the areas panel, which is beside or below the canvas. The `#error` element is below the list and takes no room while empty (see "Compact area rows").
- **No core change.** This slice changes only the web modules, tests and docs. `framecheck-core` and `framecheck-wasm` are unchanged, so no mutation run is required. The estimator, its constants and the analysis are unchanged.
- **Tests.** `web/tests/estimate-areas.spec.js` uses the real `photo-contrast-4.jpg` and the labelled boxes in `tests/corpus/real/photo-contrast-4.jpg.areas.json`, with the truth colour from `tests/corpus/colours.toml`. It draws a box around the "Contrast" line and checks the estimated colour is within 16 per channel and the marker is shown; a box over empty sky stays not set with the per-area message; a typed colour survives a box move; the Estimate button replaces a typed colour and says so; a box moved from a High line to empty sky clears the old estimate; the estimate is announced once per settled change and not per drag step; the flow works with the keyboard only with focus never lost; and axe runs in the estimated, not-set, user-colour and cleared states. Five focus tests put focus on the Delete button, colour field, Estimate button, failing-regions scroll wrapper and Add area button while another area's estimate finishes and re-renders the panel, and require the same element to still be `document.activeElement`. A pending-estimate test deletes another area immediately and requires the delete announcement to survive past the estimate debounce until the estimate announcement is written after the 2000 ms read delay. The existing tests that assumed the old `#ffffff` default now type the colour explicitly where the default was incidental.

## Text colour estimation: Method C (Slice 5c.2-5a)

- **Method C is chosen.** The shipped estimator keeps Method A's candidates, scores and stroke test, then removes a candidate whose red, green and blue channels are each within **24** of the ring median (background-like) and, in descending score order, a candidate within Euclidean RGB distance **12** of the line from the ring median to a stronger remaining candidate (a blend). The High/Low/None rule is unchanged and is applied to the remaining candidates. On the 37 model-box lines Method C has no wrong High and 25 correct High, against Method A's 20; the full table is in `docs/DETECTOR-EVAL.md`. The thresholds are the pre-registered values and are not tuned against the corpus. The estimator stays pure, deterministic and WASM-safe, and the WASM export keeps its name and `{ colour, confidence, score, runner_up }` shape. The page calls that export, so it uses Method C without a page-side change.
- **D1 is shelved.** D1 cleaned the ring by excluding every other detected line box. It raised exact-correct to 33 / 37 but produced a wrong High on `photo-contrast-small.jpg` line 1 and lost a Method C-correct High on `photo-contrast-2.jpg` line 2, so it failed the pre-registered safety rule. D2 (edge crispness) lost a correct line, D3 (enclosure) was a no-op on this corpus, and the combined Method D was rejected. D1, D2 and D3 are not in the shipped estimator. The Method D and Method E experiments remain evaluation-only.
- **Known failure types.** The estimator can still be wrong on huge letters whose model box covers only part of the letter (the fill is not a complete line and the background dominates), on outlines where the fill is smaller than the outline (the outline can be the strongest candidate), and on clouds or other soft regions that pass the stroke test and look like a text line. These are the known failure types; the corpus is small and Method C does not eliminate them.

## Unclip ratio (Slice 5c.2-6a)

- **Ratio 1.2 is the shipped default.** The corrected text-pixel-recall experiment in `docs/DETECTOR-EVAL.md` ("Unclip ratio, corrected metric", pre-registered 2026-12-11) chose 1.20 under the rule written before the run: no wrong High, more correct High than 1.5, and no line losing more than 0.05 recall. At 1.20 there are 29 correct High against 25 at 1.5, no wrong High, 33 exact-correct lines against 32, and 4 overlap pairs against 9. `DEFAULT_UNCLIP_RATIO` is 1.2.
- **1.0 and 0.84 were rejected.** Ratio 1.00 cuts text on `photo-contrast-6.jpg` line 3 (recall 1.000 -> 0.910, a 0.090 drop against the 0.05 limit). Ratio 0.84 cuts the same line further (1.000 -> 0.869, a 0.131 drop) and produces one wrong High. Neither is acceptable under the rule.
- **Overlaps are resolved in 5c.2-6b.** The tighter boxes reduce overlapping model-box pairs from 9 to 4 on the fifteen-image corpus. Slice 5c.2-6b then resolves the remaining pairs at the shipped ratio, taking the count to 0; see the overlap-resolution section below.

## Overlap resolution (Slice 5c.2-6b)

- **Model suggestions only.** `boxes_from_map` resolves overlapping model boxes after the line merge and clamp steps. Hand-drawn areas and Add area boxes never pass through this function, so they are untouched. The WASM export `detector_boxes` calls `boxes_from_map`, so it inherits the behaviour; its name and `{ boxes: [...] }` shape are unchanged.
- **Rule.** For each pair that overlaps in both axes, resolve along the axis where the overlap is smaller (a tie resolves `x`). Move the low box's far boundary and the high box's near boundary to the midpoint of the overlap, so the boxes touch but do not share pixels. Leave the pair unchanged when the overlap is more than 50 percent of the smaller box's extent on that axis, or when either box would become smaller than `MIN_BOX_SIDE` or 50 percent of its original extent. Nothing is dropped or merged. Repeat until no pair changes, at most 10 passes, with boxes sorted by `y` then `x` before each pass.
- **Evidence.** On the fifteen-image corpus at the shipped ratio 1.20, overlapping model-box pairs fall from 4 to 0. Method C is unchanged: 29 High, 29 High-correct, no wrong High, 7 Low, 1 None and 33 exact-correct. Two lines lose recall (`photo-text-cyan.jpg` line 1 by 0.012 and line 2 by 0.005), both well under the 0.05 limit. At the non-shipped 1.50 baseline one wrong Low becomes a wrong High on `photo-contrast-small.jpg` line 1; the shipped 1.20 configuration keeps it Low. The before/after tables are in `docs/DETECTOR-EVAL.md`.
- **Why the midpoint.** The midpoint is the only split that is symmetric and independent of which box is processed first. It keeps both boxes as large as possible while removing the shared pixels, and it makes the result deterministic. The 50 percent overlap limit leaves genuinely ambiguous pairs for the page's existing "Areas X and Y overlap" message instead of guessing; the shrink limit keeps a suggestion usable.

## Low-confidence candidates (Slice 5c.2-7a)

- **The estimate exposes its top two candidates.** `TextColourEstimate` gains `candidates`, up to two `{ colour, score }` entries: the highest-scoring candidates that survive Method C's background-like and blend removals, in descending score order. An exact score tie is broken by the packed colour value, ascending, so the order is deterministic. The list is empty when no candidate remains. The existing `colour`, `confidence`, `score` and `runner_up` fields, the thresholds and the High/Low/None rule are unchanged.
- **The WASM result change is additive.** `estimate_text_colour` now also returns `candidates: [{ colour, score }]`; existing callers that read `colour`, `confidence`, `score` and `runner_up` keep working. This slice only exposes the candidates; the page will offer the top two as suggestions for Low estimates in a later slice.
- **Evidence.** On the nine Low/None lines in `docs/DETECTOR-EVAL.md` ("Low-confidence suggestions"), the truth colour is the first kept candidate on five lines and the second on three more; the remaining line is the None line, where the truth was removed entirely. The checked-in model-box fixture now holds the current 40-line boxes (post-overlap-resolution, including `photo-text-black.jpg`), and a corpus test pins those ranks by hand from the table.

## Low-confidence suggestions in the interface (Slice 5c.2-7b)

- **Offer, never apply.** When an area has no colour and its latest estimate is Low with at least one candidate, the page stores the candidate hex colours on the area as a UI-only `colourCandidates` list and shows a group under the colour field. The group is labelled "Possible text colours (low confidence)", carries the help text "These are guesses. Check each one against the image.", and has one real button per candidate. Each button shows a colour chip, the visible text "Use #rrggbb" and the visible label "Best guess" on the first candidate or "Other possibility" on the second; its accessible name is "Use #rrggbb as the text colour for Area N (best guess)" or "(other possibility)". Colour is never the only cue. The candidates are not saved in the areas file and are not sent to the analysis.
- **Neutral wording (2026-12-12, replaces the wording above).** The higher-scoring candidate can be the outline (`photo-contrast-small.jpg`), so the labels are "Option 1" and "Option 2" instead of "Best guess" and "Other possibility", the accessible names end "(option 1 of 2)" and "(option 2 of 2)", and the help text is "These are guesses. A guess can be the outline or the background instead of the text. Check each one against the image." The order is still by score.
- **Choosing a candidate.** Clicking a button sets the area's colour, clears the candidates, sets `colourSuggested`, shows "Chosen from a low-confidence suggestion. Check it." in place of the estimated marker, moves focus to the colour input, and announces "Area N text colour set to #rrggbb from a suggestion. Check it." immediately through the existing `#area-announcements` polite live region because it is a user action.
- **Hidden when a colour is set.** Suggestions are shown only while the area has no colour. A typed colour, a High estimate or a chosen suggestion hides them and is never replaced by the automatic estimate. Clearing the colour clears the candidates; the next estimate (the automatic run after the box settles or the explicit "Estimate text colour" button) refreshes them. A None estimate stores no candidates. Hand-drawn and Add area boxes use the same path after the existing settle delay.
- **Area result.** While the colour is not set the area stays UNVERIFIED. When candidates exist its message is "Choose a possible text colour or set the text colour for Area N to check it."; otherwise it keeps "Set the text colour for Area N to check it."
- **Announcements.** The per-area estimate announcement is unchanged and still follows the existing delayed mechanism; no announcement is made for each candidate. The model detection summary adds "K has/have possible colours to choose from." when K is greater than zero, after the estimated-colour count, for example "Found 5 possible text lines. 4 have an estimated text colour. 1 has possible colours to choose from."
- **Areas file, additive.** The chosen marker is saved as the optional `"colour_suggested": true` on an area. `schema_version` stays `1`. A missing field loads unchanged, a present field must be a boolean, and `true` with `colour: null` is rejected as contradictory. The UI-only candidates are not saved. Loading restores the marker and the "Chosen from a low-confidence suggestion. Check it." note.
- **No core change.** This slice changes only the web modules, tests and docs. `framecheck-core` and `framecheck-wasm` are unchanged, so no mutation run is required. The estimator, its constants and the analysis are unchanged.
- **Tests.** `web/tests/low-confidence-suggestions.spec.js` draws the checked-in model boxes for `photo-text-black.jpg` line 1 and `photo-contrast-small.jpg` line 1 and checks the candidates against the truth in `tests/corpus/colours.toml` and the rank table in `docs/DETECTOR-EVAL.md`: a suggestion within 16 per channel of `#0a0a0a`; two suggestions with one within 16 of `#fffdff`; choosing one sets the colour, shows the note, moves focus and announces it; a typed colour survives a box move and the explicit button and hides the suggestions; High and None show none; the keyboard path works; the areas file round-trips `colour_suggested`; the model summary counts possible colours; and axe runs with the suggestions visible. `web/tests/unit/areas-file.test.js` covers the additive marker, and `web/tests/estimate-crop.spec.js` now reads its line count from the checked-in model-box fixture instead of a hard-coded number.

## The other possible colour after a High estimate (2026-12-26)

- **What.** A High estimate can be wrong, so its area shows one small button under the colour, "Not right? Try #rrggbb", when the estimate has another candidate. The page only; core and the WASM exports are unchanged.
- **Which colour.** The best candidate that is not the estimated colour itself (more than 12 levels away in some channel, the core's own limit). This is nearly always the second candidate. The finder's colour is not always the first one: on `photo-text-cyan.jpg` line 1 it is the second, and the first, a cloud colour, is the other possibility.
- **Choosing it** does what choosing a Low option does: the colour is set and marked as suggested, the focus moves to the colour field, the choice is announced at once and the area is checked again. The rules are those of a Low suggestion (see the next section).
- **Going back.** The button then offers the first colour. That makes it an estimate again, not a suggestion, so two clicks cannot take away the checks of an estimate.
- **One note for both.** "Chosen from a suggestion. Check it." replaces "Chosen from a low-confidence suggestion. Check it." The areas file does not say which kind it was, so the old words would be wrong after loading.
- **When it goes.** Typing, picking, confirming or clearing the colour removes it. So does moving the box after a choice: the first estimate was for the old box. It is not saved, not announced by itself, and not shown beside the two colours of a gradient, whose second candidate is often its other end.

## A chosen suggestion stays an estimate until it is confirmed (2026-12-26)

- **What.** A colour chosen from the Low options or with "Not right? Try #rrggbb" is sent as `estimated: true`, so it gets the checks of an estimate and not those of a typed colour. Before, an unmarked area measured it as if it had been typed. Page only; no core rule changed.
- **Confirming.** "Confirm this colour" shows for a chosen suggestion whatever its result is, and makes it a typed colour. A typed colour is as before. A chosen colour is still never replaced by an automatic estimate.
- **Areas file.** The schema is unchanged. `colour_suggested: true` loads as a chosen suggestion, so also as an estimate; a file saved earlier can now read "CAN'T CONFIRM" where it gave a result.
- **Marked text.** A chosen suggestion on text marked as outlined gets the messages of an estimate, so it no longer says that the text needs its effect until the colour is confirmed.
- **Cost, on the 42 labelled lines** (the boxes in `tests/corpus/real`, truth from `colours.toml`, a candidate is wrong when a channel is more than 16 off). Wrong candidates: 31, of which the page offers 27. PASS as typed: 0. PASS as an estimate: 0. The same at 3:1. So the corpus shows no wrong PASS that this removes; a drawn underlined word does (`web/tests/other-possibility.spec.js`). Six wrong candidates go from FAIL to "CAN'T CONFIRM". The right candidate on the 6 Low lines loses 1 right PASS and 3 right FAILs to "CAN'T CONFIRM", all because the text looks outlined; confirming brings them back.

## Same colour across lines (pre-registered 2026-12-12)

Written and committed before the rule was run on any corpus image. Neither the rule, the threshold nor the success conditions may change after the results are seen.

- **Problem.** Lines that share one colour get slightly different estimates (`flat-contrast-1.jpg`: `#0208fd` and `#0107fd`). It looks wrong, and the colour feeds the ratio.
- **Rule.** After one model run, take the High estimates in list order. An estimate joins the first group where every member is within **12** per channel of it; otherwise it starts a new group. Each group uses one colour: the exact colour most of its lines have, then (on a tie) the one with the highest estimate score, then the earliest in the list.
- **Why 12.** It is `DEFAULT_TEXT_TOLERANCE`, the distance at which the analysis already treats two pixels as the same text colour. It was proposed in `docs/ISSUES-2026-12.md` before measuring.
- **Scope.** Web page only, for model suggestions. Low and None estimates, hand-drawn areas, typed colours and loaded files are never changed. Confidence does not change.
- **Success needs all five,** measured on the model's boxes for all 16 corpus images:
  1. both lines of `flat-contrast-1.jpg` get the same colour;
  2. no High answer that was within 16 per channel of the truth moves outside it;
  3. no line's status (pass, fail or unverified) changes;
  4. no line's median ratio moves by more than 0.10;
  5. no line's failing percentage moves by more than 1 point.
- **If any condition fails,** the rule is not shipped and the failure is logged in `docs/RUN-LOG.md`.
- **Outcome (2026-12-12): rejected, not shipped.** Conditions 4 and 5 failed on `photo-contrast-5.jpg` and `photo-contrast-4.jpg`. Estimates stay as measured for each line. See `docs/RUN-LOG.md`.
## Weak second suggestion (pre-registered 2026-12-12)

Written and committed before the rule was run on any corpus image. Neither the rule, the threshold nor the success conditions may change after the results are seen.

- **Problem.** On `photo-text-black.jpg` line 1 the second suggestion is a cloud colour. A cut-off on the score cannot fix this: the wrong second there scores 80 percent of the first, while the correct second on `photo-contrast-small.jpg` line 1 scores 52 percent.
- **Rule.** Let `inside` be the candidate's share of the box pixels and `ring` its share of the ring pixels, both as already computed for the score. Drop the **second** candidate when `ring >= 0.5 x inside`. The constant is `TEXT_COLOUR_SECOND_RING_RATIO = 0.5`.
- **Why 0.5.** Text is concentrated inside its box, so its share falls sharply in the ring. Background runs through both. A colour at least half as common around the box as inside it is not concentrated in the text. One half is the round midpoint between "absent from the ring" (0) and "equally common in both" (1). It was not derived from corpus values. A lower value would risk dropping a real text colour when a neighbouring line of the same colour falls in the ring.
- **Scope.** The first candidate is never dropped. The third candidate is not promoted in place of a dropped second. `colour`, `confidence`, `score` and `runner_up` do not change, so the rule cannot create or remove a High answer.
- **Success needs all four:**
  1. the cloud colour is no longer suggested on `photo-text-black.jpg` line 1 (model box);
  2. no line of the 40 model boxes loses a truth colour (within 16 per channel) from its suggestions;
  3. no box of the 360-box stress set in `docs/DETECTOR-EVAL.md` loses a truth colour from its suggestions;
  4. High, Low and None counts and every top colour are unchanged on both sets.
- **If any condition fails,** the rule is not shipped and the failure is logged in `docs/RUN-LOG.md`.
- **Outcome (2026-12-12): rejected, not shipped.** Conditions 1 and 3 failed: the cloud colour was still suggested, and two stress boxes lost the truth colour. The constant and rule are not in the code. See `docs/RUN-LOG.md`.

## Panel states (2026-12-12)

- **`[hidden]` always wins.** A page-wide rule stops a component's own `display` from showing an element marked `hidden`. Before it, "Add all" and "Dismiss all" stayed visible on an empty list.
- **Empty suggestions list.** When the last suggestion is added or dismissed, the status changes from "Found N..." to "No suggestions left."
- **Low suggestions say so.** The list item reads "Text colour uncertain. Add it as an area to choose from the possible colours." None keeps "Text colour not estimated." This replaces the Low wording in Slice 5c.2-3b.
- **Unset colour picker.** While no colour is set the picker shows a crossed swatch, its name ends ", not set", and its value is `#808080`, not white. A native picker fires no event when the picked colour equals its current value, so white, the most common text colour, could not be picked.
- **Warnings heading** shows only when there is a warning.

## Calmer layout (2026-12-26)

Page only: no measurement, estimate or verdict changed. It replaces the older
points it disagrees with in "Page layout", "Compact area rows" and "One Find text
button".

- **Header.** "Find text" is the only filled button once an image is loaded. "Add area" is an outline button.
- **"More" button.** A disclosure with "Search without the model", "Save areas", "Open areas file" and "Remove model". Escape closes it and returns focus to the button. The areas file dialog also returns focus there. Keyboard help, the colours, the advanced settings and the full report stay at the bottom, in the section "Help and notes" (called "More" before).
- **One status line above the image,** with "Large text (3:1)" and "Show failing areas" at its right. The search message keeps its words.
- **One box replaces the two questions under the image.** "Check the boxes. If text was missed, add an area and move it over the text. Delete any box that is not text, or it will count in the result." (words changed 2026-12-28, see "One name for adding an area"). It shows while there are areas and after every search, also one that finds nothing, because that is when text is most likely missed.
- **Only the selected area is a card.** The others are one line. The reason for a FAIL shows only for the selected area; the button of a closed row still has it as its description. After a search or a loaded file one area is always open: the one that most needs attention. That is the first FAIL, then the first CAN'T CONFIRM, then the first with no colour, then the first. After a search only the lines it added count. The results come a moment later, so until then it is the first with no colour, or the first. It never changes once the user has opened, changed or moved to an area.
- **Badges are words only,** with no icon, and in ordinary letters: Pass, Fail, Can't confirm, Unverified, Not run. The messages that start with one follow ("Fail: 45.76% of the background..."). The docs keep the capitals as names for the verdicts, and older quotes of messages have them too. The word says the result, so colour is still never the only cue.
- **Card order:** row, message, text colour with "Confirm this colour", the estimate note, the outline checkbox, the three figures, "Measurement details", "Position, size and angle", "Gradient colours", then "Estimate colour again" and "Delete". The gradient fields open in their section. The section is not shown while a found gradient is, because that has its own "Set gradient colours" button.
- **Footer.** The model status, what runs on the device, "Keyboard help", and the button to download or remove the model. A download error is also shown at the top of the page, because the footer can be out of view.
- **Targets are at least 44 px,** except the resize and rotate handles on the image, which stay at 24 px so they do not cover small text.

## Fewer words (2026-12-26)

Page only: no measurement, estimate or verdict changed. It replaces the older points it
disagrees with, such as the footer and the gradient button in "Calmer layout".

- **Keyboard help is one section** under "Help and notes". The image caption points to it; the footer link is gone.
- **The footer has the model status and one sentence.** The sentence holds the lasting facts, with the size, and is not a live region. The status is still announced, but no longer repeats the size and that the model runs on this device.
- **The page does not call the model "optional" (2026-12-26, wording only).** "Find text", the main flow, needs it. The footer says so, and that the user starts the download. The download dialog says "Finding text needs this model." however it is opened. The model is still opt-in: nothing downloads until the user asks. Drawing areas by hand and "Search without the model" work without it.
- **An empty page has one control to choose an image,** the big button. The header controls show once there is an image. "No image loaded." is only for screen readers.
- **No notes under the areas list.** The outline checkbox has its own hint. The warnings about estimated colours and about text with an effect that is not ticked are in "Measurement details". The hex format is the description of the colour fields and is not shown: showing it on focus would move the controls below when the field is left, so a click there could miss.
- **A found gradient is one line,** "Gradient: about #f98600 at the top to #df1c00 at the bottom". "Not a gradient: use one colour" is in the "Gradient colours" section, which now also shows for a found gradient.
- **The three figures are labelled "Typical", "Worst pixel" and "Failing".** Screen readers and "Measurement details" have the full names. The notes about one pixel and about the weakest part of a gradient are in "Measurement details".

## Results that are out of date (2026-12-26)

Adam's decision, page only: a result that is out of date must never show as a pass. No measurement or verdict changed.

- **A failed check drops the old report.** Every area it covered reads "Not run", and so does the overall result, with "Waiting for a valid result." The figures, the heatmap, the outlines on the image, the warnings, the image's label and the full report show nothing from it. "Showing the last valid result." is gone. Before, two passing areas moved into an overlap both stayed "Pass", even with `#eeeeee` typed on white.
- **An unfinished colour is not checked.** While a colour field, or a gradient colour in use, holds an invalid colour, that area reads "Not run". Since 2026-12-30 leaving the one colour field keeps what is typed, with an error ("No errors while a colour is typed"); before, it put the last valid colour back.
- **A slow check does not leave an old result.** An area that has changed since its check reads "Not run" once 500 ms have passed without a new result, which is when "Checking…" shows. This is also so during a drag. Areas that have not changed keep their result. The 500 ms keep a quick check from making every result flash.
- **A new image that cannot be read is never measured on the last image's pixels.** The worker forgets the last image first.
- **Announcements.** A result lost through the user's own action is announced at once by the overall result. One lost through an automatic estimate is added to the estimate's delayed message.
- **The field being edited does not move.** While a check runs, the card keeps the room the result took (since 2026-12-29 only then: "Letting go of a lost result's room"). When a focused control goes with the result, focus moves to the area's row, and back when the result returns unless the user has moved.

## Why an area is "Not run" (2026-12-26)

Adam's decision, page only: an area with no current result says why, in one short sentence. No verdict and no count in the headline changed.

- **The reasons.** "Not checked: Areas 2 and 3 overlap." on those two areas, and "Not checked while Areas 2 and 3 overlap." on every other one, because one overlap stops the whole check. "Not checked: <setting name> is out of range." uses the setting's label. "Not checked: the colour is not valid." is only for its own area, and comes first when there is another reason. "Not checked: the image could not be read." "Not checked: this area has no background left to compare with. Draw it larger." when the text and its edges leave no background in the box, with "Not checked while Area 2 has no background to compare." on the others. The core gives the same error for a box that holds only the text's colour, whatever its size, so the reason does not say the area is too small. A larger box is the fix for both.
- **A late result is not a reason.** It still says "No result yet." A reason goes as soon as its cause does, before the next check ends. An area with no colour keeps its wording.
- **Where.** Under the area's row, open or not, and as the description of the row's button. Until 2026-12-29 it showed below the text colour while a control in the area had the focus; now it is always above. The badge stays the words "Not run".
- **Area numbers in errors are the page's.** The core numbers only the areas it is given, so with Area 1 not set it called Areas 2 and 3 "Areas 1 and 2". The page now maps the numbers, in the warnings too, and does so again when an area is deleted. The full report (JSON) is the core's own and keeps its numbers.
- **The alert never shows the core's raw text** for a text tolerance or edge radius that is out of range. It says the same as the areas, and the raw text goes to the console.
- **Announcements.** The error alert says what stops the whole check at once, so the delayed message after an automatic estimate does not repeat it. Nothing is announced while a colour is typed. When the field is left, an invalid colour is said once, with what the field went back to, and so is the overall result if it changed.

## "Make the box larger": removed 2026-12-28

Adam's decision, page only: the button added on 2026-12-26 (PR 150) is gone. No verdict and no advice text changed.

- It grew the box evenly on every side, so on stacked lines it reached into the next line.
- On a turned box it moved the box off the text (seen in a screenshot).
- Dragging a handle, or the fields under "Position, size and angle", does the job with more control.

## How to make a box larger, and a label while a check runs (2026-12-29)

Adam's decision, page only. No verdict, no advice text and nothing in the core changed.

- **A line under the advice.** Where the page says "Draw the box larger, by about a quarter of the letter height..." or "Not checked: this area has no background left to compare with. Draw it larger.", a line of its own says "Drag a handle on the image, or change the size in Position, size and angle." No other message has it. It is the same for turned boxes. It is not announced and is not part of the description of the row's button.
- **A label in the held room.** While a check runs and the card keeps the room of the lost result, each gap says "Checking this area…". It is out of the layout, so it changes no height, and it is left out where it does not fit. It is hidden from screen readers, because "Checking…" beside the Result heading is announced. When no check is running, such as after an unfinished colour, there is no label.
- **Layout shift, measured** (1440 px, a check held back by 3 s, an area over the 40% limit): 0.024 before, 0.039 after, each way. The label adds nothing: the figure is the same with it hidden. The rise is the hint line, which goes with its advice, so the held room above the colour field is taller. The fields do not move.

## Letting go of a lost result's room (2026-12-29)

Adam's decision, page only. No verdict and no wording changed.

- **The room goes when nothing is running.** When a check ends without a result (no background left, an overlap, a setting out of range) or a colour is unfinished, the card gives back the room of the lost result. Before, it kept it until a result returned, and the blank gap looked like a fault. While a check runs nothing changes: the room and "Checking this area…" stay.
- **The field in use stays where it is on the screen.** The page scrolls by as much as the card shrinks. At the top of the page there is nothing left to scroll, so the rest of the room stays, under the reason. At the bottom the page keeps its height instead.
- **"Not checked: ..." has one place,** under the area's row and above "Text colour", with its hint line, whether or not the focus is in the card and wherever the page is scrolled.
- **Layout shift, measured** (page scrolled so the control in use is in the middle, all shifts added up; losing the result, then getting it back). A normal check is as before: 0.066 each way at 1440 px, and 0.567 before and 0.566 after at 320 px.

  | | 1440 before | 1440 after | 320 before | 320 after |
  |---|---|---|---|---|
  | No background left, colour typed | 0.012, 0.011 | 0.021, 0.024 | 0.038, 0.040 | 0.093, 0.154 |
  | No background left, on a button | 0.069, 0.031 | 0.051, 0.027 | 0.199, 0.201 | 0.160, 0.185 |
  | Overlap | 0.048, 0.056 | 0.042, 0.109 | 0.271, 0.328 | 0.029, 0.457 |
  | Unfinished colour | 0.033, 0.033 | 0.038, 0.045 | 0.278, 0.288 | 0.291, 0.415 |

  Several rise because the parts of the card around the control in use now move. The control does not.

## Font and type scale (2026-12-26)

Adam's decision. Typography only: no measurement, wording or logic changed.

- **Lexend is the page's font.** Version 1.007, SIL Open Font License 1.1, from Google Fonts (<https://fonts.google.com/specimen/Lexend>, file v26 of the Latin subset, downloaded once and unchanged). The dependency rule lists MIT, Apache-2.0 and BSD, so the OFL is an exception Adam approved, for fonts only. The licence text is `web/third-party/Lexend.OFL.txt`.
- **It is served from this site.** `web/fonts/lexend-latin.woff2` is one variable file with every weight: 39,680 bytes, preloaded. The page never asks Google or any other host for it. `font-display: swap` shows the system font until it arrives, and the system font stays as the fallback. Colour codes and the JSON report stay in the system's monospace font.
- **Five sizes and no others:** 15, 17, 19 (the base), 21 and 24 px, a scale of 1.125. They are custom properties (`--text-xs` to `--text-xl`) in rem, so they follow the browser's own text size. The line height is 1.5 everywhere. The area numbers drawn on the image are 15 px on screen.
- **Changes the larger text needed:** at 480 px and narrower the position fields are in two columns, because four cut off three-digit numbers at 320 px; the advanced settings fields are 10rem wide, not 8rem, to fit "Core default". A closed area row is 69 px high; its limit was 64 px.

## Page layout (2026-12-12)

- **Image first.** The order is header (image picker), toolbar, image, result, suggestions, areas, then "More". From 901 px wide the image sits beside the results and stays in view while they scroll. A tall image is scaled to the window height.
- **"More"** holds six closed sections: save or load areas, text detection model, keyboard help (with the step size), colours in this image, advanced settings (with the heatmap opacity) and the full report.
- **Download status, progress and Cancel are in the toolbar, not in "More".** A live region in a closed section is not announced, and a download error must be seen. The page states the download size before an image is loaded.
- **Focus never goes to a hidden control.** When a download is cancelled or finishes, focus returns to the button that started it, or to the next usable control.
- **Area boxes have their own short keyboard description.** Chromium gives no description when `aria-describedby` points into a closed section.

## Compact area rows (2026-12-12)

- **One row per area:** number, a decorative crop of the image, median ratio and status badge. The row is a button with `aria-expanded`. Only the selected area shows its details, and the user can close that too. Selecting an area on the image opens its row.
- **After a search** the first area with no text colour is open, because it needs a decision. If every area has a colour, all rows stay closed.
- **Closed inside an open row:** "Position and size" and "Measurement details" (text share, reliability and the failing regions table). Opening one keeps it open for every area.
- **Names:** "Median ratio" is shown as "Typical contrast" and "Worst ratio" as "Worst single pixel" ("Worst point" until 2026-12-22). The report keeps its own names.
- **Errors sit under the list and stay at the bottom of the window.** They no longer reserve an empty line, and they never move the field being edited.
- **The file input is a "Choose image" button,** then "Change image". The native input covers the label, so the keyboard, a click and a dropped file reach the real control.

## One Find text button (2026-12-12)

- **One button.** "Find text" always runs the model, because the flat-versus-photo check calls every real photo flat. The classical detector is "Search without the model" in the "Flat graphics" section under "More". It needs no download.
- **Found lines become areas at once.** There is no suggestions list to accept. This replaces the rule that nothing is measured until a suggestion is accepted: the list added a step to every check, and each area still says its colour was estimated and needs checking.
- **An uncertain colour is never measured on its own.** A High colour is set and marked as estimated. A Low colour, from the model flow or the classical detector, leaves the area unset with the possible colours to choose from. An unset area is UNVERIFIED and never a pass.
- **Overlaps are skipped, and the page says how many.** A found line that overlaps an existing area, or a line already added, is not added. The user's own areas are never changed, and a second search adds nothing new.
- **One question before the download.** "Find text" opens the consent dialog directly. Declining changes nothing.
- **"Is any text missing?"** shows after every search, including one that finds nothing. (Since 2026-12-28 this is part of the "Check the boxes" text, and its button says "Add area".)
- **"Is any box not text?"** shows next to it while at least one box from a search is left (2026-12-24, page only). It does not show when the search found nothing, or for hand-drawn areas or a loaded areas file alone, and it goes when the last found box is deleted. Find text can box things in the picture that are not text, and a false box can fail (`docs/FALSE-BOXES-DIAGNOSIS.md`, option (a)). It asks the user to delete such a box. It says "The search", not "the model", because it also shows after the search without the model. No box is removed or left out of the result automatically.
- **A new area takes free space.** (Until 2026-12-28 the first covered the image; now it is a small box too, see "One name for adding an area".) It is a smaller box in the first free place, because a full-image box would always overlap the found lines.

## Tidy-up (2026-12-12)

- **Rejected experiments removed.** `tools/detector-eval/` keeps only the shipped detector and colour method, the classical search, the diagnostics and both box-robustness sweeps. The rest is in commit `9ed47cd`; the methods and results stay in `docs/DETECTOR-EVAL.md`. This also drops `ocrs`, `rten`, `rten-imageproc`, `playwright` and `onnxruntime-web` from that workspace.
- **Faster measuring, same results.** Core counts colours by sorting instead of a map lookup per pixel, looks up sRGB linear values in a 256-entry table, and searches for text components in buffers the size of the area instead of the whole frame. On a 4000x3000 image in Chromium the palette went from 1.9 s to 0.26 s, measuring five areas from 1.2 s to 0.45 s and one colour estimate from 0.26 s to 0.17 s. Every output was compared before and after on 96 corpus and fixture images and was identical.

## Outlined text (2026-12-12)

- **Changed on 2026-12-25:** a pass is possible when the text does not need the effect ("A pass for text that does not need its effect" below). The rest stands.
- **Text with an outline, shadow or glow is never a pass or a fail.** Adam's decision (shadows and glows get the same treatment for now; the interface may be fine-tuned later): the fill colour is measured as usual, but the result is "CAN'T CONFIRM" with a message that says whether the fill would have enough contrast on its own. (The page's words were changed on 2026-12-25; see `docs/RESULTS-WORDING.md`.)
- **The user says which text has an effect.** Each area has a "This text has an outline, shadow or glow" checkbox. The page cannot detect these: the enclosure and outward-walk experiments failed (`docs/DETECTOR-EVAL.md`). A note under the areas says so, because an unticked outlined line can still show PASS or FAIL.
- **The rule is in core, so the saved report agrees with the page.** `FlatArea::outlined` gives `Status::Unverified`, `failed: false` and the reason `outlined_fill_fails` or `outlined_fill_passes`. Another failing area still makes the overall result fail. The numbers, regions and failing-area overlay are unchanged.
- **Areas file.** An optional, additive `outlined: true`, which covers all three effects. The schema version stays 1.
- **Not covered.** The CLI has no flag for it.

## Gradient text (2026-12-12)

Method, experiments and results: "Gradient text from the image alone" and both "Steep gradients" sections in `docs/DETECTOR-EVAL.md`.

- **The bug.** Only pixels close to one colour counted as text. In a gradient or fading text the rest of the letters were measured as background, so the text was compared with itself and clearly readable text failed at about 1.1:1.
- **The text is found as a whole.** `text_finder` starts from what stands out from its surroundings and follows the colour along the letters and across the gaps between them. Each background pixel is then compared with the text next to it, so each part of a gradient is compared with its own background.
- **Reading only (reversed on 2026-12-20, see "Typed gradients").** The page reads gradients. It does not let the user enter one: an area keeps one colour, which for a gradient is the commonest one. The result lists the first and last colour (`text_colours` in the report, additive, left out for text of one colour).
- **An estimated colour must be backed by the image.** `FlatArea::estimated` is set when the page estimated the colour. Pass and fail are confirmed only when the text was clearly found. Otherwise the area is unverified with a reason: `too_close_to_call`, `text_not_separated`, `steep_gradient` or `looks_outlined`. When the text was not found, a plain fail still counts but a plain pass does not.
- **A given colour is trusted.** The found text is used only when it is clean, holds that colour and adds at least 8 pixels to it. In every other case the result is the same as before.
- **Steep gradients are never confirmed.** When the colour changes by more than 12 levels over 4 pixels, a patch of background behind a letter cannot be told from the gradient. Both registered rounds gave a few false passes, so the registered fallback ships: the numbers are shown and the result is "CAN'T CONFIRM". In practice this is a strong gradient on small text; the same colours on large text are gentle enough.
- **Memory.** Finding text takes most of the time, so `AreaMemory` keeps the answers for the image in use and a check after an edit only redoes the areas that changed. The WASM wrapper clears it when the image changes. It holds no image data beyond the page's memory and is never stored.
- **Not covered.** Vertical and tilted text, overlapping areas, and outlined text are unchanged.

## Text on a sky (2026-12-13)

Method, experiments and results: "Sky read as text" in `docs/DETECTOR-EVAL.md`.

- **The bug.** When clouds stood out as well as the letters, the finder dropped both. The older estimate then took the sky for the text, and readable text failed.
- **The fix.** When not everything that stands out looks like letters, the finder looks at each colour on its own. If exactly one is a clean line of letters (at least 3 shapes, over at least half of the area's width), that is the text and everything else is background.
- **Adopted outside its registered rule, by Adam.** The rule wanted wrong colours on the sky set halved and no correct corpus answer lost. The fix misses the first and loses one answer, but it gains 40 on the corpus, adds no false pass on any set and does not change plain or gradient text.
- **Rejected with it.** Offering a colour that does not stand out only as a suggestion (choice F2). It removes more wrong fails on skies, but it loses 134 of 692 correct fails on plain faint text, which is what this tool is for.
- **Not fixed.** When no colour is a clean line of letters, the older estimate still answers and can still pick the sky.

## Text with a drop shadow (2026-12-13)

Method, experiments and results: "Shadow mistaken for an outline" in `docs/DETECTOR-EVAL.md`.

- **The bug.** A drop shadow next to white script counted as an outline, so the finder dropped the
  right letters and the page offered the water behind them.
- **The fix.** An outline goes all round and a shadow falls to one side. When the only line of letters
  has a shadow, its colour is the estimate, with High confidence.
- **The result stays "can't confirm".** Text that may have an outline, shadow or glow is never a
  pass or a fail, as decided before.
- **Adopted outside its registered rule, by Adam,** after testing it by hand. It helped 18% of the
  held-out soft-shadow lines that were missed, where its rule asked for a third. It changes no
  answer on the existing sets and adds no pass.

## Letters hidden by their own colour (2026-12-13)

Method, experiment and results: "Letters hidden by their own colour" in `docs/DETECTOR-EVAL.md`.

- **The bug.** With a colour set by the user, every pixel of that colour counts as text. A white patch
  behind white letters was never measured, so letters nobody can read passed.
- **The fix.** When something of the text's colour is far thicker than the text's own strokes, a
  pass becomes "can't confirm" (`letters_may_be_hidden`). Only the strokes of the same text are
  the measure, so the size of the image and the weight of the font do not matter much.
- **Only a pass can change.** A fail stands, and estimated colours are not affected (since 2026-12-24 they can be: see
  "Letters hidden behind bars that the finder took for text").
- **Adopted outside its registered rule, by Adam.** On the held-out set it cuts wrong passes from
  7,528 to 361 and keeps 98.4% of correct passes. It misses its limits for two or four hidden
  letters (3.6%, limit 2%) and for a thin script font (88% kept, limit 95%).
- **Not fixed.** Hairline text and text about 10 px high, where there is too little stroke to
  compare, and a box with one solid shape and no letters.
- **A dot is not a patch (2026-12-20).** A shape that stands alone and is at most 10% of the height of the
  tallest letter, both ways, is ignored, because the dot of an "i" in thin text is far thicker than its
  strokes. A patch that small is no longer reported. `docs/THIN-FIX-2A-RESULT.md`.

## Page performance (2026-12-13)

- **The core runs in a worker.** `web/core-worker.js` holds the image pixels and the WASM module, and `web/core-client.js` gives the page one promise per request. Before this, estimating the colour of one large box froze the page for 2.6 seconds on a 1280x720 image and 9.7 seconds on a 4000x2250 one. The work takes the same time, but the page stays usable. `detector-worker.js` is still only for the model.
- **Answers can arrive late, so each is checked.** An estimate is dropped if the box, colour or image has changed since it was asked for. Only the newest check is shown. Results are matched to areas by id, not position: matching by position briefly showed a deleted area's result, such as PASS, on the next area. An area that has not been measured counts as unverified in the overall result.
- **"Checking…" appears after 500 ms**, beside the Result heading where it moves nothing, and is a polite status message. Quick checks never show it.
- **The WASM module loads when it is needed.** Opening the file picker, dragging a file in or choosing an image starts it. A visit without an image no longer downloads it (418 KB, about 140 KB with brotli). A failed load is tried again the next time the picker opens.
- **No jump while loading.** The model status text arrives after the first paint, so its room is reserved. If the download size changes, change the copy of that text in the `index.html` styles too.
- **Release build.** `lto = "fat"` and one codegen unit make the module 5% smaller and slightly faster. `opt-level = "s"` would make it 370 KB but checks take about 60% longer, so it was rejected. SIMD gave no gain.
- **Measured.** Headless Chromium, 390x844, 4x CPU slowdown, 1.6 Mbit/s, 150 ms latency, cold cache, median of three runs. LCP 0.35 s. CLS 0 on load and at most 0.037 in any later step. The slowest of six interactions took 120 ms. The longest main-thread task was 64 ms; before this it was 130 s, after "Add area" on a 1280x720 photo. These are lab numbers. There is no field data, and real-user monitoring is ruled out.
- **Known gap.** A first area covers the whole image, and estimating its colour is slow. The page no longer freezes, but "Checking…" stays up for that long. (Since 2026-12-28 a first area is a small box, so this is only for a box drawn over the whole image.)
- **Browser support.** The page now needs module workers and 2D `OffscreenCanvas`: Chrome and Edge 80, Safari 16.4, Firefox 114.
- **Hosting.** Compression and caching are still the server's job. The host must compress `.js`, `.html` and `.wasm`.

## Publishing on Netlify (2026-12-14)

- **Static files only.** Netlify builds and serves the page's own files. No functions, forms, analytics or accounts are used, and images still never leave the device. This is a way to share the page, not something the tool depends on: `dist/` works on any static host at the root of a domain.
- **`cargo site` makes `dist/`** from a list, so tests, tools and `node_modules` are never published. Licences and notices are included.
- **`wasm-pack` is downloaded in the build** at a fixed version and checked against a fixed SHA-256.
- **No header rules.** Netlify compresses `.wasm` with brotli; this was seen on another site with a file of 16 MB after compression. Its default caching asks for a fresh copy each time, which is right because file names do not change between versions.
- **Cost.** The Free plan has a hard monthly limit of 300 credits and cannot bill more. A production deploy uses 15 and 1 GB of traffic uses 20; deploy previews are free. When the credits run out, every site in the account is paused until the next month. Builds are skipped when nothing the site is made from changed.

## Image formats (2026-12-28)

- **The page opens PNG, JPEG, WebP and HEIC.** The browser decodes the first three. The CLI, a test tool, still reads PNG and JPEG only.
- **HEIC has its own reader.** Only Safari can open HEIC. `crates/contrasty-heic` wraps `heic-rs` 0.2.0 (MIT OR Apache-2.0, <https://github.com/tbraun96/heic-rs>), with its default features off, so it brings no other crate. It is used in every browser, Safari too, so one photo gives one result everywhere.
- **Why this one.** The usual decoder, libheif, is LGPL, and so are the npm packages built on it, whatever licence they state. `heic-rs` says it was written from the published standard with no copyleft code read, and it forbids `unsafe`. `heic-decoder` was ruled out because its comments say parts were checked against libde265 (LGPL).
- **Patents.** A copyright licence does not cover HEVC patents, and `heic-rs` says it grants none. This matters if the tool is ever sold.
- **Checked against libheif.** Lossless files are identical. With full colour detail (4:4:4) no channel differs by more than 1. With reduced colour detail (4:2:0, as phones store) brightness differs by less than 1, and colours at sharp edges differ more, because the two smooth them differently.
- **Downloaded only when needed.** It is a second WASM module, 235 KB (74 KB with brotli), fetched from this site the first time a HEIC photo is chosen. It runs in a worker that ends with the photo, or when another image is chosen. A 12 megapixel photo took about 0.7 s on Adam's computer. The page says "Opening the HEIC photo…".
- **Known by content, not name,** because many systems give a HEIC file no type.
- **Colour profiles are not applied,** as for the other formats. iPhone photos are usually Display P3, so their strong colours are read as slightly duller than they look.
- **Limit.** The page's own limit applies, see "Image size limit" below. The reader itself stops at 100 megapixels.

## No errors while a colour is typed (2026-12-30)

Adam's decision, page only, for the one colour field. The gradient fields are as before. No verdict changed.

- **Applied after a pause.** A valid colour, or an emptied field, is applied 600 ms after the last key, or at once on Enter or on leaving the field. Until then the area reads "Not run", from the first key, so the old result is never beside another colour.
- **When it is an error.** On Enter, on leaving the field, or at once for a text that can never be a colour: a character that is not a hex digit or one leading `#`, or more than six digits.
- **Where.** "Not checked: the colour is not valid." is under the colour field, in room that is always there, and is the field's description. When the area is closed it is under the row, as before.
- **What is typed stays.** Leaving the field no longer changes an unfinished colour back, because the error would then be about a text that has gone. The area keeps its last valid colour underneath, which is what "Save areas" writes, but shows no result for it.
- **Nothing moves.** While a colour is typed or is not valid, the open card keeps the room of its lost result, and the overall result keeps its height. This replaces "or a colour is unfinished" in "Letting go of a lost result's room". The room goes when the area is closed.
- **Announced once,** on Enter or on leaving the field: "Area 2: the colour is not valid." Correcting it says nothing about the error. The overall result is said when the field is left, if it is not what it was before the error.
- **A click that leaves the field is not lost.** The colour is applied when the button is released, because applying it can move what is pressed. A button then acts on what was typed.
- **An automatic estimate never replaces an unfinished colour.** The "Estimate colour again" button does.

## Image size limit (2026-12-29)

- **64,000,000 pixels** (width x height). Exactly that many is allowed; one more is refused. The number is `MAX_PIXELS` in `web/image-size.js`.
- **Why.** Two Firefox profiles show a peak of about 731 MB + 20 bytes per pixel: about 1.4 GB at 33 megapixels, 2.0 GB at 64 and 2.7 GB at 102.
- **Refused before it is decoded.** The size is read from the header of a PNG, JPEG or WebP, and from the size records of a HEIC photo, because only Safari can open HEIC in an `<img>`. For any other file, or a header that cannot be read, an `<img>` is asked. The decoded size is checked again at the end.
- **No downscaling,** because it could change a verdict.
- **A load that fails changes nothing.** The image, areas and results stay, and so does a search or colour estimate that is running. The worker reads the new image beside the old one and swaps only when that has worked, so while one image replaces another it also holds the old one's 4 bytes per pixel. The first image is shown once the checker has loaded.
- **Out of memory is said only when the browser gives that as the reason.** Any other failure to decode keeps "Could not decode the image...", because a broken file fails too.
- **Later:** a leaner pipeline, to raise the limit (`ROADMAP.md`).

## Rotated areas: the areas file and the CLI (2026-12-15)

Design: `docs/ROTATION-DESIGN.md` sections 1 and 6 (slice 2). The core and WASM request already
take an `angle` (slice 1).

- **Areas file.** It stays at `schema_version` 1. Each area may have an `angle`: degrees, clockwise
  on screen, about the box centre, with `x`, `y`, `width` and `height` the unrotated box. A
  missing `angle` is 0, and `angle` is written only when it is not 0, so every existing file loads
  and saves byte for byte as before (a unit test checks every corpus `.areas.json`).
- **Validation.** A present `angle` must be a finite number from -180 to 180; -180 loads as 180.
  Anything else is rejected with an error naming the area, such as "Area 2 has an angle of 200.
  Use a number of degrees from -180 to 180." A non-finite number (`1e309` in the file) is shown
  as `Infinity`.
- **On the page.** A loaded angle is kept on the area and sent with the analysis request, so a
  rotated area is measured rotated. An upright area sends exactly the request it sent before.
  There is no handle, field or key for the angle yet (slice 3).
- **Older pages.** A page from before this change ignores `angle` and measures the upright box
  without a warning. This is accepted as part of the additive approach.
- **CLI.** `--area x,y,w,h,colour[,angle]`: an optional sixth field in degrees, -180 to 180,
  with -180 read as 180. A bad value is a usage error: "angle must be a number of degrees from
  -180 to 180, got ...". The text report adds ", turned N degrees" to a turned area; the JSON
  report has `angle` on the area only when it is not 0. `visual_check` draws a turned area's
  outline turned about its centre; its crops are still of the unrotated box.
- **Not yet.** The page's colour estimate, the Find text overlap check and the drawn boxes still
  treat a loaded area as upright. They come with slice 3. (Done in slice 3; see "Rotated areas:
  the page".)

## Rotated areas: the page (2026-12-15)

Design: `docs/ROTATION-DESIGN.md` section 3 (slice 3). Choices made while building it that the
design does not spell out:

- **Turning past the image.** A turn never moves the box. The stored box (`x`, `y`, width and
  height) stays inside the image under today's rule for moves; turned corners that reach past the
  image are clipped by the check. Resizing a turned box is clamped the same way.
- **Resizing in the box's frame.** The drag is turned into the box's frame and rounded to whole
  pixels; the opposite edges stay where they are on screen, then the stored box is rounded to
  whole pixels, so an edge can drift by up to half a pixel.
- **Keys.** `]` turns clockwise and `[` anticlockwise. With Shift many layouts type `}` and `{`,
  so those count too. With Ctrl, Alt or Meta the keys are left to the browser and assistive
  technology.
- **Announcements.** Turning with the keys is announced, debounced. Turning with the handle or the
  field is not, as moves with the pointer and the position fields are not. An invalid angle is
  announced at once when the field is left ("Area 1 angle not changed. ..."). The overlap
  sentence uses the page's area numbers and names an area the turned one overlaps.
- **When the angle error shows.** A number out of range shows the error while typing. An empty or
  unfinished entry, such as "-", shows it only when the field is left, so typing a minus sign does
  not flash an error.
- **The angle field** takes a whole row of the position grid. The four position fields are now in
  a group named "Area N position and size", so the field can be named "Angle (degrees)".
- **The rotate handle** is round, with an arrow icon, 24 CSS px from the edge it sits outside,
  and kept inside the image like the resize handles.
- **Turned boxes** are clipped to the image while any area is turned, so the page never scrolls
  sideways; upright boxes are drawn exactly as before. The area number is drawn upright at the
  box's own top-left corner.
- **The colour estimate** of a turned area uses `estimate_area_colour`, which reads an upright
  copy (slice 1). Upright areas still use the old call. Find text and Add area use the
  separating-axis overlap test for turned areas.

## Explaining results on the page (2026-12-17)

Evidence: `docs/RUN-LOG.md` "2026-12-17: three local web images". Web only; core, thresholds and
the outline policy are unchanged.

- **A FAIL says why.** When an area fails because more of its background than the limit is below
  the threshold, the row and its measurement details say so: "FAIL: 45.76% of the background next
  to the text is below 4.5:1 (at most 5% may be)." The share, threshold and limit come from the
  report (`failing_pct`, `settings.threshold`, `settings.max_failing_pct`); the share is rounded
  to two decimals, as the Failing figure is, and the limit is shown as set.
- **The typical ratio is the middle value.** The row labels it "typical" and the details call it
  "Typical contrast (middle value)", so a FAIL beside a ratio above the threshold reads as
  intended.
- **An estimated colour that looks outlined can be confirmed.** The page replaces the report's
  `looks_outlined` message, which asked the user to set a colour that is already shown, with one
  that asks them to confirm it, and offers "Confirm this colour". Confirming is the same as
  typing the same hex: the estimated marker goes, `colour_estimated` is not saved, and the colour
  is trusted as a typed one is. The ticked-outline messages are unchanged.
- **A typed colour over the text-share limit says why** (2026-12-18). When a pass becomes
  unverified only because the colour covers more of the box than `max_text_share`, the row
  says: "This colour covers more than 40% of the box, so it may be the background, not the
  text. Draw the box a little larger, or check the colour." (reworded 2026-12-24, below). The limit is the report's
  (`settings.max_text_share`, added to the report settings for this; schema version 1, additive)
  and is shown as set. It is shown only for status `unverified`, reliability `low`, no reason
  code and a share above the limit; the core warning is unchanged. The advice was checked
  (`docs/CONFIRM-LIMIT-NOTE.md`, "Checking the advice"): a larger box lowers the share of a real
  text colour and raises that of a background colour, so it cannot turn a background into a
  pass. Narrow screens use 0.5rem gaps in the area row so the badge fits at 320 px in wide
  fonts.
- **Each cause of CAN'T CONFIRM says what was measured** (2026-12-24, wording only). For an estimated
  colour that is too close to call, the page gives the failing share and no longer says that setting the
  colour gives a result: the text-share limit can stop a typed colour too. The text-share message now gives
  the share measured and asks for a larger box that holds more of the background. The page replaces the
  core's message; the report and the CLI keep it. Texts: `docs/CANT-CONFIRM-WORDING.md`.
- **The 1.1 margin for estimated colours has no recorded reason** (noted 2026-12-24). `trust()` in
  `crates/contrasty-core/src/flat.rs` confirms a pass only when at most 5% of the background is below
  `CLOSE_FACTOR` (1.1) times the threshold. It came with gradient text on 2026-12-12 (cba171a). It guards
  against an estimate that is slightly off, but no note says why it is 1.1 and not another number. Do not
  read it as a tuned or tested value. Changing it needs a new registered experiment.
- **CAN'T CONFIRM for every measured result that cannot be confirmed** (2026-12-18). A result
  the core marks `unverified` (text-share limit, background too close, no matching pixels) now
  reads CAN'T CONFIRM, as estimated colours already did: the row badge and its name, the
  overall badge, the summary ("N can't confirm"), the canvas label, the CLI text and
  `cargo visual`. UNVERIFIED stayed by accident, not by choice. An area whose colour is not
  set, or not yet measured, keeps UNVERIFIED; it outweighs CAN'T CONFIRM in the overall result,
  and the summary adds "N unverified" only when there is one. The core status and reason codes,
  the JSON and the CLI `status:` line keep `unverified`.

- **A small fail of very thin typed text has a note** (2026-12-20). The verdict stays FAIL and no
  number changes; a line under the reason asks the user to check it by eye. It shows for a typed
  colour, text that was followed and is thin, and a failing share of up to 3 times the limit. Its
  code is `note: "thin_text_fail"` in the report (additive, omitted when there is none). It also
  shows on right FAILs, which the failing share cannot tell apart from blur
  (`docs/THIN-FAIL-NOTE-RESULT.md`).

## Showing contrast ratios (2026-12-17)

Evidence: `docs/RATIO-AUDIT.md` defect 1.

- **Ratios are cut down, never rounded up.** Every measured ratio is shown floored to two decimals:
  4.4985 shows 4.49:1, 4.542 shows 4.54:1, exactly 4.5 shows 4.50:1. So a ratio below a threshold
  never reads as equal to it or above it. This covers the typical ratio, the worst point, the
  failing-region rows, the area row's accessible name (it is the row's text) and the CLI output
  (`formatRatio` in `web/explain.js`, `ratio` in `crates/contrasty-cli/src/output.rs`). The page
  has no report export yet; one must use the same rule. The JSON report keeps full precision.
- Thresholds are settings, not measurements, and are shown as set. Percentages are unchanged.

## The colour of very thin text (2026-12-19)

- Text with strokes at most 1 deep gets a High colour only when that colour is within 12 per channel of the strongest text colour and at least 20% of the text pixels are too. Otherwise it is Low, with suggestions and a note on the page
- High-to-Low downgrades have their own limit, 10% of the right High results. Lost PASS and FAIL verdicts keep the 2% limit
- A right verdict that depended on a wrong High is neither a lost verdict nor a downgrade. It is listed separately
- Numbers: `docs/THIN-FIX-1-RESULT.md`. One wrong High on a held-out 60 px picture stays

## Typed gradients (2026-12-20)

Design: `docs/GRADIENT-TYPED-DESIGN.md`. Rules and results: "Typed gradients (G1)" in `docs/DETECTOR-EVAL.md`.

- **Reversed by Adam, 2026-12-20, before any code or run.** "Gradient text" above said that an area keeps one colour and the user cannot enter a gradient. The user will be able to give two colours and a direction.
- **Why.** 18 of 36 checks in `docs/GRADIENT-BASELINE.md` had no result, because the colour was only Low. Typing the gradient is the way round that.
- **What does not change.** The photo flow stays automatic, and a gradient that the app finds is still followed without any typing. An area with one colour works as before.
- **Order.** The core, WASM and command line first, scored by the registered rules. The page only if every rule holds. If one fails, the code is taken out again.
- **Stopped (2026-12-21).** The second and last round (option A, colour lost to the surroundings) held rules 1 to 5 but missed the held-out rule: on unseen drawn text only 70% of the readable neat boxes pass, because small letters drop. It was taken out again: `docs/GRADIENT-G1B-RESULT.md`. There is no third round, so an area keeps one colour.
- **Back for large letters only (2026-12-21).** Adam approved a new feature: a typed gradient is measured only when the tallest letter is at least 64 px tall in the image; smaller text is CAN'T CONFIRM, `gradient_text_too_small`, with its own message. Measurement: option A of round 2, unchanged. Every registered rule held, including a new drawn held-out set: `docs/GRADIENT-TYPED-LARGE-DESIGN.md` and `docs/GRADIENT-TYPED-LARGE-RESULT.md`. Core, WASM, CLI and areas file are in; the page followed on 2026-12-22 (`docs/GRADIENT-TYPED-LARGE-PAGE.md`). The report adds `tallest_letter_px` to `gradient` (additive, `schema_version` stays 1).
- **Not built (2026-12-20).** The first version missed two of its rules, on small text in JPEGs, and was taken out again: `docs/GRADIENT-G1-RESULT.md`. The decision itself still stands; what comes next waits for Adam.

## Showing a found gradient (2026-12-20)

- A gradient found from an estimated colour is shown as two colours with their places, not as one. The result names its weakest third. Nothing about the verdict or its numbers changed (`docs/GRADIENT-G2-RESULT.md`)
- The report has `gradient_parts` and the estimate has `text_colours`. Both are additive; `schema_version` stays 1
- "Not a gradient: use one colour" only changes what the page shows. The check still follows the gradient and the result says so
- An estimated colour is announced after its check, because the check can find a gradient that the estimate missed

## Two lines in one box (2026-12-23)

Rules and results: "Two lines in one box, round 2" in `docs/DETECTOR-EVAL.md` and `docs/SURE-TWO-LINES-2-RESULT.md`.

- **The bug.** When a box holds two lines in different colours, both are measured. A strong line then fails because of
  the faint line beside it.
- **The fix.** When the text found in the image is two flat colours, each reaching across half of the text and each in rows of
  its own, a pass or a fail becomes "can't confirm" (`other_text_in_area`). No number changes.
- **Blurred edges are left out.** A part wholly within 2 px of a stronger part is not a line, because blur gives thin strokes a
  colour of their own.
- **The cost.** About half of the right passes and a third of the right fails become "can't confirm" when the box holds part of
  a second line. The advice, one area for each line, is right there too.
- **Not fixed.** A faint line that the finder does not see can still give a wrong pass.
- **On the page (2026-12-24).** The result says "The box may hold part of another line of text. Draw one area for each
  line." Where it is shown and heard: `docs/TWO-LINES-WORDING.md`.

## Letters hidden behind bars that the finder took for text (2026-12-24)

Rules and results: "Letters hidden behind bars" and "adoption check" in `docs/DETECTOR-EVAL.md`,
`docs/SURE-HIDDEN-FOUND-RESULT.md` and `docs/SURE-HIDDEN-FOUND-ADOPT-RESULT.md`.

- **The bug.** Bars of nearly the text's colour behind the letters can be joined to the text by the finder. They are then
  never measured, and text that is partly hidden passes.
- **The fix.** The check of "Letters hidden by their own colour" now also looks at the text that the finder found, with the
  same limits. A pass becomes "can't confirm" (`letters_may_be_hidden`), also for an estimated colour. A fail stands.
- **Adopted outside its registered rule 1, by Adam.** The rule asked that none of the 14 known wrong passes stay, and 4
  stay. The fix shipped after a second check, registered first, held: on held-out pictures and the corpus it changed
  nothing, so it lost no right pass.
- **What it is known to do.** On the opened sets it stopped 58 wrong passes and lost no right pass. On the held-out
  pictures it stopped none of the 51 wrong passes with a typed colour.
- **Known gap, wrong PASS.** One JPEG picture, `trap-script-96-solid-photo-patch` (script letters, size 96, three bars),
  still passes with the boxes neat, tight, loose and shifted, typed and estimated. Its box `cut`, not one of the 14, does
  too. The bars supply over a quarter of the middle lines, so they count as the usual stroke
  (`docs/SURE-HIDDEN-FOUND-DIAGNOSIS.md`). Any picture where bars do that can pass wrongly.

## Text that depends on its outline, shadow or glow (2026-12-24)

Adds to "Outlined text (2026-12-12)". Evidence and W3C quotes: `docs/OUTLINE-DESIGN.md`.

- **Still never a pass or a fail.** Text the user marks as having an outline, shadow or glow stays "CAN'T CONFIRM". (Replaced on 2026-12-25 for a pass, see part 2 below.)
- **The page says when the text depends on the effect.** When the text colour has enough contrast close to the letters and not further
  out, the message says that without the effect it would not have enough contrast, and asks the user to check it by eye.
- **It does not say "fail".** WCAG technique G18 suggests a thin outline or a halo as a way to meet 1.4.3.
- **How the page knows.** The background is judged in rings, each 1 px further from the letters, from 3 px to a quarter of the letter
  height plus 3 px, also a little outside the box. A ring passes when at most 5% of it is below the required ratio. The message shows when the first ring
  passes and any later one fails. A ring needs at least 30 pixels and 20% of the first ring's.
- **What these rings do not decide.** They choose the message and nothing else. The status, ratios, failing share, regions and reason codes are as before.
  The pass of part 2 has rings of its own.
- **When it is not known, today's message stays:** letters under 24 px high, letters that are not clear (dropped shapes, a steep colour change, two lines, something that may
  hide letters, too much of the box in the text colour), text that is not one colour, a typed gradient, and an estimated colour until the user types or confirms it.
- **Outlines of 1 or 2 px are not seen.** They lie inside the 2 px that is never measured, and blur can hide one of 3 px. The message
  shows for none of the 9 outlined lines in the corpus, whose outlines are that thin or whose letters are too small.
- **The next line of text (Adam).** Outside the box, pixels in the text's colour and the 2 px round them are left out. Inside the box they count as failing. This is for
  the message only: the registered experiment for option C counts them everywhere.
- **It can be wrong.** A pale patch of picture a little way from the letters looks the same as the end of an effect, so the message asks for a check by eye.
- **Report.** An optional, additive `depends_on_effect: true`, left out otherwise. The report keeps its old `message`, and the page
  shows the new one. The CLI has no way to mark text as outlined, so its output is unchanged.
- **Status:** built (2026-12-24): `effect.rs` in core and `web/explain.js`. The NVDA and Orca check is still to do.

## A pass for text that does not need its effect (2026-12-25)

Part 2 of the section above. It is option C of `docs/OUTLINE-DESIGN.md`; experiment and results: "Text with an outline, shadow or glow" in `docs/DETECTOR-EVAL.md`.

- **A pass is possible when the effect is not needed.** The area must pass as it would without the mark, its letters must be clear, and the text colour must have
  enough contrast in every ring from 3 px to a quarter of the letter height plus 3 px, also a little outside the box. In a ring at most 5% may be below the required ratio.
- **A fail is not shipped (Adam).** It missed rule 2 on the held-out set: 2 wrong FAILs on text that a solid outline rescues, and none is allowed. Where option C would give
  a fail, the page keeps "CAN'T CONFIRM".
- **Everything else stays "CAN'T CONFIRM"**, including text that only its effect makes readable. For the rest the page now says when marked text can pass, in place of the
  old sentence that it never can. The page has the new words; the report's `message` keeps the old ones, because core was not changed for it.
- **Solid effects wider than the search distance count as background**, like a panel (decision 8). So text on an outline half a letter wide can pass although it fails against the picture
  without it (48 of 144 such checks in the held-out set).
- **Marked areas in a colour the user typed or confirmed only.** An estimate gives no pass. Neither does a colour picked from the low-confidence suggestions, until the
  user types or confirms it: a suggestion can be the outline's colour (confirmed by Adam). Areas that are not marked are unchanged.
- **The page offers "Confirm this colour" for a marked area with an estimate**, with a short hint, as for an estimate that looks outlined. It makes the colour a typed one. It is
  not offered while the page shows the two colours of a gradient.
- **Letters of at least 24 px**, the height that the development set chose. **The 40% text-share limit stays**, so a tight box round bold text gets no pass.
  Where only that limit stops a marked area, its row gives the same advice as for a typed colour: draw the box larger. The report cannot tell whether other things stop it too, so the page
  checks such an area again without the limit and shows the advice only if that is a pass. The result and the saved report are not changed.
- **A typed gradient** gets no pass here.
- **It can still be wrong.** Zero wrong PASSes in 1,260 held-out checks (about 200 pictures) allows a true rate of up to about 1.5%. The message asks for a check by eye.
- **Report.** The status is `pass`, with no reason and the additive note `effect_not_needed`. The page has the words. The request to the WASM module has an optional `suggested`,
  sent only for a marked area. The areas file is unchanged.
- **Status:** built (2026-12-25): `effect.rs` and `flat.rs` in core, `web/explain.js` and `web/results.js`. The NVDA and Orca check is still to do.

## Accessibility (WCAG 2.2 AA)

- The web UI targets WCAG 2.2 AA in light, dark and forced-colors modes. The success-criterion checklist, the automated coverage split and the pending manual audit live in `docs/ACCESSIBILITY.md`. That document states "targets WCAG 2.2 AA, manual audit pending"; no conformance is claimed.
- Accessibility is a standing requirement, not a retrofit: new UI work must keep every drag action (draw, move, resize) available without dragging (the Add area button, number inputs, arrow keys and Shift/Shift+Alt arrows), keep targets at least 24x24 CSS px, and keep the two-tone outlines and focus rings.
- Box outlines, the drag preview, resize handles and focus rings are two-tone (dark and light). A single status colour cannot be guaranteed to reach 3:1 against arbitrary image pixels; at least one of the two tones does. Status is also carried by an icon, text and a line style, never colour alone.
- Resize handles are real 24x24 CSS px buttons positioned over the canvas. Pointer drags start from those buttons; the keyboard resizes with Shift or Shift+Alt plus the arrow keys on a focused area box, or with the number inputs. Handles stay out of the tab order.
- The interactive canvas has `role="img"` with a label that states the image size, the number of areas and the overall result. The heatmap is decorative to assistive technology; each area renders a "Failing regions" table from the report regions (region number, position and size in image pixels, worst ratio, severity). The table never breaks words mid-word; at narrow widths a focusable, named wrapper scrolls it horizontally, and its first header shows `#` with the visually hidden word `Region` as the accessible name.
- Results use `role="status"` and errors use `role="alert"`. Live-region text is only rewritten when it changes, so the debounced final result is announced once instead of on every render. Keyboard moves and resizes use a separate polite live region with a 400 ms debounce and one message format, "Area X changed. Width W, height H, position x X0, y Y0."; the focused box's `aria-label` is updated on the same debounce, and deletes are announced immediately with the remaining count. Core errors are mapped to plain-language, actionable messages in `web/errors.js`.
- The text detection model panel uses a polite `role="status"` live region that is rewritten on state changes and at 0, 25, 50, 75 and 100 percent, so a progress tick does not announce on every chunk. The `<progress>` element has a visible label and a value text. The download confirmation is a native `<dialog>` with the heading focused on open and focus returned to the invoking button on close. The download, remove and cancel buttons are real buttons with names; cancel returns focus to the button that started the download. The panel never claims a compressed size it cannot know.
- Automated accessibility coverage: axe-core with the tags `wcag2a`, `wcag2aa`, `wcag21a`, `wcag21aa` and `wcag22aa` in empty, loaded, error, dark, forced-colors, 320 px, 200% zoom, focused-area-box, palette-disabled, palette-enabled, photographic-note, detector-idle, detector-dialog, detector-downloading, detector-ready and detector-error states, with zero violations and no disabled rules; a keyboard-only full-flow test; 24x24 target-size assertions; focus-indicator assertions; no-horizontal-overflow assertions; area-box keyboard tests for moves, resizes, step sizes, clamping, the standard announcement format, the live region's role, politeness, atomicity and initial presence, and delete focus; palette tests for the swatch names, shares and disabled state; and a dogfood test that measures UI text/background pairs with our own CLI at 4.5:1 or better. Criteria only covered by the manual audit are listed in `docs/ACCESSIBILITY.md`.

## APCA (Slice 7, not yet)

- Added as a toggle only after WCAG is verified on real images and the GUI exists
- APCA is polarity-aware and depends on font size and weight, so APCA mode needs those inputs; thresholds and bands are defined separately from WCAG
- Check the APCA licence terms before shipping; keep it in its own module with attribution
- Expected values come from published APCA test cases, not from our own code

## Testing and quality

- Expected values are hardcoded from published references (black on white = 21:1, `#777` on white about 4.48, `#767676` about 4.54, `#949494` about 3.03, `#999999` about 2.85), never computed by the code under test
- Fixtures are generated in code where practical; the CLI tests do not depend on ImageMagick
- CLI integration tests cover exit codes 0, 1 and 2, error side effects (no output file, inputs unchanged), heatmap pixels and input formats
- Property tests: ratio in [1, 21]; swapping foreground and background gives the same ratio; results stable across `--alpha-cutoff` on anti-aliased input; in flat mode every area pixel is exactly one of text, edge or background, failing regions only contain background pixels from inside their own area, `text_share` is in [0, 1], and a failing area is always `fail`
- Flat-mode reliability tests: unit tests for `text_share`, the reliability rule (text share and background proximity) and all four pass/fail x ok/low status combinations; generated fixtures for a high-text-share unverified area and a reliable failing area; manifest keys `status` (top level) and `reliability`/`status` (per area)
- Palette tests: unit tests for hand-computed shares, ties, the 0.1 percent cut-off, the lower `dominant_colours_with_min_share` cut-off, adjacent-bucket merging, determinism, `max_colours` and a single-colour image; property tests for shares in [0, 1], shares summing to at most 1, pixel counts summing to at most width x height, output length at most `max_colours` and non-increasing order; the fixture coverage table above; Playwright tests for the swatches on the parity, real and gradient images
- Detection tests: unit tests for the confidence boundaries, the padding basis (including the line's own median), the grouping expansions (including each component's own margin), the component height, the overlap rule, the per-channel tolerance, the fill and height bounds, the connectivity (U, pi and vertical-line shapes), the edge rows, the overlap retry and the deterministic output; property tests for proposals inside the image, no overlaps, the `max_proposals` cap and determinism; fixture tests for `text_rows` PNG and JPEG at qualities 75 and 85, the negative fixtures, the blind spot, the mixed-confidence fixture, the `mixed_sizes` two-size fixture, the `small_caption_1080x1920` below-cut-off fixture, the real image and the real-image pipeline; WASM unit tests for the JSON shape, the options and the errors; Playwright tests for the suggestions list, Add as area, Dismiss, Add all, the real image, the photographic warning, the no-text message and a keyboard-only run; axe states for suggestions with High and Low confidence, no suggestions and the photographic warning
- Mutation testing: `cargo mutants -p contrasty-core` must report zero unexplained missed mutants (equivalent mutants are excluded in `.cargo/mutants.toml` with a comment). The symmetric `+`/`-` neighbour visits in `group_indices`, `dominant_colours` and `detect::flood_fill` are excluded because they visit the same neighbour set in a different order, and the result is order-independent
- Mutation timeouts: `cargo mutate` exits non-zero only for missed mutants or errors. A mutant that makes the code hang is caught by the test suite (cargo-mutants kills it at the test timeout), so timeouts are counted as caught and listed separately rather than failing the run. Two `boxes_from_map` flood-fill mutants (`text_model.rs:323:38: replace && with ||` and `text_model.rs:323:41: delete !`) time out because they defeat the `!visited[neighbour]` guard and the loop has no visited check at pop; they are neither excluded nor guarded
- Test profiles: `[profile.test] opt-level = 1` speeds the normal suite, including the CLI binary the manifest suite runs. Mutation testing uses `[profile.mutants]` (inherits test, `opt-level = 0`) because every mutant rebuilds the crate and an optimised build triples that cost. `cargo mutate` passes `--profile mutants`
- Mutation exclusions are matched by function name where possible. The `group_components` prune `+` exclusion matches the column (`detect\.rs:\d+:71: ...`) rather than the line number, so a change above the function does not break it. A function-name-only exclusion would also hide the first `+` mutant, which is not equivalent
- Browser parity: the Playwright test compares the page's report JSON and heatmap pixels with the CLI for the same PNG and options; independent median values (11.50 and 2.01) are asserted separately
- Test schedule (2026-12-13): long runs happen once, at the end of a task, and evaluation sets only when text finding or colour logic changed. Repeated full runs took most of the time in five sessions. `AGENTS.md` "When to run what" has the list
- Browser unit tests: `web/tests/unit/*.test.js` run under `node --test` and are part of `cargo web-test`, before Playwright. They cover the pure area geometry and coordinate mapping
- Browser interaction tests: `web/tests/interaction.spec.js` covers drawing, moving, resizing (mouse and keyboard), multi-area pass/fail, deletion, overlap errors and input/canvas sync on the parity fixture at a known 2:1 display scale
- Browser accessibility: `web/tests/accessibility.spec.js` runs axe with the WCAG 2.2 AA tag set in the empty, two-area, error, dark, forced-colors, 320 px, 200% zoom, palette-disabled, palette-enabled and photographic-note states and requires zero violations with no disabled rules. `web/tests/accessible-interaction.spec.js` covers the keyboard-only flow, target sizes, focus indicators and 320 px overflow. `web/tests/palette.spec.js` covers the swatch names, shares and disabled state. `web/tests/dogfood.spec.js` checks UI text/background pairs with our own CLI. The coverage split and manual audit live in `docs/ACCESSIBILITY.md`
- Detector model tests: `web/tests/unit/detector-helpers.test.js` covers the pure progress, milestone, size, manifest-validation, support and error-mapping helpers with hand-computed values; `web/tests/unit/detector-manifest.test.js` recomputes every manifest byte count and SHA-256 from the served files and pins the committed model's size and checksum; `web/tests/detector.spec.js` covers no request before confirm, download/progress/cache/reload, cancel, tampered file, remove and `detectText` IoU against the hand-drawn labels; `web/tests/detector-accessibility.spec.js` runs axe in the idle, dialog, downloading, ready and error states
- Colour estimate UI tests: the page passes the full frame, because a crop matched it on only 32 of 34 labelled boxes (the crop helper and its tests were removed on 2026-12-12); `web/tests/estimate-ui.spec.js` covers the High pre-fill and marker, Low and None not set, Add all, editing and clearing, Save/Load, the announcement forms, axe and keyboard use; the real end-to-end estimate test reads the truth from `tests/corpus/colours.toml` and requires a High estimate within 16 per channel
- Definition of done, run in order:
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
  4. `cargo build -p contrasty-core --target wasm32-unknown-unknown`
  5. `cargo build -p contrasty-wasm --target wasm32-unknown-unknown`
  6. `cargo web-test`
  7. The "Mutation tests" workflow on GitHub, when `contrasty-core` changes. On a pull request it tests
     only the mutants on changed lines and is advisory: survivors are listed in the pull request and do not block
     merging (2026-12-22; before that it tested whole changed files and had to pass). It is not repeated locally. A
     weekly run covers the whole workspace, and survivors are reviewed there: only that run sees a weakened test or a
     change that affects code elsewhere
- Work one roadmap slice at a time and stop at the end of each for review

## One name for adding an area (2026-12-28)

Page only. The report on the old behaviour is in `docs/RUN-LOG.md`, "2026-12-28". "Add area" and "Add missing text" did
the same thing under two names, and the second sounded as if the app would find the text.

- **Both buttons say "Add area"** and have the same description, "Adds a box to the image for you to move over the text."
- **After a click** the new area is selected and open, its box is scrolled into view and has the focus, and the page says
  at once "Area N added. Drag it over the text, or move it with the arrow keys." The focus moves because the box can be
  moved and resized with the keyboard.
- **The first area is a small box too,** 30% by 15% of the image, like the later ones. A box over the whole image cannot be
  moved with the arrow keys and leaves no place for a second one. To check a whole image, draw or size the box to it.
- **No free space:** nothing is added, the focus stays on the button, and the page shows and says "No free space for a new
  area. Delete a box or make one smaller, then try again." The message goes when there is room.
- **A search that ends** leaves the focus and the open area alone while the user is on a box on the image.
- **Unchanged:** after a delete the focus goes to the "Add area" button in the header.

## Security headers and the policy (2026-12-30)

`netlify.toml` holds the headers, and `web/serve.mjs` reads them from there, so the browser tests run under the same
policy as the live site. `web/tests/security-headers.spec.js` runs the whole flow and fails on anything the policy blocks.

- **`X-Content-Type-Options: nosniff`:** the browser never guesses that a file is a script.
- **`Referrer-Policy: no-referrer`:** another site never learns which page a visitor came from.
- **`Permissions-Policy`:** turns off the camera, microphone, location and other device features. The page uses none.
- **`Content-Security-Policy`:** a second lock on "images never leave the device".

| Part | Why |
|---|---|
| `default-src 'self'` | Anything not named below comes from this site only |
| `script-src 'self' 'wasm-unsafe-eval'` | Scripts from this site only. The second value allows WebAssembly, not `eval` |
| `worker-src 'self'` | The workers are files of this site |
| `connect-src 'self'` | No request from a script can go to another host |
| `img-src 'self' data: blob:` | `data:` is the tab icon; `blob:` is for the image the user opens |
| `font-src 'self'`, `style-src 'self'` | Lexend and `styles.css`, both from this site |
| `object-src 'none'`, `base-uri 'self'`, `form-action 'self'` | No plug-ins, no changed base address, no form to another host |
| `frame-ancestors 'none'` | No other site can show the page inside its own |

**The app was changed to fit, not the policy.** Under this policy the old page lost its styles and Find text failed. So:

- The styles moved from `index.html` to `web/styles.css`, unchanged. No `'unsafe-inline'`.
- The check for module workers starts an empty file, `module-worker-check.js`, instead of a `blob:` script.
- The two small scripts of the model runtime (78 KB) are loaded from this site, not from `blob:` copies. The WASM file and
  the model still come from the browser's store. After a reload, the first search therefore needs the site to answer for
  those two scripts, unless the browser has them. The SHA-256 check at download does not cover the scripts that run.
- **A new runtime version must come with a new cache name.** The scripts and the stored WASM must be the same version. A
  unit test fails when one changes without the other.

**Not included:** `Strict-Transport-Security`, canonical address, Open Graph and sitemap wait for the domain. There is no
service worker.

## Restyle (2026-12-30)

Slice `restyle-1`, from Adam's mockup. Looks only: no word, control, announcement or tab stop changed.

- **One set of custom properties for each theme** in `web/styles.css`: colours, radius (cards 14 px, controls 9 px, pills
  round) and spacing. The theme still follows the system setting; there is no switch on the page.
- **Two values of the mockup were changed.** The border of "Delete" was under 3:1 (2.0 to 2.4:1). Dark `#8a3a42` became
  `#b0565f` and light `#d79a9d` became `#c06a70`, at least 3.19:1 and 3.38:1 on every surface.
- **Fail has a cross** beside the word, which replaces "Badges are words only" in "Calmer layout" for Fail alone. The reason
  for a Fail is a callout. The shapes are CSS masks in the theme's colours, so the badge still holds only its word.
- **The model card has an icon for its state:** a check when the model is stored, a download arrow when it is not or while it
  downloads, and a warning triangle when it failed or cannot run here. None while it is being checked. Never a ring: an empty
  one looked like a radio button.
- **"Remove model" and "Download text detection model"** in the footer look like buttons. They always were `<button>`s.
- **The colour error and the note about an estimate share one line.** While the error shows, the note is hidden from view; it is
  still in the description of the field.
- **The header has no logo and no chips** (Adam, after the first version). The tagline is under the title and the image status
  beside them, both as plain muted text. The tagline is 15 px, the smallest size of the type scale, not the 14 px asked for.
- **The unseen image status waits beside the title,** where it is later shown. Before, it jumped across the page when an
  image was opened, and that counted as layout shift.

## Agent workflow

- Zed with DeepSeek via OpenRouter; project instructions in the root `AGENTS.md`
- rust-skills is installed at `.agents/skills/rust-skills/`; treat it as read-only reference material, never edit it or run its scripts
- performance and core-web-vitals (Addy Osmani, https://github.com/addyosmani/web-quality-skills, MIT, unmodified) are installed in `.agents/skills/`, with symlinks in `.claude/skills/` for Claude Code; they are also read-only reference material and are not shipped with the app
- Where a generic rule from any of these skills conflicts with these decisions, these decisions win (for example, no real-user monitoring or analytics, no API keys, and no fonts or scripts loaded from another host)
