# Thin text sweep

Run on 2026-12-18, branch `thin-sweep` from `origin/main` (a270558). Measurement only: no change to `contrasty-core`,
the 5% rule or any threshold, and no fixes. One black (`#000000`) word on one clean photo of 1080 x 1920 px, in Lato
Hairline at five sizes and in Montserrat Thin at 250 px. The images are local; only numbers about them are recorded.

## Answer

**The right verdict is PASS for every size, at 4.5:1 and at 3:1.** Cells give model box / hand-style box where the two differ.

| Stroke | Size | Measuring, true colour typed, 4.5:1 | Measuring, true colour typed, 3:1 | Estimator | Verdict with the page's own estimate, 4.5:1 and 3:1 | Detection |
|---|---|---|---|---|---|---|
| 3.00 px | 250 | Numbers right, CAN'T CONFIRM | Numbers right, CAN'T CONFIRM | **None** | No colour, not measured | Found |
| 2.40 px | 200 | Numbers right, CAN'T CONFIRM | Numbers right, CAN'T CONFIRM | **None** | No colour, not measured | Found |
| 1.80 px | 150 | PASS, right | PASS, right | High, right | PASS, PASS: right | Found |
| 1.20 px | 100 | **Wrong FAIL** (13.68% / 11.79%, truth 0%) | PASS, right | High, right | CAN'T CONFIRM, PASS | Found |
| 0.72 px | 60 | **Wrong FAIL** (5.11% / 7.79%, truth 0%) | PASS, but 2.98% / 4.54% failing, truth 0% | **High, wrong** (`#384454`) | **Wrong FAIL, wrong FAIL** | Found |
| 5.00 px | Montserrat 250 | PASS, right | PASS, right | High, right | PASS, PASS: right | Found |

Where each one starts to fail:

- **Measuring:** right down to 1.80 px. At 1.20 px it gives a wrong FAIL at 4.5:1, and at 0.72 px again. At 3:1 the typed colour never gives a
  wrong verdict. At 3.00 and 2.40 px the numbers are right, but the app will not confirm them (`letters_may_be_hidden`).
- **Estimator:** it does not fail in order of stroke width. It gives no colour at 3.00 and 2.40 px, the right one at 1.80
  and 1.20 px, and **a wrong High answer at 0.72 px**. Why the two thicker strokes get none was not looked into.
- **Detection:** it never fails here. The sky is even, and `docs/THIN-TEXT-DIAGNOSIS.md` found misses only on uneven backgrounds.
- **The hand-style box** changes no verdict, no colour and no reason. It only moves the failing share.

## How to run it

    cargo eval-detect --thin-sweep <folder>                       # boxes, truth, app; target/detector-eval/thin-sweep.json
    cargo web                                                     # builds web/pkg; stop it again
    python3 tools/detector-eval/thin-sweep.py --jobs <folder>
    J=target/detector-eval/thin-sweep
    node tools/detector-eval/node/thin_text.mjs $J/job.json $J/shipped     # 5 s, Chromium
    python3 tools/detector-eval/thin-sweep.py                     # strokes, fill, map, estimates

Truth, letters, edges and the app's numbers are as in `docs/THIN-TRUTH-CHECK.md`; stroke width and fill are as in
`docs/THIN-TEXT-DIAGNOSIS.md`. Boxes:

- **Model:** the box in the areas file. Find text found the word at every size, so the tight box for a missed word was never needed.
- **Hand-style:** the box round the text-coloured pixels, grown by 12% of its height on every side. *Text-coloured* means a coverage
  of 0.5 or more, because at 60 px only 7 pixels are within 24 of black and their box misses most of the word.

## 1. Line-up and noise

| Size | Difference outside the text | Largest there | True background in the box: mean / largest difference (model box) | Largest false coverage there | Truth reliable |
|---|---|---|---|---|---|
| 250 | 0.000 | 0 | 0.013 / 3 | 0.014 | Yes |
| 200 | 0.000 | 0 | 0.018 / 4 | 0.014 | Yes |
| 150 | 0.000 | 0 | 0.021 / 3 | 0.014 | Yes |
| 100 | 0.000 | 0 | 0.028 / 4 | 0.015 | Yes |
| 60 | 0.000 | 0 | 0.070 / 3 | 0.015 | Yes |
| Montserrat 250 | 0.000 | 0 | 0.012 / 4 | 0.014 | Yes |

- All six line up exactly, and no pixel that clearly changed is lighter than the clean photo, so the text is dark as stated.
- Noise (0.015 at most) is far under the 0.1 limit for a letter. Taking the ratios from the lettered JPEG instead of
  the clean photo gives the same true numbers.
- **The verdicts do not depend on the coverage method.** Every clean pixel in every box, under the letters too, is at least 5.10:1 against black.
- At 60 px, 282 of the 482 letter pixels are not within 2 px of a half-covered pixel. They are faint ink, not noise.

## 2. Strokes

| Size | Letter box | Upright strokes (samples) | Level strokes (samples) | Strongest ink, upright / level | Seen by the model, upright (scale 0.50) |
|---|---|---|---|---|---|
| 250 | 438 x 180 | 3.00 px (1,555) | 2.73 px (273) | 100% / 100% | 1.5 px |
| 200 | 351 x 144 | 2.40 px (854) | 2.23 px (199) | 100% / 100% | 1.2 px |
| 150 | 264 x 108 | 1.80 px (405) | 1.73 px (86) | 100% / 100% | 0.9 px |
| 100 | 176 x 72 | 1.20 px (250) | 0.99 px (48) | 81% / 100% | 0.6 px |
| 60 | 105 x 42 | 0.72 px (115) | 0.74 px (24) | 49% / 76% | 0.4 px |
| Montserrat 250 | 506 x 186 | 5.00 px (2,863) | 4.74 px (595) | 100% / 100% | 2.5 px |

The wrong FAILs are the two sizes whose upright strokes do not reach full black.

## 3. Truth against the app

The true failing share is 0.00% and the true verdict is PASS in every row, at both thresholds. Typical and worst point do not
depend on the threshold. "-" means the page has no colour and does not measure.

| Size, box | Colour | Typical: truth, app | Worst: truth, app | Failing, 4.5:1 | Verdict, 4.5:1 | Failing, 3:1 | Verdict, 3:1 |
|---|---|---|---|---|---|---|---|
| 250 model | typed | 5.83, 5.83 | 5.10, 5.10 | 0.00% | CAN'T CONFIRM | 0.00% | CAN'T CONFIRM |
| | estimated | - | - | - | - | - | - |
| 250 hand | typed | 5.83, 5.83 | 5.10, 5.10 | 0.00% | CAN'T CONFIRM | 0.00% | CAN'T CONFIRM |
| | estimated | - | - | - | - | - | - |
| 200 model | typed | 5.76, 5.76 | 5.10, 5.10 | 0.00% | CAN'T CONFIRM | 0.00% | CAN'T CONFIRM |
| | estimated | - | - | - | - | - | - |
| 200 hand | typed | 5.76, 5.76 | 5.20, 5.20 | 0.00% | CAN'T CONFIRM | 0.00% | CAN'T CONFIRM |
| | estimated | - | - | - | - | - | - |
| 150 model | typed | 5.71, 5.71 | 5.20, **1.21** | 0.01% | PASS | 0.01% | PASS |
| | estimated | 5.71, 5.71 | 5.20, 5.20 | 0.00% | PASS | 0.00% | PASS |
| 150 hand | typed | 5.68, 5.68 | 5.20, **1.21** | 0.01% | PASS | 0.01% | PASS |
| | estimated | 5.68, 5.68 | 5.20, 5.20 | 0.00% | PASS | 0.00% | PASS |
| 100 model | typed | 5.60, 5.34 | 5.20, 3.84 | 13.68% | **FAIL** | 0.00% | PASS |
| | estimated | 5.60, 5.34 | 5.20, 3.84 | 13.68% | CAN'T CONFIRM | 0.00% | PASS |
| 100 hand | typed | 5.60, 5.35 | 5.20, 3.84 | 11.79% | **FAIL** | 0.00% | PASS |
| | estimated | 5.60, 5.35 | 5.20, 3.84 | 11.79% | CAN'T CONFIRM | 0.00% | PASS |
| 60 model | typed | 5.49, 5.49 | 5.20, **1.11** | 5.11% | **FAIL** | 2.98% | PASS |
| | estimated | 5.49, 2.70 | 5.20, 2.20 | 99.72% | **FAIL** | 50.49% | **FAIL** |
| 60 hand | typed | 5.49, 5.49 | 5.20, **1.11** | 7.79% | **FAIL** | 4.54% | PASS |
| | estimated | 5.49, 3.09 | 5.20, 2.20 | 99.66% | **FAIL** | 49.04% | **FAIL** |
| Montserrat model | typed and estimated | 5.83, 5.83 | 5.10, 5.10 | 0.00% | PASS | 0.00% | PASS |
| Montserrat hand | typed and estimated | 5.83, 5.83 | 5.10, 5.10 | 0.00% | PASS | 0.00% | PASS |

CAN'T CONFIRM is `letters_may_be_hidden` at 250 and 200, and `too_close_to_call` at 100. Large text (3:1) was not ticked in the
areas files, so the page shows the 4.5:1 columns.

Three different errors are behind the wrong numbers:

- **100 px, text colour read too light.** All 2,670 failing pixels (1,751 in the hand-style box) are true background that passes against black. The app
  followed the text along its blurred strokes and compared the background with that colour, not with the typed black.
- **60 px typed, letters counted as background.** Only 4 pixels are close enough to black to be text. 470 letter pixels count as
  background, and 463 of them are the whole failing share. The larger model box dilutes them to 5.11%, just over the limit.
  The same error gives 150 px its worst point of 1.21, from 4 pixels.
- **60 px estimated, wrong colour.** The background is compared with the colour of blurred strokes.

## 4. Estimator

The answers are the same for both boxes. *Place* and *share* are those of black among the box's colours (5 bits a channel), and *fill* is
the share of the line that is black. Method C looks at the first 8 colours and needs a fill of 5%.

| Size | Answer | First colour | Right | Suggestions | Place, model / hand | Share of the box, model / hand | Fill |
|---|---|---|---|---|---|---|---|
| 250 | None | none | No answer | none | 7 / 6 | 2.29% / 2.41% | 3.34% |
| 200 | None | none | No answer | none | 6 / 6 | 1.84% / 2.19% | 3.00% |
| 150 | High | `#000000` | Yes | none | 6 / 6 | 1.43% / 1.72% | 2.27% |
| 100 | High | `#000000` | Yes | none | 6 / 6 | 0.91% / 1.15% | 2.05% |
| 60 | High | `#384454` | **No** | none | **28 / 27** | 0.03% / 0.05% | 0.00% |
| Montserrat 250 | High | `#000000` | Yes | `#000001` | 5 / 5 | 3.59% / 4.00% | 5.46% |

Every Lato size is under the 5% fill, so Method C cannot answer black there. The right answers at 150 and 100 px come from the text finder.

## 5. Detection

The model saw each image at 544 x 960, in Chromium, as on the page.

| Size | Result | Map maximum | Score of the main part | Word covered | Areas file: box | Areas file: colour | Harness agrees |
|---|---|---|---|---|---|---|---|
| 250 | Found | 0.999 | 0.96 | 100% | Found | blank | Yes |
| 200 | Found | 1.000 | 0.97 | 100% | Found | blank | Yes |
| 150 | Found | 1.000 | 0.97 | 100% | Found | `#000000` | Yes |
| 100 | Found | 1.000 | 0.96 | 100% | Found | `#000000` | Yes |
| 60 | Found | 0.999 | 0.96 | 100% | Found | `#384454` | Yes |
| Montserrat 250 | Found | 1.000 | 0.97 | 100% | Found | `#000000` | Yes |

One box per image and no stray boxes. The harness's boxes round to the same pixels as the files' boxes, and its colours are the same.

## Limits

- **One word, one photo, one colour, and an even sky that passes everywhere.** The sweep can show a wrong FAIL but never a wrong PASS.
- **Stroke width and letter size change together**, so it cannot say which of the two causes a failure.
- **The steps are coarse.** Measuring starts to fail somewhere between 1.80 and 1.20 px, and the wrong colour starts between 1.20 and 0.72 px.
- Montserrat differs from Lato in both font and stroke width, so it is not a font comparison.
