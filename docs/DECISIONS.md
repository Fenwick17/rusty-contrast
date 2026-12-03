# Decisions

Settled design decisions for Frame Check. Read this before starting a slice. If a decision needs to change, ask first and then update this file.

## Scope and priorities

- Core use case: text over images. Show whether contrast passes, and where and how badly it fails
- Order: still images first (CLI, then browser UI via WASM), then APCA as a toggle, then video/animation/flash as Phase 2
- WCAG 2.x contrast comes first and must be solid before APCA is added
- Cargo workspace: `framecheck-core` (pure library) and `framecheck-cli` (native binary); `framecheck-wasm` and `web/` later
- Colour space: sRGB only. HDR and wide-gamut are out of scope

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
- Known limitation: text/background separation is colour-based, so a background close to the text colour is misclassified as text and never measured. The verdict can still be correct while the measured numbers understate the problem. A fix is planned as Slice 4c, before merging
- Automatic text detection (OCR) is out of scope for now

## APCA (Slice 7, not yet)

- Added as a toggle only after WCAG is verified on real images and the GUI exists
- APCA is polarity-aware and depends on font size and weight, so APCA mode needs those inputs; thresholds and bands are defined separately from WCAG
- Check the APCA licence terms before shipping; keep it in its own module with attribution
- Expected values come from published APCA test cases, not from our own code

## Testing and quality

- Expected values are hardcoded from published references (black on white = 21:1, `#777` on white about 4.48, `#767676` about 4.54, `#949494` about 3.03, `#999999` about 2.85), never computed by the code under test
- Fixtures are generated in code where practical; the CLI tests do not depend on ImageMagick
- CLI integration tests cover exit codes 0, 1 and 2, error side effects (no output file, inputs unchanged), heatmap pixels and input formats
- Property tests: ratio in [1, 21]; swapping foreground and background gives the same ratio; results stable across `--alpha-cutoff` on anti-aliased input; in flat mode every area pixel is exactly one of text, edge or background, and failing regions only contain background pixels from inside their own area
- Mutation testing: `cargo mutants -p framecheck-core` must report zero unexplained missed mutants (equivalent mutants are excluded in `.cargo/mutants.toml` with a comment)
- Definition of done, run in order:
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
  4. `cargo build -p framecheck-core --target wasm32-unknown-unknown`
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
