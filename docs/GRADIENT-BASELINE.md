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
