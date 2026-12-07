# Decisions

Settled design decisions for Frame Check. Read this before starting a slice. If a decision needs to change, ask first and then update this file.

## Scope and priorities

- Core use case: text over images. Show whether contrast passes, and where and how badly it fails
- Order: still images first (CLI, then browser UI via WASM), then APCA as a toggle, then video/animation/flash as Phase 2
- WCAG 2.x contrast comes first and must be solid before APCA is added
- Cargo workspace: `framecheck-core` (pure library), `framecheck-cli` (native binary), `framecheck-wasm` (WASM wrapper) and `framecheck-xtask` (workspace automation); `web/` is the browser UI
- Colour space: sRGB only. HDR and wide-gamut are out of scope

## Product constraints

These are standing product constraints. They apply to every slice, not only the one that introduces them. A slice that cannot meet them must stop and ask before proceeding.

- **No paid, metered or hosted services.** No LLM or AI API calls, no server-side processing, no accounts, no API keys and no analytics. The tool must stay free to use and free to run: a user must be able to build and run it without paying anyone or handing over data. Hosted inference, telemetry and account systems would each turn a free local tool into a metered or surveilled one, and would make the project's cost and privacy depend on a third party.
- **User images never leave the device.** No network request may carry image data or anything derived from it (pixels, crops, embeddings, hashes, filenames or reports). The value of the tool is that it can be pointed at unreleased designs, private screenshots and client work without that material being uploaded. This also keeps the tool usable offline and removes a whole class of data-handling obligations.
- **Any machine-learning model must run locally.** A model may run in the browser (WASM/WebGPU) or the desktop app, never on a server. It must be opt-in: nothing downloads or runs until the user asks. It must be a one-time cached download with a visible size, and it must be clearable so the user can reclaim the space. Its weights must be licensed for free commercial use. Record each model's licence and source in this file before it is used. Prefer classical (non-ML) methods whenever they are good enough, and compare any model against a classical baseline before adopting it, so a model has to earn its download, licence and maintenance cost.
- **Resource limits for any detection.** Cap the image side length before processing so a huge upload cannot exhaust memory or freeze the tab. Run heavy work in a Web Worker so the page stays responsive. Support cancel so a long run can be stopped. Never block the page, and show progress for downloads. These keep the tool usable on ordinary hardware and slow connections.
- **Honest UI wording.** The interface must say plainly what is downloaded and what runs on the user's device. A user should never have to guess whether an image was uploaded or a model was fetched. This follows from the privacy and opt-in constraints: the promises are only real if the UI states them.
- **Permissive dependencies only.** New dependencies must use MIT, Apache-2.0 or BSD licences. List any new dependency's licence in this file. Copyleft or unclear licences would restrict how the tool can be redistributed and used commercially, which conflicts with keeping it free to use and free to run.

## Toolchain and CI

- Toolchain is pinned in `rust-toolchain.toml` (currently 1.100.1, with rustfmt, clippy and the wasm32-unknown-unknown target); CI reads the same file, with no floating `stable`
- Upgrades are a deliberate, separate commit that also fixes any new lints
- Use `as_chunks::<4>()` for RGBA pixel iteration with an explicit empty-remainder assertion (clippy `chunks_exact_to_as_chunks`)
- Never use `#[allow]` or change lint config to make a check pass; ask first

## framecheck-core boundary

- Raw RGBA buffers in; findings, reports and buffers out
- No filesystem, no `std::process`, no threads, no `Instant`/`SystemTime`
- No `image` crate and no ffmpeg; PNG/JPEG decoding and PNG encoding live in the CLI (and the browser later)
- `std::time::Duration` is fine; `Instant` and `SystemTime` are not
- `serde` derives on report structs are allowed in core (WASM-safe); `serde_json` is CLI-only
- Enforced with `clippy.toml` (disallowed types and methods), denied in core and allowed in the CLI
- CI builds core for `wasm32-unknown-unknown`
- Region grouping, severity bands, heatmap rendering and report structures live in core so the browser can reuse them
- The flat report builder (`report::build_flat_report`) lives in core and is the only builder; the CLI and WASM both call it so the JSON schema cannot drift
- Parallelism (rayon, threads) lives in the CLI driver only
- The contrast calculation lives in one place, so another contrast model can be added later without touching callers

## Types

- `Frame<'a>` borrows `&'a [u8]` RGBA, validated with checked arithmetic, and carries `timestamp: f64` seconds (0.0 for stills)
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
- Solid opaque text only: the image is treated as opaque RGB and its alpha channel is ignored (no compositing onto white). Outlines, shadows and gradient text are out of scope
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
- An invalid request (overlap, out of bounds, no text pixels, bad settings) leaves the last good report and heatmap on screen, marks the overall and per-area results stale (85% opacity, dashed border, a visible note), and puts the message in the `role="alert"` element. The image is never cleared.
- Settings: the large-text checkbox sets the threshold to 3.0, otherwise 4.5. After the first successful run, the advanced text tolerance, edge radius and max failing percentage inputs are filled from `report.settings`. `max_text_share` is not part of `FlatReportSettings` and is deliberately left blank and omitted from the request, which means the core default; this avoids duplicating the constant in JavaScript. Threshold 3.0/4.5 is duplicated because it is the UI's WCAG large-text choice, not a core default.
- The heatmap is drawn over the image with a show/hide toggle and an opacity slider. A hidden `<canvas id="heatmap">` keeps the raw heatmap pixels for the CLI parity test. Area outlines use status colour plus a line style: solid for pass, dashed for fail, dotted for unverified, and a neutral dash for unknown. Box labels show the area number.
- Accessibility is tested with `@axe-core/playwright` (pinned to 4.11.0, which supports the CI's Node 20) in three states: empty, two areas with results, and an error. Zero violations are required and no rules are disabled. Status badges always combine an icon and text, never colour alone.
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

- **Suggestions, never silent results.** `framecheck_core::detect::propose_text_areas` only proposes. Nothing is measured and no area is added until the user accepts a suggestion. The page never adds an area on load or on search; the user presses "Add as area", "Add all", or dismisses.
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
- **Corpus.** Twelve of the author's real 1280x720 images, four of them held out for the large-text refinement (`photo-contrast-4.jpg` to `photo-contrast-7.jpg`), three of them the same photo with different text treatments, plus six generated fixtures. The per-tag figures are means over a few images and are indicative, not statistically strong.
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
- **Post-process parameters.** `boxes_from_map` defaults to the PaddleOCR values chosen in `docs/DETECTOR-EVAL.md`: pixel threshold 0.3, box threshold 0.6, unclip ratio 1.5. The other filters are named constants with comments: minimum component side 2 map pixels, minimum box side 3 original pixels, maximum box area 0.9 of the image, maximum aspect 50. Boxes are clamped to the original image and sorted by `y` then `x`; the result is deterministic. Invalid lengths, zero dimensions, NaN and infinities return a `TextModelError` instead of panicking.
- **Line-merge finding.** The old rule measured both the vertical centre tolerance and the horizontal gap against the taller box. On `photo-contrast-7.jpg` the model emits three line boxes plus a 92.7 x 340.9 tall vertical box at x 264, y 69. The tall box's half-height (170 px) and 1.5x height (511 px) let it absorb all three line boxes, producing the single 920 x 361 box. The core now measures the horizontal gap against the **shorter** box and keeps the vertical tolerance based on the taller box. That still merges the small 23 x 18 fragment into its line on `photo-contrast-6.jpg`, but it refuses the 390 px reach of the tall vertical box on `photo-contrast-7.jpg`. The rule is general, not tuned to one image: it is a single conservative reference change, it only ever removes merges, and it leaves every other real image and every synthetic fixture unchanged. Real-image means move from recall@0.5 0.833 / recall@0.3 0.875 / precision@0.3 0.875 to 0.917 / 0.958 / 0.938. The tall vertical box remains a false box on that image (precision 0.75); the fix does not invent the missing detections. The per-image before/after table is in `docs/DETECTOR-EVAL.md`.
- **Prototype vs core.** The evaluation prototype `tools/detector-eval/node/paddle_detect.mjs` keeps the old taller-box rule so the reported evaluation figures stay reproducible. The shipped core uses the shorter-box rule. The only parity fixture in the core (`crates/framecheck-core/tests/fixtures/parity-photo-contrast-2-crop.gray`) contains a single component, so the two rules cannot differ there; it is a parity check against the prototype, not ground truth.

## Detector model hosting and runtime (Slice 5c.2-2b)

- **The model is committed and served from this origin.** `web/models/PP-OCRv6_tiny_det.onnx` is the PP-OCRv6 tiny DBNet detector (Apache-2.0, <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx>), 1,780,590 bytes, SHA-256 `193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8`. `web/models/README.md` records the source, licence, checksum and size; `web/models/LICENSE-APACHE-2.0.txt` and `web/models/NOTICE` carry the licence and attribution. The checksum is pinned in `web/tests/unit/detector-manifest.test.js` and in the build-time manifest. No third-party request is made at runtime.
- **Runtime: `onnxruntime-web` 1.31.1 (MIT), exact-pinned.** It is a `dependencies` entry in `web/package.json` and the lockfile is committed. The app uses the base `ort-wasm-simd-threaded.wasm` (14,848,852 bytes), the smallest of the four WASM builds in the package, with `numThreads = 1` and `proxy = false`. Single-threaded WASM needs no cross-origin isolation and no `SharedArrayBuffer`; the base build is the one measured in `docs/DETECTOR-EVAL.md`.
- **Generated vendor folder, never committed.** `cargo web` and `cargo web-test` copy `ort.wasm.min.mjs`, `ort-wasm-simd-threaded.mjs`, `ort-wasm-simd-threaded.wasm` and the MIT licence into `web/vendor/`, then write `web/vendor/manifest.json` from the real bytes (role, URL, byte count, SHA-256, total). `web/vendor/` is gitignored. If `npm ci` has not been run, the copy fails with a message that says to run it. The manifest is the single source for the download list and the visible size; a unit test recomputes every byte count and checksum from the files.
- **Cache Storage, versioned.** The model and runtime are stored in the cache `framecheck-detector-v1`, together with the manifest. `modelStatus` reads the manifest from the cache, so a reload shows "ready" without a network request. `downloadModel` verifies every SHA-256 before it stores anything; an abort leaves nothing stored; a storage quota failure deletes the partial cache and reports it. `removeModel` deletes the cache. If Cache Storage is missing, the model still runs but is only held in memory for the session, and the UI says so. The `-v1` suffix is deliberate: shipping a new model or runtime version needs a new cache name and an explicit clean-up of the old cache. That clean-up is not built yet.
- **Compression is the server's job.** The raw total is 16,707,905 bytes (16.7 MB): 14,927,315 bytes of runtime plus the 1,780,590-byte model. `docs/DETECTOR-EVAL.md` measured 3,962,807 bytes with brotli and 5,415,445 with gzip. The app must be served with compression for `.wasm`, `.mjs` and `.onnx` (brotli preferred, gzip acceptable). The UI shows the raw total computed from the manifest and says "usually about 4 MB with compression"; it never claims a compressed size it cannot know.
- **Detection runs off the page.** The main thread caps the longer side at 960 px with `detector_input_size`, resizes with a canvas, and calls `prepare_detector_input`. A module Worker (`web/detector-worker.js`) loads onnxruntime-web from object URLs built from the cached bytes, runs the model, and returns the probability map. The main thread calls `detector_boxes` and returns boxes in original image pixels. The Worker is created lazily, only after the model is ready. Cancel terminates the Worker (a run cannot be interrupted) and the next call recreates it. No image data or derived data is sent anywhere; every request is to this origin.
- **New build-only dependencies.** `sha2` 0.10 (MIT OR Apache-2.0) is used by `framecheck-xtask` to compute the manifest checksums, with its transitive `digest`, `block-buffer`, `crypto-common`, `cpufeatures`, `generic-array` (MIT), `typenum` and `version_check` (all MIT OR Apache-2.0). `onnxruntime-web` 1.31.1 (MIT) is the runtime; its transitive dependencies are `onnxruntime-common` (MIT), `flatbuffers` and `long` (Apache-2.0), `protobufjs` and its `@protobufjs/*` packages (BSD-3-Clause), `platform` (MIT) and `guid-typescript` (ISC). ISC is permissive and OSI-approved but outside the literal MIT/Apache-2.0/BSD list; it is recorded here rather than hidden. None of this touches `framecheck-core`; the runtime is shipped, the Rust crates are build-only.

## Find text on photos (Slice 5c.2-2c)

- **Two buttons, an explicit choice.** "Find text automatically" is unchanged: it runs `propose_text_areas` first, keeps the Slice 5c.1 behaviour on a flat graphic, and only offers or runs the local model when the classical pass returns the photographic outcome (`flat_graphic: false`, no proposals). A second button, "Find text with the text detection model", always runs the model and never runs the classical detector. It works on any image, including one the check calls a flat graphic. This is an explicit user choice, not a new heuristic: the classical check calls every real photo in the corpus a flat graphic (see `docs/DETECTOR-EVAL.md`), so routing on that check alone would strand the main use case. The explicit button shares the inline prompt, consent dialog, download-then-run-once, status messages, cancel, second-press handling, suggestions wording, permanent note and colour-not-set behaviour with the automatic flow.
- **Opt-in download from either flow.** When the model is not downloaded, the inline message under the buttons says what is needed: the automatic flow says the image looks like a photo and that finding text on photos needs the text detection model; the explicit flow says finding text with the text detection model needs the model. Both use the same inline region and the same consent dialog with the same wording and sizes; no model file is requested before the user confirms. If `detectorSupport()` says the browser cannot run the model, the inline message gives the reason and says the user can still draw areas themselves; no download button is shown.
- **Automatic run when ready.** When the model is stored, either flow runs detection automatically. The inline polite live region says "Preparing image", then "Looking for text on this device". A Cancel detection button is available while it runs; cancelling announces "Detection cancelled. Nothing changed." and leaves the suggestions and areas untouched. A second press while a run is in progress is ignored: both find buttons are disabled and `aria-describedby` points at the run status.
- **Download then run once.** A successful download started from this flow runs detection once automatically and announces the result. A download started from the model panel does not start a detection.
- **Errors are specific.** Unsupported browsers get the support reason and the manual fallback. A `missing` error from `detectText` resets the model panel to "not downloaded" and says the files are missing. Worker failures and an image too small get their own messages. The page never blocks: detection runs in the existing module Worker, and the main thread only resizes the image and prepares the tensor.
- **Suggestions, not results.** Model boxes go into the existing Suggestions list and behave like the classical ones: Add as area, Dismiss, Add all, Dismiss all, keyboard use and the same focus moves. Each item says "from the text detection model". No probability or confidence number is shown, and the score is not used for anything. Boxes are used as returned (the evaluation found no benefit from padding) and clamped to the image.
- **Permanent note.** Whenever model suggestions are shown, the list carries: "These suggestions are a starting point. They can miss text or cover only part of a long line, especially very large text. Check each one before relying on it." The no-text message is "No text found. That does not mean the image passes: add areas yourself where there is text." Neither message claims accuracy or completeness.
- **Classical suggestions point to the model.** When "Find text automatically" shows classical suggestions, a short note under the list says: "If this image is a photo, try Find text with the text detection model." It is shown only when there is at least one classical suggestion, and it is hidden for model suggestions and for the no-text state. It does not call the suggestions results and does not claim the model is accurate.
- **Text colour not set.** A model box carries no text colour. The web area model now allows `colour: null`, meaning "text colour not set". An area added from a model suggestion starts in that state: the area result shows UNVERIFIED and "Set the text colour for Area N to check it.", the colour field is empty with the placeholder "Not set", and the area is left out of the analysis request. No colour is guessed and no contrast is measured for it. The overall status is fail if any measured area fails, otherwise unverified if any area has no colour, otherwise pass. Setting a colour (typing a hex value or using the picker) puts the area into the request and the normal analysis runs. Clearing the colour field returns the area to the not-set state. The core report still covers only the coloured areas; the page maps report indices back to the coloured subset and shows the uncoloured areas as unverified.
- **Areas JSON round-trips the state.** `buildAreasFile` writes `"colour": null` for an area whose colour is not set, and `parseAreasFile` accepts `null` as that state. `schema_version` stays `1`: the change is additive, old files with hex colours still load, and a missing `colour` is still rejected. The file still contains no pixels and makes no network request.
- **`detectText` accepts the canvas.** `detectText(source, width, height, options)` accepts the canvas or `ImageBitmap` the page already holds, plus its image-pixel size. It draws that source straight to the small detector canvas, so a large photo is not copied into a full-size `ImageData` first. The older `detectText(imageData, options)` form still works. The `detector_input_size` cap is unchanged.
- **No core change.** This slice changes only the web modules and tests. `framecheck-core` and `framecheck-wasm` are unchanged, so no mutation run is required. The model, runtime, cache name, manifest and licences from 5c.2-2b are unchanged. The corpus classification table is a measurement of the existing core check, not a core change.

## Immediate analysis on blur (Slice 5c.2-2c)

- **The `change` event commits on blur.** The area number and colour inputs listen for `change` as well as `input`. The browser fires `change` when the value is committed, which for these inputs is on blur (or Enter). The handler now calls `scheduleAnalysis({ immediate: true })` instead of waiting for the 150 ms debounce. The user has finished editing and moved focus, so the extra delay has no benefit.
- **No double analysis.** `scheduleAnalysis` clears any pending timer before it sets a new one, so an `input` event that already scheduled a debounced run is replaced by the immediate run. `runAnalysis` also returns early when the serialised request equals `state.lastRequestJson`, so even a repeated commit with the same values does not call the core again.
- **No extra work when the value is unchanged.** The browser does not fire `change` when the value is the same as it was when the control gained focus. Blurring an unchanged field therefore schedules nothing. If a `change` did fire with identical values, the request comparison above would still return before `analyse_flat`. `web/tests/blur-analysis.spec.js` proves the unchanged case by changing a setting without dispatching an event and asserting that an unchanged blur leaves the report's threshold unchanged.

## Accessibility (WCAG 2.2 AA)

- The web UI targets WCAG 2.2 AA in light, dark and forced-colors modes. The success-criterion checklist, the automated coverage split and the pending manual audit live in `docs/ACCESSIBILITY.md`. That document states "targets WCAG 2.2 AA, manual audit pending"; no conformance is claimed.
- Accessibility is a standing requirement, not a retrofit: new UI work must keep every drag action (draw, move, resize) available without dragging (the Add area button, number inputs, arrow keys and Shift/Shift+Alt arrows), keep targets at least 24x24 CSS px, and keep the two-tone outlines and focus rings.
- Box outlines, the drag preview, resize handles and focus rings are two-tone (dark and light). A single status colour cannot be guaranteed to reach 3:1 against arbitrary image pixels; at least one of the two tones does. Status is also carried by an icon, text and a line style, never colour alone.
- Resize handles are real 24x24 CSS px buttons positioned over the canvas. Pointer drags start from those buttons; the keyboard resizes with Shift or Shift+Alt plus the arrow keys on a focused area box, or with the number inputs. Handles stay out of the tab order.
- The interactive canvas has `role="img"` with a label that states the image size, the number of areas and the overall result. The heatmap is decorative to assistive technology; each area renders a "Failing regions" table from the report regions (region number, position and size in image pixels, worst ratio, severity). The table never breaks words mid-word; at narrow widths a focusable, named wrapper scrolls it horizontally, and its first header shows `#` with the visually hidden word `Region` as the accessible name.
- Results use `role="status"` and errors use `role="alert"`. Live-region text is only rewritten when it changes, so the debounced final result is announced once instead of on every render. Keyboard moves and resizes use a separate polite live region with a 400 ms debounce and one message format, "Area X changed. Width W, height H, position x X0, y Y0."; the focused box's `aria-label` is updated on the same debounce, and deletes are announced immediately with the remaining count. Core errors are mapped to plain-language, actionable messages in `web/errors.js`.
- The text detection model panel uses a polite `role="status"` live region that is rewritten on state changes and at 0, 25, 50, 75 and 100 percent, so a progress tick does not announce on every chunk. The `<progress>` element has a visible label and a value text. The download confirmation is a native `<dialog>` with the heading focused on open and focus returned to the invoking button on close. The download, remove and cancel buttons are real buttons with names; cancel returns focus to the download button. The panel never claims a compressed size it cannot know.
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
- Mutation testing: `cargo mutants -p framecheck-core` must report zero unexplained missed mutants (equivalent mutants are excluded in `.cargo/mutants.toml` with a comment). The symmetric `+`/`-` neighbour visits in `group_indices`, `dominant_colours` and `detect::flood_fill` are excluded because they visit the same neighbour set in a different order, and the result is order-independent
- Mutation timeouts: `cargo mutate` exits non-zero only for missed mutants or errors. A mutant that makes the code hang is caught by the test suite (cargo-mutants kills it at the test timeout), so timeouts are counted as caught and listed separately rather than failing the run. Two `boxes_from_map` flood-fill mutants (`text_model.rs:323:38: replace && with ||` and `text_model.rs:323:41: delete !`) time out because they defeat the `!visited[neighbour]` guard and the loop has no visited check at pop; they are neither excluded nor guarded
- Test profiles: `[profile.test] opt-level = 1` speeds the normal suite, including the CLI binary the manifest suite runs. Mutation testing uses `[profile.mutants]` (inherits test, `opt-level = 0`) because every mutant rebuilds the crate and an optimised build triples that cost. `cargo mutate` passes `--profile mutants`
- Mutation exclusions are matched by function name where possible. The `group_components` prune `+` exclusion matches the column (`detect\.rs:\d+:71: ...`) rather than the line number, so a change above the function does not break it. A function-name-only exclusion would also hide the first `+` mutant, which is not equivalent
- Browser parity: the Playwright test compares the page's report JSON and heatmap pixels with the CLI for the same PNG and options; independent median values (11.50 and 2.01) are asserted separately
- Browser unit tests: `web/tests/unit/*.test.js` run under `node --test` and are part of `cargo web-test`, before Playwright. They cover the pure area geometry and coordinate mapping
- Browser interaction tests: `web/tests/interaction.spec.js` covers drawing, moving, resizing (mouse and keyboard), multi-area pass/fail, deletion, overlap errors and input/canvas sync on the parity fixture at a known 2:1 display scale
- Browser accessibility: `web/tests/accessibility.spec.js` runs axe with the WCAG 2.2 AA tag set in the empty, two-area, error, dark, forced-colors, 320 px, 200% zoom, palette-disabled, palette-enabled and photographic-note states and requires zero violations with no disabled rules. `web/tests/accessible-interaction.spec.js` covers the keyboard-only flow, target sizes, focus indicators and 320 px overflow. `web/tests/palette.spec.js` covers the swatch names, shares and disabled state. `web/tests/dogfood.spec.js` checks UI text/background pairs with our own CLI. The coverage split and manual audit live in `docs/ACCESSIBILITY.md`
- Detector model tests: `web/tests/unit/detector-helpers.test.js` covers the pure progress, milestone, size, manifest-validation, support and error-mapping helpers with hand-computed values; `web/tests/unit/detector-manifest.test.js` recomputes every manifest byte count and SHA-256 from the served files and pins the committed model's size and checksum; `web/tests/detector.spec.js` covers no request before confirm, download/progress/cache/reload, cancel, tampered file, remove and `detectText` IoU against the hand-drawn labels; `web/tests/detector-accessibility.spec.js` runs axe in the idle, dialog, downloading, ready and error states
- Definition of done, run in order:
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
  4. `cargo build -p framecheck-core --target wasm32-unknown-unknown`
  5. `cargo build -p framecheck-wasm --target wasm32-unknown-unknown`
  6. `cargo web-test`
  7. `cargo mutate` — required when `framecheck-core` changes; run
     `cargo mutate --full` before merging a slice that changes core, or when
     asked. Slices that do not touch core skip mutants
- Work one roadmap slice at a time and stop at the end of each for review

## Deferred to Phase 2 (video and flash)

- Video via `ffmpeg`/`ffprobe` raw RGBA pipe: read until the buffer is full, drain stderr, clear error if ffmpeg is missing; text mask and solid opacity computed once from the overlay
- Timeline merging of failing frames lives in core; frame sampling applies to contrast only
- Flash analyser is a screening tool, not formal certification: opposing luminance transitions of at least 10%, more than 3 flashes per second fails, tile-based area approximation, full frame rate
- Tests needing ffmpeg skip locally but fail when `CI` is set

## Agent workflow

- Zed with DeepSeek via OpenRouter; project instructions in the root `AGENTS.md`
- rust-skills is installed at `.agents/skills/rust-skills/`; treat it as read-only reference material, never edit it or run its scripts
- Where a generic rust-skills rule conflicts with these decisions, these decisions win
