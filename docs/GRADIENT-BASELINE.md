# Gradient text on two photos: baseline

2026-12-20, branch `gradient-baseline`, `main` at 379bbe9. Measuring only: no product code changed and nothing was fixed. Sweep F was not opened.

Two photos that are not in the repository: **N** (a bench by the sea) and **2** (a canal at dusk). Each has the word "Victory" in Anton, 220 px, no effects, in three gradients:
**v** vertical white and yellow (`#ffffff`, `#ffcc00`), **h** horizontal red to yellow (`#ff3b30`, `#ffcc00`), **s** vertical white and pale grey-blue (`#ffffff`, `#cfd8dc`).

## The truth, written down and committed before scoring

From `tools/detector-eval/gradient-truth.py`, which does not use the app. True background is every pixel of the box more than 2 px from a letter. It is judged against the true
colour of the nearest text pixel. FAIL is more than 5% below the limit.

| Picture | Box | Typical | Worst | Below 4.5:1 | Below 3:1 | True verdict, both limits |
|---|---|---|---|---|---|---|
| N v | model | 1.95 | 1.00 | 99.93% | 94.38% | FAIL |
| N v | hand | 1.93 | 1.00 | 99.80% | 93.23% | FAIL |
| N h | model | 1.32 | 1.00 | 100.00% | 100.00% | FAIL |
| N h | hand | 1.33 | 1.00 | 100.00% | 100.00% | FAIL |
| N s | model | 1.54 | 1.02 | 96.51% | 90.28% | FAIL |
| N s | hand | 1.54 | 1.01 | 94.29% | 87.17% | FAIL |
| 2 v | model | 5.54 | 1.00 | 24.69% | 16.68% | FAIL |
| 2 v | hand | 5.31 | 1.00 | 29.81% | 21.27% | FAIL |
| 2 h | model | 3.29 | 1.00 | 71.75% | 44.88% | FAIL |
| 2 h | hand | 3.23 | 1.00 | 72.69% | 45.73% | FAIL |
| 2 s | model | 5.82 | 1.00 | 23.31% | 15.82% | FAIL |
| 2 s | hand | 5.56 | 1.00 | 28.92% | 20.75% | FAIL |

**Every true verdict is FAIL**, so these pictures can show a wrong PASS but never a wrong FAIL.

### Where the pictures differ from `truth.md`

1. **Three gradients run the other way.** N s, 2 v and 2 s have the stated end colours, but the colour stated for the top is at the bottom. The drawn direction is used here.
2. **The change is not quite a straight line** from end to end: the letters are 1.6 to 3.7 levels off it on average. The true colour of a text pixel is therefore the one drawn on its row
   (or column for h), read from the solid letter pixels. At most 6 of about 57,800 differ from it by over 10 levels.
3. **The clean photo 2 is not the photo under the text.** It is in the same place but softer: 4.56 levels off on average outside the word (photo N: 0.002). So for photo 2 the letters are
   the pixels that differ between its three text pictures, and the background is read from the text picture, which the text does not change more than 2 px away. On photo N both ways of
   finding the letters agree except for 22 of 71,932 pixels.

None of the three changes a true verdict. The same shares (4.5:1 / 3:1) worked out in the other ways:

| Picture, box | Used | Clean photo 2 | Straight line | As `truth.md` says |
|---|---|---|---|---|
| N v, model | 99.93 / 94.38 | - | 99.89 / 94.11 | 99.89 / 94.11 |
| N s, model | 96.51 / 90.28 | - | 96.66 / 90.50 | 99.93 / 94.51 |
| N s, hand | 94.29 / 87.17 | - | 94.49 / 87.39 | 99.33 / 91.99 |
| 2 v, model | 24.69 / 16.68 | 24.64 / 16.48 | 24.60 / 16.76 | 26.01 / 19.01 |
| 2 v, hand | 29.81 / 21.27 | 29.71 / 21.15 | 29.63 / 21.40 | 30.68 / 23.89 |
| 2 h, model | 71.75 / 44.88 | 72.22 / 45.08 | 72.40 / 44.05 | 72.40 / 44.05 |
| 2 h, hand | 72.69 / 45.73 | 73.12 / 45.98 | 73.50 / 44.89 | 73.50 / 44.89 |
| 2 s, model | 23.31 / 15.82 | 23.36 / 15.72 | 23.27 / 15.88 | 24.34 / 17.61 |
| 2 s, hand | 28.92 / 20.75 | 28.92 / 20.65 | 28.84 / 20.86 | 29.90 / 23.19 |

### The true end colours

The app describes a gradient by the first and last eighth of the letters, so it cannot give the very ends. Both are scored.

| Picture | Direction | Ends | First and last eighth, as drawn |
|---|---|---|---|
| N v | top to bottom | `#ffffff`, `#ffcc00` | `#fffcf0`, `#ffce0d` |
| 2 v | top to bottom | `#ffcc00`, `#ffffff` | `#ffcf0f`, `#fffdf1` |
| N h, 2 h | left to right | `#ff3b30`, `#ffcc00` | `#ff402d`, `#ffc502` |
| N s, 2 s | top to bottom | `#cfd8dc`, `#ffffff` | `#d1dadd`, `#fcfdfd` |

## The app, estimated route

Every picture as it is and saved again as JPEG at quality 90 and 75 (Pillow, 4:2:0). The truth always comes from the picture as it is, and the model box of the original is used on the
copies too: text was not searched for again. As it is, with the model box, the colours are the same as in the six areas files saved from the page. The hand-style box is the text grown by 12% of its height (28 px) on every side. The words are those of `docs/DETECTOR-EVAL.md`: for
gradient text, *right High* is High with a right verdict. The page measures nothing without a High colour, so a Low has no verdict, no numbers and no gradient.

### What is wrong, and how often

36 checks: 6 pictures, 2 boxes, 3 copies. Both limits give the same verdicts.

| | How often | Where |
|---|---|---|
| **No result: the colour is only Low** | **18 of 36** | N v, N s and 2 v, every time |
| Gradient not reported | 18 of 36 | The same 18. On every High it was reported |
| A suggested colour that is not in the text (`#b6c3d1`) | 2 of 18 Low | N v as it is: second on the model box, first on the hand-style box |
| **Right FAIL with a failing share about twice the truth or more** | **6 of 18 High** | 2 s, every time: 23.8 to 30.0 points too high, and typical 1.08 to 2.26 too low |
| An end colour over 16 levels off | 5 of 18 High | 2 s, the grey-blue top: 39 to 71 levels off. The sixth was 6 off |
| One colour also shown as the text colour | 18 of 18 High | Filled in beside the gradient, "Estimated from the image. Check it." |
| ...and which end it is changes with the box or the copy | 1 of 3 pictures | N h: red once, yellow 5 times |
| Wrong direction | 0 of 18 High | |
| Wrong PASS, wrong FAIL, wrong High, CAN'T CONFIRM | 0 | 18 right FAIL at each limit |

The red to yellow pictures (N h and 2 h) are right in everything measured: the failing share within 0.6 points, typical within 0.03, and end colours within 9 levels of the very ends.

### High: the numbers

App / truth. The worst ratio is 1.00 in both on every row.

| Picture | Copy | Box | Typical | Below 4.5:1 | Below 3:1 | Verdict, both limits |
|---|---|---|---|---|---|---|
| N h | as it is | model | 1.31 / 1.32 | 100.00 / 100.00 | 100.00 / 100.00 | FAIL, right |
| N h | as it is | hand | 1.32 / 1.33 | 100.00 / 100.00 | 100.00 / 100.00 | FAIL, right |
| N h | 90 | model | 1.30 / 1.32 | 100.00 / 100.00 | 100.00 / 100.00 | FAIL, right |
| N h | 90 | hand | 1.32 / 1.33 | 100.00 / 100.00 | 100.00 / 100.00 | FAIL, right |
| N h | 75 | model | 1.30 / 1.32 | 100.00 / 100.00 | 100.00 / 100.00 | FAIL, right |
| N h | 75 | hand | 1.32 / 1.33 | 100.00 / 100.00 | 100.00 / 100.00 | FAIL, right |
| 2 h | as it is | model | 3.30 / 3.29 | 72.07 / 71.75 | 44.74 / 44.88 | FAIL, right |
| 2 h | as it is | hand | 3.22 / 3.23 | 72.44 / 72.69 | 45.66 / 45.73 | FAIL, right |
| 2 h | 90 | model | 3.32 / 3.29 | 71.30 / 71.75 | 44.33 / 44.88 | FAIL, right |
| 2 h | 90 | hand | 3.23 / 3.23 | 72.39 / 72.69 | 45.46 / 45.73 | FAIL, right |
| 2 h | 75 | model | 3.32 / 3.29 | 71.62 / 71.75 | 44.51 / 44.88 | FAIL, right |
| 2 h | 75 | hand | 3.22 / 3.23 | 72.55 / 72.69 | 45.60 / 45.73 | FAIL, right |
| 2 s | as it is | model | 4.64 / 5.82 | 48.65 / 23.31 | 39.62 / 15.82 | FAIL, right |
| 2 s | as it is | hand | 3.37 / 5.56 | 57.51 / 28.92 | 47.03 / 20.75 | FAIL, right |
| 2 s | 90 | model | 4.49 / 5.82 | 50.10 / 23.31 | 40.71 / 15.82 | FAIL, right |
| 2 s | 90 | hand | 3.30 / 5.56 | 58.97 / 28.92 | 47.99 / 20.75 | FAIL, right |
| 2 s | 75 | model | 4.74 / 5.82 | 48.47 / 23.31 | 40.28 / 15.82 | FAIL, right |
| 2 s | 75 | hand | 3.44 / 5.56 | 56.98 / 28.92 | 47.75 / 20.75 | FAIL, right |

### High: the colours

The error is red, green, blue in levels, found minus true, against the very ends of the gradient. The direction is right on every row.

| Picture | Copy | Box | Found, start to end | Error at the start | Error at the end | Largest error against the outer eighths | One colour also shown |
|---|---|---|---|---|---|---|---|
| N h | as it is | model | `#ff432d`, `#ffc800` | 0, +8, -3 | 0, -4, 0 | 3 | `#ffc502` |
| N h | as it is | hand | `#ff432c`, `#ffc800` | 0, +8, -4 | 0, -4, 0 | 3 | `#ffc502` |
| N h | 90 | model | `#ff402c`, `#ffc801` | 0, +5, -4 | 0, -4, +1 | 3 | `#ff452b` |
| N h | 90 | hand | `#ff432c`, `#ffc800` | 0, +8, -4 | 0, -4, 0 | 3 | `#ffc601` |
| N h | 75 | model | `#ff422c`, `#ffc700` | 0, +7, -4 | 0, -5, 0 | 2 | `#ffc602` |
| N h | 75 | hand | `#ff442c`, `#ffc700` | 0, +9, -4 | 0, -5, 0 | 4 | `#ffc602` |
| 2 h | as it is | model | `#ff3f2d`, `#ffc701` | 0, +4, -3 | 0, -5, +1 | 2 | `#ff452c` |
| 2 h | as it is | hand | `#ff3e2d`, `#ffc702` | 0, +3, -3 | 0, -5, +2 | 2 | `#ff452c` |
| 2 h | 90 | model | `#ff3f2e`, `#ffc702` | 0, +4, -2 | 0, -5, +2 | 2 | `#ff5427` |
| 2 h | 90 | hand | `#ff3e2e`, `#ffc702` | 0, +3, -2 | 0, -5, +2 | 2 | `#ff5427` |
| 2 h | 75 | model | `#ff3e2e`, `#ffc703` | 0, +3, -2 | 0, -5, +3 | 2 | `#ff452c` |
| 2 h | 75 | hand | `#ff3e2e`, `#ffc703` | 0, +3, -2 | 0, -5, +3 | 2 | `#ff452c` |
| 2 s | as it is | model | `#acb1dc`, `#fefefe` | -35, -39, 0 | -1, -1, -1 | 41 | `#eef1f3` |
| 2 s | as it is | hand | `#b0aac4`, `#fcfdfd` | -31, -46, -24 | -3, -2, -2 | 48 | `#eef1f3` |
| 2 s | 90 | model | `#d5dde0`, `#fdfdfd` | +6, +5, +4 | -2, -2, -2 | 4 | `#eff1f3` |
| 2 s | 90 | hand | `#acac99`, `#fdfdfd` | -35, -44, -67 | -2, -2, -2 | 68 | `#eff1f3` |
| 2 s | 75 | model | `#b4a395`, `#fefdfd` | -27, -53, -71 | -1, -2, -2 | 72 | `#eff1f3` |
| 2 s | 75 | hand | `#b4a395`, `#fdfdfd` | -27, -53, -71 | -2, -2, -2 | 72 | `#eff1f3` |

### Low: the two suggestions

| Picture | Copy | Model box | Hand-style box |
|---|---|---|---|
| N v | as it is | `#ffd530`, `#b6c3d1` | `#b6c3d1`, `#ffd530` |
| N v | 90 | `#fdf4ce`, `#fed52f` | `#fdf4ce`, `#fed52f` |
| N v | 75 | `#fdf4cf`, `#fed52f` | `#fdf4cf`, `#fed52f` |
| N s | as it is | `#dbe2e5`, `#eef1f2` | `#dbe2e5`, `#eff1f2` |
| N s | 90 | `#dbe2e7`, `#eef1f3` | `#dbe2e7`, `#eff1f2` |
| N s | 75 | `#dbe2e7`, `#eef1f2` | `#dbe2e7`, `#eff1f2` |
| 2 v | as it is | `#fef4d0`, `#ffdb4f` | `#fef4d0`, `#ffdb4f` |
| 2 v | 90 | `#fef4d0`, `#fed531` | `#fef4d0`, `#fed531` |
| 2 v | 75 | `#fef4d0`, `#fed531` | `#fef4d0`, `#fed531` |

### The model box against the text

The text is 614 x 230 px on every picture. No box cuts it.

| Picture | Box | Width, of the text | Height, of the text | Beyond the text: left, top, right, bottom (px) |
|---|---|---|---|---|
| N v | 639 x 283 | 104% | 123% | 18, 33, 7, 20 |
| N h | 632 x 276 | 103% | 120% | 16, 27, 2, 19 |
| N s | 635 x 263 | 103% | 114% | 11, 24, 10, 9 |
| 2 v | 779 x 269 | 127% | 117% | 34, 18, 131, 21 |
| 2 h | 688 x 258 | 112% | 112% | 39, 14, 35, 14 |
| 2 s | 810 x 270 | 132% | 117% | 43, 20, 153, 20 |
| All, hand-style | 670 x 286 | 109% | 124% | 28, 28, 28, 28 |

## How to run it

From the repository root, with the pictures in `<folder>`. About 30 seconds once it is built.

```
python3 tools/detector-eval/gradient-truth.py <folder>
cargo eval-detect --gradient-baseline <folder>
```

Every number is in `target/detector-eval/gradient-baseline/truth.json` and `target/detector-eval/gradient-baseline.json`.
