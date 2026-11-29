# Frame Check: Roadmap

A Rust CLI that analyses images and video for accessibility problems that are hard to spot by eye:

1. **Contrast**: text and animated overlays over images or video (WCAG 2.x, optionally APCA)
2. **Flashing**: rapid luminance and red flashes that can trigger photosensitive seizures

Both analysers share one pipeline: decode frames, run analysers, aggregate into a timeline, report.

Settled decisions live in `docs/DECISIONS.md`. If this roadmap and that file disagree, DECISIONS.md wins.

## Status

- [x] Slice 0: workspace, CI, colour maths, Frame type
- [x] Slice 1: still-image contrast check
- [ ] Slice 2: heatmap output
- [ ] Slice 3: video input via ffmpeg
- [ ] Slice 4: timeline and report
- [ ] Slice 5: moving or animated text
- [ ] Slice 6: performance
- [ ] Slice 7: flash analyser
- [ ] Slice 8: polish
- [ ] Later: WASM crate and browser UI, then Tauri desktop app

---

## Architecture

Cargo workspace. The core must stay WASM-safe so the browser version can reuse it later.

```
framecheck/
  Cargo.toml                (workspace)
  clippy.toml               disallowed types/methods (WASM safety)
  crates/
    framecheck-core/        library: pure logic, no IO
      src/
        lib.rs
        color.rs            sRGB -> linear, relative luminance, contrast ratio, compositing
        frame.rs            Frame<'a> (borrowed RGBA, width, height, timestamp)
        analyser.rs         Analyser trait, Finding enum
        contrast/           ContrastAnalyser, thresholds, text mask
        heatmap.rs          pure buffer-to-buffer heatmap rendering
        flash.rs            FlashAnalyser (Slice 7)
        timeline.rs         merge per-frame results into time ranges (Slice 4)
    framecheck-cli/         native binary: clap, PNG/file IO, ffmpeg, exit codes
    framecheck-wasm/        (later) wasm-bindgen wrapper around core
  web/                      (later) browser UI, real DOM for accessibility
  docs/DECISIONS.md
```

Rules for `framecheck-core`:

- Raw RGBA buffers in, findings and buffers out
- No filesystem, no `std::process`, no threads, no `Instant`/`SystemTime`
- No `image` crate and no ffmpeg (PNG decode/encode happens in the CLI)
- All colour maths in f64
- Must build with `cargo build -p framecheck-core --target wasm32-unknown-unknown`

Shared analyser shape:

```rust
enum Finding { Contrast(ContrastFinding), Flash(FlashFinding) }

trait Analyser {
    fn process(&mut self, frame: &Frame) -> Option<Finding>;
    fn finish(&mut self) -> Vec<Finding>;
}
```

Use concrete types in the pipeline unless a heterogeneous collection is actually needed.

---

## Slice 0: Setup (done)

Workspace, CI (fmt, clippy -D warnings, tests, wasm build of core), colour maths with unit tests, `Frame<'a>` with timestamp.

## Slice 1: Still-image contrast check (done)

`framecheck contrast --bg photo.png --text overlay.png`

- Text layer is text only (no panels or boxes behind the text)
- Text pixel = overlay alpha >= cutoff (default 0.5, `--alpha-cutoff`)
- Composite the overlay onto the background, then compare the text colour against the local background
- Report worst ratio, 5th-percentile ratio, median, % failing, text pixel count
- Fail (exit 1) if % of text pixels below the threshold is strictly greater than `--max-failing-pct` (default 5)
- Threshold 4.5 by default, 3.0 with `--large-text`; a ratio exactly at the threshold passes
- Exit 2 for no text pixels found, dimension mismatch, or IO/usage errors

## Slice 2: Heatmap output

- `--heatmap out.png` and `--threshold <ratio>` (1.0 to 21.0, conflicts with `--large-text`)
- Heatmap rendering is a pure function in core: failing text pixels are tinted red on the composited frame
- CLI only encodes the buffer to PNG; refuse to overwrite an input file; no partial file on error
- Written on both pass and fail results

**Done when:** you can open the heatmap and immediately see which words fail.

## Slice 3: Video input via ffmpeg

`framecheck contrast --video clip.mp4 --overlay overlay.png`

- Shell out to `ffprobe` for dimensions/fps and `ffmpeg` to pipe raw RGBA frames
- Read exactly one frame per iteration, looping until the buffer is full (pipes return short reads)
- Drain ffmpeg's stderr (spawn a thread or inherit it) so it never blocks
- Clear error if ffmpeg/ffprobe is missing
- Timestamps from frame index and fps; if frames are skipped, map back to source time
- One fixed overlay image across the whole video to start

**Done when:** a 10-second clip produces a per-frame list of worst ratios.

## Slice 4: Timeline and report

- Merge consecutive failing frames into ranges (`0:42.3 - 0:47.1, worst 2.1:1`); timeline merging lives in core
- `--min-duration` to ignore sub-half-second dips
- JSON output and a plain-text summary
- Save a thumbnail of the worst frame per failing range

**Done when:** the output is something you'd read before uploading a video.

**After Slice 4:** use the tool on real videos, then start the WASM crate and a minimal browser page for the still-image case.

## Slice 5: Moving or animated text

Pick one first:

- **Overlay video input:** an alpha video as the text layer, decoded in lockstep with the source
- **Region mode:** `--region x,y,w,h --text-colour #fff` for flattened footage, with optional keyframes when the region moves

## Slice 6: Performance

- Parallelism lives in the CLI driver, not in core (rayon panics at runtime on wasm32-unknown-unknown without extra setup)
- Optional frame sampling (`--every N`) applies to contrast only; flash detection needs full frame rate
- `criterion` benchmarks on a fixed clip; profile before optimising

## Slice 7: Flash analyser

Document these approximations precisely; this is a screening tool, not a formal certification:

- A flash is a pair of opposing luminance transitions of at least 10% relative luminance
- Count flashes per one-second sliding window; more than 3 fails (WCAG 2.3.1)
- Area rule: only count flashes covering roughly 25% of a 10-degree field; approximate with tile-based area counting, not whole-frame averages
- Red flashes use a saturated-red measure, not just "red channel high"
- Runs at full frame rate

## Slice 8: Polish

- APCA behind `--model apca`
- HTML report with thumbnail strips and a timeline bar
- README with screenshots, `cargo install`, and documented limitations (sRGB only, YUV conversion differences, flash approximation)

---

## Later: Web and desktop

- `framecheck-wasm` exposes core to JS; the browser decodes video (WebCodecs or a canvas) and passes RGBA frames in
- Build the browser UI with real HTML/DOM so it works with screen readers, keyboard navigation and zoom
- Wrap the same UI in Tauri for a desktop app, calling core natively (and ffmpeg if wanted)

## Testing approach

- Colour maths: published WCAG reference values, not values the code computed itself
- Analysers: hand-built `Frame` values; fixtures generated in code where practical
- CLI: integration tests for exit codes 0/1/2
- Property tests: ratio always in [1, 21]; swapping foreground and background gives the same ratio
- CI also runs the wasm build of core

## Risks to keep in mind

- `Instant`, `SystemTime` and thread spawning compile for wasm but panic at runtime; clippy.toml guards against them
- YUV-to-RGB conversion (BT.601 vs BT.709, limited vs full range) shifts ratios slightly; document it
- Never weaken lints, tests or CI config to make a check pass
