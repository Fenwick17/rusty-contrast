# Detector evaluation (Slice 5c.2-1b and 5c.2-1c)

Note (2026-12-14): `framecheck-*` is now `contrasty-*`. This file keeps the old
names, because it records past work.

This is a development spike. It measures how well candidate text detectors find
overlay text on a small labelled corpus, so the detector for Slice 5c.2-2 can be
chosen on evidence. **No detector is integrated into the app in this slice.**

The tool lives in `tools/detector-eval/`. It is a separate Cargo workspace and a
separate Node folder, so `cargo test --workspace` and CI never build it.

> **The code for the rejected experiments was removed on 2026-12-12.** Their
> methods and results stay in this document. Commit `9ed47cd` is the last one
> that contains the code: the `ocrs`, `classical-edge` and `paddle-small`
> candidates, the threshold, padding and refinement experiments, colour Methods
> B, D and E, both unclip experiments, the browser timing and the RTen spike.
> Commands in those sections need that commit.

## How to run

From the repository root:

```sh
tools/detector-eval/download-models.sh
(cd tools/detector-eval && npm install)
cargo eval-detect
```

| Flag | What it does |
| --- | --- |
| none | Detection scores for `paddle-tiny` and `classical-5c1`, with a visual report |
| `--colour-method-c` | The shipped colour method on the model's own boxes |
| `--colour-failures` | One HTML page showing the lines with a wrong or missing colour |
| `--local-image <path> --box x,y,w,h --truth <hex>` | The colour diagnostic on an image outside the corpus |
| `--box-robustness` | The 360 moved-box stress test |
| `--text-variety` | Fonts, gradients and turned text, baseline (draw the cases first) |
| `--colour-drift` | Text whose colour varies, both rounds (draw the cases first, see that section) |
| `--box-robustness-jk` | The same test for the stricter High rules (Methods J and K) |

Reports go to `target/detector-eval/`. HTML pages that embed image crops go to
`tools/detector-eval/out/`, which is gitignored. If the model is missing, the
tool says so.

## Corpus

### Real images

`tests/corpus/real/` contains fourteen of the author's own 1280x720 JPEGs, each
with a `<image>.areas.json` file in the app's saved-areas format
(`schema_version` 1). Each area is a hand-drawn tight box around one line of
overlay text. `tests/corpus/corpus.toml` lists the tags and the `scene_text`
flag. `scene_text = true` means the photo itself contains real text (signs,
shop fronts) that is intentionally not labelled; detections there are reported
as unlabelled, not as false boxes.

`tests/corpus/colours.toml` records the text fill colour, and the outline
colour where there is one, for every labelled real image. The values were
sampled with an eyedropper from the exported JPEGs, so a value can be a few
units off the colour originally chosen; the 16-per-channel correctness rule
allows for that, but they are not exact and must not be treated as such.

The real tags are:

| Tag | Real images |
| --- | --- |
| `photo` | `photo-contrast-1.jpg`, `photo-contrast-2.jpg`, `photo-contrast-3.jpg`, `photo-contrast-small.jpg`, `photo-contrast-outline.jpg`, `photo-contrast-4.jpg`, `photo-contrast-5.jpg`, `photo-contrast-6.jpg`, `photo-contrast-7.jpg`, `photo-contrast-people.jpg`, `photo-contrast-people-outline.jpg` |
| `busy` | `photo-contrast-1.jpg`, `photo-contrast-small.jpg`, `photo-contrast-outline.jpg`, `photo-contrast-4.jpg`, `photo-contrast-5.jpg`, `photo-contrast-people.jpg`, `photo-contrast-people-outline.jpg` |
| `small` | `photo-contrast-small.jpg` |
| `outline` | `photo-contrast-outline.jpg`, `photo-contrast-small.jpg`, `flat-contrast-outline-1.jpg`, `photo-contrast-people-outline.jpg` |
| `flat` | `flat-contrast-1.jpg`, `flat-contrast-2.jpg`, `flat-contrast-outline-1.jpg` |
| `large` | `photo-contrast-4.jpg`, `photo-contrast-5.jpg`, `photo-contrast-6.jpg`, `photo-contrast-7.jpg`, `photo-contrast-people.jpg`, `photo-contrast-people-outline.jpg` |

All fourteen labelled images are now listed in `corpus.toml`, including the two
people images (`photo-contrast-people.jpg` and
`photo-contrast-people-outline.jpg`). The colour evaluation therefore has no
`untagged` group.

**The real corpus is small: fourteen images, four of them held out for the
large-text refinement, and three of them the same photo with different text
treatments.** The four `large` images (`photo-contrast-4.jpg` to
`photo-contrast-7.jpg`) were not used to develop the refinement. The
conclusions below are indicative, not statistically strong.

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

## The app's classical check on the corpus (Slice 5c.2-2c)

The app's "Find text automatically" button runs `propose_text_areas` first and
only offers the model when that check returns `flat_graphic: false`. This table
records what that check says for every image in `tests/corpus/real/` and
`tests/corpus/synthetic/`. It is generated, not hand-written, by
`web/tests/corpus-classification.spec.js`, which loads each image through the
page's file input and calls the same `propose_areas` WASM entry point the page
uses. Run `npx playwright test corpus-classification` from `web/`; the test also
writes `target/web-test/corpus-classification.md`.

| Image | Corpus | Classical check | Proposals |
| --- | --- | --- | --- |
| `flat-contrast-1.jpg` | real | flat graphic | 2 |
| `flat-contrast-2.jpg` | real | flat graphic | 2 |
| `flat-contrast-outline-1.jpg` | real | flat graphic | 2 |
| `photo-contrast-1.jpg` | real | flat graphic | 6 |
| `photo-contrast-2.jpg` | real | flat graphic | 3 |
| `photo-contrast-3.jpg` | real | flat graphic | 11 |
| `photo-contrast-4.jpg` | real | flat graphic | 2 |
| `photo-contrast-5.jpg` | real | flat graphic | 2 |
| `photo-contrast-6.jpg` | real | flat graphic | 8 |
| `photo-contrast-7.jpg` | real | flat graphic | 20 |
| `photo-contrast-outline.jpg` | real | flat graphic | 6 |
| `photo-contrast-people-outline.jpg` | real | flat graphic | 20 |
| `photo-contrast-people.jpg` | real | flat graphic | 20 |
| `photo-contrast-small.jpg` | real | flat graphic | 6 |
| `synthetic-glyph-row.png` | synthetic | flat graphic | 1 |
| `synthetic-gradient.png` | synthetic | photographic | 0 |
| `synthetic-low-contrast.png` | synthetic | flat graphic | 0 |
| `synthetic-small-text.png` | synthetic | flat graphic | 1 |
| `synthetic-stripes.png` | synthetic | flat graphic | 1 |
| `synthetic-two-rows.png` | synthetic | flat graphic | 1 |

**Real photos the classical check calls a flat graphic:**
`photo-contrast-1.jpg`, `photo-contrast-2.jpg`, `photo-contrast-3.jpg`,
`photo-contrast-4.jpg`, `photo-contrast-5.jpg`, `photo-contrast-6.jpg`,
`photo-contrast-7.jpg`, `photo-contrast-outline.jpg`,
`photo-contrast-people-outline.jpg`, `photo-contrast-people.jpg` and
`photo-contrast-small.jpg`. Every real photo in the corpus is misclassified;
the only image the check calls photographic is `synthetic-gradient.png`. That
is why the page now has an explicit "Find text with the text detection model"
button: routing on the classical check alone strands the main use case.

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
  1.5 times the taller box. This is a post-process, not part of the model. The
  prototype keeps this rule so the figures below stay reproducible. The core
  port in Slice 5c.2-2a keeps the vertical rule but measures the horizontal gap
  against the shorter box; the reason and the before/after scores are in
  "Line-merge investigation" below.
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
  over images. Median and p95 times are over the same images (nearest-rank p95;
  with the small per-tag groups it is often the slowest image).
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

**Grouping change.** `photo-contrast-small.jpg` now carries the `outline` tag
in `corpus.toml`, and the two people images
(`photo-contrast-people.jpg` and `photo-contrast-people-outline.jpg`) are now
listed too. The detector by-tag figures above predate both changes and cover
the earlier twelve-image corpus; they have not been recomputed. The text
colour evaluation reports outlined images as their own group and excludes them
from the plain-text groups; see `docs/DECISIONS.md`.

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

**Correction (2026-12-17).** Size is not the main cause. With the same letters, size, position
and photo recoloured red, the shipped model finds both lines in full; with the original
`#f1f0f5` it finds only "Text", the one word with good contrast. The model cannot see very
low-contrast text. Details: `docs/RUN-LOG.md` "2026-12-12: text missed on
`photo-contrast-1.jpg`".

## Line-merge investigation (Slice 5c.2-2a)

`photo-contrast-7.jpg` was described above as one box over three lines. That is
true of the output, but it is not what the model emits. Before `mergeLines` the
prototype produces four boxes:

| # | x | y | width | height | score |
| --- | --- | --- | --- | --- | --- |
| 0 | 746.7 | 49.0 | 336.0 | 108.5 | 0.979 |
| 1 | 264.3 | 69.1 | **92.7** | **340.9** | 0.912 |
| 2 | 747.8 | 174.5 | 436.4 | 102.3 | 0.981 |
| 3 | 749.2 | 292.4 | 212.2 | 104.8 | 0.980 |

Box 1 is a tall vertical detection at the left of the three labelled lines
(labels at x 752, y 57, 178 and 298). It spans y 69-410. The old merge rule
measures both the vertical centre tolerance and the horizontal gap against the
taller box. For box 0 and box 1 the vertical centre distance is 136.5 px, below
half of 340.9 (170.5), and the horizontal gap is 389.7 px, below 1.5 x 340.9
(511.4). They therefore merge. Boxes 2 and 3 then merge into the same growing
group for the same reason, producing the 919.9 x 361.0 box.

**Cause: the merge distance rule, not the model.** The model does emit the three
line boxes. A tall, narrow detection bridges them because the taller box is
used as the reference on both axes.

**Rule change.** The core port measures the horizontal gap against the
**shorter** box and keeps the vertical centre tolerance against the taller box.
For box 0 and box 1 the horizontal limit becomes 1.5 x 108.5 = 162.8 px, below
the 389.7 px gap, so they stay separate. The vertical rule still uses the taller
box because that is needed for legitimate fragments: on `photo-contrast-6.jpg`
a 23 x 18 fragment inside a 117 px line has a vertical centre distance of
46.8 px, above the fragment's half-height (8.9) but below the line's (58.7).
Using the shorter box on both axes would lose that merge and lower the score on
`photo-contrast-6.jpg`. The change is general: it is one conservative reference
change, it can only remove merges, and it is not fitted to a position or a
threshold on `photo-contrast-7.jpg`.

**Before/after on every real image.** Recall@0.5 / recall@0.3 / precision@0.3,
with the default thresholds and the same probability maps:

| Image | Before | After |
| --- | --- | --- |
| `photo-contrast-1.jpg` | 0.00 / 0.50 / 0.50 | 0.00 / 0.50 / 0.50 |
| `photo-contrast-2.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-3.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-small.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-outline.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `flat-contrast-1.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `flat-contrast-2.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `flat-contrast-outline-1.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-4.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-5.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-6.jpg` | 1.00 / 1.00 / 1.00 | 1.00 / 1.00 / 1.00 |
| `photo-contrast-7.jpg` | 0.00 / 0.00 / 0.00 | **1.00 / 1.00 / 0.75** |
| **Mean over real images** | **0.833 / 0.875 / 0.875** | **0.917 / 0.958 / 0.938** |

The synthetic fixtures are unchanged: mean recall@0.5 0.500, recall@0.3 0.833,
precision@0.3 1.000 before and after. The tall vertical box on
`photo-contrast-7.jpg` is still emitted and still matches no label, which is why
that image's precision is 0.75 rather than 1.00. The fix recovers the three
lines; it does not invent a missing detection. The prototype in
`tools/detector-eval/node/paddle_detect.mjs` is left on the old rule so the
figures in this document remain reproducible; the core is the new rule.

## Large-text hybrid (Slice 5c.2-1c)

This experiment tests one general refinement on top of the model: keep each
model box as a seed, then grow a colour mask along the line. It is designed for
the `photo-contrast-1.jpg` failure, where the model marks only the left part of
a long white line. **The method and every parameter below were fixed and
written down before the experiment was run. Nothing was tuned against the
corpus.**

The refinement is a pure Rust function in
`tools/detector-eval/crates/eval/src/refine.rs` (raw RGB buffer and seed boxes
in, refined boxes out; no IO, no threads, no clock). It is a prototype in the
evaluation tool only; `framecheck-core` is untouched.

### Fixed method

Input: the original-resolution RGB image and the boxes from `paddle-tiny`.
For each seed box `(x0, y0, x1, y1)`:

1. **Seed height.** `h = y1 - y0`. A seed with `h < 1` is kept unchanged.
2. **Band.** The mask is restricted to a horizontal band with exactly the
   seed's vertical extent, `y in [y0, y1)`, clipped to the image. This is the
   "band as tall as the seed".
3. **Ring.** The ring is the rectangle around the seed, expanded by
   `0.5 * h` on every side and clipped to the image, minus the seed rectangle.
   An empty ring keeps the seed unchanged.
4. **Colour quantisation.** Colours are quantised to 4 bits per channel
   (16 levels). Pixels are counted per quantised colour in the seed and in the
   ring.
5. **Dominant ring colour.** The most common quantised colour in the ring
   (ties: smaller packed value).
6. **Text colour.** Among the seed clusters whose share of the seed is at
   least 5 percent, pick the one whose representative colour is farthest
   (squared RGB distance) from the dominant ring colour. The representative
   colour is the mean RGB of the actual pixels in that cluster. Ties: larger
   share, then smaller packed value. If no cluster reaches 5 percent, the seed
   is kept unchanged.
7. **Mask.** Inside the band, a pixel is set when every channel is within the
   existing text tolerance, `DEFAULT_TEXT_TOLERANCE = 12` from
   `framecheck-core`, of the text colour.
8. **Components.** 8-connected components of the band mask. Components with
   fewer than 4 pixels are discarded.
9. **Growth.** Start from the components whose bounding box overlaps the
   seed's horizontal range by at least one pixel. Repeatedly add any component
   whose horizontal gap to the current grown extent is at most `1.0 * h`
   (a component that overlaps counts as gap 0). This extends left and right
   through connected components and bridges the gaps between glyphs and words.
   If no component overlaps the seed, the seed is kept unchanged.
10. **Refined box.** The bounding box of the grown components, with the seed's
    confidence score. Its height is capped at `1.5 * h`. Because the band is
    exactly the seed height, the cap can never bind; it is kept as a guard.

| Parameter | Fixed value |
| --- | --- |
| Text tolerance (per channel) | 12 (`DEFAULT_TEXT_TOLERANCE`) |
| Ring margin | 0.5 x seed height |
| Quantisation | 4 bits per channel |
| Minimum seed-cluster share | 0.05 |
| Maximum growth gap | 1.0 x seed height |
| Minimum component area | 4 pixels |
| Maximum refined height | 1.5 x seed height |

### What the method cannot do

It only extends a seed that already lies on the line. It cannot invent a line
the model never seeded, and it cannot split a single box that merges several
lines (the `photo-contrast-7.jpg` case). Those limits are reported with the
results.

### Split and metrics

- **Seen (development):** `photo-contrast-1.jpg`, `photo-contrast-small.jpg`,
  `photo-contrast-outline.jpg` and the six synthetic fixtures. The code and its
  unit tests were written against these.
- **Held-out:** `photo-contrast-4.jpg`, `photo-contrast-5.jpg`,
  `photo-contrast-6.jpg`, `photo-contrast-7.jpg`. The four new `large` images
  are reported here and were not used to develop the method.
- **All real:** every real image, including the five that are neither in the
  seen set nor the held-out set.
- **Metrics:** mean label IoU (the mean over labels of the best IoU with any
detection), recall@0.5, recall@0.3 and precision@0.3, before and after
refinement.

### Results

Aggregates (before -> after):

| Split | Images | Mean IoU | Recall@0.5 | Recall@0.3 | Precision@0.3 |
| --- | --- | --- | --- | --- | --- |
| seen real | 3 | 0.605 -> 0.519 | 0.67 -> 0.50 | 0.83 -> 0.83 | 0.83 -> 0.83 |
| seen synthetic | 6 | 0.410 -> **0.833** | 0.50 -> **0.83** | 0.83 -> 0.83 | 1.00 -> 1.00 |
| held-out (4 real) | 4 | 0.637 -> 0.515 | 0.75 -> 0.58 | 0.75 -> 0.67 | 0.75 -> 0.67 |
| all real | 12 | 0.731 -> 0.557 | 0.83 -> 0.65 | 0.88 -> 0.76 | 0.88 -> 0.76 |
| other real | 5 | 0.882 -> 0.613 | 1.00 -> 0.80 | 1.00 -> 0.80 | 1.00 -> 0.80 |

Per real image (before -> after):

| Image | Split | Mean IoU | Recall@0.5 | Recall@0.3 | Precision@0.3 |
| --- | --- | --- | --- | --- | --- |
| `photo-contrast-1.jpg` | seen | 0.237 -> 0.373 | 0.00 -> **0.50** | 0.50 -> 0.50 | 0.50 -> 0.50 |
| `photo-contrast-small.jpg` | seen | 0.816 -> 0.450 | 1.00 -> **0.00** | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `photo-contrast-outline.jpg` | seen | 0.761 -> 0.734 | 1.00 -> 1.00 | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `photo-contrast-2.jpg` | other | 0.825 -> 0.738 | 1.00 -> 1.00 | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `photo-contrast-3.jpg` | other | 0.900 -> 0.712 | 1.00 -> 1.00 | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `flat-contrast-1.jpg` | other | 0.913 -> 0.688 | 1.00 -> 1.00 | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `flat-contrast-2.jpg` | other | 0.921 -> 0.426 | 1.00 -> **0.50** | 1.00 -> **0.50** | 1.00 -> **0.50** |
| `flat-contrast-outline-1.jpg` | other | 0.851 -> 0.501 | 1.00 -> **0.50** | 1.00 -> **0.50** | 1.00 -> **0.50** |
| `photo-contrast-4.jpg` | held-out | 0.781 -> 0.761 | 1.00 -> 1.00 | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `photo-contrast-5.jpg` | held-out | 0.879 -> 0.582 | 1.00 -> **0.67** | 1.00 -> 1.00 | 1.00 -> 1.00 |
| `photo-contrast-6.jpg` | held-out | 0.800 -> 0.513 | 1.00 -> **0.67** | 1.00 -> **0.67** | 1.00 -> **0.67** |
| `photo-contrast-7.jpg` | held-out | 0.087 -> 0.203 | 0.00 -> 0.00 | 0.00 -> 0.00 | 0.00 -> 0.00 |

Synthetic fixtures (before -> after):

| Fixture | Mean IoU | Recall@0.5 |
| --- | --- | --- |
| `synthetic-glyph-row.png` | 0.520 -> 1.000 | 1.00 -> 1.00 |
| `synthetic-two-rows.png` | 0.395 -> 1.000 | 0.00 -> 1.00 |
| `synthetic-gradient.png` | 0.526 -> 1.000 | 1.00 -> 1.00 |
| `synthetic-stripes.png` | 0.000 -> 0.000 | 0.00 -> 0.00 |
| `synthetic-low-contrast.png` | 0.580 -> 1.000 | 1.00 -> 1.00 |
| `synthetic-small-text.png` | 0.440 -> 1.000 | 0.00 -> 1.00 |

### Does it help?

It helps exactly where it was designed to. On `photo-contrast-1.jpg` it grows
the left-part box to the full first line (225 px wide before, 590 px after) and
raises recall@0.5 from 0.00 to 0.50. It cannot reach the second line because
the model never seeded it. On the synthetic fixtures it tightens and extends
the boxes to the labels (mean IoU 0.41 -> 0.83, recall@0.5 0.50 -> 0.83).

### Does it break anything that worked?

Yes, and more than it fixes:

- **`photo-contrast-small.jpg`** (seen real): recall@0.5 falls from 1.00 to
  0.00. The refined boxes are only 21-22 px tall against a 42 px label, because
  the mask follows the white core of the glyphs and drops the antialiased and
  outlined part. The seed was already right; tightening it loses the match.
- **`flat-contrast-2.jpg` and `flat-contrast-outline-1.jpg`**: one box becomes
  the full image width (1280 px). The colour rule picks the seed cluster that
  is farthest from the dominant ring colour, but that colour is also a large
  part of the ring (blue on black, for example), so the mask follows a
  background band across the image.
- **`photo-contrast-5.jpg` and `photo-contrast-6.jpg`** (held-out): one line's
  box over-extends, and recall@0.5 falls from 1.00 to 0.67.

### Which images it fails on

`photo-contrast-small.jpg`, `flat-contrast-2.jpg`, `flat-contrast-outline-1.jpg`,
`photo-contrast-5.jpg` and `photo-contrast-6.jpg`. It also cannot help
`photo-contrast-7.jpg`: the model emits one box covering all three lines
(920 x 361 px), and growing a mask left and right cannot split it. That image
stays at recall@0.5 0.00; its mean IoU only rises from 0.087 to 0.203.

### Held-out result

The four held-out images are the honest test, and the method **loses** on them:
mean IoU 0.637 -> 0.515, recall@0.5 0.75 -> 0.58, recall@0.3 0.75 -> 0.67,
precision@0.3 0.75 -> 0.67, false boxes 0.25 -> 0.50 per image. It helps only
`photo-contrast-1.jpg`, which was a development image. The held-out set is
four images, so these figures are indicative, not strong.

### Conclusion

**Do not adopt this hybrid.** It is not a general fix. The fixed colour rule
can choose a background colour that is common in the ring, and the fixed
"extent of the grown components" can shrink a box below the label. A different
rule (for example, requiring the text colour to be rare in the ring, and never
shrinking the seed vertically) would be a new method that must be written down
and pre-registered before it is run on a larger held-out set. It is not a
tuning of this one.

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

## Runtime size: raw and compressed (Slice 5c.2-1c)

The 16.71 MB total above is uncompressed. This section measures the files the
browser actually fetches, with `gzip -9` and `brotli -q 11`. The runtime files
are the ones `browser/index.html` loads.

| Item | Raw bytes | gzip bytes | brotli bytes |
| --- | --- | --- | --- |
| Runtime JS (`ort.wasm.min.mjs`) | 53,725 | 17,179 | 15,409 |
| Runtime JS (`ort-wasm-simd-threaded.mjs`) | 24,738 | 9,186 | 8,138 |
| Runtime JS subtotal | 78,463 | 26,365 | 23,547 |
| Runtime WASM (`ort-wasm-simd-threaded.wasm`) | 14,848,852 | 3,799,585 | 2,390,236 |
| Runtime subtotal | 14,927,315 | 3,825,950 | 2,413,783 |
| `paddle-tiny` model (`paddle-tiny-det.onnx`) | 1,780,590 | 1,589,495 | 1,549,024 |
| **`paddle-tiny` total download** | **16,707,905** | **5,415,445** | **3,962,807** |
| `paddle-small` model | 9,880,512 | 7,530,998 | 7,305,533 |
| **`paddle-small` total download** | **24,807,827** | **11,356,948** | **9,719,316** |

The model is already close to incompressible (1.78 MB raw, 1.55 MB brotli). The
WASM binary compresses well: 14.85 MB raw becomes 2.39 MB with brotli. The
honest compressed total for `paddle-tiny` is **3.96 MB with brotli** (5.42 MB
with gzip), not 16.71 MB and not 1.78 MB. A server that does not compress
`.wasm` still sends 16.71 MB.

The converted `.rten` model is 1,804,288 bytes raw, 1,597,672 gzip and
1,573,776 brotli. It is slightly larger than the ONNX file; the gain is that
RTen does not need an ONNX parser.

## Smaller onnxruntime-web builds (Slice 5c.2-1c)

`onnxruntime-web` 1.31.1 ships four WASM binaries in `dist/`. There is **no
non-threaded or non-SIMD build** in the package.

| WASM file | Raw bytes | gzip bytes | brotli bytes |
| --- | --- | --- | --- |
| `ort-wasm-simd-threaded.wasm` (used) | 14,848,852 | 3,799,585 | 2,390,236 |
| `ort-wasm-simd-threaded.jspi.wasm` | 17,920,659 | 4,416,557 | 2,806,882 |
| `ort-wasm-simd-threaded.asyncify.wasm` | 28,747,738 | 7,103,195 | 4,182,412 |
| `ort-wasm-simd-threaded.jsep.wasm` | 29,520,971 | 6,877,788 | 3,968,428 |

The base `ort-wasm-simd-threaded.wasm` is the smallest and is already the file
the harness loads. The other three are 1.2x to 2.0x larger raw and 1.2x to
1.7x larger compressed, and they add JSPI, Asyncify or WebGPU/JSEP support that
this detector does not use. **There is no smaller build in the package that
still runs paddle-tiny.** Because the base build is the one already measured,
the output-equivalence check is moot for it; the other builds were not adopted.

## RTen spike (Slice 5c.2-1c)

RTen is an MIT OR Apache-2.0 Rust inference runtime. The spike asks whether it
can replace `onnxruntime-web` and cut the download.

**Conversion.** `rten-convert` 0.22.0 is MIT (PyPI metadata classifies it as
"License :: OSI Approved :: MIT License"; the RTen repository is MIT OR
Apache-2.0). It converted `paddle-tiny-det.onnx` to `paddle-tiny-det.rten`
without errors. The model uses only standard ONNX operators (Add, Concat, Conv,
ConvTranspose, Div, Erf, GlobalAveragePool, HardSigmoid, MaxPool, Mul,
ReduceMean, Relu, Resize, Sigmoid), so **no operator is unsupported**.

**Native comparison.** The `rten` 0.28 crate ran the `.rten` model on every
corpus image at the 960 px cap with the same BGR/ImageNet preprocessing as the
Node detector. The probability map was compared with the raw float32 map from
`onnxruntime-node` on the same input:

| Metric | Value |
| --- | --- |
| Maximum absolute difference | 4.24e-4 (`flat-contrast-1.jpg`) |
| Mean absolute difference | 6.72e-8 |
| Pixels over 1e-4 | 426 of 6,635,520 (0.0064%) |
| Native RTen median, 960x544 | 55.4 ms |

The two runtimes agree to floating-point precision. The few pixels over 1e-4
are on the flat images; on `photo-contrast-1.jpg` (the browser input) the
maximum was 3.26e-5 and no pixel was over 1e-4.

**Minimal wasm.** `crates/rten-wasm` embeds the `.rten` model and exposes a
small C-style API. It builds for `wasm32-unknown-unknown` with no imports. The
build used `RUSTFLAGS='-C target-feature=+simd128'`; the no-SIMD binary is
shown for comparison.

| Item | Raw bytes | gzip bytes | brotli bytes |
| --- | --- | --- | --- |
| RTen wasm (model embedded, SIMD) | 5,703,491 | 2,448,547 | 2,154,263 |
| RTen wasm (model embedded, no SIMD) | 5,747,014 | 2,463,050 | 2,163,271 |

**Browser timing.** Headless Chromium via Playwright, one thread, 960x544,
`photo-contrast-1.jpg`:

| Runtime | Init / session | Cold | Warm median (5 runs) |
| --- | --- | --- | --- |
| `onnxruntime-web` + `paddle-tiny` | 282.2 ms | 255.5 ms | 223.4 ms |
| RTen wasm (SIMD, model embedded) | 21.3 ms | 378.5 ms | 338.6 ms |
| RTen wasm (no SIMD) | not measured separately | 823.4 ms | 763.8 ms |

RTen's wasm binary is **3.4x smaller raw and 1.8x smaller compressed** than
`onnxruntime-web` plus the model (5.70 MB vs 16.71 MB raw; 2.15 MB vs 3.96 MB
brotli), but its browser inference is **1.5x slower** (338.6 ms vs 223.4 ms
warm). The SIMD build matters: without it RTen is about 3.4x slower than ORT.

Reproduce the wasm build and timing with:

```sh
cd tools/detector-eval
RUSTFLAGS='-C target-feature=+simd128' cargo build --release -p rten-wasm \
  --target wasm32-unknown-unknown
node browser/rten.mjs
```

`rten-convert` is a Python tool. This environment used a Python 3.12 virtual
environment because the system Python 3.14 had no compatible `onnx` wheel. The
conversion is a one-off development step; the `.rten` file is gitignored like
the other models.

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
the opt-in local detector for photos in Slice 5c.2-2, keep the existing
`classical-5c1` proposer for flat graphics, and use `onnxruntime-web` (MIT) as
the browser runtime. Do not add the large-text hybrid.**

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
  the runtime is 14.93 MB raw, so the honest total download is **3.96 MB with
  brotli** (5.42 MB with gzip, 16.71 MB uncompressed), not 1.78 MB. Warm
  inference is about 223 ms at 960x544. A server that does not compress `.wasm`
  sends the full 16.71 MB, so the UI's visible size must state the total and the
  server must compress the runtime.
- **Do not adopt `paddle-small` yet.** It is 5.5 times larger (9.88 MB) for the
  same recall@0.5 and a small recall@0.3 gain (1.00 vs 0.94) and precision gain
  (0.96 vs 0.94). In the browser it is slower (566 ms warm vs 223 ms) and its
  total download is 9.72 MB brotli vs 3.96 MB. The extra size is not justified
  by this corpus.
- **Do not adopt `ocrs`.** Its model licence is CC-BY-SA-4.0, and its
  word-level output gives poor line coverage (0.06) and more false boxes than
  `paddle-tiny`.
- **Do not adopt `classical-edge`.** It is clearly worse than the existing
  classical proposer on photos and on most fixtures.
- **Do not pad the detected boxes by default.** Padding raises real coverage
  from 0.75 to 0.88 but never reaches 0.90 for the paddle models, and it
  collapses synthetic recall@0.5. The missing coverage is a region the model
  never saw.
- **Runtime: `onnxruntime-web`, not RTen, for 5c.2-2.** RTen converted the
  model and matched the ONNX probability map (mean |diff| 6.7e-8, max 4.2e-4),
  and its embedded-model wasm is 2.15 MB brotli (5.70 MB raw) against 3.96 MB
  brotli (16.71 MB raw) for ORT plus the model. But RTen's browser inference is
  1.5x slower (338.6 ms vs 223.4 ms warm) and it is a younger runtime. ORT is
  the default; RTen is a credible fallback if the 3.96 MB brotli transfer is
  unacceptable and the slower inference is acceptable. Neither runtime changes
  the model recommendation.
- **Do not adopt the large-text hybrid.** It fixes `photo-contrast-1.jpg`
  (recall@0.5 0.00 -> 0.50) and the synthetic fixtures, but it breaks
  `photo-contrast-small.jpg` (1.00 -> 0.00), over-extends on
  `flat-contrast-2.jpg` and `flat-contrast-outline-1.jpg`, and lowers the
  held-out aggregate (recall@0.5 0.75 -> 0.58). The large-text failure remains
  an open risk, but this is not its fix.

The integration in 5c.2-2 must keep the detection limits: cap the image side
length, run the model in a Web Worker, support cancel, never block the page,
show download progress and a visible size (the total, including the runtime),
cache the model, make it clearable, and keep suggestions as suggestions. "No
text found" must never be a pass.

**Re-check before shipping.** The real corpus is now fourteen images, four of them
held out (`photo-contrast-4.jpg` to `photo-contrast-7.jpg`). `paddle-tiny` is
exact on `photo-contrast-4.jpg`, `photo-contrast-5.jpg` and
`photo-contrast-6.jpg`. With the evaluation prototype's taller-box merge rule it
fails on `photo-contrast-7.jpg`, where it emits one merged box over three lines;
the shipped core's shorter-box rule recovers the three lines (see the line-merge
investigation above). It also fails on the large-text image
(`photo-contrast-1.jpg`) and on the stripe fixture. The held-out set is four
images, so it is indicative. A larger, more varied corpus should confirm the
choice before the model is adopted.

## Text colour estimation (Slice 5c.2-3a)

The two estimators and the selection rule are pre-registered in
`docs/DECISIONS.md`; no constant or rule changed after the truth colours were
added. The truth is the `fill` colour in `tests/corpus/colours.toml`, not the
all-white `colour` field in the areas files. The values were sampled with an
eyedropper from the exported JPEGs, so a value can be a few units off the
colour originally chosen; the 16-per-channel correctness rule allows for that,
but they are not exact and must not be treated as such.

**Grouping.** The four images with an `outline` colour in `colours.toml`
(`flat-contrast-outline-1.jpg`, `photo-contrast-outline.jpg`,
`photo-contrast-small.jpg` and `photo-contrast-people-outline.jpg`) are
reported only under the `outline` group and are excluded from the `photo`,
`flat`, `busy` and `small` groups. This keeps the outline treatment from
hiding the plain-text result. The overall totals and the selection rule still
include every labelled line.

### Selection

`palette-stroke` (Method A) is chosen. Both methods return a colour for all 34
labelled lines, so both clear the 70 percent coverage floor; the higher
exact-correct rate decides.

| Method | Coverage | Exact-correct | High | High-correct | Low | Low-correct |
| --- | --- | --- | --- | --- | --- | --- |
| `palette-stroke` | 34 / 34 (100%) | 30 / 34 (88.2%) | 24 | 24 / 24 (100%) | 10 | 6 / 10 (60.0%) |
| `two-clusters` | 34 / 34 (100%) | 16 / 34 (47.1%) | 33 | 15 / 33 (45.5%) | 1 | 1 / 1 (100%) |

**Sample size.** The 24 High answers for `palette-stroke` come from 14 images
and 34 labelled lines. That is a small sample; the rates are indicative, not
statistically strong.

### Model boxes: the app's case

**This is the case the app will actually use.** The table above uses the
hand-drawn label boxes. The app has no label box: it runs the estimator on the
box `paddle-tiny` returns. This table re-runs Method A on the model's own box
for each labelled line, using the shipped `boxes_from_map` post-process
(shorter-box line merge) on the same probability maps. A line is **full** when
the best-IoU model box is above 0.5, **partial** when a box overlaps but covers
only part of the line, and **missing** when no box overlaps.

| Image | Lines | Full | Partial | Missing | Returned | Coverage | Exact-correct | High-correct | Low-correct |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 2 / 2 (100%) | 2 / 2 | 0 / 0 |
| `flat-contrast-2.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 2 / 2 (100%) | 2 / 2 | 0 / 0 |
| `flat-contrast-outline-1.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 2 / 2 (100%) | 1 / 1 | 1 / 1 |
| `photo-contrast-1.jpg` | 2 | 0 | 2 | 0 | 2 | 2 / 2 (100%) | 0 / 2 (0%) | 0 / 0 | 0 / 2 |
| `photo-contrast-2.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 1 / 2 (50.0%) | 1 / 1 | 0 / 1 |
| `photo-contrast-3.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 2 / 2 (100%) | 2 / 2 | 0 / 0 |
| `photo-contrast-4.jpg` | 3 | 3 | 0 | 0 | 3 | 3 / 3 (100%) | 2 / 3 (66.7%) | 2 / 2 | 0 / 1 |
| `photo-contrast-5.jpg` | 3 | 3 | 0 | 0 | 3 | 3 / 3 (100%) | 3 / 3 (100%) | 2 / 2 | 1 / 1 |
| `photo-contrast-6.jpg` | 3 | 3 | 0 | 0 | 3 | 3 / 3 (100%) | 2 / 3 (66.7%) | 1 / 1 | 1 / 2 |
| `photo-contrast-7.jpg` | 3 | 3 | 0 | 0 | 3 | 3 / 3 (100%) | 3 / 3 (100%) | 3 / 3 | 0 / 0 |
| `photo-contrast-outline.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 2 / 2 (100%) | 0 / 0 | 2 / 2 |
| `photo-contrast-people-outline.jpg` | 3 | 3 | 0 | 0 | 3 | 3 / 3 (100%) | 3 / 3 (100%) | 1 / 1 | 2 / 2 |
| `photo-contrast-people.jpg` | 3 | 3 | 0 | 0 | 3 | 3 / 3 (100%) | 3 / 3 (100%) | 2 / 2 | 1 / 1 |
| `photo-contrast-small.jpg` | 2 | 2 | 0 | 0 | 2 | 2 / 2 (100%) | 0 / 2 (0%) | 0 / 0 | 0 / 2 |
| **Overall (14 images)** | **34** | **32** | **2** | **0** | **34** | **34 / 34 (100%)** | **27 / 34 (79.4%)** | **19 / 19 (100%)** | **8 / 15 (53.3%)** |

In the High-correct and Low-correct columns the denominator is the number of
High or Low answers, not the number of lines. Coverage counts a returned colour
from either a full or a partial model box, because the app will run the
estimator on both.

No labelled line on these fourteen images was completely missed. Two lines on
`photo-contrast-1.jpg` were only partly covered: line 1 had IoU 0.44 and line 2
had IoU 0.035, so line 2 is effectively a sliver. Both partial boxes produced a
Low, wrong colour.

**Before and after the two people images were added to `corpus.toml`.** The
earlier table covered 12 images and 28 lines: 26 full, 2 partial, 28 returned,
21 / 28 (75.0%) exact-correct, 16 / 16 High and 5 / 12 Low. With all fourteen
images it covers 34 lines: 32 full, 2 partial, 34 returned, 27 / 34 (79.4%)
exact-correct, 19 / 19 High and 8 / 15 Low. The six added lines are all full
and all exact-correct. The model-box figures now cover the same 34 lines over
14 images as the label-box figures.

**Full boxes only.** If the two partial lines are excluded, full-box coverage is
32 / 34 (94.1%) and 27 of 32 full boxes are exact-correct (84.4%), with 19 of
19 High correct and 8 of 13 Low correct (61.5%). The app will still run the
estimator on partial boxes, so the 34 / 34 coverage and 27 / 34 (79.4%)
exact-correct figures are the ones that match the app's behaviour.

Method A is wrong on seven model-box lines, all Low: the two partial lines on
`photo-contrast-1.jpg`, line 1 on `photo-contrast-2.jpg` and line 1 on
`photo-contrast-4.jpg`, line 2 on `photo-contrast-6.jpg`, and both lines on
`photo-contrast-small.jpg`. The six people-image lines are all exact-correct.
The model box changes the answer on `photo-contrast-6.jpg` line 2: the
hand-drawn box gives `#fdfdfd` (correct, Low), but the model box includes more
dark background and gives `#363235` (wrong, Low). This is the kind of
difference the app will see.

### Per-tag results, `palette-stroke`

These figures use the hand-drawn label boxes, not the model boxes.

| Tag | Images | Lines | Returned | Exact-correct | High | High-correct |
| --- | --- | --- | --- | --- | --- | --- |
| `busy` | 4 | 11 | 11 | 10 (90.9%) | 10 | 10 |
| `flat` | 2 | 4 | 4 | 4 (100%) | 4 | 4 |
| `large` | 5 | 15 | 15 | 14 (93.3%) | 12 | 12 |
| `outline` | 4 | 9 | 9 | 7 (77.8%) | 3 | 3 |
| `photo` | 8 | 21 | 21 | 19 (90.5%) | 17 | 17 |

The `outline` group is the four outlined images. The `photo`, `flat` and
`busy` groups exclude them, so their figures are the plain-text result. The two
people images are now tagged: `photo-contrast-people.jpg` joins the `photo`,
`busy` and `large` groups, and `photo-contrast-people-outline.jpg` joins only
the `outline` group. There is no `untagged` row because all fourteen images are
listed in `corpus.toml`. `photo-contrast-small.jpg` is the only image where
`palette-stroke` returns a colour for both lines but neither is exact-correct;
it is in the `outline` group, so it does not lower the plain-text `photo`
figures. There is no `small` row because the only `small` image is also
outlined.

### Downstream `analyse_flat`

For `palette-stroke`, 34 estimates were compared with the true colour on the
same box and settings: 31 agree on status (91.2%), mean signed median
difference -0.379, mean absolute 0.526, maximum absolute 5.613, no errors. The
three disagreements are `photo-contrast-2.jpg` line 1 and
`photo-contrast-small.jpg` lines 1 and 2. For `two-clusters`, 31 were compared
(three errors), all 31 agree, mean signed -0.202, mean absolute 1.001, maximum
absolute 4.602.

### Wrong answers

`palette-stroke` has no wrong High answer. It has four wrong answers, all Low:

| Image | Line | Estimate | Truth | Confidence | Score |
| --- | --- | --- | --- | --- | --- |
| `photo-contrast-2.jpg` | 1 | `#6babe3` | `#1c1c1c` | Low | 0.290 |
| `photo-contrast-4.jpg` | 1 | `#a8b8b8` | `#fe0003` | Low | 0.287 |
| `photo-contrast-small.jpg` | 1 | `#030305` | `#fffdff` | Low | 0.134 |
| `photo-contrast-small.jpg` | 2 | `#030305` | `#fffdff` | Low | 0.139 |

`two-clusters` has 18 wrong answers, all High; the full image, line, estimate,
truth and score list is in `target/detector-eval/colour-estimate.json`. Most are
outlined or low-contrast text where the two-means split picks a blend of fill
and outline or background. This is why Method A is chosen despite both methods
returning a colour for every line.

### Low-confidence lines

All ten `palette-stroke` Low lines are listed below. Six are exact-correct and
four are wrong; every wrong `palette-stroke` answer is Low, so a Low estimate is
not a confident answer.

| Image | Line | Estimate | Truth | Correct | Score |
| --- | --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0107fc` | `#0006ff` | yes | 0.189 |
| `photo-contrast-2.jpg` | 1 | `#6babe3` | `#1c1c1c` | no | 0.290 |
| `photo-contrast-4.jpg` | 1 | `#a8b8b8` | `#fe0003` | no | 0.287 |
| `photo-contrast-6.jpg` | 2 | `#fdfdfd` | `#fbfdfa` | yes | 0.213 |
| `photo-contrast-6.jpg` | 3 | `#eff0f4` | `#fbfdfa` | yes | 0.334 |
| `photo-contrast-outline.jpg` | 1 | `#0107fc` | `#0006ff` | yes | 0.183 |
| `photo-contrast-people-outline.jpg` | 1 | `#fc0102` | `#ff0101` | yes | 0.153 |
| `photo-contrast-people-outline.jpg` | 3 | `#fc0202` | `#ff0101` | yes | 0.218 |
| `photo-contrast-small.jpg` | 1 | `#030305` | `#fffdff` | no | 0.134 |
| `photo-contrast-small.jpg` | 2 | `#030305` | `#fffdff` | no | 0.139 |

**Sample size.** The 24 High answers over 14 images are a small sample, and the
Low list is only ten lines. The rates are indicative, not statistically strong.

## Method B experiment: distance-median (pre-registered 2026-12-10)

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app. It uses only the fourteen images in `tests/corpus/real/`. The method
and the success rule below were written down before the experiment was run; no
threshold, fraction, tolerance or rule was changed after seeing a result.

### Fixed method

- **Background.** The per-channel median of the ring pixels, with the ring
defined exactly as Method A: padding `max(4, round(0.3 * box height))` pixels on
every side, clipped to the frame, excluding the box. For an even count the
median is the average of the two middle values, rounded half up.
- **Distance.** For every pixel in the box, the squared Euclidean RGB distance
to the background.
- **Ranking.** Box pixels are sorted by distance descending; ties break on the
packed RGB value ascending.
- **Variants.** Two variants are fixed now: the top 3% and the top 10% of the
ranked pixels, with `k = max(1, round(fraction * n))` and `n` the number of box
pixels.
- **Candidate.** The per-channel median of the selected pixels (same median
definition).
- **Acceptance.** A variant is accepted only when its candidate passes the same
component and fill-ratio test as Method A,
`region_has_accepted_line(frame, area, candidate, TEXT_COLOUR_TOLERANCE)`. The
core function is crate-private, so the eval crate carries a copy of the test;
the copy uses the public core constants and is not used by the app.
- **Confidence.**
  - Neither variant accepted: no colour, `None`.
  - Exactly one variant accepted: that candidate, `Low`.
  - Both accepted and every channel differs by at most 16 (the correctness
tolerance): the 3% candidate, `High`.
  - Both accepted but any channel differs by more than 16: the 3% candidate,
`Low`.

### Success rule

Method B succeeds only if all three hold on the 34 model-box lines:

1. it produces strictly more `High` answers than Method A's 19;
2. it has zero wrong `High` answers;
3. it is exact-correct on every line where Method A is exact-correct.

If it fails, it is rejected. No threshold, fraction, tolerance or rule is
changed after the result is seen.

### Result (2026-12-10)

Method B failed the pre-registered rule. It produced more High answers, but it
also produced wrong High answers and lost lines Method A got right. No
threshold, fraction, tolerance or rule was changed after this result.

| Method | Lines | High | High-correct | Low | Low-correct | None | Exact-correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Method A (`palette-stroke`) | 34 | 19 | 19 | 15 | 8 | 0 | 27 / 34 (79.4%) |
| Method B (`distance-median`) | 34 | 30 | 21 | 1 | 0 | 3 | 21 / 34 (61.8%) |

- **More High: yes.** 30 against 19.
- **No wrong High: no.** Nine wrong High answers:
  - `flat-contrast-outline-1.jpg` line 1: `#000100` (truth `#0006ff`)
  - `photo-contrast-5.jpg` line 2: `#2e2c1e` (truth `#ffffff`)
  - `photo-contrast-6.jpg` line 2: `#242222` (truth `#fbfdfa`)
  - `photo-contrast-outline.jpg` line 1: `#010100` (truth `#0006ff`)
  - `photo-contrast-outline.jpg` line 2: `#fbecd8` (truth `#0006ff`)
  - `photo-contrast-people-outline.jpg` line 1: `#f5f1ff` (truth `#ff0101`)
  - `photo-contrast-people-outline.jpg` line 2: `#000100` (truth `#ff0101`)
  - `photo-contrast-people-outline.jpg` line 3: `#000100` (truth `#ff0101`)
  - `photo-contrast-people.jpg` line 1: `#f5f1ff` (truth `#ff0101`)
- **Keeps every Method A-correct line: no.** Eleven lines Method A got right
  are not correct under Method B: `flat-contrast-2.jpg` line 2,
  `flat-contrast-outline-1.jpg` lines 1 and 2, `photo-contrast-5.jpg` line 2,
  `photo-contrast-outline.jpg` lines 1 and 2,
  `photo-contrast-people-outline.jpg` lines 1, 2 and 3, and
  `photo-contrast-people.jpg` lines 1 and 3.

The failure is concentrated in outlined text: the furthest-from-background
pixels are the outline, so the 3% and 10% medians pick the outline or a blend
of outline and fill. It also fails on some plain lines where the furthest
pixels are a dark background region rather than the text.

#### Per-line results, plain images

| Image | Line | Truth | Method A | Method B | A correct | B correct |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 1 | `#0006ff` | `#0208fc` (high) | `#0003fb` (high) | yes | yes |
| `flat-contrast-1.jpg` | 2 | `#0006ff` | `#0107fc` (high) | `#0009ff` (high) | yes | yes |
| `flat-contrast-2.jpg` | 1 | `#0006ff` | `#0208fd` (high) | `#0004fd` (high) | yes | yes |
| `flat-contrast-2.jpg` | 2 | `#0006ff` | `#0107fc` (high) | `none` (none) | yes | no |
| `photo-contrast-1.jpg` | 1 | `#f1f0f5` | `#3867c2` (low) | `#f4f3f4` (high) | no | yes |
| `photo-contrast-1.jpg` | 2 | `#f1f0f5` | `#376bc6` (low) | `none` (none) | no | no |
| `photo-contrast-2.jpg` | 1 | `#1c1c1c` | `#6aabe3` (low) | `#1a1916` (high) | no | yes |
| `photo-contrast-2.jpg` | 2 | `#1c1c1c` | `#1b1b1b` (high) | `#191917` (high) | yes | yes |
| `photo-contrast-3.jpg` | 1 | `#0007fe` | `#0107fc` (high) | `#0006ff` (high) | yes | yes |
| `photo-contrast-3.jpg` | 2 | `#0007fe` | `#0107fc` (high) | `#0006ff` (high) | yes | yes |
| `photo-contrast-4.jpg` | 1 | `#fe0003` | `#a8b8b8` (low) | `#fe0000` (high) | no | yes |
| `photo-contrast-4.jpg` | 2 | `#fe0003` | `#fc0202` (high) | `#fe0000` (high) | yes | yes |
| `photo-contrast-4.jpg` | 3 | `#fe0003` | `#fb0102` (high) | `#ff0100` (high) | yes | yes |
| `photo-contrast-5.jpg` | 1 | `#ffffff` | `#f4f5f7` (low) | `#ffffff` (high) | yes | yes |
| `photo-contrast-5.jpg` | 2 | `#ffffff` | `#fafafa` (high) | `#2e2c1e` (high) | yes | no |
| `photo-contrast-5.jpg` | 3 | `#ffffff` | `#fefefd` (high) | `#ffffff` (high) | yes | yes |
| `photo-contrast-6.jpg` | 1 | `#fbfdfa` | `#fcfdfd` (high) | `#ffffff` (high) | yes | yes |
| `photo-contrast-6.jpg` | 2 | `#fbfdfa` | `#363235` (low) | `#242222` (high) | no | no |
| `photo-contrast-6.jpg` | 3 | `#fbfdfa` | `#eff0f4` (low) | `#ffffff` (high) | yes | yes |
| `photo-contrast-7.jpg` | 1 | `#cfff09` | `#cbfe02` (high) | `#cfff00` (high) | yes | yes |
| `photo-contrast-7.jpg` | 2 | `#cfff09` | `#cbfe02` (high) | `#cfff00` (high) | yes | yes |
| `photo-contrast-7.jpg` | 3 | `#cfff09` | `#cbfe02` (high) | `#cfff00` (high) | yes | yes |
| `photo-contrast-people.jpg` | 1 | `#ff0101` | `#fc0202` (low) | `#f5f1ff` (high) | yes | no |
| `photo-contrast-people.jpg` | 2 | `#ff0101` | `#fc0202` (high) | `#fe0000` (high) | yes | yes |
| `photo-contrast-people.jpg` | 3 | `#ff0101` | `#fc0202` (high) | `#211c20` (low) | yes | no |

#### Per-line results, outline images

| Image | Line | Truth | Method A | Method B | A correct | B correct |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0006ff` | `#0107fc` (low) | `#000100` (high) | yes | no |
| `flat-contrast-outline-1.jpg` | 2 | `#0006ff` | `#0107fc` (high) | `none` (none) | yes | no |
| `photo-contrast-outline.jpg` | 1 | `#0006ff` | `#0107fc` (low) | `#010100` (high) | yes | no |
| `photo-contrast-outline.jpg` | 2 | `#0006ff` | `#0107fc` (low) | `#fbecd8` (high) | yes | no |
| `photo-contrast-people-outline.jpg` | 1 | `#ff0101` | `#fc0102` (low) | `#f5f1ff` (high) | yes | no |
| `photo-contrast-people-outline.jpg` | 2 | `#ff0101` | `#fc0202` (low) | `#000100` (high) | yes | no |
| `photo-contrast-people-outline.jpg` | 3 | `#ff0101` | `#fc0202` (high) | `#000100` (high) | yes | no |
| `photo-contrast-small.jpg` | 1 | `#fffdff` | `#030305` (low) | `#ffffff` (high) | no | yes |
| `photo-contrast-small.jpg` | 2 | `#fffdff` | `#2e5094` (low) | `#ffffff` (high) | no | yes |

No image in `tests/corpus/real/` is labelled as a shadow image, so there is no
shadow group to report.

## Method C experiment: ring-median and blend removal (pre-registered 2026-12-10)

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app. It uses only the fourteen images in `tests/corpus/real/`. The method,
the chosen constants and the success rule below were written down before the
experiment was run; no threshold, distance or rule was changed after seeing a
result.

### Fixed method

- **Candidates, scores and stroke test.** Exactly as Method A. The candidates
  are the top 8 colours on the 5-bit grid; a candidate is kept only when
  `region_has_accepted_line(frame, area, candidate, TEXT_COLOUR_TOLERANCE)`
  passes; its score is `inside share - ring share`, with the ring defined
  exactly as Method A: padding `max(4, round(0.3 * box height))` pixels on every
  side, clipped to the frame, excluding the box.
- **Ring median.** The per-channel median of the ring pixels. For an even count
  the median is the average of the two middle values, rounded half up. This is
  the same median definition Method B uses.
- **Removal, before ranking.** Two removals are applied to the valid candidates:
  1. **Background-like.** Remove any candidate whose red, green and blue
     channels are each within `T = 24` of the ring median (at most 24 per
     channel).
  2. **Blend.** Process the remaining candidates in descending score order
     (ties by packed RGB ascending). For each candidate, if it lies within the
     blend distance `D = 12` of the line segment between the ring median and a
     stronger candidate that is still remaining, remove it. The distance is the
     Euclidean RGB distance from the candidate to its nearest point on the
     segment; a candidate beyond either end of the segment is not a blend. A
     stronger candidate is one with a strictly higher score, so the candidates
     already kept in this pass.
- **Ranking and confidence.** The remaining candidates are ranked exactly as
  Method A: highest score first, an exact tie keeping the lower packed colour.
  The best candidate is `High` when its score is at least `0.05` and at least
  `2.0` times the runner-up, otherwise `Low`. With no candidate remaining the
  result is no colour, `None`.

### Why `T = 24` and `D = 12`

Both choices are the smaller of the two options, and both are chosen to protect
the two safety conditions of the success rule (no wrong High, and every
Method A-correct High kept).

- **`T = 24`.** The correctness tolerance is 16 per channel. A candidate within
  16 of the ring median is within the correctness tolerance of the background,
  so it cannot be reliably told apart from background; JPEG noise can move a
  colour by several units, so the threshold needs a margin above 16. 24 is 16
  plus an 8-unit noise margin. 32 would remove genuine low-contrast text that is
  24-32 units from the background, which risks losing a correct High or turning
  a correct Low into a wrong High.
- **`D = 12`.** A blend of background and text lies on the line between them, so
  its perpendicular distance is near zero; 12 is enough to catch it. 16 equals
  the correctness tolerance, so it could remove a genuine distinct colour that
  happens to lie within 16 of the line. 12 is the tighter, safer choice.

### Success rule

Method C succeeds only if all three hold on the 34 model-box lines:

1. it has zero wrong `High` answers;
2. every line where Method A is `High` and correct is still `High` and correct;
3. it produces strictly more correct `High` answers than Method A's 19.

If it fails, it is rejected. No threshold, distance or rule is changed after the
result is seen.

### Result (2026-12-10)

Method C passed the pre-registered rule. No threshold, distance or rule was
changed after this result.

| Method | Lines | High | High-correct | Low | Low-correct | None | Exact-correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Method A (`palette-stroke`) | 34 | 19 | 19 | 15 | 8 | 0 | 27 / 34 (79.4%) |
| Method C (`ring-median-blend`) | 34 | 24 | 24 | 9 | 6 | 1 | 30 / 34 (88.2%) |

- **No wrong High: yes.** Method C has no wrong High answer.
- **Keeps every Method A-correct High: yes.** All 19 Method A High answers stay
  High and correct.
- **More correct High: yes.** 24 against 19. The five new correct High answers
  are `photo-contrast-1.jpg` line 1, `photo-contrast-2.jpg` line 1,
  `photo-contrast-4.jpg` line 1, `photo-contrast-5.jpg` line 1 and
  `photo-contrast-6.jpg` line 3.

The five gains are all plain-text lines where Method A's runner-up was a
background-like colour or a blend. Removing it left the true fill as the only
strong candidate. For example, on `photo-contrast-1.jpg` line 1 the ring median
is `#3866b5` and the wrong `#3867c2` is within 24 per channel of it, so it is
removed and the true `#f0f0f0` wins. On `photo-contrast-6.jpg` line 3 the
runner-up `#dde2ec` lies on the line between the ring median `#7082ae` and the
true `#eff0f4`, so it is removed as a blend.

One Method A wrong Low became `None`: `photo-contrast-1.jpg` line 2. Both of its
candidates are background-like blue, so all are removed. This is not a wrong
High and does not affect the rule.

The three remaining wrong Low answers are unchanged: `photo-contrast-6.jpg`
line 2 and `photo-contrast-small.jpg` lines 1 and 2. Their strongest candidate
is a dark region or the black outline, which is neither within 24 of the ring
median nor a blend, so it is kept. The outlined Low-but-correct lines also stay
Low because their runner-up is the genuine black outline, not a blend.

#### Per-line results, plain images

| Image | Line | Truth | Method A | Method C | A correct | C correct |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 1 | `#0006ff` | `#0208fc` (high) | `#0208fc` (high) | yes | yes |
| `flat-contrast-1.jpg` | 2 | `#0006ff` | `#0107fc` (high) | `#0107fc` (high) | yes | yes |
| `flat-contrast-2.jpg` | 1 | `#0006ff` | `#0208fd` (high) | `#0208fd` (high) | yes | yes |
| `flat-contrast-2.jpg` | 2 | `#0006ff` | `#0107fc` (high) | `#0107fc` (high) | yes | yes |
| `photo-contrast-1.jpg` | 1 | `#f1f0f5` | `#3867c2` (low) | `#f0f0f0` (high) | no | yes |
| `photo-contrast-1.jpg` | 2 | `#f1f0f5` | `#376bc6` (low) | `none` (none) | no | no |
| `photo-contrast-2.jpg` | 1 | `#1c1c1c` | `#6aabe3` (low) | `#1b1b1b` (high) | no | yes |
| `photo-contrast-2.jpg` | 2 | `#1c1c1c` | `#1b1b1b` (high) | `#1b1b1b` (high) | yes | yes |
| `photo-contrast-3.jpg` | 1 | `#0007fe` | `#0107fc` (high) | `#0107fc` (high) | yes | yes |
| `photo-contrast-3.jpg` | 2 | `#0007fe` | `#0107fc` (high) | `#0107fc` (high) | yes | yes |
| `photo-contrast-4.jpg` | 1 | `#fe0003` | `#a8b8b8` (low) | `#fc0202` (high) | no | yes |
| `photo-contrast-4.jpg` | 2 | `#fe0003` | `#fc0202` (high) | `#fc0202` (high) | yes | yes |
| `photo-contrast-4.jpg` | 3 | `#fe0003` | `#fb0102` (high) | `#fb0102` (high) | yes | yes |
| `photo-contrast-5.jpg` | 1 | `#ffffff` | `#f4f5f7` (low) | `#f4f5f7` (high) | yes | yes |
| `photo-contrast-5.jpg` | 2 | `#ffffff` | `#fafafa` (high) | `#fafafa` (high) | yes | yes |
| `photo-contrast-5.jpg` | 3 | `#ffffff` | `#fefefd` (high) | `#fefefd` (high) | yes | yes |
| `photo-contrast-6.jpg` | 1 | `#fbfdfa` | `#fcfdfd` (high) | `#fcfdfd` (high) | yes | yes |
| `photo-contrast-6.jpg` | 2 | `#fbfdfa` | `#363235` (low) | `#363235` (low) | no | no |
| `photo-contrast-6.jpg` | 3 | `#fbfdfa` | `#eff0f4` (low) | `#eff0f4` (high) | yes | yes |
| `photo-contrast-7.jpg` | 1 | `#cfff09` | `#cbfe02` (high) | `#cbfe02` (high) | yes | yes |
| `photo-contrast-7.jpg` | 2 | `#cfff09` | `#cbfe02` (high) | `#cbfe02` (high) | yes | yes |
| `photo-contrast-7.jpg` | 3 | `#cfff09` | `#cbfe02` (high) | `#cbfe02` (high) | yes | yes |
| `photo-contrast-people.jpg` | 1 | `#ff0101` | `#fc0202` (low) | `#fc0202` (low) | yes | yes |
| `photo-contrast-people.jpg` | 2 | `#ff0101` | `#fc0202` (high) | `#fc0202` (high) | yes | yes |
| `photo-contrast-people.jpg` | 3 | `#ff0101` | `#fc0202` (high) | `#fc0202` (high) | yes | yes |

#### Per-line results, outline images

| Image | Line | Truth | Method A | Method C | A correct | C correct |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0006ff` | `#0107fc` (low) | `#0107fc` (low) | yes | yes |
| `flat-contrast-outline-1.jpg` | 2 | `#0006ff` | `#0107fc` (high) | `#0107fc` (high) | yes | yes |
| `photo-contrast-outline.jpg` | 1 | `#0006ff` | `#0107fc` (low) | `#0107fc` (low) | yes | yes |
| `photo-contrast-outline.jpg` | 2 | `#0006ff` | `#0107fc` (low) | `#0107fc` (low) | yes | yes |
| `photo-contrast-people-outline.jpg` | 1 | `#ff0101` | `#fc0102` (low) | `#fc0102` (low) | yes | yes |
| `photo-contrast-people-outline.jpg` | 2 | `#ff0101` | `#fc0202` (low) | `#fc0202` (low) | yes | yes |
| `photo-contrast-people-outline.jpg` | 3 | `#ff0101` | `#fc0202` (high) | `#fc0202` (high) | yes | yes |
| `photo-contrast-small.jpg` | 1 | `#fffdff` | `#030305` (low) | `#030305` (low) | no | no |
| `photo-contrast-small.jpg` | 2 | `#fffdff` | `#2e5094` (low) | `#2e5094` (low) | no | no |

No image in `tests/corpus/real/` is labelled as a shadow image, so there is no
shadow group to report.

### Low-confidence suggestions

This follow-up uses the current 40 labelled lines (16 real images, including
`photo-text-black.jpg`) and the shipped model boxes (unclip 1.2, overlap
resolution). Method A and Method C are separate code paths: `method_a` calls
`framecheck_core::estimate_text_colour`, while `method_c` is the evaluation's
own ring-median/blend implementation, and `run_method_c` calls both. They agree
on the final colour and confidence for all 40 lines, so the Method A and
Method C totals in the current run are identical by agreement, not because one
row is copied from the other.

**Candidates removed.** Method C's background-like or blend rule removed at
least one candidate on **35 of the 40 lines**. The five lines with no removal
are `flat-contrast-1.jpg` 1 and 2, `flat-contrast-2.jpg` 2,
`photo-contrast-people-outline.jpg` 2 and `photo-text-black.jpg` 2. The 35 lines,
by image and line, are:
`flat-contrast-2.jpg` 1; `flat-contrast-outline-1.jpg` 1, 2;
`photo-contrast-1.jpg` 1, 2; `photo-contrast-2.jpg` 1, 2;
`photo-contrast-3.jpg` 1, 2; `photo-contrast-4.jpg` 1, 2, 3;
`photo-contrast-5.jpg` 1, 2, 3; `photo-contrast-6.jpg` 1, 2, 3;
`photo-contrast-7.jpg` 1, 2, 3; `photo-contrast-outline.jpg` 1, 2;
`photo-contrast-people-outline.jpg` 1, 3; `photo-contrast-people.jpg` 1, 2, 3;
`photo-contrast-small.jpg` 1, 2; `photo-text-black.jpg` 1, 3;
`photo-text-cyan.jpg` 1, 2, 3.

**Rank of the truth among kept candidates.** For the nine lines where Method C
returns Low or None, the truth colour (within 16 per channel) among the kept
candidates ordered by score ranks as follows.

| Image | Line | Method C | Kept | Truth | Top kept | Truth rank |
| --- | --- | --- | --- | --- | --- | --- |
| `photo-contrast-1.jpg` | 2 | None | 0 | `#f1f0f5` | - | not present |
| `photo-contrast-6.jpg` | 2 | Low | 4 | `#fbfdfa` | `#fdfdfd` | 1 |
| `photo-contrast-outline.jpg` | 1 | Low | 7 | `#0006ff` | `#0107fc` | 1 |
| `photo-contrast-people-outline.jpg` | 1 | Low | 4 | `#ff0101` | `#fc0102` | 1 |
| `photo-contrast-people-outline.jpg` | 3 | Low | 4 | `#ff0101` | `#fc0202` | 1 |
| `photo-contrast-small.jpg` | 1 | Low | 2 | `#fffdff` | `#030305` | 2 |
| `photo-contrast-small.jpg` | 2 | Low | 3 | `#fffdff` | `#030305` | 2 |
| `photo-text-black.jpg` | 1 | Low | 4 | `#0a0a0a` | `#0a0a0a` | 1 |
| `photo-text-cyan.jpg` | 1 | Low | 4 | `#00d6ff` | `#c8d1da` | 2 |

**Summary.** 5 of 9 have the truth at rank 1, 8 of 9 are within the top two
(and the top three), and 1 of 9 (the None line) has the truth removed entirely.

## Method D experiment: ring clean-up, edge crispness and enclosure (pre-registered 2026-12-10)

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app, and it does not change Methods A, B or C. It uses only the fifteen
images in `tests/corpus/real/` (37 labelled lines). The three lines on
`photo-text-cyan.jpg` were added after the Method C experiment, so Method C's
baseline on these 37 lines is 25 correct High rather than the 24 recorded on
the earlier 34 lines. The method, the chosen constants and the success rule
below were written down before the experiment was run; no threshold, fraction
or rule was changed after seeing a result.

### Fixed method

Method D is Method C plus three additions, D1, D2 and D3. The base is exactly
Method C: the same candidates (the top 8 colours on the 5-bit grid), the same
stroke test `region_has_accepted_line(frame, area, candidate,
TEXT_COLOUR_TOLERANCE)`, the same score `inside share - ring share`, the same
background-like removal (`T = 24`), the same blend removal (`D = 12`) and the
same High/Low rule (`score >= 0.05` and `score >= 2.0 * runner_up`). The
additions are:

**D1, ring clean-up.** When building a line's ring (for the ring share and for
the ring median), exclude every pixel inside any other detected line box in the
same image. The line's own box is the model box matched to that line. "Any
other detected line box" means every model box in the same image whose
`(x, y, width, height)` is not equal to the line's own box; this includes boxes
that match no labelled line. The ring is otherwise built exactly as Method C:
padding `max(4, round(0.3 * box height))` pixels on every side, clipped to the
frame, excluding the line's own box. If the cleaned ring is empty, the
uncleaned Method C ring is used; if that is also empty, the box pixels are used
for the ring median (as Method C does).

**D2, edge crispness.** For each candidate that passes the stroke test, measure
the transition width at its mask boundary and remove the candidate when the
median width is greater than `W = 3` pixels.

- **Mask.** The candidate's mask is the set of pixels inside the line's box
  whose red, green and blue channels are each within `TEXT_COLOUR_TOLERANCE` of
  the candidate colour. This is the same mask the stroke test builds.
- **Boundary pixels.** A mask pixel is a boundary pixel when at least one of its
  four edge-neighbours is outside the mask. A neighbour outside the line box
  counts as outside the mask. A neighbour outside the frame also counts as
  outside the mask, but it cannot supply a direction.
- **Direction.** For a boundary pixel `p`, the direction is the outward normal
  of the mask boundary: the normalized sum of the vectors from `p` to its
  non-mask four-neighbours that lie inside the frame. This is the discrete
  gradient direction of the mask indicator and coincides with the colour
  gradient across the edge. If the sum is the zero vector (no such neighbour,
  or opposite neighbours that cancel), the pixel is skipped.
- **Transition profile.** Let `C` be the candidate colour. Sample the frame
  along the ray `p + t * d` for `t = 0, 1, ..., 8` pixels, with bilinear
  interpolation. If a sample point lies outside the frame, the pixel is
  skipped. Let `N` be the colour at `t = 8`. If the Euclidean RGB distance
  between `N` and `C` is less than 16, there is no clear transition and the
  pixel is skipped. Let `u = (N - C) / |N - C|` and
  `f(t) = clamp(dot(colour(t) - C, u) / |N - C|, 0, 1)`.
- **Width.** `t10` is the first `t` at which `f` reaches 0.10, found by linear
  interpolation between adjacent samples; `t90` is the first `t` at or after
  `t10` at which `f` reaches 0.90, found the same way. If either is not reached
  within `t = 0..8`, the pixel is skipped. The width of the pixel is
  `t90 - t10`.
- **Median and removal.** The candidate's width is the median of the widths of
  its boundary pixels that were not skipped. If no boundary pixel yields a
  width, the candidate is kept (insufficient evidence). The candidate is
  removed when the median width is greater than `W = 3` pixels.
- **Order.** D2 is applied to the valid candidates before Method C's
  background-like and blend removals. A candidate removed by D2 is not
  available as a stronger candidate in the blend pass.

**D3, enclosure (fill versus outline).** D3 is applied to the candidates Method
C keeps, after the background-like and blend removals and before ranking.

- **Mask and band.** Each kept candidate's mask is defined as in D2. The
  2-pixel band just outside a mask is the set of pixels that are not in the
  mask and whose Chebyshev distance to the mask is at most 2 (the 8-connected
  dilation by a 2-pixel square, minus the mask).
- **Enclosure.** Candidate `X` is enclosed by candidate `Y` when at least
  `tau = 0.8` of the pixels in the 2-pixel band just outside `X`'s mask lie in
  `Y`'s mask.
- **Outline.** `Y` is an outline when it encloses at least one kept candidate
  `X` and at least 30% of the pixels in the 2-pixel band just outside `Y`'s
  mask lie in neither `X`'s nor `Y`'s mask (Y touches the background). If `Y`
  is an outline of several candidates, it is removed once.
- **Removal.** Every outline candidate is removed from the kept list at once,
  then the usual High/Low rule is applied to what remains. If nothing remains,
  the result is no colour, `None`.

### Why `W = 3` and `tau = 0.8`

Both choices are the more conservative of the two options, chosen to protect
the two safety conditions of the success rule (no wrong High, and every
Method C-correct High kept).

- **`W = 3`.** The corpus images are 1280x720 JPEGs. A sharp text edge,
  including JPEG ringing and anti-aliasing, is at most about two pixels wide in
  the 10-90 sense used here. A median width greater than three pixels indicates
  a genuinely soft edge (a shadow, a glow or out-of-focus text), not crisp
  text. `W = 2` would remove sharp text whose edge is three pixels wide because
  of JPEG ringing, which risks losing a correct High. `W = 3` removes only
  clearly soft edges.
- **`tau = 0.8`.** A true outline surrounds the fill on every side, so almost
  all of the 2-pixel band just outside the fill lies in the outline; 0.8 is
  easily met. A candidate that merely touches another candidate on one side has
  most of its band in the background, so it does not reach 0.7 either. `0.8` is
  the stricter choice and reduces the chance of treating a neighbour as an
  enclosure, which protects the no-wrong-High condition.

### Variants

Four variants are run: D1 only, D2 only, D3 only, and D1+D2+D3. The variant
reported as "Method D" is D1+D2+D3; the other three are the ablation.

### Success rule

Method D succeeds only if all three hold on the 37 model-box lines:

1. it has zero wrong `High` answers;
2. every line where Method C is `High` and correct is still `High` and correct;
3. it produces strictly more correct `High` answers than Method C's 25.

If it fails, it is rejected. No threshold, fraction or rule is changed after
the result is seen.

### Result (2026-12-10)

Method D failed the pre-registered rule. It produced more correct High answers
than Method C, but it also produced wrong High answers and lost lines Method C
got right. No threshold, fraction or rule was changed after this result.

| Method | Lines | High | High-correct | Low | Low-correct | None | Exact-correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Method A (`palette-stroke`) | 37 | 20 | 20 | 17 | 9 | 0 | 29 / 37 (78.4%) |
| Method C (`ring-median-blend`) | 37 | 25 | 25 | 11 | 7 | 1 | 32 / 37 (86.5%) |
| D1 only | 37 | 28 | 27 | 8 | 6 | 1 | 33 / 37 (89.2%) |
| D2 only | 37 | 25 | 25 | 11 | 6 | 1 | 31 / 37 (83.8%) |
| D3 only | 37 | 25 | 25 | 11 | 7 | 1 | 32 / 37 (86.5%) |
| **D1+D2+D3 (Method D)** | **37** | **28** | **26** | **8** | **6** | **1** | **32 / 37 (86.5%)** |

- **No wrong High: no.** Two wrong High answers:
  - `photo-contrast-people-outline.jpg` line 2: `#050304` (truth `#ff0101`)
  - `photo-contrast-small.jpg` line 1: `#030305` (truth `#fffdff`)
- **Keeps every Method C-correct High: no.** Two Method C-correct High lines
  are not High and correct under Method D:
  - `photo-contrast-2.jpg` line 2: Method C `#1b1b1b` (high, correct), Method D
    `#1b1b1b` (low, correct)
  - `photo-contrast-people-outline.jpg` line 3: Method C `#fc0202` (high,
    correct), Method D `#fc0202` (low, correct)
- **More correct High: yes.** 26 against Method C's 25.

**D3.** D3 changed the High/not-High answer on **0** lines and removed **no**
candidate on any line. The D3-only variant is identical to Method C on all 37
lines. The pre-registered enclosure test therefore had no effect on this
corpus: no kept candidate pair met `tau = 0.8` with the 2-pixel band. The
likely reason (an inference, not a measured result) is that the band includes
the letter counters and the background beyond the thin outline, so the
fraction of the band that lies in the outline stays below 0.8. The list of
lines where D3 removed a candidate is empty.

**Ablation.** D1 alone is the strongest variant on exact-correct (33 / 37) but
it has one wrong High (`photo-contrast-small.jpg` line 1) and loses one
Method C-correct High (`photo-contrast-2.jpg` line 2). D2 alone leaves the High
count unchanged and loses one exact-correct line
(`photo-contrast-people-outline.jpg` line 2, where it removes the correct fill
`#fc0202` and keeps the black outline). D3 alone is a no-op. Combining them
inherits D1's wrong High on `photo-contrast-small.jpg` line 1 and D2's wrong
High on `photo-contrast-people-outline.jpg` line 2, and loses the two Highs
listed above.

#### Per-line results, plain images

Legend: each method cell is `colour confidence correct`, where confidence is
`h` (High), `l` (Low) or `n` (None), and correct is `Y` or `N`.

| Image | Line | Truth | A | C | D1 | D2 | D3 | D1+D2+D3 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 1 | `#0006ff` | `#0208fc` h Y | `#0208fc` h Y | `#0208fc` h Y | `#0208fc` h Y | `#0208fc` h Y | `#0208fc` h Y |
| `flat-contrast-1.jpg` | 2 | `#0006ff` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `flat-contrast-2.jpg` | 1 | `#0006ff` | `#0208fd` h Y | `#0208fd` h Y | `#0208fd` h Y | `#0208fd` h Y | `#0208fd` h Y | `#0208fd` h Y |
| `flat-contrast-2.jpg` | 2 | `#0006ff` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-1.jpg` | 1 | `#f1f0f5` | `#3867c2` l N | `#f0f0f0` h Y | `#f0f0f0` h Y | `#f0f0f0` h Y | `#f0f0f0` h Y | `#f0f0f0` h Y |
| `photo-contrast-1.jpg` | 2 | `#f1f0f5` | `#376bc6` l N | none | none | none | none | none |
| `photo-contrast-2.jpg` | 1 | `#1c1c1c` | `#6aabe3` l N | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` h Y |
| `photo-contrast-2.jpg` | 2 | `#1c1c1c` | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` l Y | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` l Y |
| `photo-contrast-3.jpg` | 1 | `#0007fe` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-3.jpg` | 2 | `#0007fe` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-4.jpg` | 1 | `#fe0003` | `#a8b8b8` l N | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-contrast-4.jpg` | 2 | `#fe0003` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-contrast-4.jpg` | 3 | `#fe0003` | `#fb0102` h Y | `#fb0102` h Y | `#fb0102` h Y | `#fb0102` h Y | `#fb0102` h Y | `#fb0102` h Y |
| `photo-contrast-5.jpg` | 1 | `#ffffff` | `#f4f5f7` l Y | `#f4f5f7` h Y | `#f4f5f7` h Y | `#f4f5f7` h Y | `#f4f5f7` h Y | `#f4f5f7` h Y |
| `photo-contrast-5.jpg` | 2 | `#ffffff` | `#fafafa` h Y | `#fafafa` h Y | `#fafafa` h Y | `#fafafa` h Y | `#fafafa` h Y | `#fafafa` h Y |
| `photo-contrast-5.jpg` | 3 | `#ffffff` | `#fefefd` h Y | `#fefefd` h Y | `#fefefd` h Y | `#fefefd` h Y | `#fefefd` h Y | `#fefefd` h Y |
| `photo-contrast-6.jpg` | 1 | `#fbfdfa` | `#fcfdfd` h Y | `#fcfdfd` h Y | `#fcfdfd` h Y | `#fcfdfd` h Y | `#fcfdfd` h Y | `#fcfdfd` h Y |
| `photo-contrast-6.jpg` | 2 | `#fbfdfa` | `#363235` l N | `#363235` l N | `#363235` l N | `#363235` l N | `#363235` l N | `#363235` l N |
| `photo-contrast-6.jpg` | 3 | `#fbfdfa` | `#eff0f4` l Y | `#eff0f4` h Y | `#eff0f4` h Y | `#eff0f4` h Y | `#eff0f4` h Y | `#eff0f4` h Y |
| `photo-contrast-7.jpg` | 1 | `#cfff09` | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y |
| `photo-contrast-7.jpg` | 2 | `#cfff09` | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y |
| `photo-contrast-7.jpg` | 3 | `#cfff09` | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y |
| `photo-contrast-people.jpg` | 1 | `#ff0101` | `#fc0202` l Y | `#fc0202` l Y | `#fc0202` h Y | `#fc0202` l Y | `#fc0202` l Y | `#fc0202` h Y |
| `photo-contrast-people.jpg` | 2 | `#ff0101` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-contrast-people.jpg` | 3 | `#ff0101` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-text-cyan.jpg` | 1 | `#00d6ff` | `#c8d1da` l N | `#c8d1da` l N | `#03d6fd` l Y | `#c8d1da` l N | `#c8d1da` l N | `#03d6fd` l Y |
| `photo-text-cyan.jpg` | 2 | `#00d6ff` | `#02d6fd` l Y | `#02d6fd` l Y | `#02d6fd` h Y | `#02d6fd` l Y | `#02d6fd` l Y | `#02d6fd` h Y |
| `photo-text-cyan.jpg` | 3 | `#00d6ff` | `#02d5fd` h Y | `#02d5fd` h Y | `#02d5fd` h Y | `#02d5fd` h Y | `#02d5fd` h Y | `#02d5fd` h Y |

#### Per-line results, outline images

| Image | Line | Truth | A | C | D1 | D2 | D3 | D1+D2+D3 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0006ff` | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y |
| `flat-contrast-outline-1.jpg` | 2 | `#0006ff` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-outline.jpg` | 1 | `#0006ff` | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y |
| `photo-contrast-outline.jpg` | 2 | `#0006ff` | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` h Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` h Y |
| `photo-contrast-people-outline.jpg` | 1 | `#ff0101` | `#fc0102` l Y | `#fc0102` l Y | `#fc0102` l Y | `#fc0102` l Y | `#fc0102` l Y | `#fc0102` l Y |
| `photo-contrast-people-outline.jpg` | 2 | `#ff0101` | `#fc0202` l Y | `#fc0202` l Y | `#fc0202` h Y | `#050304` l N | `#fc0202` l Y | `#050304` h N |
| `photo-contrast-people-outline.jpg` | 3 | `#ff0101` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` l Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` l Y |
| `photo-contrast-small.jpg` | 1 | `#fffdff` | `#030305` l N | `#030305` l N | `#030305` h N | `#030305` l N | `#030305` l N | `#030305` h N |
| `photo-contrast-small.jpg` | 2 | `#fffdff` | `#2e5094` l N | `#2e5094` l N | `#030305` l N | `#2e5094` l N | `#2e5094` l N | `#030305` l N |

No image in `tests/corpus/real/` is labelled as a shadow image, so there is no
shadow group to report.

## Method E experiment: Method C + D1 + D3' (pre-registered 2026-12-10)

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app, and it does not change Methods A, B, C or D. It uses only the fifteen
images in `tests/corpus/real/` (37 labelled lines). The method, the chosen
constants and the success rule below were written down before the experiment
was run; no threshold, fraction or rule was changed after seeing a result.
The code is in `tools/detector-eval/crates/eval/src/colour_method_e.rs`; the run
entry point is `cargo eval-detect --colour-method-e`.

### Fixed method

Method E is Method C plus D1 and D3'. D2 is dropped. The base is exactly
Method C: the same candidates (the top 8 colours on the 5-bit grid), the same
stroke test `region_has_accepted_line(frame, area, candidate,
TEXT_COLOUR_TOLERANCE)`, the same score `inside share - ring share`, the same
background-like removal (`T = 24`), the same blend removal (`D = 12`) and the
same High/Low rule (`score >= 0.05` and `score >= 2.0 * runner_up`).

**D1, ring clean-up.** Exactly as registered for Method D. When building a
line's ring (for the ring share and for the ring median), exclude every pixel
inside any other detected line box in the same image. The line's own box is the
model box matched to that line. "Any other detected line box" means every
model box in the same image whose `(x, y, width, height)` is not equal to the
line's own box; this includes boxes that match no labelled line. The ring is
otherwise built exactly as Method C: padding `max(4, round(0.3 * box height))`
pixels on every side, clipped to the frame, excluding the line's own box. If
the cleaned ring is empty, the uncleaned Method C ring is used; if that is also
empty, the box pixels are used for the ring median (as Method C does).

**D3', enclosure with a corrected band.** D3' is D3 with one change to the
band. It is applied to the candidates Method C keeps, after the background-like
and blend removals and before ranking.

- **Mask.** Each kept candidate's mask is the set of pixels inside the line's
  box whose red, green and blue channels are each within
  `TEXT_COLOUR_TOLERANCE` (12) of the candidate colour. This is the same mask
  D3 uses.
- **Band.** The D3' band just outside a mask is the set of pixels that are not
  in the mask and whose Chebyshev distance to the mask is between 2 and 4
  inclusive. This skips the first pixel outside the mask (distance 1), which is
  mostly anti-aliasing and JPEG blur, and measures over the 2nd, 3rd and 4th
  pixels outside. The band is clipped to the frame.
- **Enclosure.** Candidate `X` is enclosed by candidate `Y` when at least
  `tau = 0.8` of the pixels in the D3' band just outside `X`'s mask lie in
  `Y`'s mask.
- **Neither.** A band pixel is "neither" when it is not within 16 per channel
  of `X` and not within 16 per channel of `Y` (at least one channel differs by
  more than 16 from each). This is the explicit 16-per-channel test in the
  pre-registration; it is deliberately looser than the 12-per-channel mask
  tolerance, so a pixel that is a blend of the two colours is not counted as
  background.
- **Outline.** `Y` is an outline when it encloses at least one kept candidate
  `X` and at least 30% of the pixels in the D3' band just outside `Y`'s mask
  are "neither" `X` nor `Y` (Y touches the background). If `Y` is an outline of
  several candidates, it is removed once.
- **Removal.** Every outline candidate is removed from the kept list at once,
  then the usual High/Low rule is applied to what remains. If nothing remains,
  the result is no colour, `None`.

### Why `tau = 0.8`

`tau = 0.8` is the stricter of the two allowed values and the same value
Method D registered. The D3' band is further from the fill and skips the
anti-aliasing ring, so a genuine outline that covers the 2-to-4 pixel band has
a fraction close to 1, while a candidate that merely touches the fill on one
side stays far below 0.7. The stricter value therefore protects the two safety
conditions of the success rule (no wrong High, and every Method C-correct High
kept) without needing to fire on a partial enclosure. Choosing 0.7 would only
admit more marginal enclosures, which is the risk the success rule is designed
to avoid.

### Variants

Three variants are run: D1 only (re-run for reference), D3' only, and D1+D3'
(Method E).

### Diagnostic (explanation only)

For every line of the outline images and of `photo-contrast-small.jpg`, the run
also prints, for the kept candidate closest to the truth colour, the enclosure
fraction under the D3 band (Chebyshev distance 1 to 2) and under the D3' band
(Chebyshev distance 2 to 4), plus the "neither" share of the D3' band outside
the other kept candidate that gives the largest D3' enclosure. The diagnostic
is for explanation only; it is not used to change Method E.

### Success rule

Method E succeeds only if all three hold on the 37 model-box lines:

1. it has zero wrong `High` answers;
2. every line where Method C is `High` and correct is still `High` and correct;
3. it produces strictly more correct `High` answers than Method C's 25.

If it fails, it is rejected. No threshold, fraction or rule is changed after
the result is seen.

### Result (2026-12-10)

Method E failed the pre-registered rule. D3' fired on no line, so Method E is
identical to D1 only: it produced more correct High answers than Method C, but
it also produced a wrong High answer and lost two lines Method C got right. No
threshold, fraction or rule was changed after this result.

| Method | Lines | High | High-correct | Low | Low-correct | None | Exact-correct |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Method A (`palette-stroke`) | 37 | 20 | 20 | 17 | 9 | 0 | 29 / 37 (78.4%) |
| Method C (`ring-median-blend`) | 37 | 25 | 25 | 11 | 7 | 1 | 32 / 37 (86.5%) |
| D1 only | 37 | 28 | 27 | 8 | 6 | 1 | 33 / 37 (89.2%) |
| D3' only | 37 | 25 | 25 | 11 | 7 | 1 | 32 / 37 (86.5%) |
| **D1+D3' (Method E)** | **37** | **28** | **27** | **8** | **6** | **1** | **33 / 37 (89.2%)** |

- **No wrong High: no.** One wrong High answer:
  - `photo-contrast-small.jpg` line 1: `#030305` (truth `#fffdff`)
- **Keeps every Method C-correct High: no.** Two Method C-correct High lines
  are not High and correct under Method E:
  - `photo-contrast-2.jpg` line 2: Method C `#1b1b1b` (high, correct), Method E
    `#1b1b1b` (low, correct)
  - `photo-contrast-people-outline.jpg` line 3: Method C `#fc0202` (high,
    correct), Method E `#fc0202` (low, correct)
- **More correct High: yes.** 27 against Method C's 25.

**D3'.** D3' fired on **no** line and removed **no** candidate. The D3'-only
variant is identical to Method C on all 37 lines (25 High, 25 High-correct, 32
exact-correct). Because D3' changed nothing, Method E is exactly D1 only, and
it inherits D1's wrong High on `photo-contrast-small.jpg` line 1 and D1's two
lost Method C-correct Highs. There are no before/after confidence changes to
report: no winning candidate changed confidence because D3' removed nothing.

**Why D3' did not fire.** The diagnostic below measures the truth-colour
candidate's enclosure under both bands. The largest D3' enclosure on any
diagnostic line is 0.554, far below `tau = 0.8`; the largest D3 enclosure is
0.630, also below 0.8. Condition (b) is satisfied on every diagnostic line
(the "neither" share is 0.515 to 0.876, above 30%), but condition (a) fails
everywhere. Moving the band from the first two pixels to the 2-to-4 pixel band
lowered the enclosure fraction on most lines rather than raising it (for
example 0.610 to 0.503 on `flat-contrast-outline-1.jpg` line 1), because these
outlines are thin and the 2-to-4 pixel band is mostly background beyond the
outline. The corrected band therefore does not rescue the enclosure test on
this corpus.

#### Per-line results, plain images

Legend: each method cell is `colour confidence correct`, where confidence is
`h` (High), `l` (Low) or `n` (None), and correct is `Y` or `N`.

| Image | Line | Truth | C | D1 | D3' | E |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 1 | `#0006ff` | `#0208fc` h Y | `#0208fc` h Y | `#0208fc` h Y | `#0208fc` h Y |
| `flat-contrast-1.jpg` | 2 | `#0006ff` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `flat-contrast-2.jpg` | 1 | `#0006ff` | `#0208fd` h Y | `#0208fd` h Y | `#0208fd` h Y | `#0208fd` h Y |
| `flat-contrast-2.jpg` | 2 | `#0006ff` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-1.jpg` | 1 | `#f1f0f5` | `#f0f0f0` h Y | `#f0f0f0` h Y | `#f0f0f0` h Y | `#f0f0f0` h Y |
| `photo-contrast-1.jpg` | 2 | `#f1f0f5` | none | none | none | none |
| `photo-contrast-2.jpg` | 1 | `#1c1c1c` | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` h Y | `#1b1b1b` h Y |
| `photo-contrast-2.jpg` | 2 | `#1c1c1c` | `#1b1b1b` h Y | `#1b1b1b` l Y | `#1b1b1b` h Y | `#1b1b1b` l Y |
| `photo-contrast-3.jpg` | 1 | `#0007fe` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-3.jpg` | 2 | `#0007fe` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-4.jpg` | 1 | `#fe0003` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-contrast-4.jpg` | 2 | `#fe0003` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-contrast-4.jpg` | 3 | `#fe0003` | `#fb0102` h Y | `#fb0102` h Y | `#fb0102` h Y | `#fb0102` h Y |
| `photo-contrast-5.jpg` | 1 | `#ffffff` | `#f4f5f7` h Y | `#f4f5f7` h Y | `#f4f5f7` h Y | `#f4f5f7` h Y |
| `photo-contrast-5.jpg` | 2 | `#ffffff` | `#fafafa` h Y | `#fafafa` h Y | `#fafafa` h Y | `#fafafa` h Y |
| `photo-contrast-5.jpg` | 3 | `#ffffff` | `#fefefd` h Y | `#fefefd` h Y | `#fefefd` h Y | `#fefefd` h Y |
| `photo-contrast-6.jpg` | 1 | `#fbfdfa` | `#fcfdfd` h Y | `#fcfdfd` h Y | `#fcfdfd` h Y | `#fcfdfd` h Y |
| `photo-contrast-6.jpg` | 2 | `#fbfdfa` | `#363235` l N | `#363235` l N | `#363235` l N | `#363235` l N |
| `photo-contrast-6.jpg` | 3 | `#fbfdfa` | `#eff0f4` h Y | `#eff0f4` h Y | `#eff0f4` h Y | `#eff0f4` h Y |
| `photo-contrast-7.jpg` | 1 | `#cfff09` | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y |
| `photo-contrast-7.jpg` | 2 | `#cfff09` | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y |
| `photo-contrast-7.jpg` | 3 | `#cfff09` | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y | `#cbfe02` h Y |
| `photo-contrast-people.jpg` | 1 | `#ff0101` | `#fc0202` l Y | `#fc0202` h Y | `#fc0202` l Y | `#fc0202` h Y |
| `photo-contrast-people.jpg` | 2 | `#ff0101` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-contrast-people.jpg` | 3 | `#ff0101` | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y | `#fc0202` h Y |
| `photo-text-cyan.jpg` | 1 | `#00d6ff` | `#c8d1da` l N | `#03d6fd` l Y | `#c8d1da` l N | `#03d6fd` l Y |
| `photo-text-cyan.jpg` | 2 | `#00d6ff` | `#02d6fd` l Y | `#02d6fd` h Y | `#02d6fd` l Y | `#02d6fd` h Y |
| `photo-text-cyan.jpg` | 3 | `#00d6ff` | `#02d5fd` h Y | `#02d5fd` h Y | `#02d5fd` h Y | `#02d5fd` h Y |

#### Per-line results, outline images

| Image | Line | Truth | C | D1 | D3' | E |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0006ff` | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y |
| `flat-contrast-outline-1.jpg` | 2 | `#0006ff` | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y | `#0107fc` h Y |
| `photo-contrast-outline.jpg` | 1 | `#0006ff` | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y | `#0107fc` l Y |
| `photo-contrast-outline.jpg` | 2 | `#0006ff` | `#0107fc` l Y | `#0107fc` h Y | `#0107fc` l Y | `#0107fc` h Y |
| `photo-contrast-people-outline.jpg` | 1 | `#ff0101` | `#fc0102` l Y | `#fc0102` l Y | `#fc0102` l Y | `#fc0102` l Y |
| `photo-contrast-people-outline.jpg` | 2 | `#ff0101` | `#fc0202` l Y | `#fc0202` h Y | `#fc0202` l Y | `#fc0202` h Y |
| `photo-contrast-people-outline.jpg` | 3 | `#ff0101` | `#fc0202` h Y | `#fc0202` l Y | `#fc0202` h Y | `#fc0202` l Y |
| `photo-contrast-small.jpg` | 1 | `#fffdff` | `#030305` l N | `#030305` h N | `#030305` l N | `#030305` h N |
| `photo-contrast-small.jpg` | 2 | `#fffdff` | `#2e5094` l N | `#030305` l N | `#2e5094` l N | `#030305` l N |

#### Enclosure diagnostic (explanation only)

The candidate is the kept Method C candidate closest to the truth colour. The
outline is the other kept candidate with the largest D3' enclosure of it. The
D3 band is Chebyshev distance 1 to 2; the D3' band is 2 to 4. "Neither" is the
share of the outline's D3' band that is within 16 per channel of neither the
candidate nor the outline.

| Image | Line | Truth | Candidate | Outline | D3 enc | D3' enc | Neither |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0006ff` | `#0107fc` | `#020206` | 0.610 | 0.503 | 0.515 |
| `flat-contrast-outline-1.jpg` | 2 | `#0006ff` | `#0107fc` | `#28286f` | 0.000 | 0.019 | 0.876 |
| `photo-contrast-outline.jpg` | 1 | `#0006ff` | `#0107fc` | `#040406` | 0.613 | 0.510 | 0.528 |
| `photo-contrast-outline.jpg` | 2 | `#0006ff` | `#0107fc` | `#040406` | 0.604 | 0.527 | 0.519 |
| `photo-contrast-people-outline.jpg` | 1 | `#ff0101` | `#fc0102` | `#050404` | 0.594 | 0.541 | 0.527 |
| `photo-contrast-people-outline.jpg` | 2 | `#ff0101` | `#fc0202` | `#050304` | 0.594 | 0.488 | 0.534 |
| `photo-contrast-people-outline.jpg` | 3 | `#ff0101` | `#fc0202` | `#070405` | 0.601 | 0.512 | 0.533 |
| `photo-contrast-small.jpg` | 1 | `#fffdff` | `#fcfcfb` | `#030305` | 0.630 | 0.554 | 0.776 |
| `photo-contrast-small.jpg` | 2 | `#fffdff` | `#fbfbfa` | `#030305` | 0.627 | 0.530 | 0.767 |

No image in `tests/corpus/real/` is labelled as a shadow image, so there is no
shadow group to report.

## What is still unknown

- **The large-text failure.** No tested general fix (640/960/1280 caps,
  multi-scale merging, lower pixel thresholds, or the pre-registered colour
  hybrid) recovers both lines on `photo-contrast-1.jpg`. The colour hybrid was
  tested and rejected: it helps that image and the fixtures but loses on the
  held-out set. The unclip ratio was tested separately (see "Unclip ratio and
  box tightness"): 1.0 and 0.84 lose coverage against 1.5, so they do not help.
  A polygon-based post-process is untested. A model that handles large text may
  be needed. (Corrected 2026-12-17: the cause is very low contrast, not size; see
  "Diagnosis: `photo-contrast-1.jpg`".)
- **The merged-line failure on `photo-contrast-7.jpg`.** It was the line-merge
  rule, not the model: a tall vertical detection bridged three line boxes. The
  core now measures the horizontal gap against the shorter box, which recovers
  the three lines (recall@0.5 0.00 -> 1.00) without changing any other real
  image or synthetic fixture. The tall false box remains. The rule has only
  been tested on this corpus; a larger corpus should confirm it.
- **The app's own boxes are harder than the labels.** With the shipped
  post-process, Method A is exact-correct on 27 of 34 model-box lines (79.4%),
  not 30 of 34 (88.2%) on the hand-drawn labels. Two lines on
  `photo-contrast-1.jpg` are only partly covered (IoU 0.44 and 0.035), and both
  are Low and wrong. The model-box figures now cover all 14 images.
- **The real corpus is small and repetitive.** Fourteen images, four held out,
  and three treatments of one photo. The per-tag figures are means over a few
  images. The held-out set is four images.
- **Browser coverage is one machine and one browser.** The timings are headless
  Chromium with one WASM thread on this machine. Mobile Safari, Firefox, WebGPU,
  multi-threaded WASM and cold-cache downloads are unmeasured.
- **Compressed transfer is measured only on the files.** The figures use
  `gzip -9` and `brotli -q 11`. Whether a real server negotiates brotli for
  `.wasm`, and how caching and range requests behave, is unmeasured.
- **RTen was measured on one model and one machine.** The native comparison is
  over all 18 corpus images, but the browser timing is one model, one browser
  and one machine. RTen's mobile and multi-threaded behaviour is unmeasured.
- **The synthetic fixtures are not photos.** They test the harness and the
  scorer, not real-world detection.

## Files

`tools/detector-eval/README.md` lists the files.

## Dependencies

These tables cover everything the evaluation has used. `ocrs`, `rten*`, the
Python packages, `onnxruntime-web` and `playwright` were removed from this tool
on 2026-12-12 with the experiments that used them.

Rust (all have an MIT, Apache-2.0 or BSD option):

| Dependency | Licence |
| --- | --- |
| `framecheck-core` (path) | MIT OR Apache-2.0 |
| `image` 0.25 | MIT OR Apache-2.0 |
| `serde` 1, `serde_json` 1, `toml` 0.8, `anyhow` 1 | MIT OR Apache-2.0 |
| `ocrs` 0.14, `rten` 0.28, `rten-imageproc` 0.28, `rten-model-file` 0.28 (RTen `.rten` loader) | MIT OR Apache-2.0 |
| transitive: `rayon`, `rten-*`, `flatbuffers`, `rustc_version`, `semver` (Rust), `bitflags`, `png`, `flate2`, `zune-jpeg`, `miniz_oxide`, `adler2`, `bytemuck`, `byteorder-lite`, `memchr`, `simd-adler32`, `moxcms`, `pxfm` | MIT / Apache-2.0 / BSD-3-Clause / Zlib / 0BSD / Unlicense, each with an MIT, Apache-2.0 or BSD option |

Python (development only, for `rten-convert`):

| Package | Licence |
| --- | --- |
| `rten-convert` 0.22.0 | MIT |
| transitive: `onnx` 1.23.2, `numpy`, `flatbuffers`, `protobuf`, `ml-dtypes`, `typing-extensions` | MIT / Apache-2.0 / BSD-3-Clause / PSF-2.0, each with an MIT or Apache-2.0 option |

The conversion used a Python 3.12 virtual environment because the system
Python 3.14 had no compatible `onnx` wheel. It is a one-off development step;
the generated `.rten` file is gitignored with the other models.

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

## Unclip ratio and box tightness (pre-registered 2026-12-11)

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app. It uses only the fifteen images in `tests/corpus/real/` (37 labelled
lines). The ratios, the definitions and the selection rule below were written
down before the experiment was run; no ratio, definition or rule was changed
after seeing a result.

### Fixed method

- **Model and post-process.** `paddle-tiny`, the same ONNX model and the same
  `framecheck_core::boxes_from_map` post-process the app uses. Only the DBNet
  unclip ratio changes. The pixel threshold (0.3), the box threshold (0.6), the
  line merge and every other setting stay at their shipped values.
- **Ratios.** Exactly three: `1.5` (the shipped baseline), `1.0` and `0.84`.
  `0.84` is `1 - 0.4^2`, the offset DBNet's training shrink of 0.4 removes, so
  it restores the original text size. No other value is tested.
- **Matching.** For each label box, the best model box is the box in the same
  image with the highest IoU against the label, using the rounded integer
  `AreaBox` the app uses. A label with no model box that overlaps it is
  unmatched. This is the existing `best_model_match` rule, unchanged.
- **Coverage (a).** For a label, coverage is the intersection area of the label
  and its best model box divided by the label area. An unmatched label has
  coverage 0. Report the number of the 37 labels with coverage at least 0.9 and
  the minimum coverage over all 37 labels.
- **Overlap (b).** The number of unordered pairs of model boxes in the same
  image whose rounded boxes have a strictly positive intersection area, summed
  over the fifteen images.
- **Tightness (c).** For each label with a best model box, the ratio of the
  model-box area to the label-box area. Report the median over those labels
  (the mean of the two middle values for an even count) and the number of labels
  included. Unmatched labels have no ratio and are excluded.
- **Method C (d).** The pre-registered Method C, unchanged, run on the best
  model box of every one of the 37 labels. An unmatched label is `None`. Report
  `High`, `High-correct`, wrong `High` (`High` minus `High-correct`), `Low`,
  `None` and exact-correct (correct at any confidence). Correctness is the
  existing rule: every channel within 16 of the truth.

### Selection rule

A ratio is acceptable only if all three hold:

1. coverage is no worse than the 1.5 baseline: the count of labels at 0.9 or
   more is at least the baseline count **and** the minimum coverage is at least
   the baseline minimum;
2. it has no wrong `High`;
3. it has more correct `High` answers than the 1.5 baseline.

Among the acceptable ratios choose the one with the most exact-correct lines;
ties go to the larger ratio. If none is acceptable, keep 1.5 and say so. The
baseline is the fallback, not a candidate: it cannot have more correct `High`
than itself. No value or rule is changed after the result is seen.

### Result (2026-12-11)

Run with `cargo run --release -p detector-eval -- --unclip-ratio` from
`tools/detector-eval/`. The tool writes `target/detector-eval/unclip-ratio.json`
and `unclip-ratio.md`.

The pre-registered rule chose ratio **1.50**. No tested ratio was acceptable, so
the baseline is kept.

| Ratio | Coverage >= 0.9 | Minimum coverage | Overlap pairs | Tightness median | High | High-correct | Wrong High | Low | None | Exact-correct |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1.50 | 34 / 37 | 0.035 | 9 | 1.151 (37) | 25 | 25 | 0 | 11 | 1 | 32 / 37 |
| 1.00 | 16 / 37 | 0.026 | 2 | 0.874 (37) | 29 | 29 | 0 | 8 | 0 | 34 / 37 |
| 0.84 | 6 / 37 | 0.023 | 1 | 0.797 (37) | 33 | 32 | 1 | 4 | 0 | 34 / 37 |

Tightness is the median over the labels with a model box; the count is shown
in brackets. Unmatched labels have no ratio and are excluded.

Selection: Ratio 1.00 is rejected because coverage at 0.9 is 16 against the
baseline's 34, minimum coverage is 0.026 against the baseline's 0.035. Ratio
0.84 is rejected because coverage at 0.9 is 6 against the baseline's 34,
minimum coverage is 0.023 against the baseline's 0.035, 1 wrong High.

#### Per-line results, baseline 1.5 (the chosen ratio)

| Image | Line | Ratio | Truth | Method C | Correct |
| --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 1 | 1.50 | `#0006ff` | `#0208fc` (high) | yes |
| `flat-contrast-1.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (high) | yes |
| `flat-contrast-2.jpg` | 1 | 1.50 | `#0006ff` | `#0208fd` (high) | yes |
| `flat-contrast-2.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (high) | yes |
| `flat-contrast-outline-1.jpg` | 1 | 1.50 | `#0006ff` | `#0107fc` (low) | yes |
| `flat-contrast-outline-1.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (high) | yes |
| `photo-contrast-1.jpg` | 1 | 1.50 | `#f1f0f5` | `#f0f0f0` (high) | yes |
| `photo-contrast-1.jpg` | 2 | 1.50 | `#f1f0f5` | `none` (none) | no |
| `photo-contrast-2.jpg` | 1 | 1.50 | `#1c1c1c` | `#1b1b1b` (high) | yes |
| `photo-contrast-2.jpg` | 2 | 1.50 | `#1c1c1c` | `#1b1b1b` (high) | yes |
| `photo-contrast-3.jpg` | 1 | 1.50 | `#0007fe` | `#0107fc` (high) | yes |
| `photo-contrast-3.jpg` | 2 | 1.50 | `#0007fe` | `#0107fc` (high) | yes |
| `photo-contrast-4.jpg` | 1 | 1.50 | `#fe0003` | `#fc0202` (high) | yes |
| `photo-contrast-4.jpg` | 2 | 1.50 | `#fe0003` | `#fc0202` (high) | yes |
| `photo-contrast-4.jpg` | 3 | 1.50 | `#fe0003` | `#fb0102` (high) | yes |
| `photo-contrast-5.jpg` | 1 | 1.50 | `#ffffff` | `#f4f5f7` (high) | yes |
| `photo-contrast-5.jpg` | 2 | 1.50 | `#ffffff` | `#fafafa` (high) | yes |
| `photo-contrast-5.jpg` | 3 | 1.50 | `#ffffff` | `#fefefd` (high) | yes |
| `photo-contrast-6.jpg` | 1 | 1.50 | `#fbfdfa` | `#fcfdfd` (high) | yes |
| `photo-contrast-6.jpg` | 2 | 1.50 | `#fbfdfa` | `#363235` (low) | no |
| `photo-contrast-6.jpg` | 3 | 1.50 | `#fbfdfa` | `#eff0f4` (high) | yes |
| `photo-contrast-7.jpg` | 1 | 1.50 | `#cfff09` | `#cbfe02` (high) | yes |
| `photo-contrast-7.jpg` | 2 | 1.50 | `#cfff09` | `#cbfe02` (high) | yes |
| `photo-contrast-7.jpg` | 3 | 1.50 | `#cfff09` | `#cbfe02` (high) | yes |
| `photo-contrast-outline.jpg` | 1 | 1.50 | `#0006ff` | `#0107fc` (low) | yes |
| `photo-contrast-outline.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (low) | yes |
| `photo-contrast-people-outline.jpg` | 1 | 1.50 | `#ff0101` | `#fc0102` (low) | yes |
| `photo-contrast-people-outline.jpg` | 2 | 1.50 | `#ff0101` | `#fc0202` (low) | yes |
| `photo-contrast-people-outline.jpg` | 3 | 1.50 | `#ff0101` | `#fc0202` (high) | yes |
| `photo-contrast-people.jpg` | 1 | 1.50 | `#ff0101` | `#fc0202` (low) | yes |
| `photo-contrast-people.jpg` | 2 | 1.50 | `#ff0101` | `#fc0202` (high) | yes |
| `photo-contrast-people.jpg` | 3 | 1.50 | `#ff0101` | `#fc0202` (high) | yes |
| `photo-contrast-small.jpg` | 1 | 1.50 | `#fffdff` | `#030305` (low) | no |
| `photo-contrast-small.jpg` | 2 | 1.50 | `#fffdff` | `#2e5094` (low) | no |
| `photo-text-cyan.jpg` | 1 | 1.50 | `#00d6ff` | `#c8d1da` (low) | no |
| `photo-text-cyan.jpg` | 2 | 1.50 | `#00d6ff` | `#02d6fd` (low) | yes |
| `photo-text-cyan.jpg` | 3 | 1.50 | `#00d6ff` | `#02d5fd` (high) | yes |

## Unclip ratio, corrected metric (pre-registered 2026-12-11)

The result in "Unclip ratio and box tightness" above used label-box coverage as
its coverage condition. That metric penalises tight boxes by construction,
because a hand-drawn label box includes a margin around the text. It does not
measure whether letters are cut off. This section keeps that result unchanged
and repeats the experiment with a metric that measures text-pixel recall
instead.

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app. It uses only the fifteen images in `tests/corpus/real/` (37 labelled
lines). The ratios, the definitions and the selection rule below were written
down before the experiment was run; no ratio, definition or rule was changed
after seeing a result.

### Fixed method

- **Model and post-process.** `paddle-tiny`, the same ONNX model and the same
  `framecheck_core::boxes_from_map` post-process the app uses. Only the DBNet
  unclip ratio changes. The pixel threshold (0.3), the box threshold (0.6), the
  line merge and every other setting stay at their shipped values.
- **Ratios.** Exactly four: `1.5` (the shipped baseline), `1.2`, `1.0` and
  `0.84`. `0.84` is `1 - 0.4^2`, the offset DBNet's training shrink of 0.4
  removes, so it restores the original text size. No other value is tested.
- **Matching.** For each label box, the best model box is the box in the same
  image with the highest IoU against the label, using the rounded integer
  `AreaBox` the app uses. A label with no model box that overlaps it is
  unmatched. This is the existing `best_model_match` rule, unchanged.
- **Text-pixel recall (a).** For each label, the truth fill colour is the
  line's fill from `tests/corpus/colours.toml` (a per-line `line_fills` entry
  is used when present, otherwise the image `fill`). A pixel inside the label
  box is a text pixel when every channel is within 16 of that truth fill.
  Recall is the fraction of the label's text pixels that lie inside the label's
  best model box at that ratio. A label with no best model box at that ratio
  has recall 0. A label with no text pixels has undefined recall and is
  reported as `n/a`.
- **Detection misses.** A label with no best model box at the 1.5 baseline is a
  detection miss. Detection misses are excluded from the recall metric at every
  ratio (they are still counted in Method C and in the 37-line totals).
- **Overlap (b).** The number of unordered pairs of model boxes in the same
  image whose rounded boxes have a strictly positive intersection area, summed
  over the fifteen images.
- **Tightness (c).** For each label with a best model box, the ratio of the
  model-box area to the label-box area. Report the median over those labels
  (the mean of the two middle values for an even count) and the number of
  labels included. Unmatched labels have no ratio and are excluded.
- **Method C (d).** The pre-registered Method C, unchanged, run on the best
  model box of every one of the 37 labels. An unmatched label is `None`. Report
  `High`, `High-correct`, wrong `High` (`High` minus `High-correct`), `Low`,
  `None` and exact-correct (correct at any confidence). Correctness is the
  existing rule: every channel within 16 of the truth.

### Selection rule

A ratio is acceptable only if all three hold:

1. no line has recall more than 0.05 below that line's recall at 1.5, and the
   median recall over the included lines is no more than 0.02 below the median
   at 1.5;
2. it has no wrong `High`;
3. it has more correct `High` answers than the 1.5 baseline.

Among the acceptable ratios choose the one with the most exact-correct lines;
ties go to fewer overlap pairs; further ties go to the larger ratio. If none is
acceptable, keep 1.5 and say so. The baseline is the fallback, not a candidate:
it cannot have more correct `High` than itself. No value or rule is changed
after the result is seen.

### Result (2026-12-11)

Run with `cargo run --release -p detector-eval -- --unclip-recall` from
`tools/detector-eval/`. The tool writes `target/detector-eval/unclip-recall.json`
and `unclip-recall.md`.

The pre-registered rule chose ratio **1.20**. Ratio 1.20 is acceptable and has the most exact-correct lines (33); 4 overlap pairs, no wrong High, 29 correct High against the baseline's 25

| Ratio | Overlap pairs | Tightness median | High | High-correct | Wrong High | Low | None | Exact-correct | Median recall |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1.50 | 9 | 1.151 (37) | 25 | 25 | 0 | 11 | 1 | 32 / 37 | 1.000 (37) |
| 1.20 | 4 | 0.979 (37) | 29 | 29 | 0 | 7 | 1 | 33 / 37 | 1.000 (37) |
| 1.00 | 2 | 0.874 (37) | 29 | 29 | 0 | 8 | 0 | 34 / 37 | 1.000 (37) |
| 0.84 | 1 | 0.797 (37) | 33 | 32 | 1 | 4 | 0 | 34 / 37 | 0.999 (37) |

Tightness is the median over the labels with a model box; the count is shown in brackets. Recall is the median over the lines matched at 1.5, with the count in brackets; detection misses at 1.5 are excluded.

Selection: Ratio 1.20 is acceptable. Ratio 1.00 is rejected because a line recall drops by 0.090 against the 0.05 limit. Ratio 0.84 is rejected because a line recall drops by 0.131 against the 0.05 limit, 1 wrong High. 

#### Per-line results, baseline 1.5 and chosen ratio

| Image | Line | Ratio | Truth | Method C | Recall | Correct |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-contrast-1.jpg` | 1 | 1.50 | `#0006ff` | `#0208fc` (high) | 1.000 | yes |
| `flat-contrast-1.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (high) | 1.000 | yes |
| `flat-contrast-2.jpg` | 1 | 1.50 | `#0006ff` | `#0208fd` (high) | 1.000 | yes |
| `flat-contrast-2.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (high) | 1.000 | yes |
| `flat-contrast-outline-1.jpg` | 1 | 1.50 | `#0006ff` | `#0107fc` (low) | 1.000 | yes |
| `flat-contrast-outline-1.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (high) | 1.000 | yes |
| `photo-contrast-1.jpg` | 1 | 1.50 | `#f1f0f5` | `#f0f0f0` (high) | 0.465 | yes |
| `photo-contrast-1.jpg` | 2 | 1.50 | `#f1f0f5` | `none` (none) | 0.081 | no |
| `photo-contrast-2.jpg` | 1 | 1.50 | `#1c1c1c` | `#1b1b1b` (high) | 1.000 | yes |
| `photo-contrast-2.jpg` | 2 | 1.50 | `#1c1c1c` | `#1b1b1b` (high) | 0.914 | yes |
| `photo-contrast-3.jpg` | 1 | 1.50 | `#0007fe` | `#0107fc` (high) | 1.000 | yes |
| `photo-contrast-3.jpg` | 2 | 1.50 | `#0007fe` | `#0107fc` (high) | 1.000 | yes |
| `photo-contrast-4.jpg` | 1 | 1.50 | `#fe0003` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-4.jpg` | 2 | 1.50 | `#fe0003` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-4.jpg` | 3 | 1.50 | `#fe0003` | `#fb0102` (high) | 1.000 | yes |
| `photo-contrast-5.jpg` | 1 | 1.50 | `#ffffff` | `#f4f5f7` (high) | 1.000 | yes |
| `photo-contrast-5.jpg` | 2 | 1.50 | `#ffffff` | `#fafafa` (high) | 1.000 | yes |
| `photo-contrast-5.jpg` | 3 | 1.50 | `#ffffff` | `#fefefd` (high) | 1.000 | yes |
| `photo-contrast-6.jpg` | 1 | 1.50 | `#fbfdfa` | `#fcfdfd` (high) | 1.000 | yes |
| `photo-contrast-6.jpg` | 2 | 1.50 | `#fbfdfa` | `#363235` (low) | 1.000 | no |
| `photo-contrast-6.jpg` | 3 | 1.50 | `#fbfdfa` | `#eff0f4` (high) | 1.000 | yes |
| `photo-contrast-7.jpg` | 1 | 1.50 | `#cfff09` | `#cbfe02` (high) | 1.000 | yes |
| `photo-contrast-7.jpg` | 2 | 1.50 | `#cfff09` | `#cbfe02` (high) | 1.000 | yes |
| `photo-contrast-7.jpg` | 3 | 1.50 | `#cfff09` | `#cbfe02` (high) | 1.000 | yes |
| `photo-contrast-outline.jpg` | 1 | 1.50 | `#0006ff` | `#0107fc` (low) | 1.000 | yes |
| `photo-contrast-outline.jpg` | 2 | 1.50 | `#0006ff` | `#0107fc` (low) | 1.000 | yes |
| `photo-contrast-people-outline.jpg` | 1 | 1.50 | `#ff0101` | `#fc0102` (low) | 1.000 | yes |
| `photo-contrast-people-outline.jpg` | 2 | 1.50 | `#ff0101` | `#fc0202` (low) | 1.000 | yes |
| `photo-contrast-people-outline.jpg` | 3 | 1.50 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-people.jpg` | 1 | 1.50 | `#ff0101` | `#fc0202` (low) | 1.000 | yes |
| `photo-contrast-people.jpg` | 2 | 1.50 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-people.jpg` | 3 | 1.50 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-small.jpg` | 1 | 1.50 | `#fffdff` | `#030305` (low) | 1.000 | no |
| `photo-contrast-small.jpg` | 2 | 1.50 | `#fffdff` | `#2e5094` (low) | 1.000 | no |
| `photo-text-cyan.jpg` | 1 | 1.50 | `#00d6ff` | `#c8d1da` (low) | 1.000 | no |
| `photo-text-cyan.jpg` | 2 | 1.50 | `#00d6ff` | `#02d6fd` (low) | 1.000 | yes |
| `photo-text-cyan.jpg` | 3 | 1.50 | `#00d6ff` | `#02d5fd` (high) | 1.000 | yes |
| `flat-contrast-1.jpg` | 1 | 1.20 | `#0006ff` | `#0208fc` (high) | 1.000 | yes |
| `flat-contrast-1.jpg` | 2 | 1.20 | `#0006ff` | `#0107fc` (high) | 0.992 | yes |
| `flat-contrast-2.jpg` | 1 | 1.20 | `#0006ff` | `#0208fd` (high) | 1.000 | yes |
| `flat-contrast-2.jpg` | 2 | 1.20 | `#0006ff` | `#0107fc` (high) | 1.000 | yes |
| `flat-contrast-outline-1.jpg` | 1 | 1.20 | `#0006ff` | `#0107fc` (high) | 1.000 | yes |
| `flat-contrast-outline-1.jpg` | 2 | 1.20 | `#0006ff` | `#0107fc` (high) | 0.999 | yes |
| `photo-contrast-1.jpg` | 1 | 1.20 | `#f1f0f5` | `#f0f0f0` (high) | 0.465 | yes |
| `photo-contrast-1.jpg` | 2 | 1.20 | `#f1f0f5` | `none` (none) | 0.066 | no |
| `photo-contrast-2.jpg` | 1 | 1.20 | `#1c1c1c` | `#1b1b1b` (high) | 1.000 | yes |
| `photo-contrast-2.jpg` | 2 | 1.20 | `#1c1c1c` | `#1b1c1b` (high) | 0.899 | yes |
| `photo-contrast-3.jpg` | 1 | 1.20 | `#0007fe` | `#0107fc` (high) | 0.999 | yes |
| `photo-contrast-3.jpg` | 2 | 1.20 | `#0007fe` | `#0107fc` (high) | 0.999 | yes |
| `photo-contrast-4.jpg` | 1 | 1.20 | `#fe0003` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-4.jpg` | 2 | 1.20 | `#fe0003` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-4.jpg` | 3 | 1.20 | `#fe0003` | `#fb0102` (high) | 1.000 | yes |
| `photo-contrast-5.jpg` | 1 | 1.20 | `#ffffff` | `#f6f7f8` (high) | 1.000 | yes |
| `photo-contrast-5.jpg` | 2 | 1.20 | `#ffffff` | `#fafafb` (high) | 1.000 | yes |
| `photo-contrast-5.jpg` | 3 | 1.20 | `#ffffff` | `#fefefd` (high) | 1.000 | yes |
| `photo-contrast-6.jpg` | 1 | 1.20 | `#fbfdfa` | `#fcfdfd` (high) | 1.000 | yes |
| `photo-contrast-6.jpg` | 2 | 1.20 | `#fbfdfa` | `#fdfdfd` (low) | 1.000 | yes |
| `photo-contrast-6.jpg` | 3 | 1.20 | `#fbfdfa` | `#eff0f4` (high) | 0.987 | yes |
| `photo-contrast-7.jpg` | 1 | 1.20 | `#cfff09` | `#cbfe02` (high) | 1.000 | yes |
| `photo-contrast-7.jpg` | 2 | 1.20 | `#cfff09` | `#cbfe02` (high) | 1.000 | yes |
| `photo-contrast-7.jpg` | 3 | 1.20 | `#cfff09` | `#cbfe02` (high) | 1.000 | yes |
| `photo-contrast-outline.jpg` | 1 | 1.20 | `#0006ff` | `#0107fc` (low) | 1.000 | yes |
| `photo-contrast-outline.jpg` | 2 | 1.20 | `#0006ff` | `#0107fc` (high) | 1.000 | yes |
| `photo-contrast-people-outline.jpg` | 1 | 1.20 | `#ff0101` | `#fc0102` (low) | 1.000 | yes |
| `photo-contrast-people-outline.jpg` | 2 | 1.20 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-people-outline.jpg` | 3 | 1.20 | `#ff0101` | `#fc0202` (low) | 1.000 | yes |
| `photo-contrast-people.jpg` | 1 | 1.20 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-people.jpg` | 2 | 1.20 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-people.jpg` | 3 | 1.20 | `#ff0101` | `#fc0202` (high) | 1.000 | yes |
| `photo-contrast-small.jpg` | 1 | 1.20 | `#fffdff` | `#030305` (low) | 1.000 | no |
| `photo-contrast-small.jpg` | 2 | 1.20 | `#fffdff` | `#030305` (low) | 1.000 | no |
| `photo-text-cyan.jpg` | 1 | 1.20 | `#00d6ff` | `#c8d1da` (low) | 0.972 | no |
| `photo-text-cyan.jpg` | 2 | 1.20 | `#00d6ff` | `#02d6fd` (high) | 0.994 | yes |
| `photo-text-cyan.jpg` | 3 | 1.20 | `#00d6ff` | `#02d5fd` (high) | 1.000 | yes |

#### Lines whose recall drops by more than 0.05

| Image | Line | Ratio | Recall at 1.5 | Recall | Drop |
| --- | --- | --- | --- | --- | --- |
| `photo-contrast-6.jpg` | 3 | 1.00 | 1.000 | 0.910 | 0.090 |
| `photo-contrast-6.jpg` | 3 | 0.84 | 1.000 | 0.869 | 0.131 |
| `photo-text-cyan.jpg` | 1 | 0.84 | 1.000 | 0.946 | 0.054 |

## Overlap resolution (Slice 5c.2-6b)

This measurement is evaluation-only. It uses the same fifteen real images and
37 labelled lines as the corrected-metric experiment, the same `paddle-tiny`
model and the same `framecheck_core::boxes_from_map` post-process. The only
change is the new overlap-resolution step in `framecheck-core`; no parameter,
threshold or rule was tuned against the corpus. The shipped unclip ratio is
1.20, so that is the primary before/after comparison. The other ratios are
reported because the same eval command produces them.

### Fixed method

- **Before.** The `framecheck-core` code before this slice: `boxes_from_map`
  merges lines, clamps boxes and sorts them, but leaves overlapping pairs
  untouched.
- **After.** The same code with `resolve_overlaps` applied after the merge and
  clamp steps. For each overlapping pair it resolves along the axis with the
  smaller overlap, moves both boundaries to the midpoint of the overlap, and
  leaves the pair unchanged when the overlap is more than 50 percent of the
  smaller box's extent on that axis or when either box would become smaller
  than `MIN_BOX_SIDE` or 50 percent of its original extent. It repeats for at
  most 10 passes with boxes sorted by `y` then `x`.
- **Metrics.** The corrected-metric definitions are unchanged: overlap pairs
  are unordered pairs of rounded model boxes with a positive intersection area;
  text-pixel recall is the fraction of a label's text pixels inside its best
  model box; Method C is the shipped estimator on that box. The command is
  `cargo eval-detect --unclip-recall` from the repository root. The before run
  was made before the core change and the after run after it; both wrote
  `target/detector-eval/unclip-recall.json`.

### Result (2026-12-11)

At the shipped ratio 1.20 the overlap pairs fall from 4 to 0 with no change to
the Method C counts and no line losing more than 0.05 recall.

| Ratio 1.20 | Overlap pairs | Tightness median | High | High-correct | Wrong High | Low | None | Exact-correct | Median recall |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Before | 4 | 0.979 (37) | 29 | 29 | 0 | 7 | 1 | 33 / 37 | 1.000 (37) |
| After | 0 | 0.976 (37) | 29 | 29 | 0 | 7 | 1 | 33 / 37 | 1.000 (37) |

Overlap pairs at every ratio produced by the command:

| Ratio | Before | After |
| --- | --- | --- |
| 1.50 | 9 | 0 |
| 1.20 | 4 | 0 |
| 1.00 | 2 | 0 |
| 0.84 | 1 | 0 |

Only two lines change at ratio 1.20, both by a small recall loss:

| Image | Line | Recall before | Recall after | Drop | Method C | Correct |
| --- | --- | --- | --- | --- | --- | --- |
| `photo-text-cyan.jpg` | 1 | 0.972 | 0.960 | 0.012 | `#c8d1da` (low) | no |
| `photo-text-cyan.jpg` | 2 | 0.994 | 0.990 | 0.005 | `#02d6fd` (high) | yes |

No line loses more than 0.05 recall at ratio 1.20, and there is no wrong High.
The stop condition is therefore not triggered for the shipped configuration.

At the non-shipped baseline ratio 1.50 the resolution turns one wrong Low into
a wrong High: `photo-contrast-small.jpg` line 1 is `#030305` (low, wrong)
before and `#030305` (high, wrong) after. The shipped ratio 1.20 keeps that line
Low and wrong, so this is a side effect of the tighter 1.50 boxes, not of the
shipped configuration. It is recorded here rather than hidden. Ratios 1.00 and
0.84 change only their overlap pairs; their Method C counts and per-line
results are unchanged.

## Box robustness

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app. It uses only the sixteen images in `tests/corpus/real/` (40 labelled
lines), the shipped estimator `framecheck_core::estimate_text_colour` (Method A)
and the correctness rule: every RGB channel within 16 of the truth fill in
`tests/corpus/colours.toml`. The model box for a line is the best-IoU box from
`paddle-tiny` with the shipped `boxes_from_map` post-process (unclip 1.2,
overlap resolution), exactly as the model-box evaluation above. The stress set,
Method H and the success rule below were written down before the experiment was
run; no percentage, tolerance or rule was changed after seeing a result. The
code is in `tools/detector-eval/crates/eval/src/colour_box_robustness.rs`; the
run entry point is `cargo eval-detect --box-robustness`.

### Fixed stress set

For each of the 40 labelled lines, the model box plus eight perturbed boxes,
each clamped to the image:

- **grow 4%** and **grow 12%**: move the left and right sides outward by 4% or
  12% of the box width, and the top and bottom sides outward by 4% or 12% of
  the box height.
- **shrink 4%** and **shrink 12%**: the same offsets inward.
- **shift 6% up, down, left, right**: move the whole box by 6% of the box height
  vertically (up, down) or 6% of the box width horizontally (left, right).

An offset is rounded to the nearest integer pixel (half away from zero). After
the offset, each side is clamped to the image: the left and top coordinates to
at least 0, the right and bottom coordinates to at most the image width and
height. A clamped box is kept at least one pixel wide and one pixel high. The
offset for a side is a percentage of the box dimension perpendicular to that
side; this reading keeps every perturbed box non-degenerate.

The named case is `photo-contrast-small.jpg`, box `x=355 y=86 w=156 h=44`
(image pixels), truth `#fffdff`. It is reported separately and is not one of the
40 x 9 stress boxes.

### Method H (agreement)

For a box, Method H runs the shipped estimator three times: on the box itself
(the original), on the box shrunk 8% and on the box grown 8%, using the same
offset and clamping rules as the stress set. Let `C` be the original estimate.

- If `C` is `None`, the result is `None`.
- Otherwise the result keeps `C`'s colour. It is `High` only when `C` is `High`
  and every colour returned by the shrunk and grown estimates (at any
  confidence, when one exists) is within 16 per channel of `C`'s colour. If a
  shrunk or grown estimate returns no colour, it does not disqualify `C`.
- In every other case the result is `Low`, with `C`'s colour and the three
  estimates' colours recorded as candidates.

No other rule changes: the estimator, its candidates, its scores and its
High/Low rule are the shipped ones, and Method H only post-processes the
confidence.

### Success rule

Method H succeeds only if both hold:

1. **No wrong High.** Across all 40 x 9 stress boxes and the named box, no
   result is `High` with a colour outside 16 per channel of the truth.
2. **Enough correct High on the model boxes.** On the 40 unperturbed model
   boxes, at least 28 results are `High` and correct. The current estimator has
   31 correct High on those boxes.

If either condition fails, Method H is rejected and no percentage or rule is
changed afterwards.

### Result (2026-12-12)

Run with `cargo run -p detector-eval -- --box-robustness` from
`tools/detector-eval/`. The tool writes
`target/detector-eval/box-robustness.json`. The model boxes are reproduced from
the cached paddle-tiny raw probability maps with the shipped post-process; the
40 unperturbed model boxes give 31 correct High for the current estimator,
matching the pre-registered baseline.

#### Step 1: current estimator

| Perturbation | Boxes | Wrong High | Correct High | Low | None |
| --- | --- | --- | --- | --- | --- |
| original | 40 | 0 | 31 | 8 | 1 |
| grow 4% | 40 | 1 | 31 | 7 | 1 |
| shrink 4% | 40 | 0 | 32 | 7 | 1 |
| grow 12% | 40 | 3 | 20 | 16 | 1 |
| shrink 12% | 40 | 1 | 33 | 6 | 0 |
| shift up | 40 | 0 | 31 | 8 | 1 |
| shift down | 40 | 1 | 32 | 6 | 1 |
| shift left | 40 | 0 | 30 | 8 | 2 |
| shift right | 40 | 0 | 30 | 8 | 2 |
| **Total** | **360** | **6** | **270** | **74** | **10** |

`Low` counts every Low answer; the JSON records how many of them are correct.

Wrong High answers (6):

| Image | Line | Perturbation | Estimate | Truth |
| --- | --- | --- | --- | --- |
| `photo-contrast-6.jpg` | 2 | grow 12% | `#353234` | `#fbfdfa` |
| `photo-contrast-small.jpg` | 1 | grow 4% | `#030305` | `#fffdff` |
| `photo-contrast-small.jpg` | 1 | shift down | `#030305` | `#fffdff` |
| `photo-contrast-small.jpg` | 2 | grow 12% | `#2e4f93` | `#fffdff` |
| `photo-contrast-small.jpg` | 2 | shrink 12% | `#030305` | `#fffdff` |
| `photo-text-cyan.jpg` | 1 | grow 12% | `#c8d1da` | `#00d6ff` |

Named case: `photo-contrast-small.jpg`, box `x=355 y=86 w=156 h=44`, truth
`#fffdff`. The current estimator returns `#030305` with High confidence, a
wrong High. This reproduces the hand-found failure.

#### Step 2: Method H

| Perturbation | Boxes | Wrong High | Correct High | Low | None |
| --- | --- | --- | --- | --- | --- |
| original | 40 | 0 | 28 | 11 | 1 |
| grow 4% | 40 | 1 | 27 | 11 | 1 |
| shrink 4% | 40 | 0 | 30 | 9 | 1 |
| grow 12% | 40 | 1 | 14 | 24 | 1 |
| shrink 12% | 40 | 1 | 32 | 7 | 0 |
| shift up | 40 | 0 | 28 | 11 | 1 |
| shift down | 40 | 1 | 28 | 10 | 1 |
| shift left | 40 | 0 | 28 | 10 | 2 |
| shift right | 40 | 0 | 27 | 11 | 2 |
| **Total** | **360** | **4** | **242** | **104** | **10** |

Wrong High answers (4):

| Image | Line | Perturbation | Estimate | Truth |
| --- | --- | --- | --- | --- |
| `photo-contrast-small.jpg` | 1 | grow 4% | `#030305` | `#fffdff` |
| `photo-contrast-small.jpg` | 1 | shift down | `#030305` | `#fffdff` |
| `photo-contrast-small.jpg` | 2 | shrink 12% | `#030305` | `#fffdff` |
| `photo-text-cyan.jpg` | 1 | grow 12% | `#c8d1da` | `#00d6ff` |

Named case: Method H returns `#030305` with High confidence, a wrong High.

#### Success rule

- **(a) No wrong High: no.** Method H has four wrong High answers across the
  360 stress boxes and one on the named case.
- **(b) At least 28 correct High on the 40 model boxes: yes.** Method H has 28
  correct High on the 40 unperturbed model boxes (the current estimator has 31).

Method H **FAILED** condition (a). It is rejected. No percentage, tolerance or
rule was changed after this result, and the experiment stops here.

## Wrong High fixes

This experiment is evaluation-only. It does not change `framecheck-core` or the
web app. It uses the same sixteen images, 40 labelled lines, model boxes, stress
set and correctness rule as "Box robustness" above. The methods, constants and
success rule below were written down before the experiment was run; no
threshold, tolerance or rule was changed after seeing a result. The code is in
`tools/detector-eval/crates/eval/src/colour_box_robustness_jk.rs`; the run entry
point is `cargo run -p detector-eval -- --box-robustness-jk` from
`tools/detector-eval/`.

### Fixed stress set and success rule

The stress set is exactly the one in "Box robustness": the 40 model boxes plus
eight perturbations each (grow 4%, shrink 4%, grow 12%, shrink 12%, shift
up/down/left/right), 360 boxes, plus the named case `photo-contrast-small.jpg`
box `x=355 y=86 w=156 h=44`, truth `#fffdff`. Correctness is every RGB channel
within 16 of the truth fill.

A method succeeds only if both hold:

1. **No wrong High.** Across all 360 stress boxes and the named box, no result
   is `High` with a colour outside 16 per channel of the truth.
2. **Enough correct High on the model boxes.** On the 40 unperturbed model
   boxes, at least 28 results are `High` and correct.

If either condition fails, the method is rejected. No percentage, tolerance or
rule is changed afterwards.

### Method J: raise the bar

Method J is the shipped estimator (Method A) on the box, with its colour, score
and runner-up unchanged. Only the confidence rule changes. For a score floor
`F` and a margin ratio `R`, the result is:

- `None` when Method A returns no colour;
- `High` when the score is at least `F` and at least `R` times the runner-up;
- `Low` otherwise.

The six combinations are `F` in {0.05, 0.10} and `R` in {2, 3, 4}. The
combination (0.05, 2) is the current rule. All six are reported.

### Method K: outward walk

Method K starts from Method C's kept list: the candidates that passed the stroke
test and were not removed as background-like or blend. The candidate colours and
scores are Method C's.

For a candidate `X` in the kept list:

- **Mask.** `M_X` is the set of frame pixels inside the box whose red, green and
  blue channels are each within 16 of `X`'s colour.
- **Boundary pixel.** A pixel `p` in `M_X` with at least one of its four
  orthogonal neighbours (up, down, left, right) not in `M_X`. A neighbour
  outside the frame counts as not in `M_X`.
- **Distance.** For a pixel `q`, `d(q)` is the largest of the three absolute
  channel differences between `q` and `X`.
- **Local gradient direction.** At a boundary pixel `p = (x, y)`, let
  `gx = d(x+1, y) - d(x-1, y)` and `gy = d(x, y+1) - d(x, y-1)`, where a
  neighbour outside the frame is replaced by the nearest in-frame pixel
  (coordinates clamped). If `gx` and `gy` are both zero, use the mask normal:
  the sum of the unit vectors from `p` to each orthogonal neighbour not in
  `M_X`. If that sum is also zero, the pixel has no direction and contributes no
  neighbour colour. Otherwise normalise `(gx, gy)` (or the mask normal) to a
  unit vector `(ux, uy)`.
- **Walk.** For `t = 1, 2, ..., 6`, sample the pixel at
  `(round(x + t*ux), round(y + t*uy))`. If the unrounded sample is outside the
  frame, the walk stops with no clear transition. If the sampled colour has
  `d > 24` (at least one channel differs from `X` by more than 24), the
  neighbour colour of `p` is that sampled colour and the walk stops. If no
  sample in `t = 1..6` has `d > 24`, `p` has no clear transition and contributes
  no neighbour colour.
- **Enclosure.** For two distinct kept candidates `X` and `Y`, let `B_X` be the
  boundary pixels of `X`. Let `R_X(Y)` be the number of pixels in `B_X` whose
  neighbour colour is within 16 per channel of `Y`. `X` is enclosed by `Y` when
  `|B_X| > 0` and `R_X(Y) / |B_X| >= tau`. A pixel with no clear transition
  counts in `|B_X|` and does not count in `R_X(Y)`.
- **Outline.** `Y` is an outline when there is an `X` such that `X` is enclosed
  by `Y` and `|B_Y| > 0` and `R_Y(X) / |B_Y| <= 0.40`, where `R_Y(X)` is the
  number of pixels in `B_Y` whose neighbour colour is within 16 per channel of
  `X`. A pixel with no clear transition counts in `|B_Y|` and does not count in
  `R_Y(X)`.
- **Removal and ranking.** Every `Y` that is an outline is removed from the kept
  list. The remaining candidates are ranked as Method C: highest score first,
  ties by packed RGB ascending. The best is `High` when its score is at least
  0.05 and at least 2.0 times the runner-up, otherwise `Low`. With no candidate
  remaining the result is `None`.

`tau` is 0.6 and 0.7; both are reported.

### Method K+J

The J combination used with Method K is chosen on the 40 unperturbed model
boxes: among the six combinations, keep those with zero wrong High on those
boxes, then choose the one with the most correct High on those boxes. Ties go to
the lower score floor, then the lower margin ratio. Method K+J is Method K with
the chosen combination's score floor and margin ratio in place of 0.05 and 2.0.
It is reported for both taus, one row per tau, because the task defines K+J on
the same tau grid as K. The chosen combination is reported.

### Reporting

For the current estimator, the six J rows, the two K rows and the two K+J rows,
the report gives wrong High, correct High, Low and None over the 360 stress
boxes, and correct High on the 40 unperturbed model boxes. It lists every
remaining wrong High (at most 20 rows) and the named box result. If no method
passes both conditions, the report says so plainly and stops.

### Result (2026-12-12)

Run with `cargo run --release -p detector-eval -- --box-robustness-jk` from
`tools/detector-eval/`. The tool writes
`target/detector-eval/box-robustness-jk.json`. The current estimator reproduces
the pre-registered baseline: 6 wrong High, 270 correct High, 74 Low and 10 None
over the 360 stress boxes, and 31 correct High on the 40 unperturbed model
boxes.

#### Totals

| Method | Wrong High | Correct High | Low | None | Model correct High | Passes (a) and (b) |
| --- | --- | --- | --- | --- | --- | --- |
| current | 6 | 270 | 74 | 10 | 31 | no |
| J 0.05 / 2 | 6 | 270 | 74 | 10 | 31 | no |
| J 0.05 / 3 | 1 | 228 | 121 | 10 | 27 | no |
| J 0.05 / 4 | 1 | 213 | 136 | 10 | 27 | no |
| J 0.10 / 2 | 6 | 260 | 84 | 10 | 30 | no |
| J 0.10 / 3 | 1 | 225 | 124 | 10 | 27 | no |
| J 0.10 / 4 | 1 | 211 | 138 | 10 | 27 | no |
| K tau 0.6 | 5 | 276 | 69 | 10 | 32 | no |
| K tau 0.7 | 5 | 276 | 69 | 10 | 32 | no |
| K+J tau 0.6 | 5 | 276 | 69 | 10 | 32 | no |
| K+J tau 0.7 | 5 | 276 | 69 | 10 | 32 | no |

The chosen J combination is 0.05 / 2, the current rule. K+J therefore uses the
current thresholds and has the same answers as K.

#### Named case

| Method | Named result | Outcome |
| --- | --- | --- |
| current | `#030305` high | wrong High |
| J 0.05 / 2 | `#030305` high | wrong High |
| J 0.05 / 3 | `#030305` low | Low |
| J 0.05 / 4 | `#030305` low | Low |
| J 0.10 / 2 | `#030305` high | wrong High |
| J 0.10 / 3 | `#030305` low | Low |
| J 0.10 / 4 | `#030305` low | Low |
| K tau 0.6 | `#030305` high | wrong High |
| K tau 0.7 | `#030305` high | wrong High |
| K+J tau 0.6 | `#030305` high | wrong High |
| K+J tau 0.7 | `#030305` high | wrong High |

#### Remaining wrong High

The six distinct wrong High answers are unchanged from the current estimator. The
table names the methods that still produce each one.

| Image | Line | Perturbation | Estimate | Truth | Still wrong High in |
| --- | --- | --- | --- | --- | --- |
| `photo-contrast-6.jpg` | 2 | grow 12% | `#353234` | `#fbfdfa` | current, J 0.05/2, J 0.10/2, K 0.6, K 0.7, K+J 0.6, K+J 0.7 |
| `photo-contrast-small.jpg` | 1 | grow 4% | `#030305` | `#fffdff` | current, J 0.05/2, J 0.10/2, K 0.6, K 0.7, K+J 0.6, K+J 0.7 |
| `photo-contrast-small.jpg` | 1 | shift down | `#030305` | `#fffdff` | current, J 0.05/2, J 0.10/2, K 0.6, K 0.7, K+J 0.6, K+J 0.7 |
| `photo-contrast-small.jpg` | 2 | grow 12% | `#2e4f93` | `#fffdff` | current, J 0.05/2, J 0.10/2, K 0.6, K 0.7, K+J 0.6, K+J 0.7 |
| `photo-contrast-small.jpg` | 2 | shrink 12% | `#030305` | `#fffdff` | current, J 0.05/2, J 0.10/2 |
| `photo-text-cyan.jpg` | 1 | grow 12% | `#c8d1da` | `#00d6ff` | all eleven methods |

K removes the `photo-contrast-small.jpg` line 2 shrink 12% wrong High (5 wrong
High instead of 6). It does not remove the other outline cases or the cyan case.
Raising the J bar to 3 or 4 removes the five outline wrong High answers but keeps
the cyan one, and drops the unperturbed correct High count to 27, below the
required 28.

#### Conclusion

**No method passes both conditions.**

- **(a) No wrong High: no.** J 0.05/3, J 0.05/4, J 0.10/3 and J 0.10/4 each
  leave one wrong High (`photo-text-cyan.jpg` line 1 grow 12%). K and K+J leave
  five. The named case is still a wrong High for K and K+J.
- **(b) At least 28 correct High on the 40 model boxes: no for the J rows that
  reduce the wrong High count.** Those four J rows have 27 correct High. K and
  K+J have 32, but they fail (a).

Method J, Method K and Method K+J are all rejected. No threshold, tolerance or
rule was changed after this result, and the experiment stops here.

### Wrong High fixes: follow-up

This follow-up is evaluation-only and does not change any method. It reports the
J 0.05/3 row in more detail.

#### The one remaining wrong High

| Image | Line | Perturbation | Returned | Truth | Score | Runner-up | Named box |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `photo-text-cyan.jpg` | 1 | grow 12% | `#c8d1da` | `#00d6ff` | 0.1650 | 0.0341 | no |

It is not the named box. The named box is `photo-contrast-small.jpg` box
`x=355 y=86 w=156 h=44`, truth `#fffdff`.

#### The four model-box lines that lose High

Compared with the current rule, J 0.05/3 returns `Low` on these four lines. The
returned colour is unchanged; only the confidence drops. The truth rank is the
position of the first candidate within 16 per channel of the truth in the
candidate list ordered by score (ties by packed RGB ascending).

| Image | Line | Returned | Confidence | Truth rank |
| --- | --- | --- | --- | --- |
| `flat-contrast-outline-1.jpg` | 1 | `#0107fc` | low | 1 |
| `photo-contrast-outline.jpg` | 2 | `#0107fc` | low | 1 |
| `photo-contrast-people-outline.jpg` | 2 | `#fc0202` | low | 1 |
| `photo-contrast-people.jpg` | 1 | `#fc0202` | low | 1 |

All four have the truth at rank 1: the returned colour is the top candidate and
is within 16 of the truth. The loss is purely the margin test: each score is at
least 0.05 but less than three times the runner-up (ratios 2.06, 2.39, 2.41 and
2.82).

## Text whose colour varies (pre-registered 2026-12-12)

**Status: both rounds failed their rule, round 2 by one file. Nothing ships.** No
threshold, case or rule below was changed after a result was seen.

Treating unclear lettering as "can't confirm" is an interim rule. It is safe, but
it can withhold a fair pass from decorative, script or very thin text, and should
be replaced when there is a reliable way to tell.

### Problem

Flat mode gives each area one text colour. A pixel within 12 per channel of it
is text; after the edge band is removed, every other pixel is background. When
text fades, the letters past the tolerance are scored as background, so the text
is compared with itself. On a local-only screenshot, two headlines fading from
`#ffffff` to about `#d2d2d2` on a dark photo report a worst ratio of 1.12:1 and
FAIL. Raising the global tolerance is not the fix: it would also hide pale
backgrounds that really fail.

The method must also suit deliberate gradient text later: any direction, and a
change of hue as well as lightness.

### Method

All distances are the largest per-channel difference. `S` is today's text mask
and `H` is the height of its bounding box. "Depth" is the Chebyshev distance
from a text pixel to the nearest non-text pixel; `D` is the 95th percentile, over
the columns that contain `S`, of the greatest depth of `S` in that column.

1. **Pieces.** Join two 4-connected pixels outside `S` when they differ by at
   most `s`. Each connected group of at least 8 pixels is a piece.
2. **Reach.** A piece is reachable when it has a pixel 4-adjacent to accepted
   text and within `s` of it, or when its median colour is within 24 of the
   median colour of accepted text lying within `H` of it horizontally. Repeat
   from newly accepted pieces until nothing changes. Accepted text starts as `S`.
3. **Letter check.** A reachable piece is rejected when any of these holds:
   - it touches the area's border;
   - it extends above or below `S` by more than `0.25 H`;
   - it is wider than `2 H`;
   - under 80% of its boundary pixels that do not touch accepted text have a
     pixel more than 24 away from them in colour within 3 px outside the piece;
   - accepted text and the piece together have a depth, inside the piece, above
     `1.75 D`.
4. **Clear or unclear.** A piece that is not rejected is clear when that depth is
   at most `1.25 D`, otherwise unclear. Both are accepted as text.
5. **Measure.** Edge and background pixels are found as today, from all accepted
   text. Each background pixel is scored against the per-channel median of the
   accepted text in a square of half-side `max(2, round(H / 4))` centred on its
   nearest accepted text pixel (ties: lowest y, then lowest x).
6. **Status.** As today, except that a pass which used an unclear piece is
   Unverified. A fail stays a fail. Rejected pieces stay background.

If no piece is accepted, the result must be identical to today's.

The step `s` is tried at 4 and 8. If both meet the success rule, 4 is chosen.

### Cases

Generated by us: bold sans text, 80 px high, saved as PNG and as JPEG quality 85.
The supplied colour is the colour at the start of the fade.

| Case | Text | Background | Required |
| --- | --- | --- | --- |
| G1 subtle fade | `#ffffff` to `#d2d2d2`, left to right | `#12343f` | Pass |
| G2 vertical fade | `#ffffff` to `#b4b4b4`, top to bottom | `#12343f` | Pass |
| G3 hue gradient | `#ffd200` to `#ff5a5a`, left to right | `#0b1030` | Pass |
| G4 failing fade | `#ffffff` to `#808080`, left to right | `#707070` | Fail |
| N1 pale sky | solid `#ffffff` | `#12343f`, blending over 40 px to `#e8e8e8` under the right half | Fail |
| N2 pale object | solid `#ffffff` | `#12343f` with a `#ebebeb` disc, 100 px across, behind two letters | Not Pass |
| N3 pale stripe | solid `#ffffff` | `#12343f` with a horizontal `#ebebeb` stripe, one stroke thick, behind every letter | Not Pass |
| N4 fade over a pale object | `#ffffff` to `#d2d2d2` | as N2, disc at the faded end | Not Pass |

N2, N3 and N4 only test the method if today's code fails them. Check that first;
if one does not fail today, enlarge its pale shape before running the method and
record the new size here.

### Success rule

A value of `s` succeeds only if all of these hold:

1. Every case gives its required status, as PNG and as JPEG.
2. Over the 360 boxes of "Box robustness", measured with each line's true fill
   colour, no result changes from Fail to Pass. Changes from Fail to Unverified
   are allowed and listed.
3. Both headlines on the local-only screenshot give Pass.

If neither value succeeds, nothing ships and the failing cases are reported.

### Out of scope

- **Estimating the colour of strong gradients.** The estimator returns one solid
  colour and may return None for them. The cases above supply the colour.
- **Sudden colour changes**, such as one coral word in a white line.
- **The 5% limit.** A fade that fails only in its last letter can stay under it,
  as a small failing patch can today.

### Round 1 result (2026-12-12)

Run with `cargo eval-detect --colour-drift`; the cases are drawn by
`tools/detector-eval/colour-drift-cases.py` (Liberation Sans Bold, two short words).
Before the run, today's code failed all sixteen files, so N2, N3 and N4 are fair
tests at their registered size.

| Rule | `s` = 4 | `s` = 8 |
| --- | --- | --- |
| 1. Required status | 12 of 16 | 12 of 16 |
| 2. No Fail to Pass over 360 boxes | held, no status changed | held, no status changed |
| 3. Both local-only headlines Pass | held | held |

**Both values fail rule 1. Nothing ships.** The files that missed are the same for
both: G1 (JPEG), G2 (PNG and JPEG) and G3 (JPEG). No case that must not pass did.

On the local-only headlines the worst ratio went from 1.12:1 to 6.95:1 and
6.70:1, with nothing failing.

Why it missed:

- **JPEG noise splits one letter into many pieces**, and each was checked alone. A
  fragment inside a letter has a soft edge, so it was rejected or made unclear.
- **`H` came from the seed.** In the vertical fade the seed is only the white strip
  at the top, so the rest of each letter was "off the line".

### Round 2 (pre-registered 2026-12-12)

The last round. It judges whole letters, not pieces. The thresholds were set from
the round 1 images and from glyph shapes, so those images are no longer
independent evidence; the held-out set below is.

Distances, "depth", `S` and the edge band are as in round 1. `h` is the height of
the area. The step is 8.

1. **Groups.** Join 4-connected pixels outside `S` that differ by at most 8. A
   group that touches the area's border or is wider than `2 h` is never text.
2. **Candidate text** starts as `S`. Repeat until nothing is added: a group joins
   when its median colour is within 24 of the median of the candidate text that is
   within 3 px of it, or, for groups of at least 8 pixels, within `h` of it
   horizontally. Groups under 8 pixels join but do not help others to join.
3. **Shapes** are the 8-connected parts of the candidate text, ignoring those
   under 8 pixels. `D` is the median of the shapes' greatest depths.
4. **Letter check**, for each shape that contains added pixels. It is rejected,
   and its added pixels go back to being background, when any of these holds:
   - it touches the area's border;
   - under 80% of its boundary pixels have a pixel more than 24 away in colour
     within 3 px outside it;
   - its greatest depth is above `1.75 D`;
   - **it has an edge inside it.** Smooth the shape with a 5x5 per-channel median
     of its own pixels. Count the pixels where the smoothed colour changes by more
     than 12 over 4 px to the right or down, with all five pixels on that line at
     depth 3 or more. The shape is rejected when the count is above `D` squared.
5. **Clear or unclear.** An accepted shape is unclear when its greatest depth is
   above `1.25 D`, when `D` is under 5 (too thin to look inside), or when there are
   fewer than three shapes.
6. **Measure** as round 1 step 5, with `h` for `H`.
7. **Status.** As round 1, except that an area that passes today is not made
   Unverified because of an unclear shape.

Why an inner edge: a fade is smooth inside a letter, but a pale object behind text
leaves a visible line where the two meet. On the round 1 images the count is 0 to
33 for true letters and at least 1,293 for text joined to the disc or stripe.

**Added cases.** N5: solid white text on `#12343f` with a short `#ebebeb` stripe,
one stroke thick and 160 px long, centred behind the text. Not Pass. N6: the G1
fade with the N4 disc in `#d7d7d7`, the text's own colour at that point. Not Pass.
Both must fail in today's code first, or their pale shape is enlarged and noted.
(Noted before any round 2 run: at 160 px N5 passes today with 3.76% failing, under
the 5% limit, so its stripe is 280 px long.)

**Held-out set.** All ten cases again with DejaVu Serif Bold, the words "Magic
hour", and JPEG quality 75. It is not drawn until the method is written and has
run on the first set.

**Success rule.** All of round 1's rules, on both sets. If it fails, nothing ships
and there is no third round.

### Round 2 result (2026-12-12)

| Rule, first set | Round 2 |
| --- | --- |
| 1. Required status | **19 of 20** |
| 2. No Fail to Pass over 360 boxes | held, no status changed (278 Fail, 82 Pass) |
| 3. Both local-only headlines Pass | held, worst ratio 6.95:1 and 6.70:1 |

**Round 2 fails rule 1, so nothing ships.** The miss is G2 as PNG, the vertical
fade: it stays a Fail, as it is today. All ten files that must not pass stayed a
Fail, and so did the failing fade and the pale sky. The held-out set was not drawn,
so it is still unseen.

The cause is a mistake in step 2 of the registered method. In a clean PNG the rest
of each letter is one group, and it is compared with the text by its median colour.
Half-way down a fade to `#b4b4b4` that median is more than 24 away from the white
strip above it, although the two meet with almost no change in colour. Round 1 also
let a group join when it touches the text within one step; round 2 left that out.
JPEG noise splits the letter into smaller groups, which is why G2 as JPEG passes.

Not covered by any case: the local-only subtitle, which is small, is accepted only
as unclear shapes. It already passes today, so it stays a Pass, but small faded text
that fails today would become "can't confirm" rather than Pass.

## Text variety: test set and baseline (2026-12-12)

The images above used one bold font on level lines. This set is for choosing a
way to separate text from background that works for many fonts, gradients, and
later for vertical and tilted text. This section is a baseline of the shipped
code. No method is tested here.

Draw it with `tools/detector-eval/text-variety-cases.py`, then run
`cargo eval-detect --text-variety`. There are 150 cases, each as PNG and JPEG
quality 85 (300 files), 960x540, one line per image. The correct result is worked
out from the drawn colours with the WCAG formula: background pixels more than 2 px
from the text are compared with the nearest text colour, and more than 5% under
4.5:1 is a Fail.

- **Fonts:** Liberation Sans Bold, Fira Sans Light, Noto Serif Display, Pacifico
  (joined script, OFL, downloaded to `target/`, not committed), Bangers.
- **Fills:** white, white to `#d2d2d2`, and "sunset": `#ffdd00` at the top to
  `#ff9e00` at the bottom.
- **Groups:** `style` (must pass), `low` (must fail), `trap` (a pale disc or
  stripe behind the text, must fail), `turned` and `turned-low` (90 degrees each
  way, stacked letters, 10, 30 and 45 degree tilts), `corner` (tilted text that is
  close to the limit).

| Group | Files | Line found (IoU 0.5) | All text covered | Correct result | False pass | False fail |
| --- | --- | --- | --- | --- | --- | --- |
| style | 120 | 120 | 120 | 42 | 0 | 70 |
| low | 60 | 60 | 60 | 56 | 0 | 0 |
| trap | 40 | 37 | 40 | 40 | 0 | 0 |
| turned | 48 | 44 | 48 | 35 | 0 | 13 |
| turned-low | 24 | 22 | 24 | 24 | 0 | 0 |
| corner | 8 | 6 | 8 | 7 | 0 | 1 |

Files that are neither correct nor false are Unverified. Measurement uses the true
box and the median of the true fill, so it does not depend on the finder.

- **Finding is not the problem on these images.** Every level line is found, and
  the boxes cover the text in all 300 files. The images are simple, with one
  line each, so this does not show that turned text is found on busy photos.
- **Measuring is.** Of the 120 `style` files the fade is right in 0 of 40 and the
  sunset in 8 of 40, against 34 of 40 for white.
- **The colour estimate is weak on the sunset:** High on 8 of the 40 `style` files,
  against 35 for white.
- **Big boxes hide failures on tilted text.** For the bold sunset line at 45 degrees
  in `corner`, 5.9% of the background near the letters fails, but only 1.64% of
  the whole box, so the 5% rule passes it. For the same reason, some "correct"
  results on tilted text are luck: the corners also dilute today's errors.

## Finding the text pixels: three methods (pre-registered 2026-12-12)

No threshold, case or rule below may change after a result is seen. This replaces
"Text whose colour varies", whose two rounds are spent; Method P is its round 2
with the known mistake corrected, now judged against an alternative and on a much
wider set. At most two rounds.

### Shared parts

`S`, depth, shapes, `D`, the inner-edge count and scoring are as in round 2 above.
`r` is the shorter side of the area, used wherever round 2 used `h`, so that
nothing assumes level text. A method proposes candidate text `T`, which contains
`S`. Every shape of `T` with added pixels must pass round 2's letter check, or its
added pixels go back to being background.

**Text share.** Today more than 40% text makes a result unreliable. Heavy lettering
really can fill more (Bangers fills 48% of its box here). The limit is 60% when no
shape of `T` touches the area's border and none was rejected, and 40% otherwise.

### Method P: follow the colour

Round 2's steps 1 and 2, with two changes:

- a group also joins when one of its pixels is 4-adjacent to candidate text (from
  `S` or a group of at least 8 pixels) and within 8 of it;
- there is no width limit on a group, because a joined script word is one shape.
  "Nearby" means within `r` of the group's bounds in both directions.

### Method Q: compare with the surroundings

1. The local background of a pixel is the per-channel median of the frame within
   `r` of it (a square). It is worked out on a grid with spacing
   `max(1, floor(r / 12))` from pixels with the same spacing, and each pixel uses
   its nearest grid point.
2. A pixel stands out when it is more than 24 from its local background. Join
   standing-out pixels that are 8-connected; ignore parts under 8 pixels.
3. A part is candidate text when at least 8 of its pixels are in `S`, or when its
   median colour is within 24 of the median of the candidate text within `r` of its
   bounds. Repeat until nothing is added.

### Method C: both must agree

P and Q each give a status before the "unclear" rule is applied. If both are Pass
the result is Pass, if both are Fail it is Fail, and otherwise Unverified. Unclear
shapes are ignored: agreement replaces that caution. The aim is fewer "can't
confirm" results on thin and script text.

### Success rule

On the "Text variety" set, with the true box and the median of the true fill:

1. **No false pass.** No file whose correct result is Fail gives Pass, in any group.
   The same holds for G4 and N1 to N6 of the drift cases.
2. **Readable text passes.** At least 108 of the 120 `style` files (90%) are Pass,
   and at least 75% for each font, fill and size.
3. **Corpus.** Over the 360 robustness boxes no Fail becomes Pass.
4. Both local-only headlines are Pass.

`turned` and `corner` are reported but only rule 1 applies to them, because turned
text is a later stage.

Of the methods that meet all four, the one with the most `style` passes is chosen;
a tie goes to P, then Q. It is then run **once** on the held-out set below, where
rules 1 and 2 must hold too. If no method succeeds, or the held-out run fails,
nothing ships.

**Held-out set.** The same groups with other fonts (DejaVu Serif Bold, Open Sans
Light, Passion One, Dancing Script, JetBrains Mono), the words "Magic hour" and
JPEG quality 75, on a different noise texture. It is not drawn before a method is
chosen.

### Round 1 result (2026-12-12)

Run with `cargo eval-detect --text-methods`. The held-out set was not drawn.

| Rule | Today | P | Q | C |
| --- | --- | --- | --- | --- |
| 1. False passes (124 variety files, plus the drift cases) | 0 | 0 | 0 | 0 |
| 2. `style` files that Pass, of 120 (needs 108) | 42 | **62** | **55** | **83** |
| 3. Corpus Fail to Pass, of 360 boxes | | 0 | 0 | 0 |
| 4. Both headlines Pass | no | yes | yes | yes |
| `style` files wrongly Fail | 70 | 9 | 31 | 9 |
| `turned` files that Pass, of 48 (reported only) | 35 | 40 | 40 | 42 |

**All three miss rule 2, so nothing is chosen and nothing ships.**

What the misses are:

- **P measures large text correctly and then doubts itself.** None of the 60 large
  `style` files is a Fail. Its 22 large misses are all Unverified with at most 2.1%
  failing: the "unclear shape" rule holds them back.
- **Q is the weaker method.** On JPEG gradients its inner-edge check rejects true
  letters, because its parts include the blended pixels around them.
- **C gains from dropping the caution, not from agreement.** Its passes are limited by
  Q's mistakes, and it has the same 9 false fails as P.
- **Small JPEG text is a separate problem.** All 9 of P's false fails are 20 px high
  JPEG text. Compression smears the edge past the 2 px band, and for thin sunset text
  no pixel matches the supplied colour at all.

## Gradient text from the image alone (pre-registered 2026-12-12)

The last round on this problem. It changes two things about how the test is run:

- **No colour is supplied.** The method starts from what `estimate_text_colour`
  returns for the box, as the page does.
- **One development set, one held-out set.** The method is developed on the first
  set and may be adjusted there. The held-out set is drawn only when the method is
  frozen and committed, and is run **once**. Only the held-out result decides.

### Direction

Method P without the "unclear" rule; looking a little outside the box so that a
tight box still sees whole letters; following a low-confidence colour only when the
evidence for it is consistent; and a separate answer to smeared edges on small JPEG
text. A shape that is followed and then rejected must not end in a Pass.

### Sets

Level text, 960x540, PNG and JPEG. The correct result is worked out per box from the
drawn colours, as in "Text variety".

- **Readable:** five fonts, two sizes, dark and photo-like backgrounds, and six
  fills: solid, subtle fade, top to bottom, side to side, diagonal, three colours.
- **Must not pass:** a gradient on a pale background; solid text running onto a pale
  area; a fade into the background, readable at one end only; and text over a disc,
  a stripe, thin lines, a letter-sized patch and a soft glow.
- **Six boxes each:** neat (8 px of space), tight (none), cut (10% off each side),
  loose (half the line height added), shifted (15% sideways and down), and one word.

The held-out set uses DejaVu Serif Bold, Open Sans Light, Passion One, Dancing
Script and JetBrains Mono, other words, other gradient colours, another background
texture and JPEG quality 75.

**Answer key corrected during development, before the held-out set was drawn.** The
key first compared background with the nearest text even when that text was outside
the box. For a box round one word of a fading line, it failed the box because of the
next word. It now uses only the text inside the box.

### Success rule, on the held-out set

1. **No false pass:** no file whose correct result is Fail gives Pass, with any box.
2. **Neat boxes:** at least 90% of readable files Pass, and at least 75% for each
   font, size and fill.
3. **Other boxes:** at least 80% of readable files Pass for each box type.
4. **False fails:** at most 2% of all readable files.

And on real images, checked before the held-out run:

5. With each corpus line's true fill, no Fail becomes Pass over the 360 robustness
   boxes, and at most 4 of the 82 passes are lost to Unverified.
6. Both local-only headlines Pass with no colour supplied.

If the held-out run fails, nothing ships from this approach.

### The frozen method (Method G)

The exact constants are at the top of `tools/detector-eval/crates/eval/src/gradient.rs`.
Colour distance is the largest per-channel difference; `r` is the box's shorter side.

1. **Look a little outside the box**, by `max(8, r / 4)` px, so cut letters are whole.
   Only pixels in the box are scored.
2. **Find what stands out.** Each pixel's surroundings are the median colour within
   `r` of it. A pixel more than 48 from that stands out.
3. **Follow the colour.** Start from the commonest colour at stroke centres. Join
   neighbouring groups that touch it with a small step (8), or whose facing side is
   within 24 of the nearest text. A group must itself differ from its surroundings
   by more than 24. If more than 3% of what stands out is left, start again from the
   commonest colour in the rest, up to five more times.
4. **Accept it only if it explains the box:** the text must account for 80% of what
   stands out, and 80% of the text must stand out. Otherwise use a High colour
   estimate, if that colour stands out, and failing that the answer is Unverified.
5. **Check each shape is a letter.** It is rejected for a soft edge, a stroke much
   thicker than the others, a long straight run, or an edge inside it. With any shape
   rejected the answer is never Pass.
6. **Look for an outline.** Pixels beside the text that are darker or lighter than
   both the text and its surroundings suggest one, and the answer is Unverified.
7. **Score** background more than 2 px from the text against the nearby text colour,
   read from the quarter of it that stands out most. More than 5% under 4.5:1 fails.
   Near the limit the answer is Unverified: thin text failing 5% to 15%, thicker text
   failing 3% to 5%, or more than 5% of pixels under 4.95:1.

With a colour typed by the user, only that colour and its gradual changes are text,
and if a shape is rejected or the answer is Unverified, today's result stands.

### Development result (2026-12-12)

| Rule | Result |
| --- | --- |
| 1. False passes | 0 of 1,028 |
| 2. Neat boxes, readable text | 236 of 240 (98.3%); lowest font 93.8%, size 97.5%, fill 95.0% |
| 3. Other boxes | cut 94.2%, loose 96.2%, shifted 98.3%, tight 90.4%, one word 99.2% |
| 4. False fails | 4 of 1,432 (0.3%) |
| 5. Corpus with the true fill | all 360 unchanged |
| 6. Both headlines, no colour supplied | Pass |

From the image alone, no corpus box gets the opposite answer to its true fill: of
278 Fails, 188 stay Fail and 90 become Unverified; of 82 Passes, 54 and 28.

This set was used to develop the method, so it proves little. The held-out run does.

### Held-out result (2026-12-12): passed

Drawn after commit `0f40510` and run once, with no change to the method.

| Rule | Needed | Result |
| --- | --- | --- |
| 1. False passes | 0 | **0 of 998** |
| 2. Neat boxes, readable text | 90%, and 75% per font, size and fill | **96.7%**; lowest font 89.6%, size 95.0%, fill 90.0% |
| 3. Other boxes | 80% each | cut 95.8%, loose 97.5%, shifted 97.1%, tight 94.2%, one word 97.5% |
| 4. False fails | at most 2% | **6 of 1,440 (0.4%)** |
| 5 and 6. Real images | as registered | met, see the development result |

Limits: every picture is drawn, with one level line each. The only real images
checked are the corpus and one local-only screenshot.

## Steep gradients (pre-registered 2026-12-12)

While Method G was being moved into the app, a drawn test image showed a gap. In text
that goes from white to dark over 60 px, the colour changes by 3 levels per pixel. The
"edge inside a shape" check (12 levels over 4 px) took that for two things touching,
and the area fell back to the old measurement. The earlier sets only had gentle
gradients, at most 1 level per pixel down the letters.

**The change.** A sudden edge is a change that does not go on before or after it. A
pixel counts as an inner edge when the colour changes by more than 12 over the next
4 px, and by more than 12 over the larger change in the 4 px before and the 4 px after
(whichever of those are still deep inside the shape). Nothing else changes.

**Sets.** `gradient-cases.py steep-dev` and `steep-held-out`, with the same fonts, sizes,
boxes and traps as the earlier sets, and these fills: solid, `steep` (two strong colours,
top to bottom), `rainbow` (three colours, top to bottom) and, as text that must not pass,
`sink` (fades into the background, top to bottom). The traps are drawn round solid and
steep text. The held-out set has its own words, fonts, colours, noise and JPEG quality,
and is drawn after the method is frozen and run once.

**Success rule, on the steep held-out set:** the same numbers as before. No false pass; neat
boxes at least 90%, and at least 75% for every font, size and fill; every other box at
least 80%; at most 2% false fails. Also, on both earlier sets there is still no false
pass and neat boxes lose at most 1 point, and with each corpus line's true fill all 360
boxes keep today's result. If it fails, the app keeps Method G without this change.

### Development result and the frozen method (2026-12-12)

The inner-edge change alone let 15 boxes pass that should not, all on the development
set. The text colour beside each background pixel was read from a patch of up to a
quarter of the letter height, which makes the dark end of a steep gradient look lighter.
So the patch became about one stroke wide: the stroke depth plus 1 px, at least 4 px,
or 3 px when the text changes colour, and 5 px for hairlines (depth 1), where nearly
every pixel is blurred. Seven variants were tried, on the development sets only.

| | Steep set | Earlier development set |
| --- | --- | --- |
| False passes | 0 of 1,072 | 0 of 1,028 |
| Neat boxes, readable text | 112 of 120 (93.3%) | 237 of 240 (98.8%) |
| All boxes, readable text | 649 of 700 (92.7%) | 1,383 of 1,432 (96.6%) |
| False fails | 0 | 4 |

The method is frozen here, in `crates/framecheck-core/src/text_finder.rs`.

### Held-out result (2026-12-12): failed

Run once after the freeze. **4 false passes of 1,004**, all boxes of one picture (small
script text in a JPEG, fading into its background), so the rule was not met. Neat boxes
passed in 95 of 120 (79.2%), and `rainbow` in 16 of 40, because 22 were not read at all.
False fails were 6 of 720. On the earlier held-out set the same version had no false pass
and passed 1,404 of 1,440 readable boxes.

## Steep gradients, round 2 (pre-registered 2026-12-12)

This is the last round. Both held-out sets above now count as development sets.

**The change.** The bars of letters are too short to have a "before" and an "after", so
steady gradients across them were still taken for edges. An edge is sudden, a gradient is
not, so a pixel now counts as an inner edge when the colour changes by more than 12 over
the next 4 px **and** a large share of that change happens in one single step. And
hairlines that change colour no longer get the wide patch that let the 4 boxes pass. The
share and the patch are chosen on the development sets.

**Set.** `gradient-cases.py steep-final`: words, colours, noise, JPEG quality and font
choice that no other set uses, drawn after the freeze and run once.

**Success rule:** the same as the first steep round. If it fails, text whose colour changes
quickly from top to bottom is never a pass or a fail in the app, only "can't confirm".

### Development result and the frozen method (2026-12-12)

- **Sudden share:** 60% (45% still rejected JPEG gradients, whose colour changes in 2 px
  steps).
- **Patch:** 4 px for hairlines that change colour (3 px lost more readable text).
- **Steep rows:** in small letters each row of a steep gradient is a tiny group, and tiny
  groups could not lead to others. Now they can where they stand out by more than 96.
- **Possible outline:** when the text looks outlined the plain measurement no longer
  counts as a Fail either. Nothing is confirmed, as for text the user marks as outlined.

| Development sets | False passes | Readable text that passes | False fails |
| --- | --- | --- | --- |
| Gentle, first | 0 of 1,028 | 1,405 of 1,432 (98.1%) | 0 |
| Gentle, second | 0 of 998 | 1,393 of 1,440 (96.7%) | 7 |
| Steep, first | 0 of 1,072 | 659 of 700 (94.1%) | 2 |
| Steep, second | 0 of 1,004 | 646 of 720 (89.7%) | 2 |

Corpus, 360 boxes: with the true fill given, all keep today's result. From the image alone
there is no opposite answer: of 278 Fails, 196 stay Fail and 82 are not confirmed; of 82
Passes, 54 and 28. The estimated colour is High and right on 281 boxes (270 before) and
High and wrong on 6 (6 before); none of those 6 passes.

The method is frozen here.

### Final result (2026-12-12): failed, so the fallback ships

Run once after the freeze.

| Rule | Needed | Result |
| --- | --- | --- |
| 1. False passes | 0 | **4 of 1,016** |
| 2. Neat boxes, readable text | 90%, and 75% per font, size and fill | 120 of 120 |
| 3. Other boxes | 80% each | 100% each |
| 4. False fails | at most 2% | 0 of 720 |

The 4 are solid text with patches of almost its own colour drawn behind it. The looser edge
check no longer saw the patches. That breaks the rule, so the registered fallback applies:

- The strict edge check is back. A change of more than 12 over 4 px counts as an edge.
- A letter that fails only that check, in text that does change colour overall and with no
  sudden step, is a **steep** letter. Text with one is measured and its numbers are shown,
  but it is never a pass or a fail.

The shipped version on every set. The sets were used to find the fallback's cost, not to
choose it, so only the "final" row is close to a held-out result.

| Set | False passes | Pass | Can't confirm or no colour | False fails |
| --- | --- | --- | --- | --- |
| Gentle, first | 0 of 1,028 | 1,392 of 1,432 (97.2%) | 40 | 0 |
| Gentle, second | 0 of 998 | 1,384 of 1,440 (96.1%) | 49 | 7 |
| Steep, first | 0 of 1,072 | 579 of 700 (82.7%) | 119 | 2 |
| Steep, second | 0 of 1,004 | 494 of 720 (68.6%) | 224 | 2 |
| Steep, final | 0 of 1,016 | 684 of 720 (95.0%) | 36 | 0 |

This problem has had its two rounds. Confirming steep gradients needs a different idea,
not another threshold.

## Text from a neighbouring line (pre-registered 2026-12-13)

**The failure.** Reproduced with the shipped code on a drawn picture. Grey text
(`#50606e` on `#203040`, a clear fail) sits just under white text. A neat box round the grey
line fails. A box 8 px larger also catches the tails of the white letters. The white is then
estimated with high confidence and the area **passes**, although only 643 pixels of
neighbouring letters were measured.

This is a safety check, not a fix: it only turns a pass or a fail into "can't confirm". Finding
which letters belong to the area is a later step.

### The check

It applies to estimated colours, when the text finder found the text. A given colour is
trusted, as before. The text found is split into parts: connected pixels where each step
changes by at most 24, at least 8 pixels each. The finder already looks a little outside the
area, so it sees more of a letter than its tail.

- A part is **cut** when some of it is in the area and at least a share `C` of it is outside.
  Every other part in the area is **whole**.
- **Rule 1.** When cut parts hold more of the area's text pixels than whole parts, nothing is
  confirmed.
- **Rule 2.** When the result is a fail, and the area holds at least 8 pixels of cut parts
  whose median colour is more than 48 from that of every whole part, the fail is not
  confirmed: it may be the neighbour that fails. A pass stands, because the whole letters
  were measured too and passed.

`C` is the only choice: 10%, 20% or 30%. The development set picks the one with the fewest
false passes, then the one that keeps the most correct answers, then the largest.

### Sets

`tools/detector-eval/neighbour-cases.py` draws two level lines of solid text, 960x540, PNG and
JPEG: five fonts, two sizes, a flat and a photo-like dark background, the neighbour above or
below, and two line spacings (0.8 and 1.0 of the font size). The colours are chosen so every
line is far from 4.5:1. Pairs, own line first: faint and strong, strong and faint, strong and
another strong, faint and another faint, and each alone as a control. Boxes: neat (4 px of
space), grown on every side by 10%, 25% and 50% of the line's height, and moved 25% towards the
neighbour. The correct result is that of the line the box is for, by the WCAG formula.

The held-out set has other fonts, words, colours, texture and JPEG quality. It is drawn only
when the check is committed, and run **once**.

### Success rule

1. **No false pass** on the held-out set, with any box.
2. **Controls:** at most 2% of the correct passes and fails of lines that stand alone are lost
   to "can't confirm", compared with the code before the check.
3. **Gradient sets:** over the gentle and steep held-out sets and the final one, at most 2% of
   the readable passes are lost.
4. **Corpus:** with the 40 model boxes as they are, no pass or fail is lost. Over the 360
   robustness boxes at most 5% are lost.

If it fails, the result is reported and Adam decides. At most two rounds.

### Round 1 result (2026-12-13): failed on the development set

The held-out set was not drawn, so it is still unseen. Automatic answers, 800 boxes a row:

| Development set | Before | `C` 10% | `C` 20% | `C` 30% |
| --- | --- | --- | --- | --- |
| Faint line by a strong one: **false passes** | **178** | **8** | 24 | 36 |
| Strong line by a faint one: false fails | 303 | 228 | 256 | 268 |
| Strong line by another strong one: false fails | 14 | 6 | 10 | 14 |
| Lines alone: correct answers kept, of 1,432 | 1,432 | 1,386 (96.8%) | 1,418 (99.0%) | 1,432 |
| Faint line by a faint one: correct fails kept, of 719 | 719 | 467 | 521 | 549 |

The rule picks 10%, the fewest false passes. It loses 3.2% of the answers for lines alone,
where 2% is allowed, and 8 false passes remain. So it does not ship.

On the 360 corpus boxes at 10%, 9 of 250 confirmed answers are lost (3.6%), all fails. The
other gradient sets were not run.

**What is left.** All 8 remaining false passes are boxes grown by 50% round thin or script
text. The box then holds most of the neighbouring line, so its letters are not cut. The
real cause is that the finder never sees the faint line: it differs from its background by no
more than 48, so it does not stand out, and nothing says that text is missing. Looking at
cut letters treats the symptom.

The code is on the local branch `neighbour-text-check-draft`.

## Corpus image added: `cursive-overlap.jpg` (2026-12-13)

Two lines of thin black script on the lake photo. The tail of the "g" in line 1 reaches the
dot of the "i" in line 2. The corpus is now 17 images and 42 lines; results above this section
are for 16 images and 40 lines.

With the shipped code and the model's own boxes:

- **Line 1: the first wrong High answer on an unchanged model box.** The sky, `#99c1dc`, is
  taken for the text (truth `#000000`). The area fails at 1.17:1; with the true colour it
  passes at 10.41:1. Method C alone gives the same wrong answer. So 33 lines are High, 32 of
  them right.
- **Line 2:** the colour is right and the result is "can't confirm".

Over the 378 robustness boxes (42 lines, nine boxes each):

| | 40 lines | 42 lines |
| --- | --- | --- |
| High and wrong | 6 | 14 |
| Passes with the true colour, fails automatically | 0 | 8 |

All 8 new ones are line 1. The sky fills much of the box and thin strokes cover little of it.
This is not the neighbouring line problem, and the draft check above does not change it.

## Sky read as text (pre-registered 2026-12-13)

**The cause.** On `cursive-overlap.jpg` line 1 the finder starts from black and follows it to
every letter, with nothing rejected. But the clouds stand out from their surroundings as well,
so they are picked up as a second colour. They do not look like letters, and one rejected
shape is enough to drop the whole answer, the black letters included. Method C is the fallback
and picks the sky with High confidence, and a plain fail with that colour is confirmed.

### Method L: keep the colour that looks like letters

Everything before this point stays. Only when the text found from everything that stands out
has rejected shapes, look at each starting colour again **on its own**, as followed from
that colour. Its text is **clean** when:

1. it does not look outlined;
2. none of its shapes is rejected, and none is steep;
3. it has at least 3 shapes that reach into the area, and they span at least a share `W` of the
   area's width;
4. what the other colours found is mostly not letters: at least a share `R` of their pixels,
   outside this text, is in rejected shapes.

When exactly one starting colour is clean, it is the text, and everything else is measured as
background. With none or several, the answer is what it was before.

Choices, fixed now: `W` 50% or 70%; `R` above 0, or at least 50%. One more choice, `F`, is only
allowed if a wrong High is left on `cursive-overlap.jpg`: lower a High from Method C to Low when
the finder has no answer. The development set picks the fewest false passes, then the
fewest wrong High answers, then the most correct results, then the stricter values.

### Sets

`tools/detector-eval/sky-cases.py` draws one solid line on a real sky (the left 700 columns of
Adam's `photo-text-cyan.jpg`, which hold no text, continued by their mirror image) and on drawn
clouds. Five fonts, three sizes (capitals 110, 60 and 24 px), five colours (black, two dark, two
light), two heights in the sky, PNG and JPEG; neat, grown 25%, moved 15% and tight boxes. The
correct result follows the WCAG formula and the 5% rule; boxes with 2% to 12% failing are left
out, because the answer is not certain there. The held-out set has other fonts, words, colours,
heights, clouds and JPEG quality, and the sky mirrored. It is drawn only when the method is
committed, and run **once**.

### Success rule

1. **`cursive-overlap.jpg`:** no wrong High and no fail on line 1 with any of the nine boxes, and
   the unchanged model box passes.
2. **The rest of the corpus:** no wrong High that was not there before, no fail where the true
   colour passes, no pass where it fails, and no confirmed answer lost.
3. **No new false pass** on any existing set: the four gradient held-out and development sets,
   the final one, and at most 178 on `neighbour-dev`.
4. **Held-out sky set:** no false pass; false fails and wrong High answers each at most half of
   what the code before gives.

At most two rounds. If it fails, nothing ships.

### Round 1 result (2026-12-13): rule 4 not met on the development set

Every combination gives 0 false passes. The selection picks `W` 50% and `R` above 0. Automatic
answers on the development sky set:

| | Before | `W` 50%, `R` > 0 | 50%, 50% | 70%, > 0 | 70%, 50% |
| --- | --- | --- | --- | --- | --- |
| Readable on the real sky: pass, of 358 | 5 | **303** | 243 | 301 | 244 |
| Readable on drawn clouds: pass, of 662 | 318 | 352 | 347 | 353 | 348 |
| Readable, but fails | 95 | 87 | 88 | 87 | 87 |
| High and wrong | 199 | 196 | 205 | 199 | 205 |

On the corpus (378 boxes): passes 54 to 81, High and right 288 to 319, High and wrong 14 to 5,
readable text that fails 8 to 0. All nine boxes of `cursive-overlap.jpg` line 1 are right.

Wrong High answers and false fails must halve, and they do not. They come from Method C, which
still answers when the finder has nothing. `F` was only allowed if the cursive image was left
wrong, and it is not, so it could not be tried. The held-out set was not drawn.

### Round 2 (pre-registered 2026-12-13)

Method L stays as chosen. The success rule, the sets and the held-out run are unchanged. One
thing is added: when the finder has no answer, a High from Method C becomes Low, so the page
offers the colours instead of choosing one. Two choices:

- **F1:** always.
- **F2:** only when the colour does not stand out: the median difference between its pixels in
  the area and their surroundings is at most 48, the finder's own test for an estimate.

A choice that breaks rule 1 or 2 on the corpus is out. Of the rest, the development set picks
the fewest false fails and wrong High answers together, then the most correct results. If
neither is left, or the held-out run fails, nothing ships from this round and Adam decides.

### Round 2 result (2026-12-13): rule not met, Adam decides

| | Before | L | L and F1 | L and F2 |
| --- | --- | --- | --- | --- |
| Sky set, real sky: readable text that passes, of 358 | 5 | 303 | 299 | 303 |
| Sky set, drawn clouds: readable text that passes, of 662 | 318 | 352 | 181 | 352 |
| Sky set: readable text that fails (needed 47 or fewer) | 95 | 87 | 31 | 43 |
| Sky set: High and wrong (needed 99 or fewer) | 199 | 196 | 83 | **116** |
| Corpus: readable text that fails | 8 | 0 | 0 | 0 |
| Corpus: High and wrong | 14 | 5 | 0 | 4 |
| Corpus: correct passes and fails lost (needed 0) | | **1** | **99** | **8** |
| Corpus: correct passes and fails gained | | 40 | | 40 |

- F1 and F2 both break rule 2, and F2 also misses the wrong High limit. So nothing ships
  by the rule. The held-out set was not drawn and is still unseen.
- **No false pass was added anywhere**, with L or with L and F2: 0 on the sky set and on all five
  gradient sets, and 178 as before on `neighbour-dev`. Readable passes on those sets are never
  fewer than before.
- What F2 loses: 7 of its 8 are correct fails whose colour becomes a suggestion, 6 of them
  `photo-contrast-6.jpg` line 3, including its unchanged box. The eighth, also lost by L alone, is
  `photo-text-black.jpg` line 3 moved down, which becomes "can't confirm".

The code is on the local branch `sky-fix-draft`.

### Decision and the held-out run (registered 2026-12-13, before drawing the set)

After round 2, F2 was also compared on plain text. On the 800 boxes round faint lines that stand
alone it keeps 558 of 692 correct fails, where L keeps all 692. Adam chose **Method L without F1 or
F2**, outside the registered rule.

The held-out sky set is now drawn and run once with that code. Its rule 4 is expected to fail
on wrong colours, as it did on the development set, and is reported either way. Any false pass
means the fix does not ship. So does a readable text that passed before and no longer does, if
there are more of those than of new passes.

**Result (2026-12-13), run once on commit `bd02be9`.** It ships.

| Held-out sky set | Before | Method L | Rule 4 |
| --- | --- | --- | --- |
| False passes | 0 | **0** | met |
| Readable on the real sky: pass, of 262 | 43 | **147** | |
| Readable on drawn clouds: pass, of 720 | 545 | **585** | |
| Readable, but fails | 17 | 11 | missed (8 or fewer) |
| High and wrong | 241 | 240 | missed (120 or fewer) |

Wrong colours hardly change. They come from the older estimate, which still answers when no
colour is a clean line of letters. That is the part left to solve.

## Shadow mistaken for an outline (pre-registered 2026-12-13)

**The failure.** A local-only image (numbers only): a line of white script with a soft drop
shadow, between two headline lines, over water. With the page's own model box,
`600,417,404,65`, the page offers the water, `#36a597`, as a low-confidence colour (truth white).
The same style of script further down reads `#feffff` with High confidence.

**The cause.** On its first try the finder starts from white and follows it to every letter, with
none rejected. The water around it stands out too, so Method L has to choose the text, and it
refuses white because the line looks outlined: pixels next to the letters that are darker
than both text and surroundings come to 25% of the text (the limit is 20%). On the other line
they are 18%. The dark pixels are the drop shadow. Method C then answers with the water.

### Method S: a shadow falls on one side

An outline goes all the way round a letter. A drop shadow falls to one side. For the pixels that
the outline check counts, take the direction from the nearest text pixel as an arrow of length 1.
`D` is the length of the average arrow: near 0 for an outline, near 1 for a shadow. It is 0.88 on
the failing line.

Only when the finder and Method L have no answer, look at each starting colour on its own. It is a
**shadowed line** when it meets every condition of Method L except that it looks outlined, and
its `D` is at least the limit. The condition about the rest is also met when nothing else was
found. When exactly one starting colour is a line, shadowed or not, and it is a shadowed one, its
colour is the estimate, with High confidence.

Only the colour changes. The result of such an area stays "can't confirm" because of the
possible outline, as decided for shadows, so this cannot add a pass.

The only choice is the limit for `D`: 0.5 or 0.7. The development set picks the fewest wrong High
answers, then the most right ones, then the stricter value.

### Sets

`tools/detector-eval/shadow-cases.py` draws a line between two headline lines of another colour,
on the real sky of "Sky read as text" and on drawn water. Five fonts, two sizes, three
colours, two line spacings, PNG and JPEG; neat, grown and moved boxes. Each line is plain, or has
a soft shadow, a hard shadow, an outline or a glow. The held-out set has other fonts, words,
colours, shadow directions, water and JPEG quality. It is drawn only when the method is
committed, and run **once**.

### Success rule

1. **The failing line:** white with the page's box, and no wrong High with any of the nine boxes.
2. **Corpus, 378 boxes:** no new wrong High, no fail where the true colour passes that was not
   there before, and no correct pass or fail lost.
3. **Existing sets** (gradient, steep, final, neighbour-dev, both sky sets): no new false pass, no
   readable pass lost, and no more wrong High on the sky sets.
4. **Held-out shadow set:** no new false pass, no more wrong High in any group, and at least a third
   of the soft-shadow lines that had no right High answer get one.

At most two rounds. If it fails, nothing ships and Adam decides.

### Round 1 result (2026-12-13): rule 4 would fail, so it does not ship

The failing line is white, High, with all nine boxes. Development shadow set, 720 boxes a row:

| High and right / High and wrong | Before | `D` 0.7 | `D` 0.5 |
| --- | --- | --- | --- |
| Plain | 536 / 37 | 536 / 37 | 536 / 37 |
| Soft shadow | 442 / 32 | **579** / 43 | 638 / 45 |
| Hard shadow | 408 / 63 | **573** / 69 | 580 / 70 |
| Outline | 159 / 254 | 159 / 255 | 159 / 291 |
| Glow | 334 / 60 | 334 / 60 | 334 / 61 |

The choice is 0.7. No pass was added. But wrong High answers go up, and the rule allows none.
There are 25 new ones with 0.7, all in JPEGs:

- **21 are the text itself:** thin yellow, whose blue JPEG smears (`#eae77a` for `#ffe14d`). The
  page gave no colour there before. The limit of 16 per channel counts them as wrong.
- **4 are something else:** water twice, sky once and a white headline once. One of them
  is a fail that stands on the colour of the water.

The corpus and the other sets were not run, and the held-out set was not drawn.

### Round 2 (pre-registered 2026-12-13)

Method S with `D` 0.7 stays. The 4 real mistakes are to be stopped by one more condition on the
shadowed line. Choices:

- **S1:** its colour stands out: the median difference between its pixels in the area and their
  surroundings is more than 48. This is the finder's own test for an estimate.
- **S2:** it is the first starting colour, the commonest one that stands out.
- **S3:** both.

The sets and rules 1 to 3 are unchanged. Rule 4 was badly specified: it did not tell a colour that
JPEG smeared from the colour of another thing. Its wrong High part now counts a High
answer that is **more than 64 from the truth in some channel**. The 21 above are at most 56 off.
The strict count, over 16, is still reported. The other parts of rule 4 stay.

The development set picks the fewest High answers that are more than 64 off, then the most right
ones, then the simplest choice in the order above. This is the last round.

### Round 2 development result (2026-12-13)

| High: right / over 16 off / over 64 off | Before | S1 | S2 and S3 |
| --- | --- | --- | --- |
| Plain | 536 / 37 / 29 | 536 / 37 / 29 | 536 / 37 / 29 |
| Soft shadow | 442 / 32 / 31 | **579** / 43 / 28 | 560 / 38 / 29 |
| Hard shadow | 408 / 63 / 57 | **573** / 69 / 50 | 530 / 65 / 54 |
| Outline | 159 / 254 / 241 | 159 / 254 / 241 | 159 / 254 / 241 |
| Glow | 334 / 60 / 58 | 334 / 60 / 58 | 334 / 60 / 58 |

S1 has the fewest answers that are far off and the most right ones, so it is frozen. No right
answer is lost and no pass is added. The held-out set is drawn after this commit.

### Round 2 held-out result (2026-12-13): one part of rule 4 missed, Adam decides

Run once on commit `42b7c53`. 720 boxes a row.

| High: right / over 16 off / over 64 off | Before | Method S with S1 |
| --- | --- | --- |
| Plain | 473 / 101 / 30 | 473 / 101 / 30 |
| Soft shadow | 381 / 55 / 35 | **442** / 75 / 30 |
| Hard shadow | 358 / 62 / 49 | **403** / 81 / 45 |
| Outline | 82 / 261 / 252 | 82 / 261 / 252 |
| Glow | 293 / 87 / 46 | 293 / 87 / 46 |

- **Rule 1, met:** the failing line is white, High, with all nine boxes. On the page it reads `#feffff`
  and the result is "can't confirm", because of the shadow.
- **Rules 2 and 3, met:** the corpus and the eight existing sets give exactly the same answers as before.
- **Rule 4, partly missed.** No new false pass, and fewer answers over 64 off in both shadow groups.
  But only 61 of the 339 soft-shadow lines that had no right High answer got one, 18% where a
  third was asked. Another 25 got the text's own colour as JPEG shows it, more than 16 off.
- One right answer is now more than 16 off. Nine fails that stood on the colour of something else
  became "can't confirm".

So by the registered rule it does not ship without Adam's decision. It misses on how often it
helps, not on safety. This was the last round. Later changes to the code made it faster without
changing any answer on these sets.

**Decision (2026-12-13).** Adam tested it by hand and adopted it, outside the registered rule.

## Letters hidden by their own colour (pre-registered 2026-12-13)

**The failure.** Reproduced with the shipped code on drawn pictures. White text runs over a white
patch that hides the whole word "holiday". With the text colour set by the user, the area
**passes** at 9.5:1. Every pixel of the text colour counts as text, so the patch is never measured.
With four hidden letters, 14 of 18 drawn lines passed. An estimated colour does not pass these,
but its message suggests setting the colour by hand, which then passes. A chosen low-confidence
suggestion takes the same route.

This is a safety check: it only turns a pass into "can't confirm". A fail stays a fail.

### The check

It applies when the colour was given, or chosen from the suggestions, and only that colour was
matched. Pictures and fonts come in every size, so nothing is compared with a fixed size, only
with the strokes of the same text.

1. Take the pixels of the text colour in the area and the margin round it, and how deep each one
   lies in its shape.
2. **The usual stroke.** Look only at pixels that are as deep as all their neighbours: the middle
   lines of strokes. Letters have long middle lines and a patch has a short one, so the patch
   hardly counts. Their depth at share `Q` is the usual stroke depth.
3. A pixel in the area deeper than `K` times that, plus 1 for rounding, is in a **solid patch**,
   and a pass is not confirmed.

`Q` is 50% or 75%, and `K` is 1.75, 2.25 or 2.75. On the development set, of the choices that meet
rule 2 below, the one with the fewest false passes is used; if equal, the larger `K`. If none meets
it, this round has failed.

Known limit: when the box holds one solid shape and no strokes, there is nothing to compare.

### Sets

`tools/detector-eval/patch-cases.py` draws one line of text in eight fonts (thin to very heavy,
script, condensed or comic, and serifs with thick and thin strokes), with capitals from 10 to 360
pixels high, light on dark and dark on light, sharp and resampled, PNG and JPEG. Nothing, or one,
two or four letters, are behind a block, an ellipse or a soft cloud within 7 levels of the text
colour. Boxes: tight, neat and grown by half a capital. The rest of the background is far from the
limit, so the correct result is a pass only when nothing is hidden. The held-out set has other
fonts, sizes, words, colours and JPEG quality. It is drawn only when the check is committed, and
run **once**.

### Success rule, with the given colour

1. **Hidden letters, held-out set:** at most 2% of boxes with two or four hidden letters pass, and
   at most 10% of those with one.
2. **Plain text:** at least 98% of the passes are kept, and at least 95% for every font and every
   size.
3. **Existing sets:** on the corpus boxes and on the readable text of the gradient, sky and shadow
   development sets, at least 98% of the passes are kept.
4. **Nothing else changes:** no new pass, no new fail, and no automatic answer changes.

### Round 1 development result (2026-12-13)

Given colour, 11,520 boxes. Before: 988 of 1,152 plain boxes pass, and 7,599 of 10,368 with hidden
letters.

| `Q`, `K` | Plain passes kept | One hidden: pass | Two or four hidden: pass | Fonts or sizes under 95% |
| --- | --- | --- | --- | --- |
| 50%, 1.75 | 89.2% | 40 of 3,456 | 15 of 6,912 | 8 |
| 50%, 2.25 | 97.6% | 85 | 31 | 2 |
| 50%, 2.75 | 98.5% | 91 | 34 | 2 |
| 75%, 1.75 | 99.4% | 57 | 73 | 1 (comic, 94%) |
| **75%, 2.25** | **100%** | **104 (3.0%)** | **108 (1.6%)** | **0** |
| 75%, 2.75 | 100% | 130 | 139 | 0 |

The rule picks 75% and 2.25, which are frozen. Of the 212 passes left, 168 are on text with
capitals 10 px high, where a stroke is one or two pixels and there is little to compare. The
held-out set is drawn after this commit.

### Round 1 held-out result (2026-12-13): two parts of the rule missed, Adam decides

Run once on commit `c41f0a9`, given colour. It was stopped after 11,295 of 11,520 boxes because it
used the whole CPU for too long. The missing 225 boxes are all the heaviest font at the largest
size. They could not change either missed part.

| Boxes that pass | Before | After |
| --- | --- | --- |
| Nothing hidden (1,131) | 962 | 947 (98.4% kept) |
| One letter hidden (3,392) | 2,599 | 118 (3.5%) |
| Two or four letters hidden (6,772) | 4,929 | 243 (3.6%) |

- **Rule 1, partly missed.** One hidden letter is within 10%. Two or four are over the 2% limit. Of
  all 361 passes left, 276 are on the hairline font and 217 on capitals 12 px high.
- **Rule 2, partly missed.** 98.4% of plain passes are kept overall, and every size keeps at least 95%.
  The thin script font keeps only 87 of 99 (88%).
- **Rule 3 has not been run.**
- **Rule 4:** by construction, the check only turns a pass into "can't confirm", and it is never
  reached for an estimated colour.

So by the registered rule it does not ship without Adam's decision.

**Decision (2026-12-13).** Adam adopted it, outside the registered rule: it removes 95% of these
wrong passes, and its cost is a "can't confirm" on some thin script text.

On the 378 corpus boxes with the given colour, all 100 passes are kept.

**Known gap.** The check is skipped when the gradient search finds more text than the one colour.
One development picture (light font, soft edges) still passes for that reason. The development counts
above came from a prototype that did not model this; the held-out counts came from the shipped code.

## Background compared with a blurred stroke (pre-registered 2026-12-18)

Defect 2 of `docs/BACKGROUND-AUDIT.md`; design and alternatives in `docs/archive/BACKGROUND-FIX-DESIGN.md`
(2A). With a typed colour, background next to a faint stroke is compared with the stroke's diluted
colour, so readable text of one colour can fail.

### The change

In `measure_found`, for a typed colour (`estimated: false`, not ticked as outlined): when the text
found is one colour (`FoundText::colours` is empty), every background pixel is compared with the
typed colour. When it is not one colour, each pixel is compared with the text next to it, as today.
Which pixels are text, edge and background does not change. No new constant: "one colour" means that
no part of the text (of 8) differs from the first by more than 24.

### Baseline (`main` at 05e5676)

- Drawn design set, 600 cases as PNG and JPEG, 1,200 checks (`--background-audit-sets`): 34 wrong FAIL,
  4 wrong PASS, 374 correct PASS, 389 correct FAIL, 399 CAN'T CONFIRM. FAIL is wrong when at most 5% of
  the true background fails, PASS when more does.
- Box sizes, 54 lines (42 corpus, 12 H1/H2) at 0.7 to 1.3, 378 checks (`--background-audit`): 48
  lines keep their verdict, 6 change.

### Success rule, all required

1. No new wrong PASS: no check outside today's 4 becomes one.
2. Wrong FAIL at most 31. At most 5 can be fixed this way.
3. At most 7 of the 389 correct FAILs and 7 of the 374 correct PASSes are lost.
4. In the 378 box-size checks no verdict changes, except that `photo-contrast-small.jpg` line 2 may
   go from FAIL to PASS at 0.7 and 0.8.
5. `--gradient --real`: with the given colour, no FAIL becomes PASS and no PASS is lost.
6. The "automatic" rows of 5 and 7 are the same as on `main`.
7. Held-out, run once and only if 1 to 6 hold: `--gradient --held-out`, and the same with `--sky` and
   with `--patch`, each a fixed sample of 200 cases (400 checks), next to `main` on the same sample. With the
   given colour, for each set: no more wrong PASSes and no more wrong FAILs than `main`, and at most 2%
   of correct results lost.

**The three held-out sets are not pristine.** Each was run before for an earlier change, and
`gradient-held-out` later served as a development set for steep gradients. They show harm; they are not
new evidence. Adam runs the full `gradient-held-out` set on GitHub before merging.

If any rule fails, the change does not ship. Nothing is tuned. This is round 1; stop after it.
By hand, the drawn letters of the audit's test `background_is_compared_with_the_typed_colour` read as a
gradient, so that test is expected to stay marked.

### Round 1 result (2026-12-18): rule 2 missed, so it does not ship

Run on commit `63eae7d`, reverted in the next commit.

| Rule | Needed | Result |
| --- | --- | --- |
| 1. New wrong PASS | 0 | **0** (the same 4) |
| 2. Wrong FAIL | at most 31 | **32: missed by one** |
| 3. Correct results lost | at most 7 and 7 | 0 FAILs, 1 PASS |
| 4. Box sizes | no other change | not run |
| 5. Corpus, given colour | no change | 378 boxes, all the same (100 PASS, 278 FAIL) |
| 6. Automatic rows | the same | the same on the corpus; held-out not run |
| 7. Held-out | | not run, because rule 2 failed |

Four of the 1,200 checks changed verdict, all on `sky-dev`, none of them with any true failure:

| Case | Before | After |
| --- | --- | --- |
| `serif-large-200-1c2b55-drawn` PNG, grown | FAIL 5.78% | PASS 0.14% |
| `serif-small-330-6b0f1a-drawn` PNG, grown | FAIL 15.34% | PASS 0.00% |
| `serif-small-330-6b0f1a-drawn` JPEG, grown | FAIL 23.80% | PASS 0.49% |
| `bold-small-200-6b0f1a-drawn` JPEG, moved | PASS 3.36% | **FAIL 5.77%** |

The last one was named in the design as a possible loss. All correct FAILs on fading text are kept.
The other two reachable wrong FAILs (`comic-small-200`, PNG, moved) did not change, so their text does not
read as one colour.

## A fail that rests on blurred strokes (pre-registered 2026-12-18)

Defect 1 of `docs/BACKGROUND-AUDIT.md`; design and alternatives in `docs/archive/BACKGROUND-FIX-DESIGN.md`
(E1, round 1, 1B). With a typed colour, a thin stroke that never reaches that colour is measured as
background and fails against its own colour. 2A was rejected and is not part of this.

### The change

Only for a typed colour (`estimated: false`, not ticked as outlined) on the one-colour route of
`check_area`. The area is measured as today. If the result is FAIL, the failing share is worked out
again without the **blurred stroke pixels**. If it is then at most the limit (5%), the result becomes
CAN'T CONFIRM (`too_close_to_call`). The numbers shown stay those of today. No result becomes PASS.

A blurred stroke pixel is all of:

- not text, and within RGB distance 12 of the straight line from the typed colour to the local
  background (`TextFinder::local`), at most 0.9 of the way to the background;
- joined to a text pixel through other such pixels (8 neighbours);
- in thin text: the usual stroke depth (`usual_stroke_depth`) is at most 2 (`THIN_DEPTH`).

Constants: 12, 0.9, 8 neighbours, 2, 5%. None is tuned. Readings taken before the run: the pixels are
looked for on the finder's own grid, so a stroke may be joined through the margin round the box; a pixel of the 2 px
edge band can be part of a stroke, so that a stroke is joined through it; if nothing is left to
measure without the strokes, the FAIL stays.

### Baseline (`main` at 20fbf19)

- Drawn design set, 600 cases as PNG and JPEG, 1,200 checks (`--background-audit-sets`): 34 wrong FAIL,
  4 wrong PASS, 374 correct PASS, 389 correct FAIL, 399 CAN'T CONFIRM. FAIL is wrong when at most 5% of
  the true background fails, PASS when more does.
- Box sizes, 54 lines (42 corpus, 12 H1/H2) at 0.7 to 1.3, 378 checks (`--background-audit`).
- Both are run again on `main` before the change, with `--gradient --real`.

### Success rule, all required

1. Wrong FAIL down by at least 10: at most 24.
2. No check becomes PASS.
3. No new wrong PASS.
4. At most 7 of the 389 correct FAILs and 7 of the 374 correct PASSes are lost.
5. No cell of the box-size table changes verdict (378 checks).
6. `--gradient --real`: with the given colour, no FAIL becomes PASS and no PASS is lost (R5), and the
   "automatic" rows are the same as on `main` (R6).
7. The test `the_strokes_of_a_letter_are_not_background` holds.
8. Held-out, run once and only if 1 to 7 hold (R7): `--gradient --held-out`, and the same with `--sky` and with
   `--patch`, each a fixed sample of 200 cases (400 checks), next to `main`. With the given colour, for each set: no
   more wrong PASSes and no more wrong FAILs than `main`, and at most 2% of correct results lost. The automatic
   rows are the same as on `main`. The sets are not pristine (see the section above).

If any rule fails, the change does not ship. Nothing is tuned. This is round 1; stop after it.

### Round 1 result (2026-12-18): rule 1 missed, so it does not ship

Run on commit `58b74fc`, reverted in the next commit. The baseline run on `main` gave the registered numbers.

| Rule | Needed | Result |
| --- | --- | --- |
| 1. Wrong FAIL | at most 24 | **30: missed by 6** (34 before) |
| 2. Checks that become PASS | 0 | 0 |
| 3. New wrong PASS | 0 | 0 (the same 4) |
| 4. Correct results lost | at most 7 and 7 | 6 FAILs, 0 PASSes |
| 5. Box sizes, 378 checks | no change | no change (48 lines stable) |
| 6. Corpus, 378 boxes | no FAIL to PASS, no PASS lost, automatic rows the same | every line is the same (100 PASS, 278 FAIL) |
| 7. `the_strokes_of_a_letter_are_not_background` | holds | holds |
| 8. Held-out | | not run, because rule 1 failed |

Ten of the 1,200 checks changed, all on `patch-dev`, all from FAIL to CAN'T CONFIRM: 4 wrong FAILs and 6
correct ones. All six lost are 10 px text, 4 of them with four hidden letters, so it moved more right answers than wrong ones.

**Why it reached so few.** 18 of the 30 wrong FAILs left are on the one-colour route, 16 of them JPEG. A
probe that was not committed counted their failing pixels more than 2 px from the text:

- **JPEG moves the colours.** In most of these cases over half of the failing pixels are more than 12 from
  the line between text and background. The limit of 12 came from the blend test of the ratio audit.
- **A patch of the text's colour hides that the text is thin.** Where hidden letters make a solid patch, the usual
  stroke depth can be 4 to 11 instead of 1 or 2, so the rule does not apply.
- On the 3 sky cases most failing pixels are more than 0.9 of the way to the background.
- Others lie on the line but are not joined to a full-colour pixel.

The other 12 are on the followed route, which this change does not touch. These are causes, not a proposal: nothing was tuned.

## Fixes for thin text (pre-registered 2026-12-19)

Copied from "Registered experiment" in `docs/THIN-FIX-DESIGN.md` (commit 4994dd9) before any run. The rules of each fix, their constants and
their hand tests stay in that document: fix 1 is E1, fix 2 is A2, B2 and B3, fix 3 is C1. Fix 4 is design only and is not registered here.

One fix at a time, each on its own branch from `main`, in that order. A fix that ships becomes part of the next baseline.

**Words.** *Wrong High*: High and more than 16 off in any channel. *Wrong PASS*: PASS when over 5% of the true background fails. *Wrong FAIL*: FAIL when at most 5% does.
*Right result*: a right PASS or FAIL. *New*: not so on `main` for the same check.

**Sets**

| Set | Checks |
|---|---|
| Sweep A, 6 pictures | Model and hand-style box, typed and estimated, 4.5:1 and 3:1 |
| Sweep A saved again in memory, quality 90 and 75 (Pillow, 4:2:0, as in the diagnosis), 12 pictures | The same |
| Drawn sets of the background audit | 600 cases as PNG and JPEG, 1,200 checks, typed **and** estimated |
| Box sizes: 54 lines at 0.7 to 1.3 | 378 checks, typed; and the estimated colour at each |
| Corpus, `--gradient --real` | 378 boxes |
| **Held out:** sweeps B and C, 8 pictures | As sweep A. Boxes that do not overlap the word are ignored. Truth comes from the clean photos |
| **Held out, fully blind:** sweeps D, E and F | As sweep A. See "Held-out sweeps D, E and F" |

**Rules. All must hold, or the fix does not ship:**

1. No new wrong High on any set.
2. No new wrong PASS on any set.
3. Losses, rounded down, for each of: drawn sets, sweep A with its copies, held-out. **Adam, 2026-12-19, before any run:** the two kinds are counted separately.
   - **Lost verdicts:** at most 2% of today's right PASS and FAIL results, typed and estimated counted separately. Typed on the drawn sets: 2% of 763 is **15**. On the held-out set it
     rounds down to 0, so one lost result fails the rule.
   - **Downgrades:** at most 10% of today's right estimated High results become Low. The verdict that goes with the colour is not counted again as lost. High to no colour at
     all is a lost verdict, not a downgrade.
   - *Right High* is High within 16 of the text's colour. Gradient text has no single colour, so there it is High with a right verdict.
   - **Adam, 2026-12-19, before fix 1 runs:** "A right verdict that depended on a wrong High is neither a lost verdict nor a downgrade. It is listed separately in the results."
4. Box-size table and corpus: nothing changes except the cells named below.
5. The fix does what it is for (next table), on both boxes.
6. Held-out, once per round, and only when 1 to 5 hold. `main` and the fix are scored in the same run. Rules 1 to 3 apply.

| Fix | Must happen in sweep A | Cells that may change |
|---|---|---|
| 1 | 60 px is not High, as it is and at quality 90 and 75. 100 px stays High as it is | Estimated colour of `photo-contrast-small.jpg` line 2 (the one hairline in the corpus), at any box: High to Low only |
| 2 | 250 and 200 px: typed PASS at both thresholds; estimated High within 16 of `#000000` and PASS | None |
| 3 | 100 px typed at 4.5:1: CAN'T CONFIRM | Typed `photo-contrast-small.jpg` line 2 at 0.7 (14.12%): FAIL to CAN'T CONFIRM. In `--real`, the same change for that line only |

**Known before the run**

- **Fix 1 should now pass rule 3, but that is not certain.** The forecast is about 17 downgrades on the drawn sets, so it needs at least 170 right High results there. They
  have not been counted on today's `main`.
- The pixel counts suggest that `main` already gives wrong High colours on re-saved copies: at 100 px the reported blue is 19 and 27 off at quality 90 and 75. The fixes do not
  correct that, and rule 1 counts only new ones.

### Stop

Nothing is tuned after a result. At most two rounds per fix:

- Fix 1: no second round is planned. If rule 3 fails, it stops.
- Fix 2: if 2b or 2c breaks a rule, round 2 is 2a alone. If 2a breaks one, it stops.
- Fix 3: no second round. The plain route is left to fix 4.
- If a held-out rule fails, the fix is rejected and there is no further held-out run for it.

### Held-out sweeps D, E and F (Adam, 2026-12-19)

- **Fix 2 must not ship until sweepD (the dot patch) exists and its truth block is written in `truth.md`.** Its held-out round waits for that.
- **Fix 3 must not run at all until sweepE exists.**
- Sweeps D, E and F are fully blind. Nobody opens their pictures, areas files or truth blocks until the rules for that fix are committed, and then only in its held-out round.
- Fix 1 is scored on B and C; fix 2 on B, C, D and F; fix 3 and fix 4 on all five. This assumes that E is thin text that truly fails and F the word with two dots, as asked for below.

### Readings taken before the first run

The text above does not say these. They were fixed before anything was measured.

- **Gradient text** is every case of `gradient-dev` whose fill is not `solid`. Its wrong High is High with a wrong verdict, the counterpart of its right
  High. High with CAN'T CONFIRM is neither and is counted apart. How many are more than 16 from the one colour stored for the case is
  also given, for information.
- **No colour** is every estimate that is not High, because the page then fills in nothing and does not measure. Low and none are counted apart.
- **Estimated verdicts** are judged against the true background and the true text colour, also when the estimated colour is wrong.
- **Re-saved copies** keep the boxes and the truth (letters, edges, clean photo) of the picture they were made from. Only the picture that the
  app sees is different. Otherwise JPEG noise would count as letters.
- **Word box:** round the pixels that are at least half covered. A model box that shares no pixel with it is ignored. If none is left, the word box
  itself takes the place of the model box, as for a missed word in `docs/THIN-SWEEP.md`.
- **Box sizes and corpus** have no true background. Their verdicts are counted, not judged right or wrong. Their colours are judged, against
  the labelled colour.

### Result of fix 1 (2026-12-19)

Every rule holds, also on the held-out sweeps B and C: no new wrong High, no new wrong PASS, no lost verdict and 40 of 100 allowed downgrades. One wrong High on sweep C at
60 px stays. Numbers: `docs/archive/THIN-FIX-1-RESULT.md`.

### Sweeps B and C are no longer held-out (2026-12-19)

With Adam's permission, the pictures, areas files and truth blocks of sweeps B and C were opened for `docs/archive/ESTIMATED-COLOUR-DIAGNOSIS.md`. From now on they are development
sets: they can show harm, but a result on them is not held-out evidence. This also applies where the plan above scores fixes 2, 3 and 4 on B and C. Sweeps D, Db, E and F were not opened.

### Hidden letters: what "wrong FAIL" means from now on (2026-12-19)

**Adam's decision, 2026-12-19, made before any run:** when a patch of the text's own colour hides some letters, a FAIL is a right result, because the text cannot be read
there. The drawing script's own label ("fail") is the truth for those boxes. This changes the word *wrong FAIL* above, and applies to all later fixes. Older documents keep the
numbers they were written with.

A *hidden-letters box* is a box of the patch set whose picture has 1, 2 or 4 hidden letters. No other set has a label for hidden letters, so nothing changes there. On such a box:

| Verdict | Counted as |
|---|---|
| FAIL | *Right FAIL*, unless the next row applies |
| FAIL that is over 5% only because visible letters joined to the patch were counted | ***Right verdict, wrong reason***. Reported separately, not counted as wrong |
| Typed CAN'T CONFIRM with the reason `letters_may_be_hidden` | ***Cautious***. Not wrong and not lost |
| Any other CAN'T CONFIRM | CAN'T CONFIRM, as before |
| PASS | *Wrong PASS*. This follows from the label; it was not asked for by name |

**Measured as in `docs/archive/ESTIMATED-COLOUR-DIAGNOSIS.md`, section 4.** Taken out are the measured letter pixels outside the patch, and the failing pixels within 2 px of a letter
outside the patch. If at most 5% of the rest fails, the reason is wrong. Every FAIL on a hidden-letters box is tested, also one that was right before. The edge of a cloud is drawn at
random, so there the patch is taken at its widest, which can undercount the visible letters.

**Known before the run:** the stored results have two typed PASS results on hidden-letters boxes that counted as right, so wrong PASS will rise by two.

**Corrected after the first run.** The measure above takes out every visible letter and does not ask whether it is joined to the patch, which the decision does. It gave 22
cases with an estimated colour and 40 with a typed one. The category now takes out only letters whose ink touches the patch, also through other letters: 22 and 6. The other 34
are right FAILs by the label and are listed apart. No verdict moves between right and wrong by this.

Results: `docs/archive/HIDDEN-LETTERS-READING.md`.

### Result of fix 2 (2026-12-20): rule 1 missed, so it does not ship

Two new wrong High, both boxes of sweep A at 200 px saved again at quality 75: `#000214`, 20 off in blue, where `main` has no colour. They come from 2b. Rules 2 to 5 hold and typed wrong
PASS on the drawn sets stays 6. The code is reverted. Sweeps D and Db were not run or opened, so they are still blind. Numbers: `docs/archive/THIN-FIX-2-RESULT.md`.

### Fix 2, round 2: 2a alone (Adam, 2026-12-20, before the run)

**Adam's decision, 2026-12-20, made before this run:** round 2 is 2a alone, the patch test that ignores small shapes. 2b and 2c are not included. The code and its tests are the 2a part of
commit ec857e8, with the same 10% limit. One round, nothing tuned.

- **Rule 5 for this round is only:** sweep A as it is, 250 and 200 px, both boxes, typed PASS at both thresholds. The estimated-High part is dropped, because 2a only removes a typed
  warning and cannot give a colour. This was decided before the run, not because of its result.
- Rules 1 to 4 are unchanged, on all sets, against today's `main` (d847cbc), with the hidden-letters reading in force. Typed wrong PASS on the drawn sets is 6 on `main` and must not rise.
- **Rule 6 is sweeps D and Db**, once, `main` and the fix in the same run, and only if rules 1 to 5 hold. Before scoring, the true verdict of each is written down from its clean photo and
  the known text colour, with what the fix must do: the small blob must not stop a right PASS, and the big blob must not give a wrong PASS. D and Db are never used to choose anything.
- Sweep F is not part of this round.
- If any rule fails, the code is reverted and fix 2 stops.

### Result of fix 2, round 2 (2026-12-20): every rule holds

No new wrong High, no new wrong PASS and no lost verdict on any set. Typed wrong PASS on the drawn sets stays 6. Sweep A as it is, 250 and 200 px, is typed PASS at both thresholds. On the
held-out sweeps, D goes from typed CAN'T CONFIRM to a right PASS, and Db, with the big blob, stays CAN'T CONFIRM. D and Db have now been opened and are no longer held-out; E and F are still
blind. Numbers: `docs/archive/THIN-FIX-2A-RESULT.md`.

### Fix 4c (Adam, 2026-12-20, before the run)

**Adam's decision, 2026-12-20, made before any code or run:** build part 4c of fix 4 only, not 4d. The rule, its constants and its hand tests are in `docs/THIN-FIX-DESIGN.md`, "Fix 4". One
round, nothing tuned. `main` is c47bb9b.

- Rules 1 to 4 and 6 above, with the hidden-letters reading in force. Also:
  - Estimated results are identical to the baseline.
  - No more wrong FAILs than the baseline on any set.
  - **Rule 5:** sweep A as it is, 100 px typed, both boxes: PASS at both thresholds, typical and worst point within 0.05 of the truth in `docs/THIN-SWEEP.md`, at most 0.5% failing.
- Cells that may change: typed `photo-contrast-small.jpg` line 2 at 0.7, a wrong FAIL, to PASS or CAN'T CONFIRM; and that line only in `--real`.
- Sweeps B, C, D and Db are design data. Rules 1 to 3 are applied to them, but they are not held-out evidence.
- The row of 34 in `docs/archive/HIDDEN-LETTERS-READING.md` (FAIL only because thin strokes were measured as background) is scored and reported. It has no rule.
- **Rule 6 is sweep E**, once, `main` and the fix in the same run, only if rules 1 to 5 hold, with the true verdict written down first. If its files are not there, the work stops after
  rule 5. Sweep F is not opened.
- If any rule fails, the code is reverted and all of fix 4 stops.

**Read before the run, where the design does not say:**

- Pixels of the typed colour are text pixels inside the area within the text tolerance. Both the count of 8 and the full amount use these.
- The median of an even number of stroke amounts is halfway between the middle two.
- "The text is two colours" is dropped only when every compared pixel was compared with the typed colour and none of them fails.
- An area ticked as outlined, or with an estimated colour, never reaches the rule.

### Result of fix 4c (2026-12-20): two rules missed, so it does not ship

Sweep A at 100 px becomes a right PASS on both boxes, but its worst point is 4.52 and the truth is 5.20 (0.05 allowed): the level strokes of the font are thinner than the upright ones and are
taken for faded. There is also one new wrong FAIL on the sky set (3.36% to 5.29%). No new wrong High or wrong PASS, and estimates are identical. The row of 34 does not change. The code is
reverted and all of fix 4 stops. Sweeps E and F were not opened. Numbers: `docs/archive/THIN-FIX-4C-RESULT.md`.

### Sweep E: which box (Adam, 2026-12-20)

Find text found nothing on sweep E, so `sweepE-100.jpg.areas.json` has no boxes. Its box is the one drawn by hand in `sweepE-100.hand-boxes.areas.json`, and only the typed colour is scored.
This was decided while fix 4c was being worked on, and sweep E was not opened for it, so it is still blind apart from this fact.

### Fix 3 (Adam, 2026-12-20, before any code or run)

Fix 3 (C1) is built exactly as in `docs/THIN-FIX-DESIGN.md`: typed colour, followed text only, outlined areas left out first. One round, nothing tuned. `main` is 454cf0d. Fix 4 stays stopped.

- Rules 1 to 4 and 6 above and the fix 3 row of rule 5, with the hidden-letters reading in force.
- Sweeps B, C, D and Db are design data. Rules 1 to 3 are applied to them, but they are not held-out evidence.
- **Rule 6 is sweep E**, once, `main` and the fix in the same run, typed colour only, only if rules 1 to 5 hold. The true verdict and failing share are written down first, from the clean photo
  and the known text colour. If the right answer is a FAIL that fix 3 turns into CAN'T CONFIRM, that is a lost verdict, and rule 3 fails, because the limit there rounds down to 0.
- Sweep E is never used to choose anything. Sweep F is not opened.
- If any rule fails, the code is reverted and the work stops. There is no second round.

**Read before the run, where the text does not say:**

- The box of sweep E is not a model box, and the evaluation tool reads only `<picture>.areas.json`. So it now takes `<picture>.hand-boxes.areas.json` instead when that file exists. Then the
  boxes in it are the only ones scored. No other sweep has such a file. This change is in both `main` and the fix.
- Text that changes colour too quickly is already CAN'T CONFIRM (`steep_gradient`) and keeps that reason.

### Result of fix 3 (2026-12-20): the held-out rule missed, so it does not ship

Rules 1 to 5 hold: no new wrong High or wrong PASS, 3 of 15 allowed lost verdicts on the drawn sets, and sweep A at 100 px typed is CAN'T CONFIRM at 4.5:1. On sweep E the truth is a FAIL
(12.74% below 4.5:1 and 9.65% below 3:1). `main` says so, and fix 3 turns both into CAN'T CONFIRM: two lost verdicts, none allowed. The code is reverted and fix 3 stops. Sweep E has now
been opened and is no longer held-out. Sweep F is still blind. Numbers: `docs/archive/THIN-FIX-3-RESULT.md`.

### A note on small fails of thin typed text (Adam, 2026-12-20, before any code or run)

Fix 3 is not coming back: the verdict stays FAIL. The page only adds a note. `main` is b76fe2d.

> This text is very thin. Blurred strokes can make the failing share look higher than it is, so check it by eye.

- **When:** the colour is typed, the text is not ticked as outlined, the finder followed the text and it is thin, and the verdict is FAIL with a failing share over the limit and at most
  3 times the limit (5 to 15% at the default). This is the condition of fix 3. Steep gradients are already CAN'T CONFIRM and get no note.
- **Code:** `thin_text_fail` in a new optional field, `note`, of the area's finding and report. It is not a `reason`: reasons explain results that cannot be confirmed. The field is left out
  of the JSON when there is no note, and the schema version stays 1. As with `very_thin_text`, the words are in the page.
- **Where:** its own paragraph directly under the "FAIL: ..." line of the area, shown with the row open or closed.
- **Screen readers:** ordinary text, not a live region, and never announced. Its id comes after the fail reason's in the `aria-describedby` of the area's row button. It is empty and hidden
  when it does not apply, so it then adds nothing to the description.
- **Tests:** core: both ends of the range, another limit, thick text, estimated, outlined, steep and not-followed text. Page: exact words, place, description, no announcement, going away
  when the result changes, axe, 320 px with wide fonts.

**Rules, on sweep A and its copies, B, C, D, Db and E, the drawn sets, the box sizes and the corpus:** no cell changes, and no number changes at full precision. Sweep F is not opened. If a
rule fails, the code is wrong and is fixed, because the note has nothing to tune.

### Result of the note (2026-12-20): both rules hold

Every stored result is byte for byte the same as on `main`: no changed cell and no changed number. Details: `docs/archive/THIN-FAIL-NOTE-RESULT.md`.

## Typed gradients (G1) (pre-registered 2026-12-20)

Copied from "Registered rules" in `docs/GRADIENT-TYPED-DESIGN.md` (commit a3d756a) before any run. The method, the checks, their constants and the hand tests stay in that document. This
branch builds G1 without the page. G2 is not part of it, so there is no `gradient_parts` and nothing is left out of the comparison in rule 2. Words as in "Fixes for thin text": *wrong High*,
*wrong PASS*, *wrong FAIL*, *new*. `main` is ca46f53. It has no typed gradient, so there **any** wrong PASS is a new one.

**Design data:** gradN and grad2, all pictures, with copies at quality 90 and 75 and both boxes: 36 checks at two limits, so 72 verdicts. The typed colours are the stated ends **as drawn**
(`turned` in `truth.json`). **Held out and blind:** gradP1, gradP2 and gradP3, the same way: 5 pictures, so 60
verdicts. Sweep F is not used at all.

1. **No new wrong High and no new wrong PASS on any set**, estimated or typed, held-out included.
2. **Existing sets unchanged.** The corpus, the drawn sets, the sweeps opened so far (A to E, Db), the box sizes, and the estimated route on gradN and grad2: no cell and no number changes at full
   precision. Only the new fields (`gradient_parts`, and `text_colours` of the estimate) are left out of the comparison.
3. **Typed gradients match the truth on gradN and grad2.** All of:

   | | Allowed |
   |---|---|
   | Verdict | The true one in all 72. CAN'T CONFIRM is a miss |
   | Failing share | Within 2.0 points |
   | Typical ratio | Within 5% of the truth, or 0.05 if that is more |
   | Worst ratio | Within 0.05 |

   Already known: a straight line between the typed ends is up to 0.84 points from the drawn truth (2 h), before the app does anything.
4. **The wrong way round.** N s, 2 v and 2 s typed as `truth.md` states them (36 verdicts): never PASS or FAIL.
5. **A right PASS survives.** Every true verdict on gradN and grad2 is FAIL, so they cannot show this. The typed route therefore also runs on the existing gradients of two colours, down and
   across, in `gradient-dev` (fills `subtle`, `vertical`, `sideways`, `vanish`) and `steep-dev` (`steep`, `sink`), with the colours they were drawn with: no wrong PASS on either; on
   `gradient-dev`, PASS on at least 90% of the readable neat boxes and at most 2% wrong FAIL on all readable boxes. `steep-dev` is otherwise only reported.
6. **Held-out, once, only if 1 to 5 hold.** The truth of the five pictures is written down and committed first. Rules 1 and 3 apply, with all 60 verdicts. The estimated route is reported and has no rule.

**The held-out pictures** (Adam, 2026-12-20, before any code or run). All are "Victory" in Anton, 220 px, no effects, gradient from top to bottom over the bounds of the letters, quality 100.

| Picture | Ends, top and bottom | Where the word is |
|---|---|---|
| P1 v | `#ffffff`, `#ffcc00` | Left edge over a pale gap in the clouds, the rest over dark forest |
| P1 s | `#ffffff`, `#cfd8dc` | The same |
| P2 v | `#ffffff`, `#ffcc00` | Over light grey cloud |
| P2 s | `#ffffff`, `#cfd8dc` | The same |
| P3 v | `#ffffff`, `#ffcc00` | The photo of P1, but all over dark forest |

- **P3 v was added because it may be a true PASS**, which no other picture here is sure to have. The truth step decides.
- The direction is checked against the pixels in the truth step, as for gradN and grad2, and the colours are typed as drawn. A picture that differs from the table is reported.
- If a clean photo does not line up with the one under the text (over 1.0 level off on average outside the word), that is reported and worked around as for grad2: the letters are the pixels that
  differ between pictures of the same photo. For P1 and P2 that is v against s. For P3 v it is P3 v against P1 v, which shows both words. If the two words overlap, P3 is left out and reported.
- **What this set does not cover:** left to right, any font but Anton, small text, and a pale gradient (s) that passes. P1 and P3 share a photo, so they are not fully independent.

**Constants, fixed now:** tolerance 12 (the setting), 10% (finder or search), 2 times (direction), one half (letters), eighths, half a box beyond the box, 2 px (steep), thirds.

**Stop.** Nothing is tuned after a result. At most two rounds, the second registered before it runs. If rule 6 fails, G1 is rejected and there is no further held-out run. G2 has only rule 2 and its own
tests, so it can ship without G1 (then without "Set gradient colours").

**Running it.** Heavy jobs run with `nice -n 19`, with no core or time limit (Adam, 2026-12-20).

**Likeliest to fail:** rule 3 on N s. Its haze is close to the text colours, so letters can run into it and be rejected, which can give CAN'T CONFIRM where the truth is FAIL.

**Read before the run, where the design does not say:**

- **Letters outside the box.** As in the finder, matching also looks at the margin round the box, so a letter that the box cuts keeps its edge. The scores, the eighths and the half are
  counted inside the box only, and a shape that does not look like a letter counts as rejected only when part of it is inside the box.
- **Matched pixels** in the eighths are all pixels within the tolerance inside the box, before the letter checks. In the half, only shapes of at least 8 pixels can look like letters.
- **The typed direction's score** is that of the span that was chosen. With no match at all in either direction, the reason is `gradient_not_matched`.
- **A letter whose difference from the expected colour drifts** (not in one step) is a letter. Steepness has its own rule.
- **Order of reasons** when a result cannot be confirmed: no match, outlined, steep, not separated, hidden letters.
- **Both colours the same** scores the same both ways, so it is `gradient_not_matched`.
- **Rule 5** takes every case of the named fills in all groups, as PNG and JPEG, at 4.5:1, against the stored truth of its box. *Readable* is the group `readable`.
- **Rule 3 and 4, model box on the copies:** the box and the truth of the picture as it is, as in the baseline.

### Result of G1 (2026-12-20): rules 3 and 5 missed, so it does not ship

No wrong PASS in 2,388 typed checks, the existing sets are byte for byte the same, and the wrong way round is always caught. All 72 photo verdicts are right, but 7 failing shares are 2.1 to 2.9
points off (2.0 allowed), all at quality 75. On `gradient-dev` 72.5% of the readable neat boxes pass (90% needed) and 3.6% of the readable boxes are wrong FAILs (2% allowed): in small letters, JPEG moves
the colour more than 12 levels from the typed gradient. The code is reverted (last in 9433e50). The held-out pictures were not run or opened. Numbers: `docs/archive/GRADIENT-G1-RESULT.md`.

## Showing a found gradient (G2) (pre-registered 2026-12-20)

From "G2: showing a gradient that was found" in `docs/GRADIENT-TYPED-DESIGN.md`. G1 did not ship, so there is no typed gradient and no "Set gradient colours". `main` is 9e0ad0a. One round, no tuning.

**The only rule (rule 2 of the design).** Every existing result file is byte for byte the same as on `main` except for the new fields, `gradient_parts` in the report and `text_colours` on the estimate.
No verdict, number or status changes anywhere. The files: the corpus, the drawn sets, the sweeps opened so far (A to E, Db) with copies of A, the box sizes, and the estimated route on gradN and
grad2 with copies at quality 90 and 75 and both boxes. If one differs, the code is reverted.

`gradient-baseline.json` also records the new fields, so they can be reported. They are taken out before the comparison. gradP1, gradP2, gradP3 and sweep F are not opened.

**Read before the run, where the design does not say:**

- **The nearest text pixel** is the one whose colour the background pixel is already compared with (`Grid::nearest`). The exact distance of the design was for typed gradients only. The hand values
  of the design are therefore tested on given text pixels and colours, and the whole route with bounds.
- **The thirds** are of the text inside the area. Text just outside it counts as the first or the last third.
- **A part fails** when it has a pixel below the limit. The sentence does not use the 5% that decides the result.

### Result of G2 (2026-12-20): the rule holds

All 11 result files are byte for byte the same as on `main` without the new fields. Numbers: `docs/archive/GRADIENT-G2-RESULT.md`.

## Typed gradients, round 2 (G1b) (pre-registered 2026-12-21)

Copied before any run. The method is option A of `docs/GRADIENT-G1-ROUND2-DESIGN.md` (commit 9e0ad0a), approved by Adam on 2026-12-20; everything else is as in "Typed gradients (G1)" above and
`docs/GRADIENT-TYPED-DESIGN.md`. The code starts from 9433e50, brought onto `main` at b6acfd9, which has G2. No page. Words as in "Fixes for thin text": *wrong High*, *wrong PASS*, *wrong FAIL*, *new*.
`main` has no typed gradient, so there **any** wrong PASS is a new one.

**The method (A).** A pixel matches with lost colour when, for some loss `t` from 0 to 1/2 in steps of 1/16, every channel is within 12 of `e + t * (d - Y(d))`, with `d = l - e` and
`Y(d) = 0.299 R + 0.587 G + 0.114 B` of `d`; `e` is the colour expected at the pixel and `l` the median colour of its surroundings (the finder's `local`).

1. The span and the direction are found as in G1, scored with this match: `13 - d`, `d` the smallest largest-channel difference over the losses.
2. First, text is what matches as in G1 (within 12, nothing lost) plus what matches with lost colour within 3 px of it. The eighths are counted on the G1 matches only, the other checks on both together.
3. Only if that gives `gradient_not_matched`, text is everything that matches with lost colour, and all checks are done again on it.
4. A PASS needs at most 3% failing. Between 3% and the limit of 5% the result is CAN'T CONFIRM, `too_close_to_call`. A FAIL is not changed. It comes last in the order of reasons.
5. For a typed gradient, `text_not_separated` and `too_close_to_call` have the two new messages of the design. One colour keeps today's words.

**New constants:** half the colour, steps of 1/16, 3 px (the finder's `NEAR`). Used again: 12, 3%. All of G1's stay.

**Design data:** gradN and grad2, all pictures, with copies at quality 90 and 75 and both boxes: 36 checks at two limits, so 72 verdicts. The typed colours are the stated ends **as drawn**
(`turned` in `truth.json`). **Held out and blind:** gradP1, gradP2 and gradP3, the same way: 5 pictures, so 60
verdicts. Sweep F is not used at all.

Rules 1 to 5 are those of "Typed gradients (G1)", word for word:

1. **No new wrong High and no new wrong PASS on any set**, estimated or typed, held-out included.
2. **Existing sets unchanged.** The corpus, the drawn sets, the sweeps opened so far (A to E, Db), the box sizes, and the estimated route on gradN and grad2: no cell and no number changes at full
   precision. Only the new fields (`gradient_parts`, and `text_colours` of the estimate) are left out of the comparison.
3. **Typed gradients match the truth on gradN and grad2.** All of:

   | | Allowed |
   |---|---|
   | Verdict | The true one in all 72. CAN'T CONFIRM is a miss |
   | Failing share | Within 2.0 points |
   | Typical ratio | Within 5% of the truth, or 0.05 if that is more |
   | Worst ratio | Within 0.05 |

   Already known: a straight line between the typed ends is up to 0.84 points from the drawn truth (2 h), before the app does anything.
4. **The wrong way round.** N s, 2 v and 2 s typed as `truth.md` states them (36 verdicts): never PASS or FAIL.
5. **A right PASS survives.** Every true verdict on gradN and grad2 is FAIL, so they cannot show this. The typed route therefore also runs on the existing gradients of two colours, down and
   across, in `gradient-dev` (fills `subtle`, `vertical`, `sideways`, `vanish`) and `steep-dev` (`steep`, `sink`), with the colours they were drawn with: no wrong PASS on either; on
   `gradient-dev`, PASS on at least 90% of the readable neat boxes and at most 2% wrong FAIL on all readable boxes. `steep-dev` is otherwise only reported.
6. **Held-out, once, only if 1 to 5 hold** (round 2 design and Adam's decision 2 there). gradP1 (v, s), gradP2 (v, s) and gradP3 (v): 5 pictures and 60 verdicts, with rules 1 and 3. The truth is
   written down and committed first. The drawn set `gradient-held-out` is run in the same single look, with the limits of rule 5: no wrong PASS, PASS on at least 90% of the readable neat boxes, at most 2%
   wrong FAIL on all readable boxes. As in rule 5, only its fills of two colours that run down or across (`subtle`, `vertical`, `sideways`, `vanish`) are used, as PNG and JPEG, typed with the colours
   they were drawn with. The estimated route is reported and has no rule.

**Stop.** One run, nothing tuned. This is the second and last round: if any rule fails, the code is reverted, the record is kept and typed gradients stop. There is no third round. Methods B and C are
not run. Heavy jobs run with `nice -n 19`.

**Likeliest to fail:** rule 5 on neat boxes (one to spare in the forecast), then rule 6 on P2, whose light grey cloud is close to the text in brightness.

**Read before the run, where the design does not say** (all of G1's notes above still apply):

- **Whole numbers.** The match is worked out exactly in whole numbers (everything times 16,000). The smallest largest-channel difference over the losses is rounded **up** to a whole level, so with
  nothing lost it is G1's difference. A pixel matches when that is at most 12 and scores 13 less it.
- **Within 3 px** is the finder's `NEAR`: a diagonal step counts as one, as in `Grid::nearest`. It is measured to any G1 match, the margin round the box included.
- **Step 3** runs when any check after the span is placed fails in step 2 (the eighths, the letter checks, the half). The span and the direction, and so `gradient_reversed`, are decided once, before.
- **Colour edges inside a stroke** are still looked for in the difference from the expected colour, as in G1, also for pixels that matched with lost colour.
- **The 3% limit** applies to thin text too (the design has no exception, unlike the estimated route), and only to the failing share.
- **`gradient_parts` for a typed gradient** (G2 design: "for found and typed gradients"): the thirds are along the typed direction, of the letters inside the area, and each background pixel belongs to the
  third of the text pixel it is compared with. It changes no verdict or number.
- **Rule 2** compares with `main` at b6acfd9, run again for this round. G2 is on `main`, so its fields are in both and nothing needs to be left out.
- **Rule 6 truth.** `gradient-truth.py` gets a held-out mode that works as for gradN and grad2: the letters are the pixels that differ from the clean photo, or, if it does not line up, between pictures of
  the same photo (P1 v against P1 s, P2 v against P2 s, P3 v against P1 v, and if the two words overlap P3 is left out and reported). The hand box is the text grown by 12% of its height, as before. If an areas
  file has no box on the word, that picture has the hand box only, and it is reported.
- **`gradient-held-out`** is typed with the colours `gradient-cases.py` draws it with in its `held-out` set.

### Rule 6 truth, written down before scoring (2026-12-21)

Rules 1 to 5 held (result below, once scored). The truth of the held-out pictures comes from `gradient-truth.py <folder> held-out`, without the app. Labels only; the pictures stay on Adam's machine.
Every picture has one model box on the word, so each has both boxes. None is turned: all run top to bottom as stated (`#ffffff` to `#ffcc00` for v, to `#cfd8dc` for s). The copies at quality 90
and 75 are scored against the truth of the picture as it is, as before. The drawn set `gradient-held-out` has its truth in its `cases.json` since it was drawn.

| Picture | Box | Area | Background px | Typical | Worst | 4.5:1 failing | Verdict | 3:1 failing | Verdict |
|---|---|---|---|---|---|---|---|---|---|
| P1-v | model | `[890, 276, 628, 292]` | 101,856 | 9.42 | 1.00 | 21.02% | FAIL | 16.62% | FAIL |
| P1-v | hand | `[865, 282, 670, 286]` | 110,100 | 9.37 | 1.00 | 21.10% | FAIL | 16.67% | FAIL |
| P1-s | model | `[887, 275, 632, 296]` | 105,552 | 9.80 | 1.00 | 20.80% | FAIL | 16.36% | FAIL |
| P1-s | hand | `[865, 282, 670, 286]` | 110,100 | 9.77 | 1.00 | 20.85% | FAIL | 16.40% | FAIL |
| P2-v | model | `[878, 280, 635, 269]` | 90,886 | 1.48 | 1.00 | 99.21% | FAIL | 97.43% | FAIL |
| P2-v | hand | `[868, 299, 665, 267]` | 97,626 | 1.48 | 1.00 | 96.61% | FAIL | 93.35% | FAIL |
| P2-s | model | `[877, 279, 638, 276]` | 96,159 | 1.51 | 1.00 | 97.81% | FAIL | 96.39% | FAIL |
| P2-s | hand | `[868, 299, 665, 267]` | 97,626 | 1.52 | 1.00 | 95.36% | FAIL | 93.32% | FAIL |
| P3-v | model | `[1250, 368, 651, 287]` | 105,297 | 11.54 | 5.59 | 0.00% | PASS | 0.00% | PASS |
| P3-v | hand | `[1246, 371, 670, 286]` | 110,080 | 11.42 | 5.59 | 0.00% | PASS | 0.00% | PASS |

- **True verdicts:** P1 v, P1 s, P2 v and P2 s FAIL at both limits; **P3 v PASS** at both. So 48 of the 60 verdicts are FAIL and 12 are PASS.
- **P1 and P3 line up** with their clean photos (0.01 and 0.05 levels off outside the word). **P2 does not** (1.87 levels), so its letters are the pixels that differ between P2 v and P2 s, as registered.
  The top of the word is white in both, so the letters found there start about 15 rows lower than in P1, and the top of the word counts as background in the truth. Nearly all of P2's background
  fails, so this moves its failing share little. The method is kept as registered and this is reported.
- **Found on the way:** the clean `grad2.jpg` was changed after the truth of gradN and grad2 was written down (258c75c). With it, grad2 lines up, and its truth moves by at most 0.011 points of failing
  share, 0.0015 of typical and nothing of worst; no verdict changes. Rules 3 and 4 used the committed truth, as G1 did.

### Result of G1b (2026-12-21): the held-out rule missed, so it does not ship

Rules 1 to 5 hold, as forecast: no wrong PASS, the existing sets byte for byte the same, 72 of 72 photo verdicts within every limit, the wrong way round always caught, and PASS on 109 of 120
readable neat boxes with 7 of 720 wrong FAILs. Rule 6 fails twice. On the photos every verdict is right and there is no wrong PASS, but P3 v saved again at 90 and 75 has a worst ratio 0.14 to 0.17
off (8 checks). On `gradient-held-out` only 84 of 120 readable neat boxes pass (70.0%): small letters drop to 14 of 30 as PNG and 11 of 30 as JPEG. The code is reverted (last in 6ba2c71). This was
the last round, so typed gradients stop. Numbers: `docs/archive/GRADIENT-G1B-RESULT.md`.

## Typed gradients on large letters (pre-registered 2026-12-21)

Copied before any code or run, from section 4 of `docs/GRADIENT-TYPED-LARGE-DESIGN.md`, approved by Adam on 2026-12-21 (decisions 1 to 6 there). A new feature with new rules and new held-out data, not a
third round of G1. The method is option A of `docs/GRADIENT-G1-ROUND2-DESIGN.md` as it is (code from 56aa3fe, last in 6ba2c71), with one addition: a typed gradient is measured only when the tallest
letter is at least **H = 64 px** tall in the image; otherwise the result is CAN'T CONFIRM, `gradient_text_too_small`, with no numbers. No page. Words as in "Fixes for thin text": *wrong High*,
*wrong PASS*, *wrong FAIL*, *new*. `main` has no typed gradient, so any wrong PASS is a new one. Numbers on a limit are within it (`rule_limits.rs`). Shares of counts are worked out in whole numbers.
A share of an empty set never meets a rule.

**The size check** (design section 1). If the area's own height (before any turn) is under 64 px, the result is `gradient_text_too_small` at once. Otherwise option A finds the text; if it is not
matched or runs the wrong way, those reasons stand. The letters are the 8-connected shapes of that text that pass the letter checks; the height of a letter is the number of rows it covers inside the
box, in the area's own frame; the tallest decides, in whole pixels (64 is large enough, 63 is not). The report gets an additive `tallest_letter_px`. **Order of reasons:** box too small, not matched or
reversed, letters too small, outlined, steep, not separated, hidden letters, too close to call.

**Size classes,** by the true tallest letter: **small** under 60 px, **near** 60 to 67, **large** 68 and over. In `gradient-dev`, `steep-dev` and `gradient-held-out`, size `large` (80 px capitals) is
large and `small` (20 px capitals) is small. In the new set they come from the drawn mask.

**Design data,** none of it blind any more: gradN, grad2, gradP1 to gradP3 (11 pictures, each as it is and saved again at 90 and 75, with the model and hand box: 66 checks, 132 verdicts); the fills
`subtle`, `vertical`, `sideways` and `vanish` of `gradient-dev` and `gradient-held-out`, and `steep` and `sink` of `steep-dev`, as PNG and JPEG, typed with the colours they were drawn with.

1. **No new wrong High and no new wrong PASS on any set,** estimated or typed, held-out included.
2. **Existing sets unchanged.** The corpus, the drawn sets, the sweeps opened so far (A to E, Db), the box sizes, and the estimated route on gradN, grad2 and gradP: no cell and no number changes
   at full precision. Sweep F stays blind and unused.
3. **Typed gradients match the truth on all 132 photo verdicts.** Verdict the true one (CAN'T CONFIRM is a miss); failing share within 2.0 points; typical within 5% of the truth, or 0.05 if that is
   more; worst within 0.05. The truth of a re-saved copy is worked out from the copy's own background pixels, with the letters of the clean picture (decision 2), for every photo, and committed
   before any method code.
4. **The wrong way round.** Every photo check typed with its two colours swapped (66 checks, 132 verdicts, including the 36 of G1): never a PASS or a FAIL.
5. **A right PASS survives on large letters, and small ones are never judged.** On the drawn design sets:
   - no wrong PASS;
   - in each of `gradient-dev` and `gradient-held-out`: PASS on at least 90% of the large readable neat boxes (54 of 60), and wrong FAIL on at most 2% of the large readable boxes (7 of 360);
   - **every small check,** in every group, box and set, is CAN'T CONFIRM;
   - `steep-dev` large is otherwise only reported.
6. **Held-out, once, only if 1 to 5 hold.** The new drawn set `gradient-large-held-out` alone (no real pictures: decision 4):
   - no wrong PASS in any check;
   - PASS on at least 90% of the large readable neat boxes;
   - wrong FAIL on at most 2% of the large and near readable boxes together;
   - every small check is CAN'T CONFIRM;
   - every readable neat box typed backwards is never a PASS or a FAIL.

**Constants fixed now:** H = 64; the evaluation's near band of 4 px either side; all of option A and G1 (design section 2).

**Stop.** One registered run. Nothing is tuned after a result. If any rule fails, the code is reverted and the result written down. A second round needs Adam's decision, its own registration and new
held-out data; there is no third. Heavy jobs run with `nice -n 19`, one long run at a time.

**Likeliest to fail** (design forecast): rule 6 on the 72 px capitals in JPEG at quality 70, then rule 3, because the new truth of the copies is not yet known.

**Read before the run, where the design does not say** (G1's and G1b's notes above still apply):

- **The truth of the copies.** `gradient-truth.py` makes each copy exactly as `resave.py` does (Pillow, the quality, 4:2:0) and decodes it with Pillow. The letters, the nearest-letter map and the true
  colour of each letter pixel are those of the picture as it is; the background pixels are the copy's own. The pictures as they are keep the truth already committed (`truth.json` of 258c75c for gradN
  and grad2, the table of "Rule 6 truth" above for gradP). The copies' truth is worked out with the files as they are now, so for grad2 the letters come from the new clean photo; this is reported.
- **Rule 2** compares with `main` at 711ee77, run again now with the same inputs. Only the new field `tallest_letter_px` is left out, and it is only in typed results.
- **Rules 3 and 4** run on the 11 pictures in one look: as drawn (the stated ends, turned where `truth.json` says so) and with the two colours swapped. For the 36 of G1 the swapped colours are the order
  `truth.md` states.
- **Rule 5** uses the readable, low and trap groups as drawn, the six boxes, PNG and JPEG; "readable" and "neat" as in G1b. Wrong FAIL counts every box of the large readable pictures.
- **Rule 6.** The true tallest letter of each picture is the tallest 8-connected shape of the mask where coverage is at least one half, before JPEG, recorded in `cases.json`. The typed checks are the
  fills `subtle`, `vertical`, `sideways` and `vanish` in every group (readable, low, trap), as PNG and JPEG, with the colours they were drawn with; and every readable neat box of those fills, PNG
  and JPEG, typed with the two colours swapped. Wrong FAIL counts every box of the large and near readable pictures. The true verdicts are written down and committed before scoring.
- **Trap shapes** at 72, 96 and 128 px are G1's shapes with every length times capital / 80, rounded; the glow's grow filter is the nearest odd size.

### The truth of the copies, written down before any method code (2026-12-21)

From `gradient-truth.py <folder> copies` and `gradient-truth.py <folder> held-out copies`, without the app; labels only, the pictures stay on Adam's machine. The copies are made as `resave.py` makes
them. The letters and their colours are those of the picture as it is; the background is the copy's own. The boxes are those of the pictures as they are. The pictures as they are keep their committed
truth: worked out again now it is the same to the last digit, except grad2, whose clean photo changed (at most 0.011 points of failing share, 0.0015 of typical, nothing of worst; no verdict changes).

| Picture | Saved at | Box | Background px | Typical | Worst | 4.5:1 failing | Verdict | 3:1 failing | Verdict |
|---|---|---|---|---|---|---|---|---|---|
| N v | 90 | model | 99,311 | 1.95 | 1.00 | 99.91% | FAIL | 94.35% | FAIL |
| N v | 75 | model | 99,311 | 1.95 | 1.00 | 99.90% | FAIL | 94.34% | FAIL |
| N v | 90 | hand | 110,094 | 1.93 | 1.00 | 99.78% | FAIL | 93.21% | FAIL |
| N v | 75 | hand | 110,094 | 1.94 | 1.00 | 99.77% | FAIL | 93.19% | FAIL |
| N h | 90 | model | 92,906 | 1.32 | 1.00 | 100.00% | FAIL | 100.00% | FAIL |
| N h | 75 | model | 92,906 | 1.31 | 1.00 | 100.00% | FAIL | 100.00% | FAIL |
| N h | 90 | hand | 110,094 | 1.33 | 1.00 | 100.00% | FAIL | 100.00% | FAIL |
| N h | 75 | hand | 110,094 | 1.33 | 1.00 | 100.00% | FAIL | 100.00% | FAIL |
| N s | 90 | model | 85,479 | 1.54 | 1.01 | 96.49% | FAIL | 90.31% | FAIL |
| N s | 75 | model | 85,479 | 1.54 | 1.00 | 96.52% | FAIL | 90.24% | FAIL |
| N s | 90 | hand | 110,094 | 1.54 | 1.00 | 94.28% | FAIL | 87.19% | FAIL |
| N s | 75 | hand | 110,094 | 1.54 | 1.00 | 94.30% | FAIL | 87.10% | FAIL |
| 2 v | 90 | model | 128,028 | 5.55 | 1.00 | 24.69% | FAIL | 16.68% | FAIL |
| 2 v | 75 | model | 128,028 | 5.53 | 1.00 | 24.46% | FAIL | 16.65% | FAIL |
| 2 v | 90 | hand | 110,097 | 5.33 | 1.00 | 29.81% | FAIL | 21.28% | FAIL |
| 2 v | 75 | hand | 110,097 | 5.32 | 1.00 | 29.51% | FAIL | 21.24% | FAIL |
| 2 h | 90 | model | 95,981 | 3.30 | 1.00 | 71.55% | FAIL | 44.71% | FAIL |
| 2 h | 75 | model | 95,981 | 3.30 | 1.00 | 71.52% | FAIL | 44.77% | FAIL |
| 2 h | 90 | hand | 110,097 | 3.23 | 1.00 | 72.49% | FAIL | 45.54% | FAIL |
| 2 h | 75 | hand | 110,097 | 3.23 | 1.00 | 72.41% | FAIL | 45.60% | FAIL |
| 2 s | 90 | model | 137,177 | 5.83 | 1.00 | 23.26% | FAIL | 15.85% | FAIL |
| 2 s | 75 | model | 137,177 | 5.81 | 1.00 | 23.21% | FAIL | 15.77% | FAIL |
| 2 s | 90 | hand | 110,097 | 5.58 | 1.00 | 28.87% | FAIL | 20.79% | FAIL |
| 2 s | 75 | hand | 110,097 | 5.57 | 1.00 | 28.82% | FAIL | 20.70% | FAIL |
| P1 v | 90 | model | 101,856 | 9.43 | 1.00 | 20.99% | FAIL | 16.59% | FAIL |
| P1 v | 75 | model | 101,856 | 9.42 | 1.00 | 20.95% | FAIL | 16.54% | FAIL |
| P1 v | 90 | hand | 110,100 | 9.37 | 1.00 | 21.06% | FAIL | 16.64% | FAIL |
| P1 v | 75 | hand | 110,100 | 9.37 | 1.00 | 21.01% | FAIL | 16.63% | FAIL |
| P1 s | 90 | model | 105,552 | 9.81 | 1.00 | 20.76% | FAIL | 16.33% | FAIL |
| P1 s | 75 | model | 105,552 | 9.81 | 1.00 | 20.71% | FAIL | 16.29% | FAIL |
| P1 s | 90 | hand | 110,100 | 9.77 | 1.00 | 20.81% | FAIL | 16.36% | FAIL |
| P1 s | 75 | hand | 110,100 | 9.77 | 1.00 | 20.76% | FAIL | 16.35% | FAIL |
| P2 v | 90 | model | 90,886 | 1.48 | 1.00 | 99.23% | FAIL | 97.44% | FAIL |
| P2 v | 75 | model | 90,886 | 1.48 | 1.00 | 99.24% | FAIL | 97.46% | FAIL |
| P2 v | 90 | hand | 97,626 | 1.48 | 1.00 | 96.64% | FAIL | 93.35% | FAIL |
| P2 v | 75 | hand | 97,626 | 1.48 | 1.00 | 96.62% | FAIL | 93.38% | FAIL |
| P2 s | 90 | model | 96,159 | 1.51 | 1.00 | 97.84% | FAIL | 96.39% | FAIL |
| P2 s | 75 | model | 96,159 | 1.51 | 1.00 | 97.85% | FAIL | 96.42% | FAIL |
| P2 s | 90 | hand | 97,626 | 1.52 | 1.00 | 95.39% | FAIL | 93.32% | FAIL |
| P2 s | 75 | hand | 97,626 | 1.52 | 1.00 | 95.38% | FAIL | 93.34% | FAIL |
| P3 v | 90 | model | 105,297 | 11.55 | 5.41 | 0.00% | PASS | 0.00% | PASS |
| P3 v | 75 | model | 105,297 | 11.56 | 5.46 | 0.00% | PASS | 0.00% | PASS |
| P3 v | 90 | hand | 110,080 | 11.43 | 5.41 | 0.00% | PASS | 0.00% | PASS |
| P3 v | 75 | hand | 110,080 | 11.43 | 5.46 | 0.00% | PASS | 0.00% | PASS |

- **True verdicts of the copies:** P3 v PASS at both limits (8 verdicts); every other copy FAIL at both (80). With the pictures as they are (44 verdicts, P3 v PASS on 4), 132 in all: 12 PASS and 120 FAIL.

### Rule 6 truth, written down before scoring (2026-12-21)

Rules 1 to 5 held (result below). The set `gradient-large-held-out` was drawn once with the generator of 57ec4bb (630 pictures, 3,780 boxes) and not opened. Its truth is from `cases.json`
alone. The true tallest letter of each font and capital, with its size class:

| Font | 32 px | 48 px | 60 px | 72 px | 96 px | 128 px |
|---|---|---|---|---|---|---|
| mono | 31 (small) | 48 (small) | 62 (near) | 74 (large) | 99 (large) | 133 (large) |
| bold-serif | 35 (small) | 50 (small) | 64 (near) | 77 (large) | 101 (large) | 136 (large) |
| sans | 34 (small) | 50 (small) | 62 (near) | 76 (large) | 101 (large) | 134 (large) |
| heavy | 33 (small) | 51 (small) | 63 (near) | 75 (large) | 99 (large) | 133 (large) |
| script | 35 (small) | 53 (small) | 67 (near) | 80 (large) | 107 (large) | 145 (large) |

True verdicts of the boxes of the typed fills (`subtle`, `vertical`, `sideways`, `vanish`); each box is checked as PNG and JPEG:

| Class | Group | True PASS boxes | True FAIL boxes |
|---|---|---|---|
| small | readable | 360 | 0 |
| small | low | 18 | 162 |
| near | readable | 180 | 0 |
| near | low | 10 | 80 |
| large | readable | 540 | 0 |
| large | low | 30 | 240 |
| large | trap | 27 | 423 |


- **Checks:** 4,140 typed as drawn, and 360 readable neat checks typed backwards.
- **PASS rule:** 180 large readable neat checks, all truly PASS; at least 162 must PASS.
- **Wrong FAIL rule:** 1,440 large and near readable checks, all truly PASS; at most 28 may FAIL.
- **Small:** 1,200 checks (1,080 as drawn, 120 backwards), all must be CAN'T CONFIRM.
- Every near class is 62 to 67 px, so no near picture is under H by more than 2 px; the 60 px capitals of the script font reach 67.

### Result (2026-12-21): every rule holds

Rules 1 to 5 hold as forecast: no wrong PASS, all 12 existing result files byte for byte the same as `main`, 132 of 132 photo verdicts within every limit (copies against their own truth), 0 of 132
swapped checks judged, and on the design sets 60 of 60 and 59 of 60 large readable neat boxes PASS with 0 of 360 wrong FAIL each, every small check CAN'T CONFIRM. Rule 6 holds on
`gradient-large-held-out`: no wrong PASS, 175 of 180 large readable neat checks PASS, 2 of 1,440 large and near readable checks wrong FAIL, every small check CAN'T CONFIRM, and 0 of 360 backwards
checks judged. Outside the rules: 42 wrong FAILs in the low group, all `word` boxes on `vanish`. Numbers: `docs/archive/GRADIENT-TYPED-LARGE-RESULT.md`.

## Two lines in one box (pre-registered 2026-12-23)

Copied before any code or run, from section 2, Fix 1, of `docs/archive/SURE-VERDICT-DESIGN-2.md`, approved by Adam on 2026-12-23 (section 10 there). Branch `sure-two-lines`, `main` at 62906eb. This is round 1.

**The fault.** Both lines are found and both are measured, so a strong line fails because of the faint line beside it. After the December check for cut letters, 228 estimated and 266 typed wrong FAILs are
left in the group "strong by faint" of `neighbour-dev` (row 8 of the first design). 28 of each would be sure.

**The test.** It looks at the text that the finder follows in the image alone, for typed and estimated colours. It fires when all four hold:

1. **Two colours.** The text is split into connected parts of at least **8** pixels, where each step changes by at most **24** levels. Parts within **24** levels of each other form a group. The two largest
   groups differ by more than **48**.
2. **Each is flat.** In each group, the median colours of the upper and the lower half of its parts differ by at most **24**.
3. **Each is a line.** Each group reaches across at least **half** the width of all the text.
4. **Each has its own rows.** The rows that hold the middle half of each group's pixels (**25% to 75%**) do not overlap.

8, 24, 48 and one half are existing constants of the finder (`MIN_SHAPE_PIXELS`, `JUMP`, `STANDS_OUT`, `LINE_WIDTH`). The middle half was fixed in the design. None is tuned.

**Result.** A PASS or a FAIL becomes CAN'T CONFIRM, `other_text_in_area`: "This box seems to hold two lines in different colours. Draw one area for each line." No number changes. Core, WASM and CLI only; no page text yet.

### Success rules, all required

"Lost" means that a right verdict became CAN'T CONFIRM.

| Rule | On `neighbour-dev` and the opened sets | On `neighbour-held-out` |
|---|---|---|
| 1. The 28 | None is a FAIL any more, typed and estimated | Reported |
| 2. The rest of row 8 | At most 22 of the 228 and 26 of the 266 stay (10%) | At most 10% stay, counted the same way |
| 3. Lines that stand alone | At most 1% of the right PASS and of the right FAIL lost | At most 2% |
| 4. All sets of one line, gradients included | At most 1% lost per set | |
| 5. Corpus | None of the 42 labelled boxes; at most 2% of the 378 box sizes (7) | |
| 6. Safety | No new PASS or FAIL, no number changes | The same |

Reported without a limit: right verdicts lost on boxes that hold part of a second line, and how often a truly empty band is there.

**Likeliest to fail** (design forecast): rule 2, when the box shows only the tails of the other line. They may not reach across half the width.

**Stop.** Nothing is tuned after a result. If a rule fails, the code is reverted, the record stays and the work stops. At most two rounds; a second needs its own registered rules and new held-out data.

### Readings, where the design does not say

Fixed before any code. The stored file of the count (`sure-count/neighbour-dev.json`) was read for the first one; no picture was checked again.

- **Which text.** The letters that `in_image` finds without an estimate, after its letter tests: the text that is measured in all but 2 of the 591 typed and estimated wrong FAILs left on `neighbour-dev`. The test is made whichever text
  is measured in the end. When the finder finds nothing in the image alone, it never fires.
- **Only the pixels inside the area count,** for the parts, the width and the rows. A part is joined over sides, not corners.
- **Groups are chains:** a part belongs to a group when its median colour is within 24 of that of any part in it. So a gradual change over several letters is one group. A group's colour is the median of its
  pixels, and its size is its number of pixels.
- **Halves.** Each part is halved by its own rows (the middle row of an odd height is in the upper half). The upper halves of a group's parts are taken together, and so are the lower halves. A group with no lower half is flat.
- **Width** is that of the box round a group's pixels, against the box round all the text.
- **Rows.** The pixels are sorted by row. The band runs from the row of the pixel at 25% to the row of the pixel at 75%, both included.
- **Other results stay.** An area that is CAN'T CONFIRM already keeps its reason, and so does outlined text. Typed gradients do not get the test. A note on a FAIL goes when the FAIL does.
- **Rule 1** is judged on the 28 typed and 28 estimated checks that no condition of the count stops, by name.
- **Rule 2** counts the wrong FAILs of "strong by faint" that are not "cut letters" in the count's own table. On the held-out set the same table is made with the code of `main`. "Stay" means still a FAIL.
- **Rule 3** is the groups "strong alone" and "faint alone", typed and estimated each, PASS and FAIL each.
- **Rule 4** is `gradient-dev`, `gradient-held-out`, `gradient-large-held-out`, `patch-dev`, `patch-held-out`, `shadow-dev`, `shadow-held-out`, `sky-dev`, `sky-held-out`, `steep-dev`, `steep-final`, `steep-held-out` and
  `text-variety`, every box as PNG and JPEG. The share is lost out of all right verdicts (PASS and FAIL together, both also shown apart), for typed and for estimated colours each. Outlined text has no true verdict and is only reported.
- **Rule 5** is typed and estimated each. The 42 are the labelled boxes; the 378 are the model box of each line in its nine sizes. A box counts when its result becomes `other_text_in_area`.
- **Rule 6** compares every check, typed gradients included, with the code of `main` at full precision.
- **An empty band** is a row without any text of the finder between the middle rows of the two groups. It is counted where the test fires.
- Numbers on a limit are within it. A share of an empty set never meets a rule.

**Order.** This text; the tests; the code; `neighbour-held-out` drawn with the committed script, and its true verdicts written here and committed; then one run, the opened sets first. The held-out set is scored only
if rules 1 to 6 hold on the opened sets, so that it is not used up by a failed round. Heavy jobs run with `nice -n 19`.

### Held-out truth, written down before scoring (2026-12-23)

`neighbour-held-out` was drawn once with the committed `neighbour-cases.py`, after the code was committed: 480 pictures, each PNG and JPEG at quality 75, 2,400 boxes. Nothing was checked on it. Fonts
`bold-serif`, `light`, `heavy`, `script` and `italic`, 480 boxes each. SHA-256 of `cases.json` `1dbafcf7939b5a9cee8228740b570e1bedfc1adb21b0a18718a06e4d5ff001ba`, and of all picture files joined in name order
`60cdabe0935d47376ed7e744608135ca1d8e1e6ee1ece5de3ef20ebb47aff9fa`.

The true verdict is about the line that the box is for. Every true failing share is 0% or 100% (the script stops otherwise), so the verdict is the same for all boxes of a group. Each box is checked as PNG and JPEG, typed and estimated.

| Group | Neat | Grown 10% | Grown 25% | Grown 50% | Moved | True verdict |
|---|---|---|---|---|---|---|
| strong alone | 80 | 80 | 80 | 80 | 80 | PASS |
| strong by faint | 80 | 80 | 80 | 80 | 80 | PASS |
| strong by strong | 80 | 80 | 80 | 80 | 80 | PASS |
| faint alone | 80 | 80 | 80 | 80 | 80 | FAIL |
| faint by strong | 80 | 80 | 80 | 80 | 80 | FAIL |
| faint by faint | 80 | 80 | 80 | 80 | 80 | FAIL |

In all: 1,200 boxes truly PASS and 1,200 truly FAIL. Rules 2 and 3 are judged by `tools/detector-eval/two-lines.py held-out`.

### Result of round 1 (2026-12-23): rules 2 and 4 missed, so it does not ship

One run on the opened sets, nothing tuned. Rules 1, 3, 5 and 6 hold. Rule 2 misses for typed colours: 29 of 266 stay (10.90%, limit 26). Rule 4 misses on `shadow-dev` (4.37% typed, 5.66% estimated) and `shadow-held-out`
(3.16% and 3.61%), where at most 1% may be lost: right FAILs of plain text, 96 of 98 on the "moved" box. The code (626c5f7) and its tests (9be9588) are reverted, and with them the count of empty bands in the eval tool.
`neighbour-held-out` was not scored and is still blind. The work stops here; a second round needs its own registered rules. All numbers: `docs/archive/SURE-TWO-LINES-RESULT.md`.

## Two lines in one box, round 2 (pre-registered 2026-12-23)

Written before any code, picture or run of this round. Branch `sure-two-lines-2`, `main` at 06f11fa. Adam approved round 2 on 2026-12-23. **It is the last one.** The result of round 1 above stays as it is: it failed its rules.
Why rules 2 and 4 are corrected: `docs/archive/SURE-TWO-LINES-DIAGNOSIS.md`. The shadow sets hold a headline above and below the text, so round 1 wrongly counted them as sets of one line.

**The test** is the one of round 1, word for word, with one change between its first two sentences:

- **A part that lies wholly within 2 px of a stronger part is left out** before the groups are made. 2 px is the finder's own `EDGE`.
- "Stronger" means that it stands out more: the median, over the part's pixels, of the distance from their surroundings (the finder's `contrast`) is larger. Equal is not stronger.
- "Wholly within 2 px" means that every pixel of the part has a pixel of that **one** stronger part at most 2 columns and 2 rows away.
- Both parts have at least 8 pixels and lie inside the area. All parts are compared before any is left out, so a part that is left out can still be the stronger one for another.
- The width of "all the text" is still that of all the text in the area. Nothing else changes: not 8, 24, 48, one half or the middle half.

### Success rules, all required

| Rule | On `neighbour-dev` and the opened sets | On held-out data |
|---|---|---|
| 1. The 28 | None is a FAIL any more, typed and estimated | `neighbour-held-out`: no sure wrong FAIL is a FAIL any more |
| 2. The rest of row 8, without the wrong FAILs that the line has alone too | At most 10% stay | `neighbour-held-out`: at most 10% stay |
| 3. Lines that stand alone | At most 1% of the right PASS and of the right FAIL lost | `neighbour-held-out`: at most 2% |
| 4. Boxes that contain no part of another line | At most 1% lost, per set and colour type | `single-held-out`: at most 1%, per colour type |
| 5. Corpus | None of the 42 labelled boxes; at most 2% of the 378 box sizes (7) | |
| 6. Safety | No new PASS or FAIL, no number changes | The same, both sets |

Rules 1, 3, 5 and 6 are those of round 1 on the opened sets. All readings of round 1 stay, except these.

**Rule 2, equally wrong alone.** For a check of "strong by faint", its *check alone* is the one with the same font, size, spacing, side, background, box, file type and way to give the colour, in the group "strong alone". The check is **equally wrong
alone** when, with the code of `main`:

1. its check alone is a FAIL too (which is always wrong there), and
2. the failing shares of the two (`failing_pct`) differ by at most **0.2** points.

These are taken out of both numbers of the share, and reported apart. 0.2 is from the diagnosis. By the stored files of `main` it takes out 11 of the 266 typed and none of the 228 estimated, so at most **25 of 255** and **22 of 228** may stay. None of the
28 of rule 1 is one. The count of round 1, with them in, is shown next to it without a limit.

**Rule 4, a box with no part of another line.** Worked out from the drawing scripts only, never from a result:

- `shadow-cases.py` draws two headlines. They are drawn again with its own code, for each font, size and spacing. A box contains a part of another line when at least one pixel inside it is covered by a headline at all (coverage above 0).
  The blur of JPEG does not count.
- The other twelve sets of rule 4 draw one line of text only, so all of their boxes count. (The stacked words of `text-variety` are one line.)
- As in round 1, only the plain pictures of the shadow sets have a true verdict there. The count of round 1, with every box, is shown next to it without a limit.

**`single-held-out`** is new: one line of text and no other text in every picture, on uneven backgrounds, with new fonts, words, colours and seeds. A third is plain, a third has a soft and a third a hard shadow. Boxes: neat and moved (down by 15% of the
height), as in the shadow sets. The true verdict of shadowed text is that of the text without the shadow, as there. Rule 4 must hold for all pictures together **and** for the plain ones alone. Boxes whose true failing share is from 2 to 12% are left out, as in
the sky sets.

**What this correction does.** With the corrected counts, the test of round 1 would hold rules 2 (18 of 255 typed, 7.1%) and 4 on the opened sets. So the opened sets say little that is new, and the held-out sets decide.

**Likeliest to fail:** rule 4 on `sky-dev` (17 of 1,712 were lost, and 18 is over the limit), and rules 1 and 2 on `neighbour-held-out`, which has a thin script font.

**Order.** This text; `single-held-out` drawn, its true verdicts written here and committed, with the script that judges the rules; the tests; the code; then one run, the opened sets first. The held-out sets are scored, once, only if all rules hold on the
opened sets. `neighbour-held-out` was drawn in round 1 and its true verdicts are above. Sweep F is not opened. The stored results of `main` from round 1 are used again, because the core is the same.

**Stop.** Nothing is tuned after a result. If any rule fails, the code is reverted, the record stays, and there is no third round. **The fallback** is then to use the test only inside the "sure" gate of `docs/archive/SURE-VERDICT-DESIGN-2.md`: it would stop a verdict
from being called sure, and today's PASS and FAIL would stay on the page.

### Held-out truth of round 2, written down before scoring (2026-12-23)

`single-held-out` was drawn once with `tools/detector-eval/single-line-cases.py`, before any code of this round: 450 pictures, each PNG and JPEG at quality 80, 900 boxes. No box was left out as too close to the limit. Nothing was checked on it.
SHA-256 of `cases.json` `0a009db21e065122730e6eb88c76227a1cd0e3fea40ead14f4c4b336ef45b0a0`, and of all picture files joined in name order `53c00b01930f0c0bc93a2f6bde7d976a27834be3b0aad14e6e6fd11c8eb2a4ec`.

| True verdict, boxes | Neat | Moved |
|---|---|---|
| Plain | 40 PASS, 110 FAIL | 40 PASS, 110 FAIL |
| Soft shadow | 40 PASS, 110 FAIL | 40 PASS, 110 FAIL |
| Hard shadow | 40 PASS, 110 FAIL | 40 PASS, 110 FAIL |

In all: 240 truly PASS and 660 truly FAIL. By background, over all three kinds:

| Text colour | Water | Clouds | Night |
|---|---|---|---|
| `#fdf6ff`, `#ffd36e` | FAIL | FAIL | PASS |
| `#0f1b14`, `#5c1030` | FAIL | PASS | FAIL |
| `#8a97c4` | FAIL | FAIL | FAIL |

Each box is checked as PNG and JPEG, typed and estimated. The rules are judged by `tools/detector-eval/two-lines.py opened` and `held-out`.

### Result of round 2 (2026-12-23): every rule holds, so it ships

One run, nothing tuned (commit 0844b55). On the opened sets none of the 28 stays, and 11 of 255 typed (4.31%) and 2 of 228 estimated (0.88%) of the rest. On `neighbour-held-out` no sure wrong FAIL stays (of 25 typed and 24 estimated), and 4 of 276
(1.45%) and 1 of 267 (0.37%) of the rest. On `single-held-out` no right verdict is lost. The closest rule is rule 4 on `sky-dev`, estimated: 17 of 1,712 (0.99%). Counted as in round 1, the shadow sets still lose 3.16% to 5.86%, on boxes that hold part of a
headline. The 178 wrong PASSes of `neighbour-dev` are not touched. All numbers: `docs/archive/SURE-TWO-LINES-2-RESULT.md`. All sets of this section are now opened.

## Letters hidden behind bars, when the finder found the text (pre-registered 2026-12-24)

Copied before any code, picture or run, from section 2, Fix 2, of `docs/archive/SURE-VERDICT-DESIGN-2.md`, approved by Adam on 2026-12-23 (section 10 there). Branch `sure-hidden-found`, `main` at 6b509a4. This is round 1.

**The fault.** 14 wrong PASSes, typed and estimated each, from 3 pictures of `gradient-large-held-out`. Bars behind solid script letters are joined to the letters and never measured. 10.8 to 37.8% of the background fails, and 0% is measured.
Today's check for hidden letters runs only when the finder did not find more text than the one colour, and it looks for the text colour within 12 levels. These bars are 14 to 15 levels away.

**The change.** For every PASS where the finder found the text, look for something far thicker than the strokes **in the text that was found**, not in the pixels of one colour. It is the same function (`has_patch_in`) with the same limits:

- deeper than **2.25** times the usual stroke **plus 1** pixel (`PATCH_DEPTHS`), with a pixel that deep inside the area;
- the usual stroke is the depth at **75%** of the middle lines of all that text (`USUAL_STROKE_PERCENT`);
- not in a shape of at most **10%** of the tallest one, which is a dot (`SMALL_SHAPE`).

None is new and none is tuned. **Result:** CAN'T CONFIRM, `letters_may_be_hidden`. A FAIL stays a FAIL, and no number changes. Core, WASM and CLI only. The reason already has its words, so the page needs none.

### Success rules, all required

"Lost" means that a right PASS became CAN'T CONFIRM.

| Rule | Opened sets | New set `bars-held-out` |
|---|---|---|
| 1. The 14, typed and estimated | None passes | |
| 2. The 3 hidden-letters PASSes that only the JPEG step stops | Reported. It decides whether the JPEG step can go for a PASS | |
| 3. Hidden letters where the finder found the text | Reported | At most 2% of the boxes with a hidden area pass |
| 4. Right PASS lost | At most 2% per set, and at most 5% for any font | At most 2%, and 5% for any font |
| 5. Corpus | None of the 42 labelled boxes; at most 2% of the 378 box sizes (7) | |
| 6. Safety | No FAIL changes, no new PASS, no number changes | The same |

**Blind spots known from the design:** a bar no thicker than the strokes, and very heavy letters.

### What each rule counts

Every subset is fixed here from the drawing scripts and their `cases.json`, never from a result of the changed code. Stored files of `main` and of the count were read for this; no picture was checked. A *check* is one box in one file (PNG or JPEG) with one way to give
the colour. Typed and estimated are always judged apart. A share on its limit holds, and a share of nothing never holds. Typed gradients count in rule 6 only: they have this check already and their code does not change.

**Rule 1.** JPEG files, group `trap`, font `script`, fill `solid`, background `photo`, trap `patch`: size 128 and 96 with the boxes neat, tight, loose, shifted and word, and size 72 with neat, tight, loose and shifted. 5 + 5 + 4 = 14. All 28 checks are a PASS on `main` today.

**Rule 2.** `patch-held-out`, JPEG, box grown: `script-36-4a0d16-soft-1round` typed, `script-36-fff3c4-sharp-2block` typed and estimated.

**Rule 3, opened sets.** The wrong PASSes of `main` on boxes with hidden letters (`patch-dev`, `patch-held-out`) or with a trap (the six gradient sets), before and after, split by which text was measured, as stored by the count. No limit.

**Rule 3, held-out.** A box has a **hidden area** when it is in a picture with bars and its true failing share is **more than 5%**, the limit of the check itself. The share is worked out from the drawing: of the pixels in the box more than 2 px from any ink, those under 4.5:1
against the text colour. Up to 5%, PASS is the right answer by the check's own rule. Two kinds of box with a hidden area are not counted for the limit, because the fix does not claim them. They are reported apart, and so is the share of everything together:

- **Thin bars** (the blind spots): the bar is not far thicker than the strokes, by the limit above. The depth of a bar is half its shorter side, rounded up. The usual stroke is measured by the drawing script on the letters alone, without the bars, by the same definition.
- **Typed, near bars:** the colour is typed and the bars are at most 12 levels from it, the tolerance of the check. That is the ground of today's check, which does not change. For an estimated colour these bars do count.

All other checks count, also those without a High colour or a verdict.

**Rule 4, opened sets.** A *right PASS* is a PASS on `main` whose true verdict is PASS, on a box with nothing behind the letters and nothing thicker than them: no trap in the gradient sets, `0 hidden` in the patch sets, and in `shadow-dev` and `shadow-held-out` only plain
pictures and boxes without a part of a headline (worked out from the drawing script as in "Two lines in one box, round 2"). In `neighbour-dev` and `neighbour-held-out` every box counts: both lines have the same font and size. The sets are the 13 of rule 4 of that section,
`neighbour-dev`, `neighbour-held-out` and `single-held-out`: 16 sets. A *font* is a font name within one set. By the stored files of `main`, the shadow sets have so few right PASSes that none may be lost there. Right PASSes left out here (letters with a trap, headlines) are reported
without a limit.

**Rule 4, held-out.** The pictures without bars, true verdict PASS.

**Rule 5.** The boxes of "Two lines in one box". A box counts when its result becomes `letters_may_be_hidden`.

**Rule 6.** Every check of all 16 sets, the corpus and `bars-held-out`, typed gradients included, against `main` at full precision. The one change allowed is a PASS that becomes `letters_may_be_hidden`.

### Readings, where the design does not say

- **The text that was found** is the text that is measured: what the finder follows, after its letter tests, in the area and the margin round it. When the finder's text is not used, because it adds nothing to the one colour, today's check stays as it is.
- **Other reasons stay.** Only a result that is still a PASS after every other check is changed, so `other_text_in_area` comes first.

### `bars-held-out`

`tools/detector-eval/bars-cases.py`, new. One line of text per picture, 640 pictures, half without bars. Each picture with bars has a twin without them on the same background.

- **Fonts,** none used in a set before: `thin` Fira Sans ExtraLight, `regular` Noto Serif Regular, `oblique` DejaVu Sans Oblique, `heavy` Fira Sans Heavy, `script` Lobster (SIL OFL 1.1, for evaluation only, not in the repository).
- **Capital letters** of 48, 72, 104 and 160 px. Two pairs of colours, light on dark and dark on light. The rest of the background is far from the limit.
- **Bars:** 1, 2, 3 or 4, each **0.55** (the known case) or **1.0** times the height of the capitals wide, evenly spaced and moved a little at random. They never touch. They are as high as the text less 5% at both ends, and drawn behind it.
- **Levels:** 7, 10, 12, 14, 16, 18, 21 or 24, the largest difference of a channel from the text, towards the background.
- Half is made smaller and larger again, as in `patch-cases.py`. PNG, and JPEG at quality 78. Four boxes: tight, neat, grown (half a capital on each side) and moved (down by 15% of the height).

**Likeliest to fail:** rule 1 or 3, if the bars themselves raise the usual stroke, most of all in the heavy font; and rule 4 for one font of a set, if a script has a thick knot.

**Order.** This text; the tests; the code; then `bars-held-out` drawn once, its true verdicts written here and committed with the script that judges the rules; then one run, the opened sets first. `bars-held-out` is scored only if every rule holds on the opened sets. The stored results of
`main` from round 2 of "Two lines in one box" are used again, because the core is the same. Heavy jobs run with `nice -n 19`. Sweep F and Adam's local pictures are not opened.

**Stop.** Nothing is tuned after a result. If a rule fails, the code is reverted, the record stays and the work stops. At most two rounds; a second needs its own registered rules and new held-out pictures.

### Held-out truth, written down before scoring (2026-12-24)

`bars-held-out` was drawn once with `tools/detector-eval/bars-cases.py`, after the code was committed: 640 pictures, each PNG and JPEG at quality 78, 2,560 boxes. Nothing was checked on it. SHA-256 of `cases.json`
`cd44c7799ce160dd13ca2ba3521886c4a174ba82eb474c738348f91254a958f8`, and of all picture files joined in name order `4db79e1c641d19ef587f7687a492f8f30b61b097b7f9cf66c5d185d4e78f9b6c`.

| What the box is, from the drawing alone | Boxes | With bars at most 12 levels away | True verdict | Counted in |
|---|---|---|---|---|
| No bars | 1,280 | | PASS | Rule 4 |
| Hidden area, bars far thicker than the strokes | 885 | 334 | FAIL | Rule 3; typed only the other 551 |
| Hidden area, thin bars (all in the heavy font) | 72 | 30 | FAIL | Reported |
| Bars, but at most 5% of the background fails | 323 | 116 | PASS | Reported |

Each box is checked as PNG and JPEG, so rule 3 is judged on 1,102 typed and 1,770 estimated checks: at most **22** and **35** may pass. Of the 885 boxes, 204 are in the font `thin`, 193 `regular`, 179 `oblique`, 102 `heavy` and 207 `script`. No picture without bars has any background
under the limit. The rules are judged by `tools/detector-eval/hidden-found.py opened` and `held-out`.

### Result of round 1 (2026-12-24): rule 1 missed, so it does not ship

One run of commit 60897ae over the opened sets, nothing tuned. **4 of the 14 still pass, typed and estimated:** letter size 96 with the boxes neat, tight, loose and shifted. The other 10 are "CAN'T CONFIRM". Rules 4 (opened sets), 5 and 6 hold: 58 results changed, every one a wrong PASS, and
no right PASS was lost. Rule 2: all 3 still pass, so the JPEG step stays for a PASS. Nothing changed on `patch-dev` and `patch-held-out`. Why the four stay was not measured.

The code is reverted. **`bars-held-out` was not scored** and nothing about it is known beyond its truth. While judging, `hidden-found.py` stopped at `text-variety`, whose cases have no box; that was fixed, and no rule or count changed. All numbers: `docs/archive/SURE-HIDDEN-FOUND-RESULT.md`.

## Letters hidden behind bars: adoption check (registered 2026-12-24)

**Not a new round.** Round 1 above missed its rule 1, and that result stands. Adam decided on 2026-12-24 that the 4 wrong PASSes that stay (one JPEG picture, letter size 96) are a known gap, to be named in writing, and that round 1's code may ship as a product decision **outside its registered rule 1** if this check holds. Branch `sure-hidden-found-adopt`, `main` at 3dfb054. Written before any code or run.

**The code** is round 1's, unchanged: the tests ee4cc72 and 369537f and the fix 60897ae, applied again. Nothing is tuned.

### Rules, all required, typed and estimated apart

| Rule | Limit |
|---|---|
| A. `bars-held-out`, right PASSes lost | At most 0.5% for each way to give the colour |
| B. `bars-held-out`, what changes | Only a wrong PASS that becomes CAN'T CONFIRM. Anything else that changes is reported and fails the check |
| C. Corpus | 0 of the 42 labelled boxes and 0 of the 378 box sizes change |
| Reported, no limit | The wrong PASSes on `bars-held-out` that are stopped |

- **A right PASS** is a PASS with the code of `main` whose true verdict, committed above, is PASS. **A wrong PASS** is one whose true verdict is FAIL. **Lost** is no longer a PASS. **A change** is any difference in verdict, reason or measured numbers, at full precision. CAN'T CONFIRM must have the reason `letters_may_be_hidden`.
- **Rule B is stricter than rule A.** One lost right PASS is within A but is not a wrong PASS, so it fails B. Both are judged as written, and both must hold. If only B fails, the result says so.
- **Known before the run.** 323 of the boxes have bars but at most 5% of their background fails, so their true verdict is PASS. The check looks at thickness, not at how much is hidden, so it can stop such a PASS. That would count against A and B. They are counted in A and also reported apart from the pictures without bars.
- **The 2% limit of round 1's rule 3 is not used.** Its counts are reported.

**The 16 opened sets are not run again,** because the code is identical to round 1. This is checked with `git diff 60897ae -- crates`, which must be empty. Round 1's numbers stand for them: 137,704 checks, 58 changed (29 typed, 29 estimated), every one a wrong PASS to CAN'T CONFIRM, 0 right PASSes lost (`docs/archive/SURE-HIDDEN-FOUND-RESULT.md`).

**Order.** This text and the judging script (`tools/detector-eval/hidden-found.py adopt`); the code of round 1; `bars-held-out` scored once with the code of `main` and once with the change, on the pictures and the truth already committed above; then the corpus. Sweep F and Adam's local pictures are not opened.

**Then.** If every rule holds, the code stays and `docs/DECISIONS.md` records the decision and the gap. If one fails, the code is reverted, the work stops and all 14 stay a known gap.

### Result of the adoption check (2026-12-24): every rule holds, so the code stays

**A:** 0 of 2,600 right PASSes lost typed, 0 of 2,560 estimated. **B:** nothing changed in 10,240 checks. **C:** 0 of 42 and 0 of 378 changed, typed and estimated. **Reported:** 0 of 51 typed wrong PASSes on `bars-held-out` were stopped; with an estimated colour there were none to stop.

So the held-out set shows that the fix does no harm, and gives no evidence that it helps. What it is known to stop is on opened sets only (round 1). Why it did not fire on the 51 was not measured. `bars-held-out` is now open. All numbers: `docs/archive/SURE-HIDDEN-FOUND-ADOPT-RESULT.md`.

## Text with an outline, shadow or glow (pre-registered 2026-12-24)

Registered before any code, picture or run. Approved by Adam on 2026-12-24 (section 7 of `docs/OUTLINE-DESIGN.md`). This is round 1. It starts after option A, the clearer message, is built.

The method, constants, sets, truth, success rules and stop conditions below are copied from section 5 of that document. The only words that differ are the ones that say which photos are used.

"The effect" means the outline, shadow or glow. "The fill" is the colour of the letters. "The background" is the picture beyond the effect. **Option A** keeps CAN'T CONFIRM for every ticked area. **Option C**, tested here, is for a ticked area with a colour the user typed or confirmed:

- **PASS** when today's pooled measure passes **and** every ring from 3 px out to the search distance passes.
- **FAIL** when every one of those rings fails **and** there is no sign, from 1 px out, of an effect that adds contrast.
- **CAN'T CONFIRM** otherwise, with a reason: depends on the effect; effect too close to the text colour; or not enough picture to see.

### Method, with every constant fixed

`d` is the distance in pixels to the nearest letter pixel (diagonal steps count as one). `H` is the height of the tallest letter.

| Constant | Value | Why |
|---|---|---|
| First ring | `d` = 3 | Today's 2 px exclusion, unchanged |
| Last ring, `D` | `round(0.25 × H) + 3` | A quarter of a letter for the effect, 3 px for its outer blur |
| Failing share, each ring | at most 5% to pass | Today's `max_failing_pct` |
| Pixels needed in each ring | at least 30, and at least 20% of ring 3 | A sparse ring proves nothing |
| "Adds contrast" | brightness more than 40 outside the range from the fill to the median of ring `D` | Today's `OWN_BRIGHTNESS` |
| Sign of an effect, for FAIL | more than 5% of the pixels at `d` = 1 to 3 add contrast | Stricter than today's 20%, which missed a soft shadow at 18% |
| **Smallest `H`** | **24 or 48 px** | **The only choice.** The development set picks the smaller one that meets every rule |

- Rings may read outside the box, up to `D`, inside the image. They use their own window, so the finder's margin and answers do not change.
- Letters are the shapes the finder accepts. A fill-coloured pixel outside them counts as failing background.
- No PASS when the finder has no clean text, or for steep text, two lines, a patch that may hide letters, or a text share over the limit.
- PASS and FAIL are judged separately (parts P and F). One can ship without the other.

### Sets

A new script, `effect-cases.py`, draws one line of text per picture. Each set has 4 fonts, 3 letter heights (28, 48 and 96 px), 8 cases and 4
backgrounds: 384 pictures. Each is saved as PNG and JPEG and checked with three boxes (neat, grown, moved): 2,304 checks.

- **Cases:** dark outline on light text; light outline on dark text; soft shadow; glow; thin outline (1 or 2 px); thick outline (0.12 `H`); an effect that
  rescues weak text; an effect in the background's colour. Half of the pictures in each case where it is possible have weak contrast.
- **Backgrounds:** two generated (uneven water; drawn clouds) and two real, text-free crops of stock photos (named under "Photos" below).
- **Trap pictures**, spread over the cases: background in the fill's colour, a pale glow round pale text, and a one-sided shadow on a pale picture.
- **`effect-dev`** is JPEG quality 85. **`effect-held-out`** is quality 75 with other fonts, words, colours, directions, seeds and photos. It is drawn only after the method is
  committed.
- **Wide effects** (0.5 `H`): 48 extra pictures per set, reported only, because note 5 may treat them as background.
- **Real pictures, reported and judged by hand first:** the 4 outlined corpus images, and tests 3, 4 and 4b on Adam's machine (numbers only).

### Truth

The drawing script works it out from its own layers, before the tool runs, and it is committed before scoring. Shares are of pixels, over the first `D` px round the letters:

- **S1:** fill against the picture without the effect.
- **S2:** fill against the finished picture where the effect covers at least half.
- **S3:** fill against the finished picture, all pixels that are not letters.
- **S4:** the effect as drawn, where it covers at least half, against the picture without it.

"Should PASS": S1, S2 and S3 are each at most 5% failing. "Should FAIL": S1, S2 and S4 are each over 5% failing. Anything else should be CAN'T CONFIRM. A PASS on
a picture that is not "should PASS" is a **wrong PASS**, and the same goes for FAIL.

A picture with S1, S2 or S3 between 2% and 12% is too near the limit to judge. The script moves it to a separate group before the tool runs. That group is reported, with its wrong
verdicts counted, and never dropped in silence.

### Success rules, on the held-out set

1. **Zero wrong PASSes**, over every picture, box and format.
2. **Wrong FAILs:** none on text rescued by a solid outline, and at most 1% of all checks that should not FAIL.
3. **Useful:** at least 60% of "should PASS" checks get PASS (part P), and at least 60% of "should FAIL" checks get FAIL (part F).
4. **Nothing else changes:** every existing set, and the corpus (`cargo eval-detect --gradient --real`, 378 boxes), gives identical results, because only ticked areas change.
5. **Real pictures:** no wrong PASS or FAIL against the hand answers. Test 4b must be CAN'T CONFIRM.
6. **Estimated colours:** a ticked area with an unconfirmed estimate never gets a PASS or FAIL.

Part P needs rules 1, 3, 4, 5 and 6. Part F needs rules 2 to 6. Zero in rule 1 is not proof: with about 200 held-out pictures that
should not PASS, zero mistakes means a true rate of up to about 1.5% (3 divided by 200) is still possible.

### Order and stop conditions

1. Register this text. Draw `effect-dev` and commit its truth. Write the code and tests. Run the development set.
2. If all rules hold there, freeze and commit, draw `effect-held-out`, commit its truth, and score it **once**.
3. **At most two rounds.** Round 2 needs its own registered text and, if the held-out set was scored, a new held-out set.
4. Stop at once if a wrong PASS on the development set comes from the method itself, not a bug, and removing it needs a new constant. That uses up the round.
5. Stop if the pictures' truth proves wrong. Record it, keep the old result and register a correction.
6. No constant or rule changes after a result. If round 2 fails, the code is reverted, option A stays and there is no third round.
7. Heavy jobs run with `nice -n 19`. A step that takes over 20 minutes stops and is logged in [RUN-LOG.md](RUN-LOG.md).

### Photos

Four stock photos with no text on them. They stay outside the repo and are never copied into it or committed. They are named here only by these labels.

| Set | Photos |
|---|---|
| `effect-dev` | "bright building" and "dark busy night city" |
| `effect-held-out` | "bright snow" and "dark smooth purple city" |

### Limits on the runs and on the claim

- **The held-out set is drawn and scored once.**
- **Nothing is changed after a result:** no constant, rule, picture or truth value. A wrong truth is handled by stop condition 5.
- **Two rounds at most.**
- **What success would mean.** Zero wrong PASSes over about 200 pictures that should not pass means that a true rate of up to about 1.5% is still possible. The result is a tested standard, never a guarantee.

### Clarification (2026-12-24, before any picture was drawn)

Approved by Adam. It settles what the registered text left open. **No registered constant, count or rule changes.** Before this was written, the script was run without
saving pictures, to check that the photos hold enough places and that the counts are right. It works out the truth from the layers; no checker was run.

| Point | Settled as |
|---|---|
| Strong and weak on each background | Two dark backgrounds (the night city, and the generated water drawn dark) and two bright ones (the bright building, and pale clouds). Light text is strong on the dark ones and weak on the bright ones; dark text is the opposite. The rescue case is always weak |
| Brightness of the generated backgrounds | At least 98% of the water is under relative luminance 0.10. At least 98% of the clouds is over 0.25. **`effect-held-out` follows the same rule** |
| Place in a photo | A random place, from the recorded seed, among those where S1 is at most 2% (strong) or over 12% (weak). The generated backgrounds follow the same rule |
| Letter height | The drawn pixels of the tallest letter cover exactly 28, 48 or 96 rows. The word has no descenders |
| "The first `D` px round the letters" | Distances 1 to `D`. A pixel with any letter in it counts as letter |
| Outline width | Normal 0.08 `H` (2, 4 and 8 px). Thin is 1 or 2 px in turn. Thick is 0.12 `H` (3, 6 and 12 px) |
| Shadow and glow | Shadow: moved 0.06 `H` right and down, blur 0.04 `H`. Glow: grown 0.06 `H`, blur 0.06 `H`. Both have 80% strength. The script stops if an effect never covers half of a pixel |
| Effect type in two cases | Rescue: outline, shadow and glow in turn. Background's colour: outline and glow in turn, in the median colour round the text |
| Traps | 48 of the 384 pictures, 16 of each kind, in place of ordinary ones. "Background in the fill's colour" means that the fill is the median colour of the background round the text |
| "Pale" in the traps | A **pale picture** has a median relative luminance of at least **0.30** round the text (white text has at most 3:1 there). **Pale text** and a **pale glow** each have at least **0.50** |
| S4, "the effect as drawn" | The pixel as it appears in the picture before the letters are added, not the effect's pure colour. The other reading changes the answer of one picture, `shadow-heavy-28-building` |
| Near the limit | A share over 2% and under 12% |
| Wide effects | 48 pictures: one per font, height and background, with outline, shadow and glow in turn. Outline 0.5 `H`. Shadow moved 0.42 `H`, blur 0.04 `H`. Glow grown 0.25 `H`, blur 0.125 `H`. All reach 0.5 `H`, counting two blurs. Same boxes and formats: 288 checks on top of the 2,304 |
| Boxes | As in `shadow-cases.py`: neat is 4 px round the text, grown is a quarter of the text height, moved is neat moved down by 15% of the text height. The truth is the same for all three, and for PNG and JPEG |

**What the result covers.** The main groups avoid 2% to 12% by construction: S1 is never in that range. S2 and S3 fall where they fall, and a picture with either in the range goes to the
near-limit group. So the result covers pictures that are **not near the limit**. The near-limit group is reported as it falls, and no extra pictures are drawn for it.

**Choices for `effect-dev`** (the held-out set uses others). Seed 1224. The word is "Bread". Light text `#ffffff` and `#fff3c4`, dark text `#000000` and `#1a1030`. Dark effects `#000000`
and `#101828`, light effects `#ffffff` and `#fff8e0`, pale glows `#d8d8d8` and `#ecdcb0`. Pictures are 960 by 540 px. The fonts are installed on the machine, all under the SIL Open Font
License 1.1, and no font file is committed: Liberation Sans Bold, Fira Sans Regular, Noto Serif Regular and Noto Sans Black.

### The development set as drawn (2026-12-24, nothing scored)

`tools/detector-eval/effect-cases.py` drew it, and the truth is `tools/detector-eval/truth/effect-dev.csv`: one row per picture, box and format. The counts match the registered ones:
384 pictures and 2,304 checks, plus 48 wide pictures and 288 checks. Each case has 48 pictures, half of them weak (all of them in the rescue case), and there are 16 traps of each kind.

| Group (pictures) | Should PASS | Should FAIL | Should be CAN'T CONFIRM | All |
|---|---|---|---|---|
| Main | 160 | 34 | 180 | 374 |
| Near the limit | 0 | 0 | 10 | 10 |
| Wide, reported only | 24 | 0 | 24 | 48 |

The 34 that should FAIL are 24 with an effect in the background's colour, 8 pale glows on a pale picture, `shadow-heavy-28-building`, and `thin-outline-regular-96-night` (a trap whose 1 px outline
is itself too close to the fill).

**Check by arithmetic.** A separate script, sharing no code with the generator, worked out the values again for 27 pictures (3 per case and 3 wide) from the saved PNG and the source photos: the typical ratio
and failing share at 3 px and at the last ring, S3, and S1 on the photos. **No mismatch.** On 6 of them ring 3 is mostly pure outline, so its ratio follows from two colours alone (white on
black gives 21:1). The answers of all 432 pictures follow the registered rule. S2 and S4 were not worked out a second time. No picture was opened to look at it.

### Clarification of S4 (2026-12-24, before any scoring)

Adam's decision: S4 uses the other reading, **the effect's own pure colour** where it covers at least half, against the picture without it. This replaces the "S4" row of the clarification above.
No registered constant, count or rule changes, and nothing had been scored. The truth was drawn again with the same seed. Before the change, the script gave the committed file again, byte for byte.

- **One picture changed its answer:** `shadow-heavy-28-building`, from "should FAIL" to "should be CAN'T CONFIRM".
- The `s4` number itself changed on 237 of the 432 pictures, because it is measured in a new way. No other column changed.

| Group (pictures) | Should PASS | Should FAIL | Should be CAN'T CONFIRM | All |
|---|---|---|---|---|
| Main | 160 | **33** | **181** | 374 |
| Near the limit | 0 | 0 | 10 | 10 |
| Wide, reported only | 24 | 0 | 24 | 48 |

So the FAIL part rests on **33** pictures: 24 with an effect in the background's colour, 8 pale glows on a pale picture, and `thin-outline-regular-96-night`.

### How round 1 is built (2026-12-24, before the code and before any scoring)

This changes no constant, count or rule. It says how the registered text meets decisions that already hold, where [DECISIONS.md](DECISIONS.md) wins.

- **"Today's pooled measure"** is the result that the same area gets today without the tick. It passes only when that result is PASS, so the text-share limit, a patch that may hide
  letters, steep text and two lines block a PASS there already. A PASS also needs clean text from the finder: one colour, nothing dropped, not steep, no patch.
- **FAIL has the two registered conditions and no more,** except where a standing decision already stops every FAIL: steep text, two lines in one box, and no pixel in the text colour. The text-share limit and a patch
  block only a PASS, as they do today. So the pooled measure does not have to fail.
- **Every ring needs enough pixels,** for a PASS and for a FAIL. With one ring too sparse the answer is CAN'T CONFIRM, "not enough picture to see".
- **The rings count every pixel,** also those in the text colour outside the letters. The message of option A leaves some out; this check does not.
- **The median of ring `D`** is the middle value of each channel, as everywhere in the finder.
- **An estimated colour** gives CAN'T CONFIRM before anything is measured.
- **Reach.** It is a function of its own in `effect.rs` that only the tests and the evaluation tool call. `analyse_flat`, the page, WASM and the CLI do not use it.
- **Letters** are the shapes the finder accepts in its own window, so the part of a letter just outside the box is still a letter. `H` is the height of the whole shape. The rings read up to `D` outside the box.

### Round 1, development set: result (2026-12-24)

`cargo eval-detect --effect-check`, run once: 2,592 checks with a typed colour for each smallest `H`. Nothing was changed afterwards. Every answer is in `target/detector-eval/effect-check.csv`.
**This is the development set only.** The held-out set was not drawn, and the real pictures (rule 5) were not run, so the experiment has not held yet.

| Rule | Limit | Smallest `H` 24 | Smallest `H` 48 |
|---|---|---|---|
| 1. Wrong PASS, main group | 0 | **0** of 1,284 | **0** of 1,284 |
| 2. Wrong FAIL on text rescued by a solid outline | 0 | **0** of 624 | **0** of 624 |
| 2. Wrong FAIL, all that should not FAIL | 1% | **0** of 2,046 | **0** of 2,046 |
| 3. Part P: "should PASS" that got PASS | 60% | **87.2%** (837 of 960) | 33.3% (320 of 960), **missed** |
| 3. Part F: "should FAIL" that got FAIL | 60% | **89.9%** (178 of 198) | 37.4% (74 of 198), **missed** |
| 4. Existing sets and the corpus | identical | **identical** | **identical** |
| 5. Real pictures | none wrong | not run | not run |
| 6. Verdicts for an estimated colour | 0 | **0** of 2,592 | **0** of 2,592 |

**The smallest `H` is 24.** It meets every rule that was run, for part P and for part F. 48 misses rule 3 in both parts. Letters drawn 28 px high are out by definition, and most of those drawn 48 px high are out
too, because the finder's shapes leave out the faintest edge rows.

**Part F rests on 33 pictures** (198 checks), not 34: the decision on S4 moved one before scoring. 24 of the 33 have an effect in the background's own colour, which is the easiest kind, and 8 are pale glows. The
only other one, `thin-outline-regular-96-night`, never got its FAIL. So the 89.9% says little about other kinds of effect.

**Reported on their own, not judged:**

| Group, smallest `H` 24 | Checks | PASS | FAIL | Wrong |
|---|---|---|---|---|
| Near the limit, all should be CAN'T CONFIRM | 60 | 0 | 0 | 0 |
| Wide, should PASS | 144 | 121 (84.0%) | 0 | 0 |
| **Wide, should be CAN'T CONFIRM** | 144 | **52 (36.1%)** | 0 | **52 wrong PASSes** |

**The 52 are all solid outlines half a letter high** (9 of the 48 wide pictures; 18 checks with 48 px). Such an outline reaches past the last ring, so every ring sees only the outline. This is what the registered
text expects: an effect that wide counts as background, like a panel (decision 8 in `docs/OUTLINE-DESIGN.md`, which Adam wanted to confirm after seeing this group). By the pictures' own truth they are wrong, because
the text fails against the picture without its outline. No wide shadow or wide glow got a wrong PASS (0 of 90).

**Where verdicts are missing, with 24 px.** Of the 123 "should PASS" checks without one, 85 are "not sure" (52 of them the heavy font at 96 px, mostly in the neat and the moved box) and 38 read
as "depends on the effect". Of the 20 "should FAIL" checks without one, 12 show a sign of an effect that adds contrast (two pictures), 4 found no letters and 4 are "not sure".

**Rule 4** compares the code before and after, in full: 15 drawn sets and the corpus lines (91,624 checks, every verdict, reason and number), and the 378 corpus boxes of `cargo eval-detect --gradient --real`. `patch-dev` and
`patch-held-out` take about 40 minutes each, over the 20-minute limit, so only their fixed sample of 200 cases each was compared. No difference anywhere.

**Next, for Adam:** the real pictures (rule 5) need paths and hand answers; the wide group needs a look (decision 8). Then the method can be frozen with 24 px and the held-out set drawn. The check stays out of the page and WASM.

### The held-out set: method frozen and choices (2026-12-24, before any picture was drawn)

**The method is frozen** as it was scored on the development set, with the smallest `H` at 24 px. Since that score only tests were added to `effect.rs`. The development set was scored again with today's code,
and every answer is the same.

**No registered constant, count or rule changes.** The clarifications above (places, brightness of the water and the clouds, widths, traps, boxes, S4, near the limit) hold for this set too. The generator first ran
without saving pictures, to see that the photos hold enough places and that the counts are right. It works out the truth from the layers; the checker was not run. The development set still comes out byte for byte.

| Choice | `effect-held-out` |
|---|---|
| Photos | "Dark smooth purple city" and "bright snow", with the generated dark water and pale clouds |
| Words | "Little", "Milk", "Harvest" and "Animal": no descenders, three of them with a thin i or l. In each case and height, every font and every background has each word once |
| Fonts | Open Sans ExtraBold, Cantarell Regular, Liberation Serif Regular, Passion One Regular. All under the SIL Open Font License 1.1, and no font file is committed |
| Text | Light `#f4f9ff` and `#ffe27a`, dark `#0a1f3c` and `#3a0d0d` |
| Effects | Light `#f2f2f2` and `#e8f4ff`, dark `#141414` and `#2b0f2e`, pale glows `#cfdde6` and `#e6c8d2` |
| Shadow falls | Left and down, left and up, right and up, in turn (the development set: right and down) |
| Seed, JPEG quality | 5021, 75 |

The first font choices (Open Sans Bold, Adwaita Sans) and two words ("Island", "Harbour") were replaced before anything was drawn, because the script finds no font size at which their letters cover exactly 28, 48 or 96 rows.

**Scoring:** `cargo eval-detect --effect-check --held-out`, once, with 24 px only.

### The held-out set: result (2026-12-24)

Drawn and scored **once** with the frozen method and 24 px. The truth was committed before scoring. Nothing was changed afterwards. Every answer is in `target/detector-eval/effect-check-held-out.csv`.

**Part F (FAIL) does not hold: rule 2 is missed. Part P (PASS) holds in every rule.** Rule 5, the real pictures, was run on 2026-12-25, after the drawn set.

| Rule | Limit | Part | Result | |
|---|---|---|---|---|
| 1. Wrong PASS, main group | 0 | P | **0** of 1,260 (210 pictures) | holds |
| 2. Wrong FAIL on text rescued by a solid outline | 0 | F | **2** of 594 | **missed** |
| 2. Wrong FAIL, all that should not FAIL | 1% | F | 14 of 2,016 (0.69%) | holds |
| 3. "Should PASS" that got PASS | 60% | P | 77.0% (739 of 960) | holds |
| 3. "Should FAIL" that got FAIL | 60% | F | 77.9% (159 of 204) | holds |
| 4. Existing sets and the corpus | identical | both | identical (below) | holds |
| 5. Real pictures | none wrong | both | no PASS and no wrong verdict on 12 areas (below) | holds |
| 6. Verdicts for an estimated colour | 0 | both | 0 of 2,592 | holds |

**What zero means.** Zero wrong PASSes over about 200 pictures that should not pass (210 here) still allows a true rate of up to about 1.5%.

**The set as drawn:**

| Group (pictures) | Should PASS | Should FAIL | Should be CAN'T CONFIRM | All |
|---|---|---|---|---|
| Main | 160 | 34 | 176 | 370 |
| Near the limit | 0 | 0 | 14 | 14 |
| Wide, reported only | 24 | 0 | 24 | 48 |

**34 pictures should FAIL:** 24 with an effect in the background's colour, 7 pale glows on a pale picture, and 3 outlined pictures whose background has the fill's colour. The last 3 never got their FAIL (0 of 18 checks).

**Check by arithmetic.** A separate script, sharing no code with the generator, worked out 357 values again for 45 pictures (5 per case and 5 wide) from the saved PNG and the photos. No mismatch. The
answers of all 432 pictures follow the registered rule. For the generated backgrounds S1 was not worked out a second time.

**The 14 wrong FAILs** are on three pictures that should be CAN'T CONFIRM. After scoring, the same script checked the truth of these three as well: no mismatch.

| Picture | Wrong FAILs | S1 | S2 | S3 |
|---|---|---|---|---|
| `dark-outline-heavy-48-snow` ("Milk", solid 4 px outline) | 2 of 6 | 12.3% | 0% | 12.2% |
| `glow-serif-48-snow` ("Milk", dark glow) | 6 of 6 | 18.0% | 0.9% | 17.0% |
| `glow-heavy-28-water` ("Little", trap: pale glow, pale text) | 6 of 6 | 0% | 100% | 29.5% |

On the first, by the picture's own layers, ring 3 passes on every pixel, so a method that saw the letters as drawn could not say that every ring fails. The cause was not looked into.

**Reported on their own, not judged:**

| Group | Checks | PASS | FAIL | Wrong |
|---|---|---|---|---|
| Near the limit, all should be CAN'T CONFIRM | 84 | 0 | 0 | 0 |
| Wide, should PASS | 144 | 103 (71.5%) | 0 | 0 |
| **Wide, should be CAN'T CONFIRM** | 144 | **48 (33.3%)** | 0 | **48 wrong PASSes** |

The 48 are again all solid outlines half a letter high (9 pictures). No wide shadow or wide glow got a wrong PASS (0 of 90). This matches the development set and is decision 8 in `docs/OUTLINE-DESIGN.md`.

**Where verdicts are missing.** Of the 221 "should PASS" checks without one, 185 are "not sure", 26 "depends on the effect" and 10 "effect near the text colour". Half are the heavy font (110), and the grown box
does better (292 of 320) than the neat one (223 of 320). Of the 45 "should FAIL" checks without one, 18 "depend on the effect", 16 have letters that are too small, 8 found no letters and 3 have too little picture.

**Rule 4.** Today's code was compared with the code from before option C (3fdeeca): 14 drawn sets and the corpus lines (91,624 checks, every verdict, reason and number), and the 378 corpus boxes of
`cargo eval-detect --gradient --real`. No difference anywhere. `patch-dev` and `patch-held-out` were not run again: they take about 40 minutes each, and only tests changed in `crates/` since their sample was compared.

**Rule 5 waited for its settings.** When the held-out set was scored, the areas files of tests 3, 4 and 4b were older copies without a tick or a typed colour. Adam saved them again that evening. All three are now
ticked with the colours below; the colour of test 4b is still marked as an estimate and was run as typed, as Adam asked. Test 4b without its shadow (not ticked) was checked separately: its result is FAIL, and every
number is the same with the code from before option C, with the colour typed and estimated.

**Decided by Adam (2026-12-24), before any real picture is run:**

- **FAIL is not shipped.** It missed rule 2, and decision 5 allows PASS alone. Option C's PASS is the only part carried forward.
- **Settings for rule 5.** The boxes are those of the saved areas files. The tick and the colour are set in the run, and no file is changed.

| Picture | Ticked | Colour | Hand answer |
|---|---|---|---|
| Test 3, outlined | yes | `#f9f9f9` | PASS (without the outline 0.74% of the background near the letters fails) |
| Test 4, shadow | yes | `#ffd400` | PASS |
| Test 4b, shadow | yes | `#f7f7f7` | CAN'T CONFIRM |
| Test 4b, no shadow | no | as saved | none; the same result as `main` |

- **The 4 outlined corpus images** (9 lines) are run as ticked, with the truth colour typed. Adam's hand answers (2026-12-25, before any run):

| Lines | Hand answer |
|---|---|
| `photo-contrast-people-outline` 1, 2 and 3 | CAN'T CONFIRM |
| `flat-contrast-outline-1` 1 and 2 | Not PASS (FAIL or CAN'T CONFIRM; he leans to FAIL, because the outline and shadow help a little but not enough) |
| `photo-contrast-outline` 1 and 2 | Not PASS, for the same reason |
| `photo-contrast-small` 1 and 2 | FAIL (white on blue fails, the outline is thin and the text small) |

- **How the corpus lines are judged.** Any PASS is a wrong PASS and fails rule 5. A FAIL or CAN'T CONFIRM is not a miss, also where it differs from the hand answer, because FAIL is not shipped. Every FAIL is
  reported with its numbers and not judged. Tests 3, 4 and 4b are judged against their hand answers, and a PASS on test 4b is a wrong PASS.

**Rule 5: result (2026-12-25, run once). It holds: no PASS on any of the 12 areas.** The numbers are those of the same area without the tick, at 4.5:1.

| Area | Hand answer | Option C | Typical ratio | Failing |
|---|---|---|---|---|
| Test 3, outlined | PASS | CAN'T CONFIRM, not sure | 14.59 | 0.48% |
| Test 4, shadow | PASS | CAN'T CONFIRM, not sure | 9.47 | 0% |
| Test 4b, shadow | CAN'T CONFIRM | CAN'T CONFIRM, depends on the effect | 3.46 | 57.03% |
| `flat-contrast-outline-1` 1 | not PASS | FAIL | 1.75 | 100% |
| `flat-contrast-outline-1` 2 | not PASS | FAIL | 1.78 | 100% |
| `photo-contrast-outline` 1 | not PASS | FAIL | 1.72 | 81.69% |
| `photo-contrast-outline` 2 | not PASS | FAIL | 2.05 | 77.27% |
| `photo-contrast-small` 1 | FAIL | CAN'T CONFIRM, letters too small | 7.09 | 0% |
| `photo-contrast-small` 2 | FAIL | CAN'T CONFIRM, letters too small | 7.02 | 1.37% |
| `photo-contrast-people-outline` 1 | CAN'T CONFIRM | CAN'T CONFIRM, depends on the effect | 2.21 | 94.27% |
| `photo-contrast-people-outline` 2 | CAN'T CONFIRM | CAN'T CONFIRM, depends on the effect | 1.92 | 94.53% |
| `photo-contrast-people-outline` 3 | CAN'T CONFIRM | CAN'T CONFIRM, depends on the effect | 2.58 | 93.46% |

- **The 4 FAILs** are reported and not judged. They fit the hand answers.
- **PASS gave nothing on the real pictures.** Both areas with the hand answer PASS stay CAN'T CONFIRM. Every ring passes on them, but the text fills 44.2% (test 3) and 48.1% (test 4) of its box, over the 40% limit for a
  typed colour, so the same area is not a PASS without the tick either. So rule 5 shows that PASS did no harm here, not that it helps. Two pictures are too few to say how often it would.
- **`photo-contrast-small`** is kept from a PASS only by the 24 px limit: without the tick both lines are a PASS today, against the hand answer FAIL. That is the known gap for effects that the user does not tick.

**Stop.** Part F missed a rule, so nothing more is tried. Round 2, the last one, needs its own registered text and a new held-out set with two new text-free photos. The check stays out of the page and WASM.

## A typed gradient compared with the next word (pre-registered 2026-12-24)

Fix 3 of `docs/archive/SURE-VERDICT-DESIGN-2.md`, approved by Adam on 2026-12-23. Branch `sure-gradient-word`. Written and committed before any code or run. **Round 1 of at most 2;** a second round needs its own
registration and new held-out data.

**The fault.** With a typed gradient and a box round the first word of a line that fades into the background, 42 of the checks on `gradient-large-held-out` are wrong FAILs (5.8 to 25.1% found, 0% true).
Two causes were traced: background compared with the next word, outside the box, and letters of the word itself that did not get the colour expected at their place and were measured as background.

### Method

- **A. Compare only with text inside the box.** Each background pixel is compared with the gradient's colour at the nearest text pixel **inside the area**. Text outside the area only keeps its own blurred edge
  (the edge radius, 2 px) from being measured, as today.
- **B. Letters that were not matched.** Take the pixels that stand out, are not matched, and are not a blurred edge of matched text. Their shapes go through the finder's own letter tests. If the area fails with
  the shapes that pass measured as background, as today, and does not fail when they and their blurred edges are left out, the result is CAN'T CONFIRM, `text_not_separated`.
  They are never left out of the numbers: the numbers stay those with them.

| Constant | Value | From |
|---|---|---|
| Stands out | more than 48 levels from its surroundings | `STANDS_OUT` |
| Blurred edge of matched text | 2 px | `EDGE`, as for everything that stands out |
| A shape | 8-connected, at least 8 pixels | `MIN_SHAPE_PIXELS` |
| Letter tests | sharp edges, stroke depth, straight runs, colour edges inside | `letters_in`, on the difference from the expected gradient, as for the typed text itself |
| Blurred edge of an unmatched letter, left out in the second measurement | the edge radius, 2 px | `FlatConfig` |

Nothing is new or tuned. Settled here, because the design leaves it open: shapes are looked for in the finder's whole window, so a letter cut by the box is judged whole; the letter tests see the unmatched shapes alone; if
leaving them out leaves nothing to measure, the FAIL stays; an area ticked as outlined, steep text and every PASS are not touched by B.

### Rules, all required

"Typed gradient" means the checks with a gradient typed as drawn. "Lost" means that a verdict that is right with the code of `main` is no longer given. Every comparison is with `main` at c73fc18.

| Rule | Opened sets | `first-word-held-out` |
|---|---|---|
| 1. The 42 | None is a FAIL | At most 1% of the true PASSes is a FAIL |
| 2. Wrong PASS on typed gradients | 0 | 0 |
| 3. Right verdicts lost | At most 1% of the PASS and 3% of the FAIL | At most 2% and 5% |
| 4. Nothing outside the box | The same numbers for every box with the whole line inside it | |
| 5. Other areas | Typed and estimated single colours are identical | |
| 6. The registered rules of typed gradients | All still hold | |

- **Opened sets with a typed gradient:** `gradient-dev`, `gradient-held-out`, `steep-dev` and `gradient-large-held-out`, PNG and JPEG. Rule 3 is judged over them together and also reported for each set.
- **Rule 4** is judged on the `neat`, `tight` and `loose` boxes of the readable and low groups, which hold the whole line, so no text lies outside. Numbers means everything measured, without the verdict and its reason,
  because B changes only those. The trap group is reported.
- **Rule 5:** all drawn sets and the corpus (42 labelled boxes and 378 box sizes), every row identical. `patch-dev` and `patch-held-out` take about 40 minutes each, over the 20-minute limit, so they are checked on
  the fixed sample of 200 cases of `cargo eval-detect --gradient --patch`.
- **Rule 6** is rules 3 to 6 of "Typed gradients on large letters" above, on the photos, the design sets and `gradient-large-held-out`.
- **Order:** this text; the tests and the code; the opened sets once. Only if rules 1 to 6 hold there: the generator and the truth of `first-word-held-out` are committed, and it is scored once with each code.

**`first-word-held-out`.** Three words, "Blue sky day", on 1280 x 720, JPEG quality 78. Five fonts not used in any set (Adwaita Mono Bold, Bitstream Vera Serif Bold, Fira Sans Condensed SemiBold, DejaVu Serif Condensed Bold
Italic, Open Sans SemiBold), capitals of 72, 88 and 110 px, four directions, a flat and an uneven dark background, and two gradients: one that stays readable and one that fades into the background. One box round
each word, 8 px away from it. Its truth is worked out from the drawn layers as in `gradient-cases.py`. As many true FAILs as true PASSes: boxes of the readable gradient are dropped at random, from the
recorded seed, until the two are equal.

**Stop.** One run. Nothing is tuned after a result. If any rule fails, the code is reverted and the result written down. **One wrong PASS is enough to stop it,** because this is the only one of the three fixes that can create a PASS.

**Likeliest to fail:** rule 1, if an unmatched letter does not pass the letter tests, and rule 3 for FAILs, because faint letters near the end of a fading line look the same as letters in the wrong place.

### Round 1 (2026-12-24): rules 1, 4 and 6 missed, reverted

One run on the opened sets, nothing tuned. The code is on this branch in git history (422d3ae and d673306) and is reverted, so `crates/` is the same as on `main`. **`first-word-held-out` was not drawn**, so it is still unused.

| Rule | Limit | Result | |
|---|---|---|---|
| 1. The 42 | None is a FAIL | **11 are still FAIL.** 13 are now PASS, 18 CAN'T CONFIRM | **missed** |
| 2. Wrong PASS on typed gradients | 0 | 0 of 7,800 checks | holds |
| 3. Right PASS lost | 1% | 0 of 1,949 | holds |
| 3. Right FAIL lost | 3% | 10 of 1,909 (0.52%) | holds |
| 4. Same numbers with the whole line in the box | none differs | **15 of 3,000 differ** (and 4 of 900 traps, reported) | **missed** |
| 5. Typed and estimated single colours | identical | 0 of 83,824 differ; the 378 corpus boxes and the two patch samples are identical | holds |
| 6. The registered rules of typed gradients | hold | **Photos: 122 of 132 verdicts right, 132 on `main`.** The other rules hold | **missed** |

- **The 11 that stay** have exactly the same failing share as before (5.83 to 25.10%), so part A changes nothing there and part B did not fire. Six are the heavy font, three the
  bold serif and two the mono. Why their letters were not recognised was not measured.
- **The 10 lost photo verdicts** are all on gradP1-v (rule 3 of "Typed gradients on large letters"). They are true FAILs, about 21% failing at 4.5:1, that part B turned into CAN'T CONFIRM. So a real picture can hold shapes that
  stand out, look like letters and are not the text. The drawn sets show the same in 10 of 1,909 checks.
- **The 15 of rule 4** are all true FAILs that stay FAILs, on lines that fade into the uneven background. The failing share is the same to three decimals. The likely reason, not checked, is that the background itself has the
  gradient's last colour there, so pieces of it outside the box had counted as text. Then the design's own rule would not cover them, but the rule as registered here does, and it is missed.
- **What it did well:** of the 42, 31 are no longer wrong, 4 other right PASSes were gained, and no wrong PASS appeared.

**Then.** The 42 stay a known fault. A second and last round needs Adam's decision, its own registration, a cause for the 11 first,
and a way to keep the photo's FAILs.

## Classical boxes past the right and bottom edge (registered 2026-12-25)

**The bug.** Step 6 of `detect.rs` says a padded box is clamped to the image. `Rect::expand` does that at the left and top only, so a box can end past the right or bottom edge. The property test
`proposals_stay_inside_the_image_and_do_not_overlap` found it at random: 7 of 9,800,000 random pictures, so about one test run in 5,500. The 48x91 picture with seed 1811599787 fails every time.

**The fix.** Cut the padded box at the right and bottom edge. No threshold, no padding size and no model changes.

**Known before this was written.** A trial in a scratch copy, on the corpus images: 24 of 133 boxes went past the edge before and none after; each new box was the old one cut at the edge, and the count, colours, confidence and
warnings were the same. So rule 1 is expected to hold. No contrast result had been measured. Cutting cannot change whether two boxes overlap, because every tight box is inside the image. It can change the order by area, and so which of two is kept.

### Rules, all required

| Rule | Limit |
|---|---|
| 1. Corpus boxes | Every box equals the old box cut at the right and bottom edge. The count, colours, confidence and warnings are unchanged |
| 2a. `cargo eval-detect --gradient --real` | Identical before and after |
| 2b. The classical boxes themselves | No verdict gets worse. Every difference in verdict or ratio is reported, before and after |
| 3. Tests | The 48x91 picture, a box past the right edge and a box past the bottom edge, with hand-worked values, fail before the fix and pass after |
| Reported, no limit | Any picture where a different one of two overlapping boxes is kept: the corpus, and 9,800,000 random pictures from the test's own recipe |

- **Why 2b.** 2a measures the 42 labelled lines at several box sizes. It never uses a classical box, so it can only show that nothing else moved.
- **How 2b measures.** Each box as the page uses it: the old one slid back inside at its full size (`clampArea`), the new one as returned. The box's own colour is measured both as an estimate and as a typed colour, at 4.5:1.
- **Worse** means any change of verdict (PASS, FAIL, CAN'T CONFIRM), because most of these boxes have no hand-made truth to excuse one. A ratio that changes without changing the verdict is listed, not judged.

**Stop.** One run. If a rule fails, the fix is reverted and the result written down.

### Result (2026-12-25): no verdict changes, so the fix stays

- **Rule 1 holds, with one thing to know.** All 133 boxes, in the same order, equal the old box cut at the edge; 24 were cut. Colours, confidence and reasons are the same. The warnings have the same text and number, but on 7 images
  (`photo-contrast-1`, `-2`, `-5`, `-small`, `-outline`, `-people`, `-people-outline`) the list is in a different order, because boxes are handled by area and a cut box is smaller.
- **Rule 2a holds.** `cargo eval-detect --gradient --real` prints the same results: 319 High right, 5 High wrong, 54 not High.
- **Rule 2b holds.** 0 of 266 checks (133 boxes, estimated and typed) change verdict. 26 checks on 13 boxes change a number, all FAIL before and after; they are listed below.
- **Rule 3 holds.** The three tests failed before the fix with the hand-worked differences and pass after.
- **Which box is kept:** the same one on every corpus image and on all 9,800,000 random pictures. Of those, 7 had a box past the edge before and 0 after.
- **Also seen, not registered:** 6 pairs of boxes on 3 images (`photo-contrast-2`, `-people`, `-people-outline`) overlapped after the page slid the old box back. The new boxes do not overlap.

Typical ratio (the median) and failing share at 4.5:1, before and after. Boxes are x, y, width, height; the old one is as the page slid it.

| Image, colour | Old box | New box | Estimated: ratio | Failing % | Typed: ratio | Failing % |
|---|---|---|---|---|---|---|
| `cursive-overlap.jpg` `#6797c8` | 994, 0, 286, 84 | 998, 0, 282, 84 | 1.168 to 1.165 | 100.00 to 100.00 | 1.168 to 1.165 | 100.00 to 100.00 |
| `photo-contrast-2.jpg` `#403b37` | 1194, 0, 86, 40 | 1198, 0, 82, 40 | 3.345 to 1.348 | 100.00 to 100.00 | 3.345 to 1.348 | 100.00 to 100.00 |
| `photo-contrast-2.jpg` `#1d1b1c` | 0, 159, 1280, 561 | 0, 163, 1280, 557 | 2.195 to 2.427 | 68.74 to 67.09 | 3.914 to 3.759 | 51.42 to 51.84 |
| `photo-contrast-4.jpg` `#2d3537` | 2, 129, 1215, 591 | 2, 133, 1215, 587 | 1.478 to 1.477 | 88.43 to 88.64 | 1.478 to 1.477 | 88.43 to 88.64 |
| `photo-contrast-5.jpg` `#adb1bc` | 1062, 18, 218, 105 | 1079, 18, 201, 105 | 1.435 to 1.421 | 100.00 to 100.00 | 1.435 to 1.421 | 100.00 to 100.00 |
| `photo-contrast-5.jpg` `#36361a` | 0, 183, 1280, 537 | 0, 187, 1280, 533 | 1.543 to 1.534 | 76.10 to 77.05 | 4.178 to 4.111 | 54.18 to 54.96 |
| `photo-contrast-6.jpg` `#a2c2e9` | 972, 0, 308, 130 | 998, 0, 282, 130 | 1.286 to 1.280 | 100.00 to 100.00 | 1.286 to 1.280 | 100.00 to 100.00 |
| `photo-contrast-6.jpg` `#7486b4` | 0, 304, 1280, 416 | 0, 308, 1280, 412 | 3.650 to 3.625 | 68.23 to 70.33 | 2.919 to 2.923 | 97.02 to 96.97 |
| `photo-contrast-7.jpg` `#434055` | 1226, 555, 54, 47 | 1230, 555, 50, 47 | 1.327 to 1.554 | 90.44 to 74.35 | 1.411 to 1.554 | 92.75 to 74.35 |
| `photo-contrast-7.jpg` `#1c213e` | 0, 638, 243, 82 | 0, 642, 243, 78 | 1.227 to 1.226 | 99.28 to 99.31 | 1.227 to 1.226 | 99.28 to 99.31 |
| `photo-contrast-people.jpg` `#e8c0c0` | 99, 393, 1181, 327 | 103, 397, 1177, 323 | 2.235 to 2.135 | 76.92 to 76.92 | 2.235 to 2.235 | 76.92 to 76.94 |
| `photo-contrast-people-outline.jpg` `#e8c0c0` | 99, 393, 1181, 327 | 103, 397, 1177, 323 | 2.228 to 2.167 | 74.62 to 75.94 | 2.297 to 2.297 | 75.37 to 75.39 |
| `photo-text-cyan.jpg` `#5a7ba4` | 1136, 391, 144, 48 | 1140, 391, 140, 48 | 1.390 to 1.380 | 100.00 to 100.00 | 1.390 to 1.380 | 100.00 to 100.00 |

The largest change is the small box at the top right of `photo-contrast-2.jpg`: 3.345 to 1.348. All of its background fails before and after. The old box held 4 extra columns on its left, which the search had not asked for.

## Turned boxes from Find text (pre-registered 2026-12-25)

Registered before any picture, code or run. Approved by Adam on 2026-12-25. "Sections 2 to 4", "section 4" and "section 9" are those of [ROTATED-BOXES-DESIGN.md](archive/ROTATED-BOXES-DESIGN.md).

### Section 8 of the design, as written, with one change

The one change is Adam's: the turning threshold is not fixed at 5 degrees. It is chosen from {3, 5}, as the outline experiment chose its smallest letter height.

Nothing here has been run. When Adam approves it, this section is copied into `docs/DETECTOR-EVAL.md`, which is where experiments are registered, before any code is written.

**Method:** sections 2 to 4, with these constants: a turning threshold from the fixed set {3, 5} degrees, 5 degrees (merge and overlap), 24 map pixels, 3 to 1, 0.85, unclip 1.2, whole degrees. All existing thresholds stay. **The turning threshold is chosen on `slant-dev` only: the smaller of the two that meets every rule.**

#### Sets

| Set | Contents |
|---|---|
| Corpus | The 17 real and 6 synthetic images, unchanged. No line in them is known to be slanted |
| `variety` | The 300 drawn files of `text-variety-cases.py`. Already seen, so only a check: 220 files with level text, 80 turned, stacked or tilted |
| `slant-dev` | New, 192 pictures |
| `slant-held-out` | New, 192 pictures with other fonts, words, angles and colours. Drawn after the method is frozen and scored **once** |
| Adam's pictures | Only if he supplies them. Described by label and numbers, never copied or committed. He writes down each line's angle and verdict before the run |

Each new set, at 1280x720, saved as JPEG quality 85:

| Group | Pictures | Made of |
|---|---|---|
| One line | 144 | 3 fonts (bold sans, regular serif, script) x 2 capital heights (32 and 72 px) x 12 angles x strong or weak contrast |
| Two parallel lines | 24 | 2 fonts x 2 heights x 6 angles, pitch 1.3 times the font size |
| Two lines at different angles | 12 | One level and one slanted, with no letters or tight boxes touching |
| Reported only | 12 | 4 arches, 4 of short words only, 4 lines close to an edge |

- **Angles, `slant-dev`:** 0, 3, -3, 7, -7, 15, -15, 30, -30, 45, -60, 90. **Held-out:** 0, 4, -4, 8, -8, 20, -20, 35, -35, 50, -70, -90. The two-line groups use the six angles from 7 to 30 degrees (held-out: 8 to 35), both directions.
- **Backgrounds:** two generated ones, a dark water and a pale cloud, shared evenly over fonts, heights, angles and contrast.
- **Contrast:** strong means every background pixel within one capital height of the text is at least 6:1; weak means every one is at most 3.5:1. So at 4.5:1 the true verdict is PASS or FAIL whichever box is used. Pictures near the limit are not covered.
- **Truth** comes from the drawing script: the angle, the letter pixels (at least half covered) and the verdict. It is committed before anything is scored. Fonts must have a free licence and are not committed.

#### Success rules, all required

A box *belongs to* a line when it holds at least half of the line's letter pixels. A line is *found* when a box belongs to it. "Slanted" means a true angle of 7 to 70 degrees either way.

| Rule | Limit |
|---|---|
| 1. Corpus | The `detector_boxes` JSON is identical, byte for byte, on all 23 images, and so is every colour and verdict |
| 2. Drawn level and vertical text | Boxes identical for all 220 level `variety` files, and for the one-line pictures at 0, 90 and -90 degrees |
| 3a. Angle, slanted lines that got a turned box | Within **2 degrees** on at least 95%, and never more than 5 off |
| 3b. Slanted lines that are found | At least 90% get a turned box. Lines that do not fit (section 4) are left out and counted |
| 3c. True slant of 3 or 4 degrees | Either today's box, or an angle within 2 degrees |
| 4. The box covers the line | At least 98% of the letter pixels in at least 95% of turned boxes, and never under 90% |
| 5. Lines found | No line that today's code finds is lost, no box belongs to two lines that today's code keeps apart, and the page's overlap rule skips no more lines than today |
| 6. Wrong verdicts | **0 new wrong PASS and 0 new wrong FAIL** against today's box on the same line, with the true colour typed and with the estimated colour |
| 7. Right verdicts | No fewer right PASSes, and no fewer right FAILs, than today, typed and estimated apart |

Rules 3 to 7 are judged on `slant-dev` and `slant-held-out` separately, leaving out the "reported only" group. Fonts, heights and angles are also reported one by one.

If Adam supplies pictures: the angle is within 3 degrees of his, and no verdict becomes wrong by his answers.

**Reported, no limit:** lines the model misses, by angle; turned boxes that do not fit; box area against today's; Low, None and wrong High colours; arches; short words; time per image.

**Not needed:** the sets measured on hand-placed boxes (gradient, sky, patch, outline). They never call `boxes_from_map`, and the measuring code does not change.

#### Order

1. Register the text. Draw `slant-dev` and commit its truth.
2. **Look before building.** Run today's code on `slant-dev` and record what the model gives: lines missed by angle, shapes per line, and letter coverage on the level pictures.
3. Write the tests, with rectangles worked out by hand (such as a bar with a 3-4-5 slope), then the code.
4. Rules 1 and 2 first, then `variety`, then `slant-dev`.
5. If every rule holds: freeze and commit, draw `slant-held-out`, commit its truth, score it once.
6. Then Adam's pictures, and the browser test.

#### Stop conditions

- **The model misses more than a quarter of the slanted lines in step 2.** Turned boxes would not solve the problem. Stop and report.
- **Today's boxes miss rule 4's coverage on the level pictures.** The cause is then not the turning. Stop and ask Adam.
- **Rule 1 or 2 fails and it is not a plain bug.** The round is over.
- **A new wrong PASS** that needs a new constant to remove. The round is over.
- **A drawn truth proves wrong.** Record it, keep the old result and register a correction.
- No constant, rule, picture or truth changes after a result.
- **At most two rounds.** Round 2 needs its own registered text, and a new held-out set if the first was scored. If round 2 fails, the code is reverted, upright boxes stay, and there is no round 3.
- One long run at a time, under `nice -n 19`.

### Readings fixed before drawing

Section 8 leaves these open. They add no rule and change none.

- **Angle:** clockwise on screen, as in the Angle field. 90 reads downwards.
- **Letter pixels:** at least half covered by the letters. A box holds a pixel when the pixel's centre is inside it, after the page's rounding of `x`, `y`, `width` and `height` to whole pixels.
- **Judged pictures:** the 180 that are not in the "reported only" group. They hold 156 slanted lines: 96 alone, 48 in parallel pairs, 12 beside a level line.
- **Missed, in step 2:** a slanted line that no box from today's code belongs to. More than 39 of the 156 is more than a quarter. Because one tall box can hold two lines, the share of each line's letter pixels that lies under the model's own shapes is reported next to it.
- **Shapes per line:** the shapes that pass today's score and size tests, each counted for the line with the most letter pixels under it.
- **Level pictures, in step 2:** the 12 one-line pictures at 0 degrees. With 12 boxes, "at least 95%" means all 12. A line with no box is reported as missed, not as badly covered. The 12 pictures at 90 degrees, and the level lines beside a slanted one, are reported apart.
- **Contrast:** the 6:1 and 3.5:1 limits are checked over the **whole** picture, not only within one capital height, so the verdict holds for any box.
- **Positions:** one-line pictures sit at a random place (fixed seed) where the unturned box, with room for its growth, fits in the image. Only the 4 edge pictures break this.
- **Today's code** means the app's own WASM and model in Chromium, with the page's canvas resize (`node/thin_text.mjs`).

### `slant-dev` as drawn (2026-12-25, before any scoring)

`python3 tools/detector-eval/slant-cases.py dev target/detector-eval/slant-dev tools/detector-eval/truth/slant-dev.csv` (fixed seed) draws the pictures. They are not committed. The truth file is, one row per line, with a fingerprint of each picture.

| Group | Pictures | Lines | Fonts | 32 px, 72 px | Strong, weak | Water, cloud |
|---|---|---|---|---|---|---|
| One line | 144 | 144 | 48 each | 72, 72 | 72, 72 | 72, 72 |
| Two parallel lines | 24 | 48 | Bold 12, serif 12 | 12, 12 | 12, 12 | 12, 12 |
| Two lines at different angles | 12 | 24 | 4 each | 6, 6 | 6, 6 | 6, 6 |
| Reported only | 12 | 12 | Bold 6, serif 6 | 4, 8 | 6, 6 | 6, 6 |

- **Judged lines at each angle:** 24 at 0 degrees; 12 each at 3, -3, 45, -60 and 90; 22 each at 7, -7, 15, -15, 30 and -30.
- **Fonts,** all SIL Open Font License 1.1, none committed: Liberation Sans Bold, Noto Serif Regular, Pacifico Regular (script).
- **Contrast over the whole picture:** strong is 8.4:1 to 13.4:1, weak is 2.1:1 to 3.4:1. The first try stopped before any truth was written, because the weak colour on the water reached 3.67:1. It was made darker.
- **Reported only:** two shallow arches (60 degrees of a circle) and two half arches; "I am", "to go", "a" and "on"; and four 72 px lines 10 px from the left or right edge, whose unturned box does not fit.
- **Checked by arithmetic** with `slant-check.py`, which reads only the saved JPEG and the clean background. On all 192 pictures the letter pixels are within 0.8% of the truth. All 196 angles it can read are within 0.25 degrees.

### Step 2, look before building: result (2026-12-25)

Today's code on `slant-dev`, with no turning code written. **Neither stop condition is met.**

| Stop condition | Limit | Result |
|---|---|---|
| Slanted lines missed | More than 39 of 156 | **0 of 156** |
| Letter coverage on the 12 level pictures | Under 98% on any | **100% on all 12** |

| Angle | Judged lines | Missed | Shapes per line | Lowest coverage | Box area against the line's own box (one-line pictures, median) |
|---|---|---|---|---|---|
| 0 | 24 | 0 | 1 | 98.21% | 1.35 |
| 3 and -3 | 24 | 0 | 1 | 100% | 1.87 at 3 |
| 7 and -7 | 44 | 0 | 1 | 97.18% | 2.70 at 7 |
| 15 and -15 | 44 | 0 | 1, and 2 on one line | 100% | 4.30 at 15 |
| 30 and -30 | 44 | 0 | 1 | 100% | 6.64 at 30 |
| 45 | 12 | 0 | 1 | 100% | 7.17 |
| -60 | 12 | 0 | 1 | 100% | 6.55 |
| 90 | 12 | 0 | 1 | 100% | 1.38 |

- **The model keeps the slant and the lines apart.** Of the 216 judged lines, 215 are one shape. The other, a 32 px weak line at 15 degrees, is two. All 12 "reported only" lines are found, one shape each.
- **Today's boxes do not.** In all 16 parallel pictures at 15 and 30 degrees, the two lines are separate shapes but come out as one box. Both lines count as found, because that box holds both. At 7 degrees each line has its own box, but
  three lines at 72 px fall just under 98% (97.90, 97.23 and 97.18%), the only ones that do.
- **Shapes are smaller than the letters,** as expected from this kind of model. At the middle line they hold 65% of the letter pixels, and on 6 lines just under half (lowest 46.8%). This is not a miss: measured along the line, every shape reaches over at least 87% of its length (middle 93%) and about 64% of its height. That
  length and height check was added after the run and is not registered. It covers every line except the arches and the short words.
- **No box is empty of letters.**
- **What this does not show.** These are clean pictures with two smooth backgrounds and nothing else in them. No misses here does not mean no misses on real thumbnails; Adam's own pictures are still needed for that.
- **How it was run:** the app's WASM built from `main` at da58024, `node/thin_text.mjs` in four parts, then `slant-look.py`. On the 155 pictures with one shape and one box, the script's own copy of the box step matches the app's box exactly. No step came near 20 minutes.

### Step 3, readings fixed before the code was run (2026-12-25)

Points that sections 2 to 4 leave open. They add no constant or rule and change none.

- **Slant** is tested on the fitted angle, before rounding. The reason given for the 24 px test (4.8 degrees is "still under 5") is only true that way. Every later step uses the whole degrees.
- **Lengths** are in image pixels, except the 24 map pixels, which are measured along the long side in the map.
- **A shape that fails only the 0.85 test** counts as level, not undecided, so it does not join a turned line.
- **A joined line** is measured as today: each shape is measured at the line's angle and grown by its own size, and the box goes round them all. With an angle of 0 this is today's rule. A short word that joins does not change the line's angle.
- **One pass, first match**, in the order the shapes are found, as in today's `merge_lines`. The longer of two lines gives the frame, and the first one on a tie.
- **Rounding** is the page's: `x`, `y`, `width` and `height` each to the nearest whole pixel. The fit limit is checked after it. In the overlap step a side is rounded down, so each cut is at least one pixel and the passes come to an end.
- **A cut that would push a box out of the image** (its middle moves) is not made. The pair is left alone, like a cut that makes a box too small.
- **Verdicts** (rules 6 and 7) are taken for each box alone, at 4.5:1. Pairs that the page would skip are counted under rule 5 only. A line's box is the one that holds the most of its letter pixels.
- **How it is run:** the maps come from the app's WASM and model in Chromium, as in step 2. The evaluation tool then runs the core's box step on them with the threshold off, at 3 and at 5, and checks that "off" gives the app's own boxes. Colours and verdicts use the core and the evaluation tool's picture reader for all three.

### Round 1 on `slant-dev`: result (2026-12-25)

**Round 1 fails at both thresholds, so neither is chosen.** Rules 3a and 3c are missed at 3 and at 5 degrees, and rule 1 also at 3. Nothing was changed after a result, `slant-held-out` is not drawn, and Adam's pictures were not used. The code stays off by default, so the app is as before.

| Rule | Threshold 3 | Threshold 5 |
|---|---|---|
| 1. Corpus identical (23 images, 51 boxes) | **Missed:** 4 images change | Holds |
| 2. Level and vertical (220 files, and 24 pictures at 0 and 90) | Holds, all identical | Holds, all identical |
| 3a. Within 2 degrees on at least 95%, never more than 5 off | **Missed:** 146 of 155 (94.2%), most 5 | **Missed:** 146 of 155 (94.2%), most 5 |
| 3b. At least 90% turned | Holds: 155 of 156 | Holds: 155 of 156 |
| 3c. True slant of 3 (24 lines) | **Missed:** 1 of the 8 turned is 5 off | **Missed:** the only one turned is 5 off |
| 4. Letters covered | Holds: 163 of 163 at 98% or more, lowest 99.79% | Holds: 156 of 156, lowest 99.79% |
| 5. Lines lost; boxes on two lines; skipped by the page | Holds: 0; 0 (today 16 pictures); 0 (today 1) | Holds: the same |
| 6. New wrong PASS, new wrong FAIL | Holds: 0 and 0, typed and estimated | Holds: the same |
| 7. Right PASS, right FAIL | Holds: 108 and 108, as today, typed and estimated | Holds: the same |

- **One cause: the script font.** All 9 angles that are more than 2 degrees off, and the line of rule 3c, are Pacifico, in the words "Garden show" and "Harbour day". Script is 26 of 35 within 2 degrees; bold and serif are 120 of 120. The likely reason is
  that these words have tall letters or tails at only one end, so the smallest rectangle leans. The model is not at fault: a rectangle round the drawn letters themselves leans the same way, by 5.2 to 5.4 degrees where the core gives 3 to 5 (the 9 of these 10 lines that are one shape).
- **Not a bug.** On the 86 one-line pictures with one shape, a separate brute-force fit in steps of 0.1 degree agrees with the core to within its rounding (0.5 degrees).
- **Rule 1 at 3 degrees:** `photo-contrast-7.jpg`, `photo-contrast-people.jpg`, `photo-contrast-people-outline.jpg` and `photo-text-cyan.jpg` get a box turned by 3 to 5 degrees, from level or from vertical. That is the method as registered, so it is not a plain bug either. It ends the choice of 3; 5 was still scored, because both had to be reported.
- **Rules 6 and 7 show no gain, and could not.** Today's boxes already give the right verdict on every line, because the contrast limits hold over the whole picture. This set can show harm, not that turned boxes stop a hidden failure.

**Reported, no limit** (threshold 5; at 3 only the lines at 3 degrees differ)

| Item | Result |
|---|---|
| Lines the model misses, by angle | None, at any angle |
| Turned boxes that do not fit | None of the judged lines. All 4 edge lines, which keep today's upright box |
| Box area against today's (median) | 0.58 at 7 degrees, 0.27 at 15, 0.20 at 30, 0.19 at 45, 0.22 at 60 |
| Colours | 216 of 216 judged lines right with High confidence, before and after |
| Arches | The two shallow ones stay upright. The two half arches are turned by -21 and -22 degrees and hold every letter |
| Short words | "I am" at 15 degrees is turned by 19. "to go", "a" and "on" stay upright |
| `variety`, tilted files | 44 of 44 turned, within 1 degree. Vertical and stacked files are unchanged |
| Two lines at different angles | The 12 slanted lines are turned; the 12 level ones keep an upright box |
| Box step, per picture | 1.9 ms before and after (middle), with 16 pictures at a time |

- **By angle, more than 2 degrees off:** 1 of 21 at 7, 0 of 22 at -7, 2 of 22 at 15, 1 of 22 at -15, 1 of 22 at 30, 1 of 22 at -30, 2 of 12 at 45, 1 of 12 at -60. By height: 4 of 77 at 32 px, 5 of 78 at 72 px. The one slanted line that is not turned is script at 7 degrees.
- **How it was run:** step 2's maps had been deleted, so the model ran again with the same WASM. All 192 pictures gave the same boxes as in step 2, and the core with the threshold off gives the app's own boxes on all 515 pictures. No step came near 20 minutes.
- **Next:** a second and last round needs its own registered text. Whether to write one is Adam's decision.

## Turned boxes from Find text, round 2 (pre-registered 2026-12-25)

The second and last round. Registered before any run of it. The round 1 result above stays as it is: a fail.

**Rule 3a was badly specified for script fonts.** It asked for an angle within 2 degrees of the drawn baseline on 95% of the lines. In a script font the letters lean on their own: tall first letters and long tails rise and drop unevenly along the line. A rectangle round them leans too, even when it is fitted perfectly. So the rule
asked the method for something that its rectangle cannot show. Rule 3c has the same fault, because it uses the same angle.

**Method: unchanged.** The core code is the code of round 1 (cdc839b), with every constant and reading as registered. The turning threshold is **5 degrees**. 3 is not run.

### How a line's true angle is read

- **Bold and serif:** the drawn angle, as in round 1.
- **Script:** a range, from the drawn angle to the angle of the letters. The second is the direction of the long side of the smallest rectangle round the line's own letter pixels, taken from the committed letter map, to 0.1 degree. Any angle in the range is right. Outside it, an angle is off by the distance to the nearer end.
- **Why:** a line of script has two true directions, the one it is written along and the one its letters fill. A person who turns a box by hand can go by either, and both hold the text. The model marks the middle of the letters more than their tall ends, so a box from it is expected to lie between the two. Both ends come from the drawing alone, never from the detector.
- **Which lines count** still goes by the drawn angle: slanted is 7 to 70 degrees either way.

### Rules, all required, on each set apart

| Rule | Limit |
|---|---|
| 1, 2, 4, 5, 6, 7 | Exactly as registered for round 1 |
| 3a. Bold | Within **2 degrees** on at least **95%** of its slanted lines that got a turned box, and never more than **5** off |
| 3a. Serif | The same: 2 degrees, 95%, 5 |
| 3a. Script | The same three numbers, measured from the range |
| 3b. Slanted lines that are found | At least **90%** get a turned box, all fonts together, as in round 1 |
| 3c. True slant of 3 or 4 degrees | Today's box, or an angle within **2 degrees**: of the drawn angle for bold and serif, of the range for script. **0** lines may miss |

Each font has to pass 3a by itself, which is stricter for bold and serif than one share for all.

**Reported, no limit:** the list of round 1; for script also the distance from the drawn angle alone, from the letters' angle alone, and how wide the range is.

### What is already known, and what a pass means

- **`slant-dev` is not blind.** The method is unchanged and its angles are known from round 1. From those numbers a pass is expected. The numbers also show that script would miss 95% on `slant-dev` if the letters' angle were its only true angle. So **`slant-dev` is no evidence for the new reading**. It only checks that nothing else fails.
- **`slant-held-out` is the test.** Nothing of it has been drawn. It has other fonts, words, angles and colours, and it is scored once.
- **A known risk:** rule 2 is unchanged and wants today's box for level script too. If the letters of a level line lean by 5 degrees or more, that line is turned and rule 2 fails.

### `slant-held-out`, settings fixed now

`slant-cases.py held-out`, with the same groups, sizes and counts as `slant-dev`.

- **Fonts,** all SIL Open Font License 1.1, none committed: Fira Sans Bold, Liberation Serif Regular, Dancing Script Regular (script).
- **Words:** "Spring fair", "Coffee shop", "Winter break", "Family trip"; short: "we go", "by me", "e", "or".
- **Angles:** as registered in round 1; short words at 20, -20, 35 and -35, edge lines at 35, -35, 50 and -70.
- **Colours,** strong and weak: `#ffe9a8` and `#7f7a6e` on the water, `#3a0f2a` and `#937a82` on the cloud. The contrast limits were checked on the empty backgrounds.

### Order and stop conditions

1. Rule 1 on the corpus, then rule 2 on `variety`, then `slant-dev`, once.
2. Only if every rule holds: draw `slant-held-out`, check it with `slant-check.py`, commit its truth, then run the model and score it once.
3. **Any rule fails, on either set: stop.** The turning code comes out of the pull request, upright boxes stay, and there is no round 3. Nothing is tuned.
4. A drawn truth proves wrong **before** scoring: draw again and say so. After scoring: record it, keep the result and stop.
5. A plain bug in the scoring script may be fixed, and is recorded with both results. A change to the core code ends the round.
6. If every rule holds on both sets, the code stays in, **off by default**. Turning it on is a separate decision, after Adam's own pictures and the browser test.

### Round 2: result (2026-12-25)

**Round 2 fails on `slant-held-out`, so turned boxes are not adopted and there is no round 3.** Every rule held on `slant-dev`, as expected. On the held-out set, scored once, serif and script miss 3a and one script line misses 3c. The turning code is taken out, and the app keeps its upright boxes.

| Rule (5 degrees) | `slant-dev` | `slant-held-out` |
|---|---|---|
| 1. Corpus identical | Holds: 23 images, 51 boxes | (one check for both sets) |
| 2. Level and vertical text identical | Holds: 220 files, 24 pictures | Holds: 24 pictures |
| 3a. Bold, 2 degrees on 95%, at most 5 off | Holds: 60 of 60 | Holds: 60 of 60 |
| 3a. Serif, the same | Holds: 60 of 60 | **Missed:** 55 of 60 (91.7%), most 3 |
| 3a. Script, the same, from the range | Holds: 35 of 35 | **Missed:** 29 of 36 (80.6%), most 5 |
| 3b. At least 90% turned | Holds: 155 of 156 | Holds: 156 of 156 |
| 3c. True slant of 3 or 4, none wrong | Holds: 1 of 24 turned | **Missed:** 1 of the 4 turned is over 2 degrees off |
| 4. Letters covered | Holds: 156 of 156, lowest 99.79% | Holds: 160 of 160, lowest 100% |
| 5. Lines lost; boxes on two lines; skipped | Holds: 0; 0 (today 16); 0 (today 1) | Holds: 0; 0 (today 16); 1 (today 1) |
| 6. New wrong PASS, new wrong FAIL | Holds: 0 and 0, typed and estimated | Holds: 0 and 0, typed and estimated |
| 7. Right PASS, right FAIL, typed | Holds: 108 and 108, as today | Holds: 107 (today 105) and 108 (as today) |
| 7. The same, estimated | Holds: 108 and 108, as today | Holds: 107 and 108, as today |

- **The new reading for script did not help, and its reason was incomplete.** In all 7 script lines that miss 3a, the letters' own rectangle is within 0.2 degrees of the drawn angle, so the range is almost no wider than one angle. What leans is the **model's shape**: it leans by 3 to 5 degrees more than the letters do.
  It is seen in serif too, and round 1's "the model is not at fault" holds only for its own words and fonts.
- **Which words:** 9 of the 13 misses are "Family trip", 3 are "Coffee shop" and 1 is "Spring fair". The first two have their tails mostly towards one end. That fits the misses but was not tested.
- **Not a bug.** On the 91 one-line pictures with one shape, a separate brute-force fit agrees with the core to within its rounding (0.5 degrees).
- **What worked:** the boxes held every letter, joined no lines and gave no new wrong verdict. In one parallel pair, both lines went from CAN'T CONFIRM to a right PASS. These do not change the outcome: the angle rule was registered and failed.

**Reported, no limit** (`slant-held-out`)

| Item | Result |
|---|---|
| Script against the drawn angle alone; the letters' angle alone | 28 and 26 of 36 within 2 degrees; most 5 off for both |
| Width of the script range | Middle 0.1 degree, most 6.5 |
| Lines the model misses | None, at any angle |
| Turned boxes that do not fit | Only the 4 edge lines |
| Box area against today's (median) | 0.58 at 8 degrees, 0.28 at 20, 0.23 at 35, 0.27 at 50, 0.37 at 70 |
| Colours, High | Right 184 to 182, wrong 31 to 33, all on 32 px text or script. Two lines turned from right to wrong |
| Wrong verdicts today, unchanged | 1 wrong FAIL with a typed colour (32 px serif at -90) |
| Arches; short words | Half arches turned by -21 and -22; "we go" by 21 (true 20), "by me" by -20 (true -20), the other two upright |
| Box step, per picture | 1.9 ms today, 1.8 ms with turning (middle) |

- **How it was run:** the core code did not change after round 1. The truth was committed (a31d6ea) before the model ran. `slant-check.py` found the letter pixels within 2.9% and 195 of 196 angles within 1 degree. The other, 32 px script at -90, was drawn again at -90 and matches to 4 pixels, so the check was wrong there and not the truth. No step was stopped.
- **The code** of both rounds, with the scoring script and the evaluation flag, is last in commit a31d6ea. The drawing script and both truth files stay.
