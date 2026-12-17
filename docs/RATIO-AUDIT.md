# Ratio audit

Run on 2026-12-17, branch `ratio-audit` from `main` (27af848). Read and test
only: no change to `contrasty-core`, the 5% rule or any threshold.

## What was checked

1. Relative luminance, contrast ratio and the pass rule against hand-computed
   values: `crates/contrasty-cli/tests/ratio_audit.rs` (7 tests). They sit in
   the CLI's integration tests so the core is not touched.
2. Every labelled corpus line (17 images, 42 lines) measured on its labelled
   box with the truth colour typed in, default settings:
   `cargo eval-detect --ratio-audit` (one core, about a minute). JSON goes to
   `target/detector-eval/ratio-audit.json`.
3. The page's display of ratios: `web/tests/ratio-display.spec.js`.

Definitions fixed before the corpus run:

- **Near pixel**: a measured background pixel 3 or 4 px (Chebyshev) from a
  text pixel, just outside the 2 px band that is already left out.
- **Blend pixel**: a near pixel within RGB distance 12 of the straight line
  from the truth colour to the area's per-channel median background, at most
  0.9 of the way to the background.
- **One-pixel flip**: one background pixel changing between pass and fail
  flips the 5% rule, or one pixel changing between text and not text flips the
  40% text-share rule.
- **Box moves**: 1 or 2 px left, right, up or down (8 moves per line).

Baseline with the truth typed: 11 PASS, 31 FAIL, 0 CAN'T CONFIRM. For 41 of
42 lines, recomputing typical, worst and failing share from the
classification map with the one truth colour gives the core's numbers exactly
(to 1e-9). The other, `photo-contrast-6.jpg` line 2, is measured against the
text's own gradual colour changes, as designed for a typed colour.

## Defects

1. **A failing ratio can be shown as 4.50:1.** The page formats ratios with
   `toFixed(2)`, which rounds 4.495 to 4.4999 up to "4.50". White text on
   `#807474` (4.4985:1 by hand) gives a row that reads "typical 4.50:1 FAIL".
   WCAG ratios are not rounded: 4.499:1 does not meet 4.5:1. The same
   formatting is used for "Worst point" and for each failing region's worst
   ratio, so a failing region can also read 4.50:1. The failing share already
   has a "just over" guard; ratios do not.
   Test: `web/tests/ratio-display.spec.js`. It fails today (shows 4.5) and is
   marked `test.fail` so the suite stays green; it will report when the
   display is fixed, and the mark must then be removed. Fixed on branch
   `ratio-display-floor`: ratios are now cut down to two decimals
   (`docs/DECISIONS.md` "Showing contrast ratios") and the mark is removed.

No defect was found in the core's luminance, ratio or pass rule.

## Risks (no fix)

1. **Blend pixels just outside the edge band count as background.** Over the
   42 lines, 174,998 of 1,097,917 measured pixels (15.9%) are near pixels and
   6,671 (0.61%) are blend pixels, on 32 lines (10 lines have 100 or more).
   Leaving out the blend pixels raises the typical ratio by up to 0.83
   (`photo-contrast-5.jpg` line 3; 5 lines change by more than 0.01), the worst
   point by up to 0.057, and lowers the failing share by up to 2.65 points.
   It flips one verdict: `photo-text-black.jpg` line 3 goes from FAIL (5.55%)
   to PASS (4.80%); that line is 137 pixels over the limit. Leaving out all
   near pixels (an edge band of 4 px) flips none. Blend pixels lower the
   measured contrast, so they push results towards FAIL, not towards a false
   pass.
2. **One pixel sets the worst point.** On 29 of 42 lines the worst ratio comes
   from a single pixel; the median gap to the next pixel is 0.018 (largest
   0.43). 16 lines have a worst point of 1.00, all of them FAIL anyway. The
   verdict does not use the worst point, only the failing share, so this is a
   display risk: "Worst point" can describe one stray pixel.
3. **Close to the 5% limit.** No line is within one pixel of flipping. The
   smallest margins are 125 pixels (`photo-contrast-small.jpg` line 2, 3,434
   background pixels) and 137 pixels (`photo-text-black.jpg` line 3). The
   nearest to the 40% text-share rule is 1,543 pixels away.
4. **Box moves.** None of the 336 moved boxes changed its verdict. The largest
   change in failing share was 2.47 points (`photo-contrast-5.jpg` line 3,
   already 35% failing). `photo-text-black.jpg` line 3 stays between 5.40% and
   5.71% (FAIL) under every move.
5. **A tight box can make a typed true colour unconfirmable.** Seen in the
   solid-text baseline (`docs/SOLID-BASELINE.md`, branch `solid-baseline`): a
   model box that is 42.8% text pixels is over the 40% text-share rule, so the
   exact colour typed in gives CAN'T CONFIRM, while the page's own estimate on
   the same box passes. No corpus line with its labelled box hits this.

## What is correct

- Black on white is 21:1 (to 1e-12) both ways round.
- `#777777` on white is 4.478089:1 and fails 4.5; `#767676` is 4.542225:1 and
  passes (to 1e-6 of the hand values).
- The sRGB curve switches at 0.04045: grey 10 is 0.003035270 (linear branch)
  and grey 11 is 0.003346536 (power branch), to 1e-9. No 8-bit value lies
  between the WCAG 2.0 value 0.03928 and 0.04045, so both give the same
  results.
- The pass rule is a strict `ratio >= threshold` with no rounding: 4.4999 and
  4.499999999 fail 4.5, 4.5 passes.
- The large-text setting is exactly 3.0: `#949494` on white (3.033470:1)
  passes it and `#959595` (2.995346:1) fails it; 2.9999 fails, 3.0 passes.
- The whole check on a drawn bar agrees: white on `#777777` and on `#959595`
  (large text) FAIL; on `#767676` and on `#949494` (large text) PASS.
- An area fails only when its failing share is more than the limit, and the
  typical (median) and 5th-percentile ratios use linear interpolation; the
  independent recount matches on 41 of 42 lines (the other is explained above).
