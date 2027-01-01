# Result: typed gradients (G1)

2026-12-20, branch `gradient-typed-g1`. `main` is ca46f53. Design: `docs/GRADIENT-TYPED-DESIGN.md`. Rules: "Typed gradients (G1)" in `docs/DETECTOR-EVAL.md`, committed before the code and the run.

**Rules 3 and 5 failed, so it does not ship.** The code is reverted; commit 9433e50 is the last one that has it. One run, nothing tuned. Rule 6 was not run, so gradP1, gradP2, gradP3 and sweep F
are still blind.

| Rule | Result | |
|---|---|---|
| 1. No new wrong High, no wrong PASS | **holds** | 0 wrong PASS in 2,388 typed checks |
| 2. Existing sets unchanged | **holds** | All 11 result files are byte for byte the same as on `main` |
| 3. Typed gradients match the truth | **fails** | All 72 verdicts are right, but 7 failing shares are more than 2.0 points off |
| 4. The wrong way round | **holds** | 36 of 36 are CAN'T CONFIRM, all `gradient_reversed` |
| 5. A right PASS survives | **fails** | PASS on 87 of 120 readable neat boxes: 72.5%, at least 90% needed. Wrong FAIL on 26 of 720 readable boxes: 3.6%, at most 2% allowed |
| 6. Held-out | not run | |

## Rule 3: the photos

Every check that had no result in the baseline now has one, and the doubled failing share of `2 s` is gone. Photo N is within every limit on all 36 checks, including N s, the forecast problem.
The seven misses are all on photo 2 saved again at quality 75:

| Picture | Box | Limit | Failing | Truth | Off |
|---|---|---|---|---|---|
| 2 v | model | 3:1 | 19.01% | 16.68% | 2.33 |
| 2 v | hand | 4.5:1 | 32.00% | 29.81% | 2.19 |
| 2 v | hand | 3:1 | 23.80% | 21.27% | 2.52 |
| 2 h | model | 4.5:1 | 74.26% | 71.75% | 2.51 |
| 2 h | model | 3:1 | 46.97% | 44.88% | 2.09 |
| 2 h | hand | 4.5:1 | 75.61% | 72.69% | 2.92 |
| 2 h | hand | 3:1 | 47.83% | 45.73% | 2.10 |

Every typical and worst ratio is within its limit.

## Rule 5: the drawn sets

`gradient-dev`, readable text, neat boxes. Each cell has 30 checks.

| Letters | PNG: PASS | JPEG: PASS |
|---|---|---|
| Large (80 px capitals) | 30 | 27 |
| Small (20 px capitals) | 24 | **6** |

- Of the 33 neat boxes without a PASS, 27 are `gradient_not_matched` (all small letters), 1 is `text_not_separated` and 5 are wrong FAILs.
- All 26 wrong FAILs are JPEG copies, and 25 of them are in one font (comic).
- `steep-dev`, reported only: no wrong PASS. On readable text 100 PASS, 12 right FAIL, 4 wrong FAIL, 124 CAN'T CONFIRM, mostly `steep_gradient`.

## Why

**JPEG colour loss in thin strokes.** JPEG stores colour at half the resolution, so the colour inside a thin saturated stroke mixes with the background. Letter pixels are then more than 12 levels from
the typed gradient.

- **Checked without the app,** with the exact true span. On small serif letters, yellow to orange, the PNG has 409 letter pixels within 12 levels and the JPEG **none**. The other small JPEGs
  that did not pass, on the plain dark background, have 0 to 271. So the span is not the cause, and neither is the search for it.
- When few pixels match, the area is `gradient_not_matched`. When some match, the rest of the letters is measured as background, next to text of nearly the same colour, and the area fails. That is
  the wrong FAIL of rule 5. The small shifts of rule 3 at quality 75 probably have the same cause, but that was not checked.
- **PNG has a smaller version of it.** 6 of 60 neat boxes are `gradient_not_matched`, in the light, serif and script fonts. On the plain background, an eighth at the top of the letters has too few solid pixels.

## What was learned

- The idea works on large text: 57 of 60 neat boxes pass, every photo verdict is right, the wrong way round is always caught and nothing gave a wrong PASS.
- Matching every pixel against a fixed tolerance of 12 does not work on small or thin letters in a JPEG.
- A second round is allowed by the rules, but it must be registered first, and what it changes is Adam's decision. Limiting typed gradients to large letters, or following the colour along the letters
  from the matched pixels as the finder does, are two directions. Neither was tried.

## Also found

- **The gradP3 pictures were not in the folder:** no `gradP3.jpg`, `gradP3-v.jpg` or areas file. They are needed before any held-out run.
- **Every hand-worked result in the design came out as written.** One intermediate number did not: for bars of one colour the two directions both score 6,760, not 6,920 and 6,760, when halves are
  rounded up exactly. The result is the same.
- `text_not_separated` tells the user to "set the text colour yourself", which makes no sense for a typed gradient. It needs other words if this comes back.

Numbers: `target/detector-eval/gradient-typed.json` and `gradient-typed-sets.json` on Adam's machine.
