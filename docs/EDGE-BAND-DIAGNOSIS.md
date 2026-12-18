# Edge band diagnosis

Run on 2026-12-18, branch `edge-band-diagnosis` from `main` (db9aaf2). Diagnosis only: no change to
the core, the 5% rule, the shipped 2 px band or any threshold. Nothing is chosen here.

## Answer

- **The failing pixels of `photo-text-black.jpg` line 3 are mostly picture, not blurred letter
  edges.** 1,028 of 1,375 (75%) lie 5 px or more from any text pixel. They are a darker band of the
  photo behind the upper part of the line.
- **A 3 px or 4 px band changes no verdict on the 54 real lines.** Line 3 goes from 5.55% to 5.48%
  and 5.30%, still FAIL.
- **Text edges in these images are sharp:** the median 10% to 90% width is 0.6 to 1.6 px.
- The 4.80% "without blend pixels" in `docs/RATIO-AUDIT.md` should not be read as "4.80% once blur is
  removed". The blend test also accepts ordinary dark parts of this photo.

## How to run it

    cargo eval-detect --edge-band <folder with the H1/H2 images>     # 12 s
    cargo eval-detect --edge-band-sets     # about 2 min; needs background-truth.py first
    python3 tools/detector-eval/edge-band.py > target/detector-eval/edge-band.txt

The band is the existing setting `edge_radius`, so the shipped code is what was measured. Truth
colours are typed. The lines are the 42 labelled corpus lines and 12 H1/H2 lines.

**Definitions.** Distance is Chebyshev, to the nearest text pixel in the box; pixels 1 and 2 px away
are the shipped band and are never measured. *Blend line*: the ratio audit's test (within RGB 12 of
the line from the text colour to the median background, at most 0.9 of the way), here at any distance.
*Gap*: text within 8 px on both sides, along the row or the column. *x-height*: the top of the
shortest shape that stands on the line.

## 1. Where the failing pixels are

Lines are numbered as in the areas file. Line 1 has no failing pixel. Line 2 has 5 (4 at 3 px, 1 at
4 px; none on the blend line, in a gap or above the x-height). Line 3 has 1,375 of 24,779:

| Distance | Failing | Measured | Share failing | On blend line | In a gap | Both | Above x-height | Median failing ratio |
|---|---|---|---|---|---|---|---|---|
| 3 px | 163 | 2,673 | 6.1% | 86 | 3 | 1 | 151 | 3.81 |
| 4 px | 184 | 2,695 | 6.8% | 112 | 4 | 1 | 172 | 3.70 |
| 5 to 8 px | 666 | 9,668 | 6.9% | 322 | 63 | 11 | 642 | 3.65 |
| 9 to 16 px | 299 | 6,620 | 4.5% | 206 | 0 | 0 | 299 | 3.86 |
| over 16 px | 63 | 3,123 | 2.0% | 63 | 0 | 0 | 63 | 4.44 |
| **All** | **1,375** | 24,779 | 5.55% | 789 | 70 | 13 | **1,327** | |

Adam saw the right places: 105 failing pixels lie between the "i" stem and its dot, 346 above the
"u", and 97% of all of them are above the x-height. The cause is different:

- **No extra failures next to the letters.** Blur would make the share failing highest at 3 px. It is
  the same at 3 px as at 5 to 8 px.
- **The "i" gap is darkest in its middle.** Down the gap (12 rows, dot to stem) the median ratio is
  4.8, 4.7, 4.1, 3.6, 3.6, 3.5, 3.5, 3.6, 3.7, 4.0, 4.2, 2.5. Next to the dot it passes; it is lowest 5 to 6 px
  from any letter. Blur does the opposite. Only the row touching the stem (2.5) looks blurred,
  and it is already left out.
- **They form large patches.** Five joined groups hold 1,238 of the 1,375 pixels.
- **The blend line does not show blur here.** All 63 failing pixels more than 16 px from a letter are
  on it. Near-black text and a blue background put every darker blue on that line.

Some of the 347 pixels at 3 and 4 px may still hold a little blur or JPEG noise; the data cannot rule
that out pixel by pixel. Leaving all of them out still gives 5.30%.

## 2. Edge width

Measured along rows and columns from the last text-coloured pixel, only at edges that are square to the
row or column and have 5 even pixels beyond. A perfectly sharp edge reads 0.8 to 1.6 px this way.
*Reach* is how far from the last text pixel the edge is 90% background: the 2 px band covers up to 2.

| Image | Width | JPEG | Edges | Median width | Reach, median | Reach, 95% |
|---|---|---|---|---|---|---|
| H1 | 4156 | yes | 14,254 | 1.39 | 1.59 | 1.88 |
| H2 | 5547 | yes | 7,384 | 1.45 | 1.83 | 1.90 |
| `cursive-overlap` | 1280 | yes | 1,235 | 1.51 | 1.82 | 1.92 |
| `flat-contrast-1` | 1280 | yes | 1,341 | 1.41 | 1.81 | 1.89 |
| `flat-contrast-2` | 1280 | yes | 1,393 | 1.43 | 1.75 | 3.90 |
| `flat-contrast-outline-1` | 1280 | yes | 733 | 1.37 | 1.87 | 4.81 |
| `photo-contrast-1` | 1280 | yes | 358 | 1.03 | 1.80 | 1.91 |
| `photo-contrast-2` | 1280 | yes | 1,063 | 1.38 | 1.80 | 1.90 |
| `photo-contrast-3` | 1280 | yes | 404 | 1.31 | 1.82 | 1.91 |
| `photo-contrast-4` | 1280 | yes | 1,316 | 1.49 | 1.79 | 1.89 |
| `photo-contrast-5` | 1280 | yes | 568 | 1.30 | 1.56 | 2.87 |
| `photo-contrast-6` | 1280 | yes | 901 | 1.43 | 1.75 | 3.80 |
| `photo-contrast-7` | 1280 | yes | 41 | 1.40 | 1.78 | 1.89 |
| `photo-contrast-outline` | 1280 | yes | 94 | 0.71 | 0.83 | 1.71 |
| `photo-contrast-people-outline` | 1280 | yes | 274 | 1.61 | 4.80 | 4.89 |
| `photo-contrast-people` | 1280 | yes | 331 | 1.53 | 1.83 | 1.96 |
| `photo-contrast-small` | 1280 | yes | 25 | 0.61 | 0.72 | 1.46 |
| `photo-text-black` | 1280 | yes | 1,625 | 1.38 | 1.66 | 1.89 |
| `photo-text-cyan` | 1280 | yes | 1,651 | 1.40 | 1.65 | 1.91 |

- Edge width does not grow with image size: the large H1 and H2 read the same as the corpus.
- Every file is a JPEG, so these images cannot show what JPEG itself adds.
- `photo-contrast-people-outline` reaches 4.8 px because the fill ends in an outline, not in blur.
- Curved edges and edges on busy background are skipped, so the table describes the clean ones.
  `photo-contrast-small` (25), `photo-contrast-7` (41) and `photo-contrast-outline` (94) rest on few edges.

## 3. What a 3 px and a 4 px band do

**Verdicts: none of the 54 lines changes** at 3 or at 4 px (12 PASS, 41 FAIL, 1 CAN'T CONFIRM).
The failing % changes on 24 lines:

| Line | 2 px (today) | 3 px | 4 px | Verdict |
|---|---|---|---|---|
| H1 4 | 98.60 | 98.49 | 98.36 | FAIL |
| H2 3 | 80.57 | 80.67 | 80.75 | FAIL |
| H2 4 | 11.33 | 11.48 | 11.72 | FAIL |
| H2 5 | 77.98 | 80.10 | 93.48 | FAIL |
| H2 6 | 35.32 | 35.28 | 35.21 | FAIL |
| `photo-contrast-1` 1 | 54.66 | 54.85 | 55.10 | FAIL |
| `photo-contrast-1` 2 | 74.29 | 73.69 | 73.14 | FAIL |
| `photo-contrast-2` 2 | 42.80 | 41.37 | 39.98 | FAIL |
| `photo-contrast-4` 3 | 85.63 | 86.32 | 87.00 | FAIL |
| `photo-contrast-5` 2 | 81.35 | 82.09 | 83.00 | FAIL |
| `photo-contrast-5` 3 | 35.30 | 36.04 | 36.97 | FAIL |
| `photo-contrast-6` 2 | 36.82 | 36.40 | 35.54 | FAIL |
| `photo-contrast-outline` 1 | 81.69 | 80.31 | 79.36 | FAIL |
| `photo-contrast-outline` 2 | 77.27 | 75.75 | 75.05 | FAIL |
| `photo-contrast-people-outline` 1 | 94.27 | 99.18 | 99.63 | FAIL |
| `photo-contrast-people-outline` 2 | 94.53 | 99.76 | 99.96 | FAIL |
| `photo-contrast-people-outline` 3 | 93.46 | 99.50 | 99.58 | FAIL |
| `photo-contrast-people` 1 | 99.63 | 99.60 | 99.57 | FAIL |
| `photo-contrast-people` 2 | 99.97 | 99.96 | 99.96 | FAIL |
| `photo-contrast-people` 3 | 99.56 | 99.57 | 99.57 | FAIL |
| `photo-contrast-small` 2 | 1.37 | 1.63 | 1.95 | PASS |
| `photo-text-black` 2 | 0.03 | 0.01 | 0.00 | PASS |
| `photo-text-black` 3 | 5.55 | 5.48 | 5.30 | FAIL |
| `photo-text-cyan` 2 | 99.46 | 99.47 | 99.48 | FAIL |

By 4 px the share falls on 11 of them and rises on 13. For small text it can move a lot: H2 line 5 goes from
77.98% to 93.48% at 4 px, and at 6 px no background is left in its box to measure at all.

**Drawn sets (NOT INDEPENDENT).** Their truth leaves out 2 px round the letters, so it agrees with a 2 px
band by design and cannot judge a wider one. 1,200 checks:

| Band | Wrong FAIL | Wrong PASS | Correct FAIL | Correct PASS | CAN'T CONFIRM | No background left |
|---|---|---|---|---|---|---|
| 2 px | 34 | 4 | 389 | 374 | 399 | 0 |
| 3 px | 32 | 5 | 387 | 376 | 400 | 0 |
| 4 px | 28 | 10 | 379 | 374 | 405 | 4 |

By set (wrong FAIL, wrong PASS at 2 / 3 / 4 px): gradient 3/3/7 and 2/3/4; sky 9/8/7 and 0/0/0; patch
22/21/14 and 2/2/6. The band also leaves out more true background: in the median patch case 7.5%, 11.6% and
20.5%. Five of the six new wrong PASSes at 4 px are cases over the limit by more than 1 point (6.4% to 24.5% true).

## 4. Options

| Option | Effect on the 54 lines | Drawn sets (not independent) | What it could break |
|---|---|---|---|
| Keep 2 px | None. Line 3 stays FAIL at 5.55% | 34 wrong FAIL, 4 wrong PASS | Nothing new |
| Fixed 3 px | No verdict changes. Line 3 5.48% | 32 and 5 | Hides a little real background near letters |
| Fixed 4 px | No verdict changes. Line 3 5.30% | 28 and 10 | Small text: narrow gaps vanish, failing background is hidden (more wrong PASSes), and some boxes have nothing left to measure |
| Follow the median edge width, never under 2 px | Nothing changes: every median is under 2 px | Not run | Needs clean edges to measure (25 to 94 on three images), and only helps on soft images, which neither set has |
| Follow the 95% reach, never under 2 px | 3 to 5 px on five images, no verdict changes | Not run | Reads an outline as a soft edge and leaves the outline out of the check |
| Follow the stroke depth (half the stroke's thickness), never under 2 px | 5 px on most 1280 px images. **Line 3 turns into a PASS (4.90%)** | Not run | That PASS comes from leaving out real dark picture, so it is a wrong PASS risk. H1 and H2 would get 7 to 22 px; only up to 6 px was measured |

Stroke depth is the median, over the shapes of at least 20 px, of their greatest distance to a pixel that is not text. The
table in `edge-band.txt` lists it for each line with the failing % at 2 to 6 px.

**What is not known.** No image here has soft text edges (upscaled or heavily compressed text), so none
of this says how the 2 px band does on one. Such an image would be the evidence needed for any wider band.
