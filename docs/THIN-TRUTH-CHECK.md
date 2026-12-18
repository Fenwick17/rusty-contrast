# Thin text against its clean background

Run on 2026-12-18, branch `thin-truth-check` from `main` (20fbf19). Measurement only: no change to
`contrasty-core`, the 5% rule or any threshold, and no fixes. T1, T2 and T3 are the local images of
`docs/THIN-TEXT-DIAGNOSIS.md` (1080 x 1920 px, three lines each); only numbers about them are recorded.

## Answer

- **T1 (white, 5.0 px strokes): the app is right on all three lines**, at 4.5:1 and at 3:1, with the true colour
  typed and with the colour the page estimates. Failing % is at most 0.24 points off and typical at most 0.05.
- **No thin stroke was counted as background on T1.** Some blurred edges were (0.8% to 2.2% of what the app calls
  background), but too few to matter.
- **T2 and T3 have no truth.** The clean photo has a slightly different scale, so whole-pixel shifts cannot
  line it up. T3 has the thinnest strokes (2.4 px) and two wrong colours, so **the hardest case is still not checked**.

## How to run it

    cargo eval-detect --thin-truth <folder>     # 22 s with the build; writes target/detector-eval/thin-truth.json

Boxes: T1's areas file (line 1 is the model's box, lines 2 and 3 are drawn by hand), T2's untouched file and T3's
hand-boxes file. The method is in the header and tests of `thin_truth.rs`:

- **Coverage** of a pixel is (clean - final) / (clean - text colour), the three channels joined by least
  squares, clamped to 0 to 1. It is worked out in the box and 8 px round it.
- **Letter**: coverage of 0.1 or more. **Edge**: within 2 px (Chebyshev) of a letter. **True background**: the rest of the box.
- **True ratio**: the clean pixel against the true text colour. More than 5% under the threshold is a true FAIL.
- **App**: the shipped check on the final picture. "Typed" is the true colour as a given colour. "Estimated"
  is what the page fills in by itself, which is only a High answer.

## 1. Do the pictures line up?

Mean absolute difference per channel (0 to 255) outside the text lines. The boxes and 24 px round them are left out.

| Image | Same size | No shift | Best shift (up to 64 px) | Used |
|---|---|---|---|---|
| T1 | Yes | **0.000** | not needed | Yes |
| T2 | Yes | 5.116 | 3.600 at (1, 3) | **No** |
| T3 | Yes | 4.885 | 3.257 at (1, 3) | **No** |

- **T1's noise level is 0.** Every pixel away from the text is exactly the same. Inside the boxes, the true background
  differs by 0.015 to 0.019 on average and by at most 5, which is JPEG noise next to the letters.
- **Why T2 and T3 fail.** The best shift is not the same everywhere: in small patches it goes from -1 to +2 px from left to
  right and from -2 to +3 px from top to bottom. That is a difference in scale of about 0.3%. Scaling was ruled out for this task.

## 2. T1: true numbers against the app's

Each cell is typed / estimated. All three estimates are `#ffffff`, High, which is the truth.

| Line | | Truth | App | Off by |
|---|---|---|---|---|
| 1 | Typical | 5.38 | 5.38 / 5.38 | 0.00 / 0.00 |
| | Worst point | 3.12 | 3.12 / 3.12 | 0.00 / 0.00 |
| | Failing, 4.5:1 | 16.33%, FAIL | 16.32% / 16.30%, FAIL | -0.01 / -0.03 |
| | Failing, 3:1 | 0.00%, PASS | 0.00% / 0.00%, PASS | 0.00 / 0.00 |
| 2 | Typical | 9.90 | 9.85 / 9.87 | -0.05 / -0.03 |
| | Worst point | 3.81 | 3.81 / 3.81 | 0.00 / 0.00 |
| | Failing, 4.5:1 | 10.74%, FAIL | 10.75% / 10.76%, FAIL | +0.01 / +0.02 |
| | Failing, 3:1 | 0.00%, PASS | 0.00% / 0.00%, PASS | 0.00 / 0.00 |
| 3 | Typical | 11.03 | 11.07 / 11.06 | +0.04 / +0.03 |
| | Worst point | 1.48 | 1.48 / 1.48 | 0.00 / 0.00 |
| | Failing, 4.5:1 | 28.21%, FAIL | 27.97% / 27.99%, FAIL | -0.24 / -0.22 |
| | Failing, 3:1 | 0.03%, PASS | 0.03% / 0.03%, PASS | 0.00 / 0.00 |

Large text was ticked, so the page shows the 3:1 rows: PASS on all three lines, which is right.

What the app counted as background (typed / estimated):

| Line | True background (all of it counted) | Letter pixels | Edge pixels | Failing edge pixels at 4.5:1 |
|---|---|---|---|---|
| 1 | 91,139 | 0 / 0 | 2,072 / 1,822 | 326 / 265 |
| 2 | 88,148 | 0 / 0 | 891 / 723 | 96 / 92 |
| 3 | 74,491 | 0 / 0 | 1,416 / 1,359 | 223 / 218 |

No true background was left out. The edge pixels are more than 2 px from a pixel the app calls text but within 2 px of one with
coverage of 0.1 or more.

## 3. T2 and T3: the app's numbers, without truth

The true colour is `#000000`. None of these can be called right or wrong here.

| Line | Colour | Typical | Worst | Failing, 4.5:1 | Failing, 3:1 | Verdict (the same at both unless given) |
|---|---|---|---|---|---|---|
| T2 1 | typed / estimated | 5.94 / 5.94 | 5.42 / 5.42 | 0.00% | 0.00% | PASS / PASS |
| T2 2 | typed / estimated | 6.77 / 6.77 | 6.18 / 6.18 | 0.00% | 0.00% | PASS / PASS |
| T2 3 | typed / estimated | 7.55 / 7.55 | 6.93 / 6.93 | 0.00% | 0.00% | PASS / PASS |
| T3 1 | typed | 7.57 | 6.60 | 0.00% | 0.00% | CAN'T CONFIRM (`letters_may_be_hidden`) |
| T3 2 | typed / estimated | 6.73 / 6.73 | 5.60 / 5.60 | 0.00% | 0.00% | PASS / PASS |
| T3 3 | typed | 3.76 | 1.04 | 73.76% | 24.85% | FAIL |

T3 lines 1 and 3 have no estimated row: the answer is Low, so the page leaves the colour unset and does not measure the line.

## 4. What the estimator returns

*Place* is where the true colour comes among the colours of the box (5 bits a channel, by number of pixels). The solid-colour
estimate (Method C) looks at the first 8.

| Line | Truth | First colour | Confidence | Right | Place of the truth | Share of the box |
|---|---|---|---|---|---|---|
| T1 1 | `#ffffff` | `#ffffff` | High | Yes | 5 | 5.9% |
| T1 2 | `#ffffff` | `#ffffff` | High | Yes | 5 | 5.2% |
| T1 3 | `#ffffff` | `#ffffff` | High | Yes | 4 | 5.4% |
| T2 1 | `#000000` | `#000000` | High | Yes | 5 | 4.3% |
| T2 2 | `#000000` | `#000000` | High | Yes | 5 | 3.7% |
| T2 3 | `#000000` | `#000000` | High | Yes | 4 | 4.1% |
| T3 1 | `#000000` | `#b3aeb3` | Low | **No** | 3 | 2.0% |
| T3 2 | `#000000` | `#000000` | High | Yes | 12 | 2.0% |
| T3 3 | `#000000` | `#2b4a67` | Low | **No** | 11 | 2.0% |

On T3 lines 1 and 3 black is not among the suggestions the page offers either. This agrees with `docs/THIN-TEXT-DIAGNOSIS.md`.

## 5. Wrong verdicts

**None on T1**, in 12 checks (3 lines, 2 thresholds, typed and estimated). T1's strokes are 5 px wide, so they reach full white and the
2 px band covers most of their blur. No verdict is close: the failing share is either under 0.1% or over 10%.

The page still does not give a verdict on T3 lines 1 and 3 by itself, because the colour is missing.

## Limits

- **One picture, three lines, one font and one colour.** This does not show that thin text is measured correctly in general.
  The known wrong FAILs (`docs/BACKGROUND-AUDIT.md`, defect 1) come from strokes that never reach the text colour. T1 has none.
- **The 0.1 floor.** Fainter ink counts as no text. Where it lies more than 2 px from any letter it is in the true background, but there
  the true ratio uses the clean pixel, so the ink cannot change it.
- **JPEG noise.** Both pictures are saved at the highest quality. Noise moves at most 10 background pixels per line across 4.5:1.
- **The same band on both sides.** True background uses the app's own 2 px distance, so this cannot say whether 2 px is right.
- **White on white.** Coverage cannot be seen where the photo already has the text's colour. No pixel in T1's boxes is within 12 of white.
- **Outside the rules of this task, not used:** T2 and T3 share the same background (identical below the text), so each could be
  the clean photo of the other's lines where the two texts do not overlap. This was only noticed, not measured.
