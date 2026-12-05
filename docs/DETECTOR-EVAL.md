# Detector evaluation (Slice 5c.2-1)

This is a development spike. It measures how well candidate text detectors find
overlay text on a small labelled corpus, so the detector for Slice 5c.2-2 can be
chosen on evidence. **No detector is integrated into the app in this slice.**

The tool lives in `tools/detector-eval/`. It is a separate Cargo workspace and a
separate Node folder, so `cargo test --workspace` and CI never build it.

## How to run

From the repository root:

```sh
tools/detector-eval/download-models.sh   # optional; the eval reports missing models
cargo eval-detect
```

`cargo eval-detect` builds the release binary, regenerates the synthetic corpus,
runs every available candidate, scores the results and writes:

- `target/detector-eval/index.html` — the visual contact-sheet report;
- `target/detector-eval/results.json` — the same numbers as JSON.

The Node side needs its dependencies once:

```sh
cd tools/detector-eval
npm install
```

If a model is missing or a download is blocked, the evaluation prints a clear
message and continues with the candidates that are available. The report marks
the unavailable candidate as "not run" with the reason.

## Corpus

### Real images

`tests/corpus/real/` contains eight of the author's own 1280x720 JPEGs, each
with a `<image>.areas.json` file in the app's saved-areas format
(`schema_version` 1). Each area is a hand-drawn tight box around one line of
overlay text. `tests/corpus/corpus.toml` lists the tags and the `scene_text`
flag. `scene_text = true` means the photo itself contains real text (signs,
shop fronts) that is intentionally not labelled; detections there are reported
as unlabelled, not as false boxes.

**The real corpus is small: eight images, and three of them are the same photo
with different text treatments.** The conclusions below are indicative, not
statistically strong.

### Synthetic fixtures

`tests/corpus/synthetic/` is generated deterministically by
`cargo run -p detector-eval-corpus --bin gen-synthetic` (the eval runs it
automatically). The six 320x200 fixtures have hand-specified ground truth:

| Fixture | What it tests |
| --- | --- |
| `synthetic-glyph-row.png` | one row of rectangular glyphs over deterministic noise |
| `synthetic-two-rows.png` | two rows over noise |
| `synthetic-gradient.png` | a row over a smooth gradient |
| `synthetic-stripes.png` | a row over a high-contrast stripe pattern |
| `synthetic-low-contrast.png` | a low-contrast row (`#808080` on `#707070`) |
| `synthetic-small-text.png` | an 8-glyph row of 6x12 glyphs |

Synthetic and real results are reported separately. The fixtures test the
harness and the scorer; they are not evidence about photos.

## Candidates

All candidates write the same JSON shape:
`{ "image": "...", "boxes": [{ "x", "y", "width", "height", "score" }] }`.
Each candidate's output is also written to
`target/detector-eval/detections/<candidate>.json`.

| Candidate | What it is | Source | Licence | Model size | SHA-256 |
| --- | --- | --- | --- | --- | --- |
| `classical-5c1` | `framecheck_core::detect::propose_text_areas` with its flatness gate bypassed through the dev-only `propose_text_areas_ignoring_flatness` entry point | `crates/framecheck-core/src/detect.rs` | MIT OR Apache-2.0 | none | n/a |
| `classical-edge` | Sobel gradient, Otsu threshold, horizontal morphological closing, connected components, size/aspect filter, line grouping | `tools/detector-eval/crates/eval/src/candidates/classical_edge.rs` | MIT OR Apache-2.0 | none | n/a |
| `ocrs` | ocrs 0.14 detection only (no recognition model); word boxes grouped by ocrs's line finder | <https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx> (crate: <https://github.com/robertknight/ocrs>) | crate MIT OR Apache-2.0; **model CC-BY-SA-4.0** | 2,499,479 bytes (2.50 MB) | `a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe` |
| `paddle-tiny` | PP-OCRv6 tiny DBNet detector, ONNX, `onnxruntime-node` | <https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx> | model Apache-2.0; `onnxruntime-node` MIT | 1,780,590 bytes (1.78 MB) | `193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8` |
| `paddle-small` | PP-OCRv6 small DBNet detector, ONNX, `onnxruntime-node` | <https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx> | model Apache-2.0; `onnxruntime-node` MIT | 9,880,512 bytes (9.88 MB) | `d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e` |

The ocrs model is the file the ocrs CLI downloads. The Hugging Face mirror
(`robertknight/ocrs`, `text-detection-ssfbcj81.onnx`) is an older export that
produced a saturated whole-image mask in this harness; the S3 file is the one
pinned above.

### The 3a change to `framecheck-core`

The only change to `framecheck-core` is a dev-only entry point:

```rust
#[doc(hidden)]
pub fn propose_text_areas_ignoring_flatness(frame: &Frame, config: &DetectConfig) -> Detection
```

It calls the same private implementation as `propose_text_areas` with the
flat-graphic early return disabled. The shipped function is unchanged in
behaviour. The final `Detection.flat_graphic` field now reports the palette's
actual value instead of a hard-coded `true`; on the shipped path the value is
always `true` because the early return handles the false case. A unit test
covers both entry points.

### Dependencies

Rust (all have an MIT, Apache-2.0 or BSD option):

| Dependency | Licence |
| --- | --- |
| `framecheck-core` (path) | MIT OR Apache-2.0 |
| `image` 0.25 | MIT OR Apache-2.0 |
| `serde` 1, `serde_json` 1, `toml` 0.8, `anyhow` 1 | MIT OR Apache-2.0 |
| `ocrs` 0.14, `rten` 0.28, `rten-imageproc` 0.28 | MIT OR Apache-2.0 |
| transitive: `rayon`, `rten-*`, `png`, `flate2`, `zune-jpeg`, `miniz_oxide`, `adler2`, `bytemuck`, `byteorder-lite`, `memchr`, `simd-adler32`, `moxcms`, `pxfm` | MIT / Apache-2.0 / BSD-3-Clause / Zlib / 0BSD / Unlicense, each with an MIT, Apache-2.0 or BSD option |

Node:

| Package | Licence |
| --- | --- |
| `onnxruntime-node` 1.31.1, `onnxruntime-common` 1.31.1 | MIT |
| transitive: `adm-zip`, `define-data-property`, `define-properties`, `escape-string-regexp`, `es-define-property`, `es-errors`, `globalthis`, `gopd`, `has-property-descriptors`, `matcher`, `object-keys`, `serialize-error`, `type-fest` | MIT (or MIT OR CC0-1.0) |
| transitive: `global-agent` | BSD-3-Clause |
| transitive: `semver` | **ISC** |

`semver` is an ISC-licensed transitive dependency of `onnxruntime-node` via
`global-agent`. ISC is permissive and OSI-approved, but it is outside the
literal MIT/Apache-2.0/BSD list in `AGENTS.md`. It is recorded here rather than
hidden. If the project wants a strict list, the Node side needs a different
ONNX runtime or a patched dependency tree before this tool is relied on.

## Method

- **Resize rule.** The model candidates (`ocrs`, `paddle-tiny`, `paddle-small`)
  cap the longer image side at **960 px** and map boxes back to original
  pixels. PP-OCRv6 needs dimensions that are multiples of 32, so its input is
  rounded to the nearest multiple of 32 after the cap (for example 1280x720
  becomes 960x544). The classical candidates run at full resolution.
- **Line-level output.** The labels are one box per line. ocrs word boxes are
  grouped by `find_text_lines`; PP-OCRv6 boxes are merged when their vertical
  centres are within half the taller box and their horizontal gap is at most
  1.5 times the taller box. This is a post-process, not part of the model.
- **Recall@0.5 / recall@0.3.** A labelled box counts as found when a detection
  reaches that IoU with it.
- **Coverage recall.** A labelled box counts as found when the union of all
  detections covers at least 90 percent of its area. Detections may be larger
  than the label.
- **Precision@0.3.** The share of detections that reach IoU 0.3 with some
  labelled box.
- **False boxes.** Detections that reach no labelled box. On a `scene_text`
  image they are reported as unlabelled detections instead, because the photo
  contains real text that was not labelled. Precision on those images is a
  lower bound, because legitimate scene text is in the denominator but not in
  the labels.
- **Aggregates.** Per candidate and per tag, the per-image metrics are averaged
  over images. Median and p95 times are over the same images (nearest-rank p95,
  so with eight images p95 is the slowest image).
- **Timing.** Native Rust/Node timings on this machine. **Browser WASM timing is
  not measured here.** Model load is reported separately where it is available.

## Results

### Real images

| Candidate | Licence | Model | Recall@0.5 | Recall@0.3 | Coverage | Precision@0.3 | False boxes/img | Median ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `classical-5c1` | MIT OR Apache-2.0 | none | 0.50 | 0.50 | 1.00 | 0.40 | 1.50 | 73.1 | 112.4 |
| `classical-edge` | MIT OR Apache-2.0 | none | 0.38 | 0.38 | 0.12 | 0.29 | 2.75 | 15.0 | 25.1 |
| `ocrs` | crate MIT/Apache; model CC-BY-SA-4.0 | 2.50 MB | 0.75 | 0.88 | 0.06 | 0.46 | 1.38 | 141.8 | 158.2 |
| `paddle-tiny` | model Apache-2.0 | 1.78 MB | **0.88** | 0.94 | 0.69 | 0.94 | **0.00** | 39.5 | 54.1 |
| `paddle-small` | model Apache-2.0 | 9.88 MB | **0.88** | **1.00** | 0.69 | **0.96** | **0.00** | 77.2 | 84.7 |

### Synthetic fixtures

| Candidate | Licence | Model | Recall@0.5 | Recall@0.3 | Coverage | Precision@0.3 | False boxes/img | Median ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `classical-5c1` | MIT OR Apache-2.0 | none | 0.50 | 0.50 | 0.83 | 0.67 | 0.33 | 2.0 | 5.9 |
| `classical-edge` | MIT OR Apache-2.0 | none | 0.50 | 0.50 | 0.50 | 1.00 | 0.00 | 1.4 | 2.5 |
| `ocrs` | crate MIT/Apache; model CC-BY-SA-4.0 | 2.50 MB | 0.58 | 0.67 | 0.58 | 0.92 | 0.33 | 130.2 | 137.3 |
| `paddle-tiny` | model Apache-2.0 | 1.78 MB | 0.50 | 0.83 | 0.83 | 1.00 | 0.00 | 5.8 | 7.0 |
| `paddle-small` | model Apache-2.0 | 9.88 MB | 0.67 | 0.83 | 0.83 | 1.00 | 0.00 | 8.9 | 9.1 |

### Recall@0.5 by tag

An image can carry several tags, so the columns overlap. The full per-tag
figures (every metric plus median and p95 time) are in `results.json` under
`candidates[].by_tag`.

| Candidate | busy | flat | outline | photo | small |
| --- | --- | --- | --- | --- | --- |
| `classical-5c1` | 0.20 | 0.80 | 0.50 | 0.33 | 0.33 |
| `classical-edge` | 0.10 | 0.80 | 0.25 | 0.22 | 0.83 |
| `ocrs` | 0.50 | 1.00 | 1.00 | 0.50 | 1.00 |
| `paddle-tiny` | 0.60 | 0.80 | 1.00 | 0.67 | 0.67 |
| `paddle-small` | 0.60 | 1.00 | 1.00 | 0.67 | 1.00 |

## What each candidate failed on

### `classical-5c1`

- Real: `photo-contrast-1.jpg`, `photo-contrast-2.jpg`,
  `photo-contrast-small.jpg` and `photo-contrast-outline.jpg` have recall@0.5
  of 0.00. Its boxes cover the labels (coverage 1.00) but are far too large, so
  IoU is low. On `photo-contrast-3.jpg` it finds both lines but emits 9 false
  boxes. It is exact on the flat images.
- Synthetic: `synthetic-glyph-row.png` and `synthetic-two-rows.png` produce a
  box with IoU 0 (the noise background confuses the palette), and
  `synthetic-low-contrast.png` is missed entirely because the text colour is
  too close to the background.

### `classical-edge`

- Real: it fails on every photo except `photo-contrast-3.jpg`, and it also
  misses one line on `flat-contrast-2.jpg` and `flat-contrast-outline-1.jpg`.
  It emits 14 false boxes on `photo-contrast-3.jpg` and 6 on
  `photo-contrast-2.jpg`. The edge map is dominated by the building texture.
- Synthetic: it misses `synthetic-glyph-row.png`, `synthetic-two-rows.png` and
  `synthetic-stripes.png`. It works on the gradient, low-contrast and
  small-text fixtures.

### `ocrs`

- Real: it finds words but not whole lines. Coverage is 0.06 because its
  word-level boxes do not cover 90 percent of the labelled line boxes. It has
  8 false boxes on `photo-contrast-2.jpg` and 3 on `photo-contrast-3.jpg`, and
  it misses both lines on `photo-contrast-3.jpg`. On the `scene_text` images it
  produces many unlabelled detections (17 on `photo-contrast-1.jpg`).
- Synthetic: it misses `synthetic-glyph-row.png` and `synthetic-stripes.png`,
  and only finds one of the two rows on `synthetic-two-rows.png`.
- Licence: the model is CC-BY-SA-4.0, which is not a permissive licence under
  the project's dependency rule.

### `paddle-tiny`

- Real: it fails on `photo-contrast-1.jpg` (recall@0.5 0.00, recall@0.3 0.50).
  The large white text over the busy building is detected only in part. It is
  otherwise exact: recall@0.5 1.00 and no false boxes on the other seven
  images. Coverage is 0.69 because some boxes are slightly narrower than the
  labelled line.
- Synthetic: it misses `synthetic-stripes.png` entirely and gets
  `synthetic-two-rows.png` and `synthetic-small-text.png` at recall@0.3 but not
  recall@0.5.

### `paddle-small`

- Real: the same `photo-contrast-1.jpg` failure, but recall@0.3 is 1.00 there.
  It is exact on the other seven images and has no false boxes.
- Synthetic: it misses `synthetic-stripes.png` and gets
  `synthetic-two-rows.png` at recall@0.3 but not recall@0.5.

## Recommendation

**Adopt `paddle-tiny` (PP-OCRv6 tiny detection, Apache-2.0, 1.78 MB) as the
opt-in local detector for photos in Slice 5c.2-2, and keep the existing
`classical-5c1` proposer for flat graphics.**

Reasoning against the product constraints in `AGENTS.md`:

- **Local only, no network with image data.** All candidates run on the device.
  The models are downloaded once by the user; no image or derived data is sent
  anywhere. The evaluation itself only reads local files.
- **Permissive weights.** PP-OCRv6 tiny is Apache-2.0. The ocrs model is
  CC-BY-SA-4.0, so it is not a candidate for adoption under the permissive-only
  rule even though its crate is MIT/Apache-2.0.
- **A model has to earn its download.** `paddle-tiny` is 1.78 MB and takes about
  40 ms per 1280x720 image in native release. It beats the free classical
  baselines on photos by a wide margin (recall@0.5 0.88 vs 0.50 and 0.38;
  precision@0.3 0.94 vs 0.40 and 0.29; zero false boxes vs 1.5 and 2.75 per
  image). The classical methods are still better on flat graphics, which is why
  the existing proposer stays.
- **Do not adopt `paddle-small` yet.** It is 5.5 times larger (9.88 MB) for the
  same recall@0.5 and a small recall@0.3 gain (1.00 vs 0.94). The extra size is
  not justified by this corpus.
- **Do not adopt `ocrs`.** Its model licence is CC-BY-SA-4.0, and its
  word-level output gives poor line coverage (0.06) and more false boxes than
  `paddle-tiny`.
- **Do not adopt `classical-edge`.** It is clearly worse than the existing
  classical proposer on photos and on most fixtures.

The integration in 5c.2-2 must keep the detection limits: cap the image side
length, run the model in a Web Worker, support cancel, never block the page,
show download progress and a visible size, cache the model, make it clearable,
and keep suggestions as suggestions. "No text found" must never be a pass.

**Re-check before shipping.** The real corpus is eight images and three of them
are the same photo. `paddle-tiny` fails on the one large-text-over-a-busy-photo
image and on the stripe fixture. A larger, more varied corpus should confirm the
choice before the model is adopted.

## Files

- `tools/detector-eval/crates/corpus/` — corpus loading, synthetic generation,
  resize helpers and the common box type.
- `tools/detector-eval/crates/eval/` — candidates, scoring, report and the
  orchestrator.
- `tools/detector-eval/node/paddle_detect.mjs` — PP-OCRv6 ONNX inference and
  DBNet post-process.
- `tools/detector-eval/download-models.sh` — pinned model downloads.
- `target/detector-eval/index.html` and `results.json` — generated output.
- `target/detector-eval/detections/<candidate>.json` — each candidate's boxes in
  the common format.
