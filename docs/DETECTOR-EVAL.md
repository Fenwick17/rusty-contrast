# Detector evaluation (Slice 5c.2-1b)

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
runs every available candidate, runs the follow-up experiments, scores the
results and writes:

- `target/detector-eval/index.html` — the visual contact-sheet report;
- `target/detector-eval/results.json` — the same numbers as JSON;
- `target/detector-eval/experiments/prob/` — raw probability maps;
- `target/detector-eval/browser-runtime.json` — browser timing, when the browser
  measurement has been run.

The Node side needs its dependencies once:

```sh
cd tools/detector-eval
npm install
```

The browser timing is a separate command because it needs Playwright and a
headless Chromium download. Run `cargo eval-detect` first so the 960 px input
exists; otherwise the harness falls back to a deterministic gradient.

```sh
cd tools/detector-eval
npx playwright install chromium
node browser/run.mjs
```

If a model is missing or a download is blocked, the evaluation prints a clear
message and continues with the candidates that are available. The report marks
the unavailable candidate as "not run" with the reason. The follow-up
experiments do the same.

## Corpus

### Real images

`tests/corpus/real/` contains eight of the author's own 1280x720 JPEGs, each
with a `<image>.areas.json` file in the app's saved-areas format
(`schema_version` 1). Each area is a hand-drawn tight box around one line of
overlay text. `tests/corpus/corpus.toml` lists the tags and the `scene_text`
flag. `scene_text = true` means the photo itself contains real text (signs,
shop fronts) that is intentionally not labelled; detections there are reported
as unlabelled, not as false boxes.

The real tags are:

| Tag | Real images |
| --- | --- |
| `photo` | `photo-contrast-1.jpg`, `photo-contrast-2.jpg`, `photo-contrast-3.jpg`, `photo-contrast-small.jpg`, `photo-contrast-outline.jpg` |
| `busy` | `photo-contrast-1.jpg`, `photo-contrast-small.jpg`, `photo-contrast-outline.jpg` |
| `small` | `photo-contrast-small.jpg` |
| `outline` | `photo-contrast-outline.jpg`, `flat-contrast-outline-1.jpg` |
| `flat` | `flat-contrast-1.jpg`, `flat-contrast-2.jpg`, `flat-contrast-outline-1.jpg` |

**The real corpus is small: eight images, and three of them are the same photo
with different text treatments.** The conclusions below are indicative, not
statistically strong.

### Synthetic fixtures

`tests/corpus/synthetic/` is generated deterministically by
`cargo run -p detector-eval-corpus --bin gen-synthetic` (the eval runs it
automatically). The six 320x200 fixtures have hand-specified ground truth:

| Fixture | Tags | What it tests |
| --- | --- | --- |
| `synthetic-glyph-row.png` | `photo`, `busy` | one row of rectangular glyphs over deterministic noise |
| `synthetic-two-rows.png` | `photo` | two rows over noise |
| `synthetic-gradient.png` | `photo` | a row over a smooth gradient |
| `synthetic-stripes.png` | `photo`, `busy` | a row over a high-contrast stripe pattern |
| `synthetic-low-contrast.png` | `flat`, `small` | a low-contrast row (`#808080` on `#707070`) |
| `synthetic-small-text.png` | `flat`, `small` | an 8-glyph row of 6x12 glyphs |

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

## Method

- **Resize rule.** The model candidates (`ocrs`, `paddle-tiny`, `paddle-small`)
  cap the longer image side at **960 px** and map boxes back to original
  pixels. PP-OCRv6 needs dimensions that are multiples of 32, so its input is
  rounded to the nearest multiple of 32 after the cap (for example 1280x720
  becomes 960x544). The classical candidates run at full resolution. The
  diagnosis section also tests 640 and 1280 px for the two paddle models.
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
- **Precision with and without unlabelled detections.** On a `scene_text`
  image, a detection that reaches no label is scene text, not a false box. The
  headline precision keeps those detections in the denominator, which is the
  honest figure. The report also shows precision after removing them from the
  denominator; that figure is flattering and is labelled as such.
- **False boxes.** Detections that reach no labelled box on a non-`scene_text`
  image.
- **Aggregates.** Per candidate and per tag, the per-image metrics are averaged
  over images. Median and p95 times are over the same images (nearest-rank p95,
  so with eight images p95 is the slowest image).
- **Per-tag aggregates are split by kind.** Real and synthetic images are
  aggregated separately. An image can carry several tags, so the tag columns
  overlap. The per-image scores behind every tag figure are in the report's
  "Tag membership and per-image scores" section and in `results.json` under
  `images[].candidates[].score`.
- **Padding.** Padding moves every edge of a detected box outward by the stated
  percentage of that box's own height. Coordinates are not clamped; the scorer
  clips them against the label.
- **Thresholds.** The PP-OCRv6 post-process is compared under the Slice 5c.2-1
  settings (`THRESH 0.2`, `BOX_THRESH 0.4`, `UNCLIP_RATIO 1.4`) and the
  PaddleOCR reference defaults (`0.3`, `0.6`, `1.5`). The main candidate run
  uses the chosen setting.
- **Timing.** Native Rust/Node timings on this machine, plus a browser WASM
  timing in headless Chromium via Playwright. Model load is reported
  separately where it is available.

## Results

These are the figures with the chosen thresholds (PaddleOCR defaults,
`0.3 / 0.6 / 1.5`) for the two paddle candidates; the classical and `ocrs`
candidates have no such thresholds. Recall, coverage and precision are
deterministic for a given model and setting; the millisecond timings are from
one run on this machine and vary by a few milliseconds.

### Real images

| Candidate | Licence | Model | Recall@0.5 | Recall@0.3 | Coverage | Precision@0.3 | Precision (labelled only) | False boxes/img | Median ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `classical-5c1` | MIT OR Apache-2.0 | none | 0.50 | 0.50 | 1.00 | 0.40 | 0.77 | 1.50 | 74.3 | 120.4 |
| `classical-edge` | MIT OR Apache-2.0 | none | 0.38 | 0.38 | 0.12 | 0.29 | 0.64 | 2.75 | 17.2 | 29.3 |
| `ocrs` | crate MIT/Apache; model CC-BY-SA-4.0 | 2.50 MB | 0.75 | 0.88 | 0.06 | 0.46 | 0.78 | 1.38 | 144.7 | 163.3 |
| `paddle-tiny` | model Apache-2.0 | 1.78 MB | **0.88** | 0.94 | 0.75 | 0.94 | **1.00** | **0.00** | 42.5 | 50.5 |
| `paddle-small` | model Apache-2.0 | 9.88 MB | **0.88** | **1.00** | 0.75 | **0.96** | **1.00** | **0.00** | 83.1 | 96.8 |

### Synthetic fixtures

| Candidate | Licence | Model | Recall@0.5 | Recall@0.3 | Coverage | Precision@0.3 | False boxes/img | Median ms | p95 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `classical-5c1` | MIT OR Apache-2.0 | none | 0.50 | 0.50 | 0.83 | 0.67 | 0.33 | 2.0 | 6.3 |
| `classical-edge` | MIT OR Apache-2.0 | none | 0.50 | 0.50 | 0.50 | 1.00 | 0.00 | 1.4 | 2.8 |
| `ocrs` | crate MIT/Apache; model CC-BY-SA-4.0 | 2.50 MB | 0.58 | 0.67 | 0.58 | 0.92 | 0.33 | 132.1 | 137.1 |
| `paddle-tiny` | model Apache-2.0 | 1.78 MB | 0.50 | 0.83 | 0.83 | 1.00 | 0.00 | 6.2 | 9.5 |
| `paddle-small` | model Apache-2.0 | 9.88 MB | 0.67 | 0.83 | 0.83 | 1.00 | 0.00 | 9.3 | 9.6 |

### Recall@0.5 by tag, real images only

| Candidate | busy | flat | outline | photo | small |
| --- | --- | --- | --- | --- | --- |
| `classical-5c1` | 0.00 | 1.00 | 0.50 | 0.20 | 0.00 |
| `classical-edge` | 0.17 | 0.67 | 0.25 | 0.20 | 0.50 |
| `ocrs` | 0.83 | 1.00 | 1.00 | 0.60 | 1.00 |
| `paddle-tiny` | 0.67 | 1.00 | 1.00 | 0.80 | 1.00 |
| `paddle-small` | 0.67 | 1.00 | 1.00 | 0.80 | 1.00 |

Image counts: `busy` 3, `flat` 3, `outline` 2, `photo` 5, `small` 1.

### Recall@0.5 by tag, synthetic fixtures only

| Candidate | busy | flat | photo | small |
| --- | --- | --- | --- | --- |
| `classical-5c1` | 0.50 | 0.50 | 0.50 | 0.50 |
| `classical-edge` | 0.00 | 1.00 | 0.25 | 1.00 |
| `ocrs` | 0.00 | 1.00 | 0.38 | 1.00 |
| `paddle-tiny` | 0.50 | 0.50 | 0.50 | 0.50 |
| `paddle-small` | 0.50 | 1.00 | 0.50 | 1.00 |

Image counts: `busy` 2, `flat` 2, `photo` 4, `small` 2.

### Why the 5c.2-1 by-tag table could not be reproduced

The first report computed `by_tag` over **all** images, real and synthetic, but
the table was described as if it were about the real corpus. That is the whole
discrepancy:

- `small` had three images: `photo-contrast-small.jpg` (real) plus
  `synthetic-low-contrast.png` and `synthetic-small-text.png`. With the old
  settings `paddle-tiny` scored 1.00, 1.00 and 0.00 on those three, so the
  column read `2 / 3 = 0.67` even though only one real image carries `small`.
- `busy` had five images: three real (`photo-contrast-1.jpg`,
  `photo-contrast-small.jpg`, `photo-contrast-outline.jpg`) plus
  `synthetic-glyph-row.png` and `synthetic-stripes.png`. `paddle-tiny` scored
  0.00, 1.00, 1.00, 1.00 and 0.00, so the column read `3 / 5 = 0.60`.

The fix is to aggregate real and synthetic images separately. The tables above
are the corrected figures, and a hand-computed two-image, two-tag unit test in
`crates/eval/src/score.rs` now pins the aggregation rule.

### Per-image scores on the real images

The report's "Tag membership and per-image scores" section lists every image
under every tag with each candidate's recall@0.5 / recall@0.3. The same numbers
are in `results.json`. Every real image, its tags and each candidate's
recall@0.5 / recall@0.3:

| Image | Tags | classical-5c1 | classical-edge | ocrs | paddle-tiny | paddle-small |
| --- | --- | --- | --- | --- | --- | --- |
| `photo-contrast-1.jpg` | photo, busy | 0.00 / 0.00 | 0.00 / 0.00 | 0.50 / 1.00 | 0.00 / 0.50 | 0.00 / 1.00 |
| `photo-contrast-2.jpg` | photo | 0.00 / 0.00 | 0.50 / 0.50 | 0.50 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 |
| `photo-contrast-3.jpg` | photo | 1.00 / 1.00 | 0.00 / 0.00 | 0.00 / 0.00 | 1.00 / 1.00 | 1.00 / 1.00 |
| `photo-contrast-small.jpg` | photo, small, busy | 0.00 / 0.00 | 0.50 / 0.50 | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 |
| `photo-contrast-outline.jpg` | photo, outline, busy | 0.00 / 0.00 | 0.00 / 0.00 | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 |
| `flat-contrast-1.jpg` | flat | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 |
| `flat-contrast-2.jpg` | flat | 1.00 / 1.00 | 0.50 / 0.50 | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 |
| `flat-contrast-outline-1.jpg` | flat, outline | 1.00 / 1.00 | 0.50 / 0.50 | 1.00 / 1.00 | 1.00 / 1.00 | 1.00 / 1.00 |

For the two paddle candidates, the same rows with coverage and precision:

| Image | Tags | paddle-tiny r@0.5 / r@0.3 / coverage / precision | paddle-small r@0.5 / r@0.3 / coverage / precision |
| --- | --- | --- | --- |
| `photo-contrast-1.jpg` | photo, busy | 0.00 / 0.50 / 0.00 / 0.50 | 0.00 / 1.00 / 0.00 / 0.67 |
| `photo-contrast-2.jpg` | photo | 1.00 / 1.00 / 0.50 / 1.00 | 1.00 / 1.00 / 0.50 / 1.00 |
| `photo-contrast-3.jpg` | photo | 1.00 / 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 / 1.00 |
| `photo-contrast-small.jpg` | photo, small, busy | 1.00 / 1.00 / 0.50 / 1.00 | 1.00 / 1.00 / 0.50 / 1.00 |
| `photo-contrast-outline.jpg` | photo, outline, busy | 1.00 / 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 / 1.00 |
| `flat-contrast-1.jpg` | flat | 1.00 / 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 / 1.00 |
| `flat-contrast-2.jpg` | flat | 1.00 / 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 / 1.00 |
| `flat-contrast-outline-1.jpg` | flat, outline | 1.00 / 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 / 1.00 |

## Threshold comparison

Both settings were run over every image for both paddle models. The report's
"Threshold comparison" section has the per-image before/after table; the
aggregate is:

| Candidate | Setting | Real r@0.5 | Real r@0.3 | Real coverage | Real precision | Synthetic r@0.5 | Synthetic coverage | Synthetic precision |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `paddle-tiny` | Slice 5c.2-1 (0.2 / 0.4 / 1.4) | 0.88 | 0.94 | 0.69 | 0.94 | 0.50 | 0.83 | 1.00 |
| `paddle-tiny` | PaddleOCR defaults (0.3 / 0.6 / 1.5) | 0.88 | 0.94 | **0.75** | 0.94 | 0.50 | 0.83 | 1.00 |
| `paddle-small` | Slice 5c.2-1 (0.2 / 0.4 / 1.4) | 0.88 | 1.00 | 0.69 | 0.96 | 0.67 | 0.83 | 1.00 |
| `paddle-small` | PaddleOCR defaults (0.3 / 0.6 / 1.5) | 0.88 | 1.00 | **0.75** | 0.96 | 0.67 | 0.83 | 1.00 |

**Chosen: the PaddleOCR defaults (`THRESH 0.3`, `BOX_THRESH 0.6`,
`UNCLIP_RATIO 1.5`).** They match the old settings on real and synthetic recall
and precision, and improve real coverage from 0.69 to 0.75. The choice is made
on both kinds of image, not on the real corpus alone: the synthetic figures are
identical, so the defaults do not buy the real gain by hurting the fixtures.
The main candidate run and the diagnosis use these defaults.

## Diagnosis: `photo-contrast-1.jpg`

This is the one image where both paddle models fail. The photo has two very
large white lines ("Text Over" / "A Photo!") over a busy building. The raw
probability maps at 960 px are written beside the contact sheet:

- `target/detector-eval/experiments/prob/paddle-tiny-photo-contrast-1-jpg.png`
- `target/detector-eval/experiments/prob/paddle-small-photo-contrast-1-jpg.png`

| Candidate | Condition | Recall@0.5 | Recall@0.3 | Coverage | Precision | Matched / labels | Detections |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `paddle-tiny` | cap 640 px | 0.50 | 0.50 | 0.00 | 0.50 | 1 / 2 | 2 |
| `paddle-tiny` | cap 960 px | 0.00 | 0.50 | 0.00 | 0.50 | 0 / 2 | 2 |
| `paddle-tiny` | cap 1280 px | 0.00 | 0.50 | 0.00 | 0.50 | 0 / 2 | 2 |
| `paddle-tiny` | merge 640 + 960 | 0.50 | 0.50 | 0.00 | 0.50 | 1 / 2 | 2 |
| `paddle-tiny` | merge 640 + 1280 | 0.50 | 1.00 | 0.00 | 1.00 | 1 / 2 | 2 |
| `paddle-tiny` | merge 640 + 960 + 1280 | 0.50 | 1.00 | 0.00 | 1.00 | 1 / 2 | 2 |
| `paddle-tiny` | cap 960 px, `THRESH` 0.10 | 0.00 | 0.50 | 0.00 | 1.00 | 0 / 2 | 1 |
| `paddle-tiny` | cap 960 px, `THRESH` 0.05 | 0.00 | 0.50 | 0.00 | 1.00 | 0 / 2 | 1 |
| `paddle-small` | cap 640 px | 0.00 | 0.50 | 0.00 | 0.50 | 0 / 2 | 2 |
| `paddle-small` | cap 960 px | 0.00 | 1.00 | 0.00 | 0.67 | 0 / 2 | 3 |
| `paddle-small` | cap 1280 px | 0.50 | 1.00 | 0.00 | 1.00 | 1 / 2 | 2 |
| `paddle-small` | merge 640 + 960 | 0.00 | 1.00 | 0.00 | 0.67 | 0 / 2 | 3 |
| `paddle-small` | merge 640 + 1280 | 0.50 | 1.00 | 0.00 | 1.00 | 1 / 2 | 2 |
| `paddle-small` | merge 640 + 960 + 1280 | 0.50 | 1.00 | 0.00 | 0.67 | 1 / 2 | 3 |
| `paddle-small` | cap 960 px, `THRESH` 0.10 | 0.00 | 1.00 | 0.00 | 1.00 | 0 / 2 | 2 |
| `paddle-small` | cap 960 px, `THRESH` 0.05 | 0.00 | 1.00 | 0.00 | 1.00 | 0 / 2 | 2 |

What is wrong:

- The maps show that the model only marks the **left part** of each long line.
  At 960 px `paddle-small` marks both lines but only the first word or so; the
  rest of each line is near zero. The detector therefore returns boxes about
  220 px wide against labels 476 and 391 px wide. IoU is just under 0.5, which
  is why recall@0.5 is 0.00 while recall@0.3 is 1.00.
- Lowering the pixel threshold does not add the missing part. At `THRESH` 0.10
  and 0.05 the boxes stay the same or get smaller (components merge), so the
  text is not merely hidden under the threshold.
- The 960 px cap is not the cause. At 640 px `paddle-tiny` reaches line 1; at
  1280 px `paddle-small` reaches line 2. Each scale recovers a different single
  line. Merging 640 + 960 + 1280 still reaches only one line for each model,
  because each model's partial box for a line never grows to the full label.

**No tested general fix recovers both lines.** The failure is the model's
handling of very large text over a busy background, not the cap, the
post-process or the pixel threshold. A fix that worked only for this image
(such as switching models between lines) would be tuning, not a general
improvement, so it is not recommended. This remains an open risk for 5c.2-2.

## Box padding

Padding moves every edge outward by a percentage of the detected line height.
The effect on the real and synthetic aggregates:

| Candidate | Padding | Real coverage | Real r@0.5 | Real precision | Synthetic coverage | Synthetic r@0.5 | Synthetic precision |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `classical-5c1` | 0% | 1.00 | 0.50 | 0.40 | 0.83 | 0.50 | 0.67 |
| `classical-5c1` | 10% | 1.00 | 0.50 | 0.40 | 0.83 | 0.00 | 0.67 |
| `classical-5c1` | 20% | 1.00 | 0.50 | 0.40 | 0.83 | 0.00 | 0.67 |
| `classical-5c1` | 30% | 1.00 | 0.25 | 0.40 | 0.83 | 0.00 | 0.33 |
| `classical-edge` | 0% | 0.12 | 0.38 | 0.29 | 0.50 | 0.50 | 1.00 |
| `classical-edge` | 10% | 0.38 | 0.38 | 0.41 | 0.50 | 0.50 | 1.00 |
| `classical-edge` | 20% | 0.50 | 0.38 | 0.29 | 0.50 | 0.50 | 1.00 |
| `classical-edge` | 30% | 0.56 | 0.38 | 0.29 | 0.50 | 0.33 | 1.00 |
| `ocrs` | 0% | 0.06 | 0.75 | 0.46 | 0.58 | 0.58 | 0.92 |
| `ocrs` | 10% | 0.44 | 0.81 | 0.46 | 0.58 | 0.42 | 0.92 |
| `ocrs` | 20% | 0.56 | 0.81 | 0.47 | 0.58 | 0.08 | 0.92 |
| `ocrs` | 30% | 0.81 | 0.75 | 0.47 | 0.58 | 0.00 | 0.92 |
| `paddle-tiny` | 0% | 0.75 | 0.88 | 0.94 | 0.83 | 0.50 | 1.00 |
| `paddle-tiny` | 10% | 0.88 | 0.88 | 0.94 | 0.83 | 0.00 | 0.92 |
| `paddle-tiny` | 20% | 0.88 | 0.81 | 0.94 | 0.83 | 0.00 | 0.67 |
| `paddle-tiny` | 30% | 0.88 | 0.56 | 0.94 | 0.83 | 0.00 | 0.33 |
| `paddle-small` | 0% | 0.75 | 0.88 | 0.96 | 0.83 | 0.67 | 1.00 |
| `paddle-small` | 10% | 0.88 | 0.88 | 0.96 | 0.83 | 0.17 | 1.00 |
| `paddle-small` | 20% | 0.88 | 0.88 | 0.96 | 0.83 | 0.00 | 0.83 |
| `paddle-small` | 30% | 0.88 | 0.69 | 0.96 | 0.83 | 0.00 | 0.67 |

**Smallest padding with real coverage >= 0.90 and no real precision loss:**

| Candidate | Smallest padding |
| --- | --- |
| `classical-5c1` | 0% (already at 1.00) |
| `classical-edge` | none of 0/10/20/30% |
| `ocrs` | none of 0/10/20/30% |
| `paddle-tiny` | none of 0/10/20/30% |
| `paddle-small` | none of 0/10/20/30% |

For the paddle models, 10-30 percent padding raises real coverage from 0.75 to
0.88 but never to 0.90, because the missing coverage is the undetected part of
`photo-contrast-1.jpg`; padding cannot invent a region the model never saw. It
also collapses synthetic recall@0.5 (a small label plus a padded box falls
below IoU 0.5). **Do not pad by default.**

## Unlabelled detections on `scene_text` images

The contact sheet draws unmatched detections on `scene_text` images with a
distinct fine dotted style in the candidate's colour. The report's
"Unlabelled detections" section lists every box. Precision with those
detections in the denominator is the honest figure; precision without them
removes the scene text from the denominator and is flattering.

| Image | Candidate | Unlabelled | Precision (with) | Precision (without) | Boxes (x, y, w x h) |
| --- | --- | --- | --- | --- | --- |
| `photo-contrast-1.jpg` | `paddle-tiny` | 1 | 0.50 | 1.00 | 279, 328, 34 x 39 |
| `photo-contrast-1.jpg` | `paddle-small` | 1 | 0.67 | 1.00 | 388, 389, 54 x 48 |
| `photo-contrast-1.jpg` | `classical-5c1` | 6 | 0.00 | 1.00 | 6 boxes, including a whole-frame box |
| `photo-contrast-1.jpg` | `classical-edge` | 5 | 0.00 | 1.00 | 5 boxes |
| `photo-contrast-1.jpg` | `ocrs` | 17 | 0.11 | 1.00 | 17 word/line boxes |
| `photo-contrast-small.jpg` | `paddle-tiny` | 0 | 1.00 | 1.00 | — |
| `photo-contrast-small.jpg` | `paddle-small` | 0 | 1.00 | 1.00 | — |
| `photo-contrast-outline.jpg` | `paddle-tiny` | 0 | 1.00 | 1.00 | — |
| `photo-contrast-outline.jpg` | `paddle-small` | 0 | 1.00 | 1.00 | — |

The other candidates have unlabelled boxes on `photo-contrast-small.jpg` and
`photo-contrast-outline.jpg`; the full list is in `results.json` under
`unlabelled` and in the HTML report. The paddle models are clean on the other
two `scene_text` images.

## Browser runtime cost

Measured with `onnxruntime-web` 1.31.1 (MIT) in headless Chromium via
Playwright 1.65.2 (Apache-2.0). The harness serves the model, the runtime files
and one 960x544 raw RGB input over loopback HTTP; no image data leaves the
machine. WASM execution provider, one thread. Sizes are bytes actually served,
including the files the ONNX runtime fetches inside its Web Worker. The input
is `photo-contrast-1.jpg` at the 960 px cap.

| Item | Bytes | Size |
| --- | --- | --- |
| Runtime JS (`ort.wasm.min.mjs` + `ort-wasm-simd-threaded.mjs`) | 78,463 | 78 KB |
| Runtime WASM (`ort-wasm-simd-threaded.wasm`) | 14,848,852 | 14.85 MB |
| Total runtime | 14,927,315 | 14.93 MB |
| `paddle-tiny` model | 1,780,590 | 1.78 MB |
| **`paddle-tiny` total download** | **16,707,905** | **16.71 MB** |
| `paddle-small` model | 9,880,512 | 9.88 MB |
| **`paddle-small` total download** | **24,807,827** | **24.81 MB** |

Inference timings (milliseconds, 960x544):

| Candidate | Session create | Cold (first run) | Warm median (5 runs) |
| --- | --- | --- | --- |
| `paddle-tiny` | 282.2 | 255.5 | 223.4 |
| `paddle-small` | 79.0 | 561.8 | 566.2 |

Both models use the same runtime files, so the runtime is downloaded and
cached once. The totals above are for a user who has not loaded the runtime
before; the marginal cost of the second model is its model file only.

The runtime, not the model, dominates the download: 14.93 MB of the
`paddle-tiny` total is `onnxruntime-web` (14.85 MB of it the WASM binary). A
production site can compress the JS and the WASM with gzip or brotli, which
will reduce the transfer, but the uncompressed figures above are the honest
upper bound and the UI must not promise a 1.78 MB download for a detector that
needs the runtime.

Browser inference is also about five times slower than native for `paddle-tiny`
(223 ms vs 42.5 ms) and about seven times slower for `paddle-small` (566 ms vs
83.1 ms), so the Web Worker, progress and cancel requirements are not optional.

The browser measurement is reproducible with `node browser/run.mjs`; it writes
`target/detector-eval/browser-runtime.json`. It is not part of
`cargo eval-detect` because it needs Playwright and a Chromium download.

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

- Real: it fails on `photo-contrast-1.jpg` (recall@0.5 0.00, recall@0.3 0.50,
  coverage 0.00). The large white text over the busy building is detected only
  in part. It is otherwise exact: recall@0.5 1.00 and no false boxes on the
  other seven images. Coverage is 0.75 because `photo-contrast-1.jpg` is not
  covered at all, and `photo-contrast-2.jpg` and `photo-contrast-small.jpg`
  cover only one of their two lines.
- Synthetic: it misses `synthetic-stripes.png` entirely and gets
  `synthetic-two-rows.png` and `synthetic-small-text.png` at recall@0.3 but not
  recall@0.5.

### `paddle-small`

- Real: the same `photo-contrast-1.jpg` failure, but recall@0.3 is 1.00 there.
  It is exact on the other seven images and has no false boxes.
- Synthetic: it misses `synthetic-stripes.png` and gets
  `synthetic-two-rows.png` at recall@0.3 but not recall@0.5.

## Recommendation

**Adopt `paddle-tiny` (PP-OCRv6 tiny detection, Apache-2.0, 1.78 MB model) with
the PaddleOCR defaults (`THRESH 0.3`, `BOX_THRESH 0.6`, `UNCLIP_RATIO 1.5`) as
the opt-in local detector for photos in Slice 5c.2-2, and keep the existing
`classical-5c1` proposer for flat graphics.**

Reasoning against the product constraints in `AGENTS.md`:

- **Local only, no network with image data.** All candidates run on the device.
  The models are downloaded once by the user; no image or derived data is sent
  anywhere. The evaluation itself only reads local files, and the browser
  measurement serves local files over loopback.
- **Permissive weights.** PP-OCRv6 tiny is Apache-2.0. The ocrs model is
  CC-BY-SA-4.0, so it is not a candidate for adoption under the permissive-only
  rule even though its crate is MIT/Apache-2.0. The runtime is
  `onnxruntime-web`, MIT.
- **A model has to earn its download.** `paddle-tiny` beats the free classical
  baselines on photos by a wide margin (real recall@0.5 0.88 vs 0.50 and 0.38;
  coverage 0.75 vs 1.00 and 0.12; precision@0.3 0.94 vs 0.40 and 0.29; zero
  false boxes vs 1.5 and 2.75 per image). Its native cost is about 40 ms per
  1280x720 image. The classical methods are still better on flat graphics,
  which is why the existing proposer stays. The browser cost is the caveat:
  the runtime is 14.93 MB, so the honest total download is **16.71 MB**, not
  1.78 MB, and warm inference is about 223 ms at 960x544. If 16.7 MB is
  unacceptable, no PaddleOCR candidate is viable through `onnxruntime-web`, and
  the classical proposer remains the only zero-download option.
- **Do not adopt `paddle-small` yet.** It is 5.5 times larger (9.88 MB) for the
  same recall@0.5 and a small recall@0.3 gain (1.00 vs 0.94) and precision gain
  (0.96 vs 0.94). In the browser it is slower (566 ms warm vs 223 ms) and its
  total download is 24.81 MB vs 16.71 MB. The extra size is not justified by
  this corpus.
- **Do not adopt `ocrs`.** Its model licence is CC-BY-SA-4.0, and its
  word-level output gives poor line coverage (0.06) and more false boxes than
  `paddle-tiny`.
- **Do not adopt `classical-edge`.** It is clearly worse than the existing
  classical proposer on photos and on most fixtures.
- **Do not pad the detected boxes by default.** Padding raises real coverage
  from 0.75 to 0.88 but never reaches 0.90 for the paddle models, and it
  collapses synthetic recall@0.5. The missing coverage is a region the model
  never saw.

The integration in 5c.2-2 must keep the detection limits: cap the image side
length, run the model in a Web Worker, support cancel, never block the page,
show download progress and a visible size (the total, including the runtime),
cache the model, make it clearable, and keep suggestions as suggestions. "No
text found" must never be a pass.

**Re-check before shipping.** The real corpus is eight images and three of them
are the same photo. `paddle-tiny` fails on the one large-text-over-a-busy-photo
image and on the stripe fixture. A larger, more varied corpus should confirm the
choice before the model is adopted.

## What is still unknown

- **The large-text failure.** No tested general fix (640/960/1280 caps,
  multi-scale merging, lower pixel thresholds) recovers both lines on
  `photo-contrast-1.jpg`. Whether another documented DBNet setting (for
  example a different unclip ratio or a polygon-based post-process) would fix
  it is untested. A model that handles large text may be needed.
- **The real corpus is tiny and repetitive.** Eight images, three treatments of
  one photo, and one image with the large-text failure. The per-tag figures are
  means over one to five images.
- **Browser coverage is one machine and one browser.** The timings are headless
  Chromium with one WASM thread on this machine. Mobile Safari, Firefox, WebGPU,
  multi-threaded WASM and cold-cache downloads are unmeasured.
- **Compressed transfer is unmeasured.** The 16.71 MB total is uncompressed.
  Gzip/brotli will reduce it, but the exact figure depends on the server and the
  `.wasm` compression.
- **The synthetic fixtures are not photos.** They test the harness and the
  scorer, not real-world detection.

## Files

- `tools/detector-eval/crates/corpus/` — corpus loading, synthetic generation,
  resize helpers and the common box type.
- `tools/detector-eval/crates/eval/` — candidates, scoring, experiments, report
  and the orchestrator.
- `tools/detector-eval/node/paddle_detect.mjs` — PP-OCRv6 ONNX inference and
  DBNet post-process. Accepts the thresholds and an optional raw probability
  map dump.
- `tools/detector-eval/browser/` — the Playwright browser timing harness.
- `tools/detector-eval/download-models.sh` — pinned model downloads.
- `target/detector-eval/index.html` and `results.json` — generated output.
- `target/detector-eval/detections/<candidate>.json` — each candidate's boxes in
  the common format.
- `target/detector-eval/experiments/prob/` — raw probability maps.
- `target/detector-eval/browser-runtime.json` — browser timing output.

## Dependencies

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
| `onnxruntime-web` 1.31.1 | MIT |
| `playwright` 1.65.2 | Apache-2.0 |
| transitive: `adm-zip`, `define-data-property`, `define-properties`, `escape-string-regexp`, `es-define-property`, `es-errors`, `globalthis`, `gopd`, `has-property-descriptors`, `matcher`, `object-keys`, `serialize-error`, `type-fest` | MIT (or MIT OR CC0-1.0) |
| transitive: `global-agent` | BSD-3-Clause |
| transitive: `semver` | **ISC** |

`semver` is an ISC-licensed transitive dependency of `onnxruntime-node` via
`global-agent`. ISC is permissive and OSI-approved, but it is outside the
literal MIT/Apache-2.0/BSD list in `AGENTS.md`. It is recorded here rather than
hidden. If the project wants a strict list, the Node side needs a different
ONNX runtime or a patched dependency tree before this tool is relied on.

The browser runtime and Playwright are development-only; they are not part of
the shipped app.
