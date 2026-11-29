# Decisions

Settled design decisions for Frame Check. Read this before starting a slice. If a decision needs to change, ask first and then update this file.

## Scope and structure

- CLI first; the browser (WASM) version and a Tauri desktop app come after Slice 4 works natively
- Cargo workspace: `framecheck-core` (pure library) and `framecheck-cli` (native binary); `framecheck-wasm` and `web/` later
- Rust toolchain pinned in `rust-toolchain.toml` (currently 1.100.1), edition 2024; no MSRV pinning beyond the toolchain file
- Colour space: sRGB only. HDR and wide-gamut are out of scope

## framecheck-core boundary

- Raw RGBA buffers in, findings and buffers out
- No filesystem, no `std::process`, no threads, no `Instant`/`SystemTime`
- No `image` crate and no ffmpeg; PNG decoding/encoding and video decoding live in the CLI
- `std::time::Duration` is fine; `Instant` and `SystemTime` are not
- Enforced with `clippy.toml` (disallowed types and methods), denied in core and allowed in the CLI
- CI builds core for `wasm32-unknown-unknown`
- Timeline merging, heatmap rendering and report data structures live in core so the browser can reuse them
- Parallelism (rayon, threads) lives in the CLI driver only

## Types

- `Frame<'a>` borrows `&'a [u8]` RGBA, validated with checked arithmetic, and carries `timestamp: f64` seconds (0.0 for stills)
- `Finding` is a shared enum (`Contrast`, `Flash`); `Analyser::finish` takes `&mut self`
- Use concrete analyser types in the pipeline; add `dyn` only if a heterogeneous collection is genuinely needed
- All colour maths in f64; compare unrounded values, display to 2 decimal places

## Contrast method (Slice 1)

- The text layer contains text only (no panels or boxes behind the text)
- The layer's **solid opacity** is the 95th percentile of alpha among pixels with alpha > 0. Fully opaque text gives 1.0; a layer exported at 80% opacity gives 0.8
- A pixel is text if its alpha >= `alpha_cutoff * solid_opacity` (default cutoff 0.5, configurable with `--alpha-cutoff`). The cutoff keeps its meaning as a fraction of the intended opacity
- Composite every text pixel at the solid opacity, not at its own alpha, then compare the composited text colour against the background pixel underneath it
- Compositing at the solid opacity avoids anti-aliased edge pixels scoring artificially low ratios: an edge pixel is part of the glyph, not a lighter version of it. Without this, worst/p05 ratios depend on `--alpha-cutoff` and thin text can falsely fail
- The "background underneath" is a proxy for the surrounding background the viewer compares against
- Reported stats: worst ratio, 5th-percentile ratio, median, % failing, text pixel count, solid opacity
- Percentile and median use `total_cmp` (or `select_nth_unstable_by`); luminance maths cannot produce NaN, asserted in a test

## Pass/fail and exit codes

- Threshold: 4.5 by default, 3.0 with `--large-text`, or `--threshold <ratio>` (1.0 to 21.0, conflicts with `--large-text`)
- A ratio exactly at the threshold passes
- Fail (exit 1) if the % of text pixels below the threshold is strictly greater than `--max-failing-pct` (default 5)
- The 5th-percentile ratio is reported as information; it does not decide pass/fail separately
- Exit codes: 0 pass, 1 findings, 2 usage or IO error
- A check that examines nothing must not pass: zero text pixels is exit 2 with a clear message
- Dimension mismatch between background and text layer is exit 2 with both sizes in the message; no offset support yet
- Output: human-readable summary to stdout, errors to stderr; JSON arrives in Slice 4

## Heatmap (Slice 2)

- Pure function in core: composited frame plus failure mask in, RGBA buffer out
- Failing text pixels are tinted red by blending toward pure red at a fixed, named strength (`HEATMAP_STRENGTH = 0.65`); passing pixels stay byte-identical to the composited frame
- The blend target is pure red `(255, 0, 0)`: the red channel moves toward 255, green and blue toward 0
- CLI encodes to PNG only; the format comes from the file extension, other extensions are exit 2
- Refuse to write if the output path is the same file as an input (canonicalised where possible)
- Written on both pass and fail; never written on an exit 2 error, and no partial file is left behind
- The PNG is encoded in memory first, then written to a temporary file in the same directory and renamed into place; the temporary file is removed on error
- The heatmap path is printed to stdout next to the summary

## Video pipeline (Slice 3 onwards)

- Shell out to `ffmpeg`/`ffprobe`, piping raw RGBA frames
- Loop until each frame buffer is completely filled (short reads are normal on pipes)
- Drain ffmpeg's stderr so it can't block
- Clear error when ffmpeg is missing
- Frame sampling applies to contrast only; flash detection runs at full frame rate
- If frames are skipped, timestamps must map back to source time

## Flash analyser (Slice 7)

- Screening tool, not formal certification; the docs and report must say so
- Count opposing luminance transitions of at least 10% relative luminance; more than 3 flashes in any one-second window fails
- Area rule approximated with tile-based counting; red flashes use a saturated-red measure
- Frame timestamps are required (variable frame rate must not break the maths)

## Testing and quality

- Test against published WCAG reference values (black on white = 21:1, `#777` on white is about 4.48, `#767676` about 4.54, `#949494` about 3.03), not values the code produced itself
- Generate fixtures in code where practical
- CLI integration tests cover exit codes 0, 1 and 2
- Definition of done, run in order:
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
  4. `cargo build -p framecheck-core --target wasm32-unknown-unknown`
- Never weaken lints, tests, `clippy.toml` or CI config to make a check pass; ask first
- The toolchain is pinned in `rust-toolchain.toml`, and CI reads the version from that file. Upgrading the toolchain is a deliberate, separate commit that also fixes any new lints; never bump it as a drive-by change
- Work one roadmap slice at a time and stop at the end of each for review

## Agent workflow

- Zed with DeepSeek via OpenRouter; project instructions in the root `AGENTS.md`
- rust-skills is installed at `.agents/skills/rust-skills/`; treat it as read-only reference material, never edit it or run its scripts
- Where a generic rust-skills rule conflicts with these decisions, these decisions win
