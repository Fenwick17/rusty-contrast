# Run log

Investigations, stops and results that do not belong in `docs/DECISIONS.md`.

## 2026-12-15: rotated areas, slice 1 (stopped at step 2, then answered; finished)

Branch `rotation-core`. Done: step 1, the angle-0 parity tests
(`crates/contrasty-cli/tests/rotation_parity.rs`: 35 flat cases, 17 corpus
images, 40 model boxes; they pass on unchanged code, and every output was
saved to compare with the finished slice). Written but not committed:
`AreaMask` with the 45-degree 12-pixel test and tests for quarter turns,
half turns and clipping.

Before: Method C on the 42 corpus lines gives 33 High (32 correct; the wrong
one is `cursive-overlap.jpg` line 1, known), 8 Low (5 correct), 1 None. The
brief's "31 High, 8 Low, 1 None" is the count from before `cursive-overlap.jpg`.
`cargo eval-detect --gradient --real` gives High right 319, High wrong 5, not
High 54.

Stopped because two rules need a choice that the design does not make.

1. **Copy pixels from outside the image.** Section 2 says they "are marked
   outside", but the finder and the estimator have no outside pixel inside
   their rectangle: today they only clip rectangles to the frame. Near an image
   edge the copy's margin (the finder's window plus the reach of its
   surroundings, about 1.25 times the shorter side plus 8 px, and the
   estimator's ring) reaches outside the image, so this cannot be avoided.
   - A. Treat them as pixels beyond the frame are treated today: never text,
     never standing out, skipped by the surroundings, ring, box and candidate
     masks, and outside for neighbours and stroke depth. This follows the
     design, but it adds an outside check to about a dozen grid and finder
     functions, each needing its own test for the mutation run.
   - B. Give them the colour of the nearest image pixel. No new colours and
     almost no finder changes, but they are not marked outside: border pixels
     are repeated outwards and can change what stands out near the edge.
2. **The 30-degree bar fixture.** Boxes have whole-pixel positions, so a 20 x 4
   box always has its centre on a whole pixel and its pixel centres at the same
   offsets wherever it is placed. At 30 degrees the closest centre is 0.013 px
   from an edge, so "no pixel centre within 0.05 px of an edge" cannot be met.
   Of the nearby choices only 20 x 4 at 31 degrees meets it (0.054 px).
   Rounding error is about 1e-15 px, so 0.013 px is still unambiguous.

Also open, not blocking step 3:

3. **A turned box that leaves the image.** The core checks only the unturned
   box today. Section 2 clips the mask to the image; section 3 has the page
   keep a turned box inside the image. Should the core reject a turned box
   whose corners leave the image, as it rejects an unturned one?
4. **The mutation run.** `cargo mutate --full` runs every mutant in all of
   core, not only the changed files, and the standing rules keep mutants on
   GitHub. `cargo mutate` with no flag runs the changed files on a quarter of
   the cores.

**Answered by Adam, 2026-12-15:** 1 A (as beyond the frame); 2 keep 30 degrees
and record that the 0.05 px rule is not met; 3 clip the mask, so the core
checks only the unturned box as today; 4 mutants on GitHub only. Work went on.

5. **Step 4, a pixel centre on the far edge.** Section 2 maps an image pixel
   inside the mask to copy pixel `(floor(u + w/2), floor(v + h/2))`. Edges count
   as inside, so a centre at `u = w/2` maps to column `w`, one past the box's
   last copy column, where the finder has no class (likewise `v = h/2`). This
   happens for every quarter turn of a box with one odd and one even side.
   Asked Adam whether to use the box's last copy column (`w - 1`), which is
   the nearest copy pixel of the box, or leave such pixels unmeasured.
   **Answered by Adam, 2026-12-15:** the last copy column (and row).

Recorded, not asked: section 5's overlap fixture says a pair 0.5 px apart does
not overlap and "the same pair 0.5 px closer does", but 0.5 px closer is
touching, which section 2's rule says is no overlap. The tests follow the rule:
0.5 px apart and touching along an edge or at a corner do not overlap, 0.5 px
into each other does.

Not a question, recorded: the core rejects an angle that is not a finite number
from -180 to 180, by the rule section 1 gives for the areas file.

Also recorded, choices the design leaves open:

- The upright copy is not stored. Each copy pixel is read from the image on
  demand (nearest pixel), so a turned area allocates nothing extra.
- The WASM `estimate_text_colour` keeps its seven arguments and angle 0. A
  turned area is estimated with a new export, `estimate_area_colour(rgba, width,
  height, area_json)`, whose JSON takes an optional `angle`, so the page needs
  no change in this slice.
- The text share of a turned area still divides by `w x h`, the box's own area.

### Result

All seven steps are done, one commit each.

- **Parity:** at angle 0 the report JSON, heatmap, maps, warnings, regions and
  estimates are byte for byte the same as before, for the 35 flat cases, 17
  corpus images and 40 model boxes, after steps 3 to 6.
- **Thin strokes:** `#1a4bd6` exactly at 10, 20 and 30 degrees on the first
  run, from both Method C (High) and the finder. The doubled copy was not
  needed.
- **144-pixel 45-degree fixture:** 4 text, 108 background, 21:1, on the
  one-colour path, as worked out in the design.
- **Corpus after:** unchanged. Method C 33 High (32 correct), 8 Low (5 correct),
  1 None, and its JSON is byte for byte the same; `--gradient --real` High right
  319, High wrong 5, not High 54.

## 2026-12-12: same colour across lines (STOPPED)

The rule was written and committed in `docs/DECISIONS.md` ("Same colour across
lines") before it was run: High estimates within 12 per channel on one image
share one colour. It was written as a web helper with hand-worked unit tests,
measured once on all 16 corpus images, then removed. The threshold was not
changed.

Seven lines changed colour. "From truth" is the largest channel difference.

| Image and line colour | Shared colour | From truth | Median ratio | Failing % |
| --- | --- | --- | --- | --- |
| `flat-contrast-1` `#0208fd` | `#0107fd` | 2 to 2 | 8.552 to 8.571 | 0.00 to 0.00 |
| `flat-contrast-2` `#0208fd` | `#0107fd` | 2 to 2 | 1.767 to 1.771 | 100.00 to 100.00 |
| `photo-contrast-2` `#1b1c1b` | `#1b1b1b` | 1 to 1 | 6.005 to 6.049 | 46.31 to 46.28 |
| `photo-contrast-4` `#fb0102` | `#fc0202` | 3 to 2 | 3.292 to 3.319 | 90.40 to **88.17** |
| `photo-contrast-5` `#f6f7f8` | `#fafafa` | 9 to 5 | 1.381 to 1.420 | 100.00 to 100.00 |
| `photo-contrast-5` `#fefefd` | `#fafafa` | 2 to 5 | 7.287 to **7.024** | 33.84 to **35.24** |
| `photo-text-cyan` `#02d5fd` | `#02d6fd` | 2 to 2 | 2.067 to 2.085 | 100.00 to 100.00 |

| Condition | Result |
| --- | --- |
| 1. `flat-contrast-1.jpg` lines match | Passed |
| 2. No correct High moves outside 16 of the truth | Passed |
| 3. No status changes | Passed |
| 4. No median moves by more than 0.10 | **Failed**: 0.26 on `photo-contrast-5.jpg` |
| 5. No failing percentage moves by more than 1 point | **Failed**: 2.2 on `photo-contrast-4.jpg`, 1.4 on `photo-contrast-5.jpg` |

**Answers before and after are the same:** 31 correct High, 1 wrong High, 11 Low
and 0 None over 43 detected boxes. The wrong High is an 18x8 box on scenery in
`photo-text-cyan.jpg`, not a labelled line. These boxes come from the shipped
model run in Chromium by a test script; its image resize is not identical to
the page's, so a few boxes differ from the page and from the 40-box fixture.

**Why it failed.** Sharing a colour can move a line away from its true colour.
On `photo-contrast-5.jpg` the best white estimate was replaced by a greyer one.

**What this says about the original issue.** On `flat-contrast-1.jpg` the
difference is cosmetic: 0.02 on a ratio of 8.55, with the same result. If it
still looks wrong to users, a display note is safer than changing the colour
that is measured.
## 2026-12-12: weak second suggestion rule (STOPPED)

The rule was written and committed in `docs/DECISIONS.md` ("Weak second
suggestion") before it was run: drop the second candidate when its ring share is
at least half its inside share. It was implemented with hand-calculated unit
tests, measured once, then removed. The threshold was not changed.

| Condition | Result |
| --- | --- |
| 1. Cloud colour dropped on `photo-text-black.jpg` line 1 | **Failed**: `#c8d1da` is still suggested |
| 2. No model box loses the truth colour | Passed: 39 of 40 before and after |
| 3. No stress box loses the truth colour | **Failed**: 336 of 360 before, 334 after |
| 4. Answers and counts unchanged | Passed |

| Set | Correct High | Wrong High | Low | None |
| --- | --- | --- | --- | --- |
| 40 model boxes, before | 31 | 0 | 8 | 1 |
| 40 model boxes, with the rule | 31 | 0 | 8 | 1 |
| 360 stress boxes, before | 270 | 6 | 74 | 10 |
| 360 stress boxes, with the rule | 270 | 6 | 74 | 10 |

The two stress boxes that lost the truth colour are `photo-contrast-5.jpg` line 1
(grown 12%) and `photo-text-cyan.jpg` line 1 (shifted right). In both, the true
text colour was the second suggestion and is also common just outside the box.

**Why it failed.** The cloud sits mostly inside the box on
`photo-text-black.jpg`, so the ring does not show it as background. When a box is
slightly off, real text spills into the ring and looks like background. The ring
is weak evidence in both directions, so another ring threshold is unlikely to
work, and choosing one now would mean choosing it from these results.
## 2026-12-12: text missed on `photo-contrast-1.jpg` (investigation only)

**Finding: the model cannot see very low-contrast text. Size is not the main
cause.** No code was changed.

### What the detector returns

The page returns one box, `253,186,216,97` (score 0.98), around "Text". The
table shows the model's raw output inside each word at the shipped 960x544
input. Contrast is the median WCAG ratio of `#f1f0f5` against the pixels around
the word.

| Word | Highest probability | Pixels over 0.3 | Median contrast | Found |
| --- | --- | --- | --- | --- |
| Text | 1.00 | 48% | 5.02 | yes |
| Over | 0.00 | 0% | 1.69 | no |
| A | 0.95 | 2% | 4.55 (43% of pixels fail) | no, only a fragment |
| Photo | 0.02 | 0% | 1.47 | no |

### Why the boxes are missing

- **Not the post-process.** The probability over "Over" and "Photo" is close to
  zero, so no threshold, merge or unclip change can recover them.
- **Low contrast is the cause.** The letters were recoloured in memory, with
  the same shapes, size, position and photo:

| Letter colour | Result |
| --- | --- |
| Original `#f1f0f5` | "Text" only |
| Red | both lines, full width (433 and 391 px) |
| Blue | all of line 1; "Photo" on line 2 |
| Black | all of line 1; three fragments of line 2 |

- `docs/DETECTOR-EVAL.md` ("Diagnosis: `photo-contrast-1.jpg`") and `CLAUDE.md`
  blame very large text. The red result shows the model can read this size, so
  that explanation should be corrected.
- **Why it matters:** the words the model misses are the ones that fail WCAG
  worst. A user who trusts the list would not see the most serious failures.

### Option A: a second detection pass

| Second pass tried | "Over" | "A" | "Photo" |
| --- | --- | --- | --- |
| 640 px input | joined by a box that covers part of it | found | no |
| 480 px input | no | no | no |
| 1280 px input | no | found | part |
| Contrast filter 1.5x or 2x | no | no | no |
| Four overlapping 768x432 tiles | no | found | part |

- **For:** automatic. Larger inputs or tiles find "A" and a piece of "Photo".
- **Against:** nothing tried finds all three words. Four tiles add about 0.6 s
  to a 0.27 s run on this machine. Tiles also gave a false box on the building,
  and more boxes means more merging rules. A partial box is risky because it
  looks as if the word was checked.
- These are single probes on one image, not a pre-registered experiment. They
  must not be used to choose a setting.

### Option B: prompt the user to draw the box

After every model run, show a short prompt beside the results with an "Add
area" button. Suggested wording: "Is any text missing? Text that blends into
the photo is the most likely to be missed, and the most likely to fail. Add an
area for it."

- **For:** covers every kind of miss, adds no false boxes and no run time, is
  honest, and works by keyboard. Boxes drawn here already get the right colour.
- **Against:** not automatic, so it relies on the user looking. The page cannot
  know that text was missed, so the prompt must always show and may be ignored.

### Recommendation

Do option B first. Consider option A only as a pre-registered experiment on
more low-contrast images, with false boxes counted as well as finds.

### Corpus

No code changed, so before and after are the same: 31 correct High, 0 wrong
High, 8 Low, 1 None on the 40 model boxes; 6 wrong High over the 360 stress
boxes.

## 2026-12-17: three local web images (reproduced, no code changed)

Local-only images L1 (600x600), L2 (600x364), L3 (1920x1080); names are in Adam's notes. Boxes and settings from the areas files. Truth: L1 `#000000` (Adam's eyedropper). L2 and L3 are white, sampled by a throwaway script at thick-stroke centres: L2 `#ffffff` at (148,112) and (180,206), L3 `#ffffff` at (403,485) and (910,519). Run with a scratch program that calls `check_flat_again` and `estimate_area_colour` as the page does, plus an instrumented scratch copy of the core for the outline counts. Differences of 0.01 from the notes (L1-1 worst 1.15 vs 1.16, failing 45.76 vs 45.75%; L2-2 44.95 vs 44.96%) are most likely the browser's JPEG decoder versus the `image` crate.

| Area | Colour | 4.5:1: typical / worst / failing / status | 3:1: failing / status |
|---|---|---|---|
| L1-1 | `#000000` estimated | 4.78 / 1.15 / 45.76% / FAIL | 18.22% / FAIL |
| L1-2 | `#000000` typed (page: none, Low) | 13.94 / 5.35 / 0% / PASS | 0% / PASS |
| L2-1 | `#fcfcfa` estimated | 4.88 / 1.00 / 42.39% / FAIL | 26.19% / FAIL |
| L2-2 | `#fbfcfa` estimated | 5.19 / 1.16 / 44.95% / CAN'T CONFIRM (`looks_outlined`) | 28.26% / same |
| L2-2 | `#fbfcfa` typed | same / FAIL | 28.26% / FAIL |
| L3-1 | `#fbfbf7` chosen, box unticked / ticked | 1.77 / 1.00 / 63.29% / FAIL / CAN'T CONFIRM (`outlined_fill_fails`) | 58.31% / same |

**1. FAIL beside a passing "typical" (L1-1, L2-1).** The numbers are right. "Typical" is `median_ratio`, the median over background pixels; the verdict is `failing_pct > max_failing_pct` (5), in `flat.rs` `measure` and `area_status`. With 42 to 46% of the background under 4.5:1 the median sits just above 4.5, so the two agree. The page does not show the reason. Proposed wording: "FAIL: 46% of the background next to the text is below 4.5:1 (at most 5% may be)." Large text changes no verdict on these images.

**2. A translucent band beats thin black text (L1-2).** The notes' hypothesis is wrong. Black (`#040505`, bucket rank 4, 7.9% of the box) passes the line test (8 components, fill 0.079 against the line's own box, floor 0.05). It is the third kept candidate: `#dce3e4` 0.129, `#edefef` 0.104, black 0.073 (`#cfd2d2` 0.127 was removed as a blend). The band fills the box but not the ring (ring median `#9b9da3`), so "inside minus ring" scores it like text. A box tightened to the black letters (108,394,386,68) still ranks black third (0.099, 0.085, 0.079). Only two options are shown, so black is never offered. Options: offer the darkest or lightest valid candidate as well (one more button, it can be wrong); a pick-from-image control (needs a keyboard route, e.g. arrows move a sampler and Enter picks, plus the hex as text). The fill ratio is already judged against the line's own box.

**3. The outline check fires on inline lettering (L2-2).** In `text_finder.rs` `hugged`, pixels that stand out 1 to 3 px from the text, with brightness more than 40 outside the range between the text and its surroundings, count as "own". More than 20% of the text pixel count means an outline; a mean direction of 0.70 or more means a shadow. L2-2 has 1,457 own pixels for 5,547 text pixels (26.3%), mean direction 0.35, and all are darker than the text. Only 108 lie between letter pixels (the stripes); without them it is still 24.3%. So a dark fringe all round the letters triggers it, not the stripes. L2-1 is 18.1%, just under. `check_estimated` turns `looks_outlined` into neither pass nor fail. Typing the same hex skips that path, so the area becomes FAIL. That is how the code is meant to work (an estimate is checked, a typed colour is trusted), but the message "set the text colour yourself" reads wrongly when a colour is already shown. Proposed wording: "The text seems to have an outline, shadow or glow, so the estimated colour cannot be confirmed. If it has none, confirm the colour to measure it as given."

**4. Worst points (L2).** L2-1 1.00 at (453,115), `#fdfcfa`: inside a near-white, letter-sized shape (9x33 at 451,111) touching a stroke, so most likely part of a letter that the finder left as background. Which rule dropped it was not traced. Of 5,724 failing pixels, 225 are near-white (4%) and 289 lie between letter pixels (5%); the remaining 91% is mid-tone background really below 4.5:1, so the FAIL stands. L2-2 1.16 at (151,178), `#edebdc`: a blurred letter edge just past the 2 px edge radius. The red regions are these same failing pixels.

**5. Low on white text with a drop shadow (L3).** `#fbfbf7` scores 0.126 and `#e3dbce` 0.110, a margin of 1.15x against the 2x needed. The beige forms lines only at x 846 to 1544, where the haze lies; it is split into letter-like pieces by the white letters. `#e9e5d8` (0.116) was removed as a blend (distance 11.4, limit 12). The finder found no text, so Method C's Low stands.

**Outline and shadow policy (L2, L3).** The notes say 5c.2-4 was never decided. `docs/DECISIONS.md` "Outlined text (2026-12-12)" decides it: the area is measured but never passes or fails. The tick changes only the status and the message, not the numbers. The fill is compared with every non-text, non-edge pixel, shadow and outline pixels included. WCAG 2.2 Understanding 1.4.3, note 5 to "contrast ratio": a narrow border is used as the letter; a wide border that fills the inner details acts as a halo and is background. Shadows are not mentioned. Options: (a) fill against the background only (strict, ignores the effect); (b) the effect as part of the letter, for a narrow border; (c) fill against the effect where they touch, for a halo; (d) the better of (a) and (b). How often it matters: 4 of the 17 corpus images and 2 of these 3 have such effects, so it is probably common for thumbnails.

**Not reproduced.** L2 "Found 4 lines" with 2 areas: `foundMessage` counts lines added plus lines skipped, and none were skipped, so 4 areas were added and 2 were removed afterwards (Adam to confirm; the model was not run). Large-text hint: the text in all three images is large, but 3:1 changes no verdict here.

## 2026-12-17: solid-text baseline and ratio audit (two phases, finished)

Unattended run; "master" was read as `main`. Nothing was merged or pushed.

**Phase A, branch `solid-baseline`** (commit dcffeca): `docs/SOLID-BASELINE.md`
and `cargo eval-detect --solid-baseline <folder>`. Two full-size photos, H1
(DSC09737) and H2 (DSC09480), 12 solid lines, the model's own boxes. Ran: the
eval tool once (10 s) and Find text once in Chromium with a temporary spec
(not committed). Result: 12 of 12 lines found, no extra boxes; 11 High, all
correct; 1 Low with the truth second; no wrong High, no None. With the truth
colour typed, every verdict matches the page's, except one tight box (42.8%
text) that gives CAN'T CONFIRM while the estimate passes. Nothing failed
because of size (about 23 MP each; Find text 3.8 s and 4.5 s). One reading
logged there: the first matching rule was wrong and was replaced before use.
That branch's RUN-LOG entry has the details.

**Phase B, branch `ratio-audit`** (commit e7537e1): `docs/RATIO-AUDIT.md`.
Ran: 7 new Rust tests (all pass: luminance, ratio, 0.04045, 4.4999 below 4.5,
3.0 large text), `cargo eval-detect --ratio-audit` over 42 corpus lines (56 s,
one core), and one new Playwright spec. Found one defect: a failing ratio of
4.495 to 4.4999 is shown as "4.50:1"; its test is marked `test.fail` and is
not fixed. Risks recorded, no fix: blend pixels just outside the edge band
flip one corpus verdict (`photo-text-black.jpg` line 3, FAIL to PASS if left
out); the worst point is one pixel on 29 lines; no one-pixel flips; no flips
over 336 moved boxes.

Not run: the full `cargo web-test` suite and the GitHub mutation workflow (no
core change on either branch). Nothing stopped.

## 2026-12-17: rule S for the typed-colour text-share limit (stopped)

Branch `confirm-limit-test` from `main`. Pre-registered in
`docs/CONFIRM-LIMIT-NOTE.md` (commit 5183965) before the run; results there.
New evaluation flag `cargo eval-detect --confirm-limit <folder>`; no core change.
Ran once: 42 corpus lines and 12 H1/H2 lines, truth and background typed
(108 checks), 54 s. With the limit off, 6 of 54 background-typed cases become a
false PASS. Rule S turns H2 line 1 into a PASS but leaves 4 false PASS
(the stroke test accepts the background between large letters), so it fails
conditions 2 and 3 and is rejected. Stopped after one round as agreed.

## 2026-12-18: background audit

Branch `background-audit` from `main`. Results in `docs/BACKGROUND-AUDIT.md`; method
committed before the runs. New evaluation flags `--background-audit <folder>` (378 checks, 27 s)
and `--background-audit-sets` (1,200 checks, 48 s; run
`python3 tools/detector-eval/background-truth.py` first). No core change. Found three
defects that push towards a wrong FAIL, each with a test marked `should_panic`; not fixed.

## 2026-12-18: text of one colour against the typed colour (round 1, stopped)

Branch `one-colour-comparison`. Design in `docs/archive/BACKGROUND-FIX-DESIGN.md` (2A), pre-registered in
`docs/DETECTOR-EVAL.md` "Background compared with a blurred stroke" before the run; full result there.

- `--background-audit-sets` (1,200 checks): wrong FAIL 34 to 32 (limit 31, so the rule is missed by
  one), wrong PASS 4 to 4, correct PASS 374 to 376, correct FAIL 389 unchanged. Three wrong FAILs fixed, one new.
- `--gradient --real` (378 boxes), fix and `main`: every line is the same.
- Not run: `--background-audit` (box sizes) and the three held-out sets, because the round had already failed.
- The code is reverted, so `crates/`, `web/` and `tools/` are the same as on `main`. The audit's tests stay marked.

Stopped after round 1 as agreed. Nothing was tuned.

2026-12-18, branch `thin-text-diagnosis`: diagnosis finished (`docs/THIN-TEXT-DIAGNOSIS.md`, scripts `node/thin_text.mjs`, `thin-text.py` and `thin-text-variants.py` in `tools/detector-eval`); lines are missed when thin letters lie on an uneven background, not by stroke width alone, and hairline colours fail because they fill under 5% of the line. Readings taken: the model ran in Chromium with the app's own WASM, because the evaluation tool shrinks pictures in another way; T1 line 1 and T2 have no hand-drawn box, so a region round their text was used; a small check with changed copies of T1 and T3 was added to separate the causes.

## 2026-12-18: unattended queue of two diagnoses (summary)

- **Ran, A:** `edge-band-diagnosis`, all four steps. Its document, evaluation flags and log line are on that branch only.
- **Ran, B:** `thin-text-diagnosis`, all seven steps. Its document and scripts are on this branch.
- **Stopped or failed:** neither task. Two commands were started again. The first edge band run ended with an error because a
  6 px band left one small box with no background; that is now recorded as a result. The drawn-set run started with it was
  stopped and run again in full.
- **Not changed:** the core, the model, the settings, the tests and `tests/corpus`. Nothing was merged or pushed.
- **Not run:** `cargo web-test` and the mutation tests, because no app code changed. Formatting, clippy and the tests of the evaluation
  workspace passed on branch A; branch B adds only scripts.
- Both branches add lines at the end of this file, so the second one to be merged will have a small conflict here.
2026-12-18, branch `edge-band-diagnosis`: diagnosis finished (`docs/EDGE-BAND-DIAGNOSIS.md`, flags `--edge-band` and `--edge-band-sets`); 75% of the failing pixels of `photo-text-black.jpg` line 3 are 5 px or more from any letter, so they are picture and not blur, and a 3 or 4 px band changes none of the 54 verdicts. Readings taken: the blend test is used at every distance with the ratio audit's limits; `truth.md` now holds notes for other photos, so the evaluation tool skips entries without numbered lines.

## 2026-12-18: a fail that rests on blurred strokes (E1 round 1, 1B, stopped)

Branch `fix-defect1` from `main` (20fbf19). Pre-registered in `docs/DETECTOR-EVAL.md` before the run; full result there.
**The rules did not all hold**, so it does not ship.

- `--background-audit-sets` (1,200 checks): wrong FAIL 34 to **30, limit 24: the rule is missed by 6**. 6 correct FAILs and no correct
  PASS lost (limit 7 each). No check became PASS; the same 4 wrong PASSes.
- `--background-audit` (378 checks) and `--gradient --real` (378 boxes): no verdict changed.
- `the_strokes_of_a_letter_are_not_background` held with the change. Its `should_panic` mark is back, because the defect is.
- Not run: the three held-out sets, because rule 1 failed.
- The code (commit `58b74fc`) is reverted, so `crates/`, `web/` and `tools/` are the same as on `main`. Formatting, clippy, `cargo test --workspace` and both WASM builds pass; `cargo web-test` was not run, because no page or core code changed.
- Readings taken: a stroke may be joined through the margin round the box and through the 2 px edge band; if nothing is left to measure, the FAIL stays.
- Noticed: the page's text for `too_close_to_call` says "set the text colour yourself", which is wrong advice when the colour was
  typed. Any later version of this change needs its own wording.

Stopped after round 1 as agreed. Nothing was tuned.

## 2026-12-18: unattended queue, thin truth and defect 1 (summary)

- **Ran, task 1:** branch `thin-truth-check`. On T1 the app is right on all three lines, at 4.5:1 and 3:1, with the typed and the estimated
  colour; failing % is at most 0.24 points off. Its document (`docs/THIN-TRUTH-CHECK.md`), evaluation flag and log line are on that branch only.
- **Stopped, part of task 1:** the truth for T2 and T3. Their clean photo has another scale (about 0.3%), so no whole-pixel shift lines it up.
  Their app numbers are recorded without truth, so the thinnest strokes (T3) are still not checked.
- **Ran and failed, task 2:** this branch. 1B missed its main rule and is reverted.
- **Not changed:** the core, the page, the thresholds, the tests and `tests/corpus`. Nothing was merged or pushed. No mutation run.
- Both branches add lines at the end of this file, so the second one to be merged will have a small conflict here.
2026-12-18, branch `thin-truth-check`: measured thin text against its clean background (`docs/THIN-TRUTH-CHECK.md`, flag `--thin-truth <folder>`). T1 lines up exactly and the app is right on all three lines. T2 and T3 were skipped as the rules say: the best whole-pixel shift leaves 3.6 and 3.3 levels against T1's 0, because the clean photo has another scale. Readings taken: the three channels are joined by least squares; coverage is also worked out 8 px round the box, so a letter cut by the box makes an edge inside it; all lines were checked at both 4.5:1 and 3:1, because all three files have Large text ticked; a Low estimate is not measured, because the page leaves that colour unset.
2026-12-18, branch `thin-sweep`: sweep finished (`docs/THIN-SWEEP.md`, flag `--thin-sweep`, script `thin-sweep.py`); every size is found, measuring gives a wrong FAIL at 4.5:1 from 1.20 px strokes down, and the estimator gives no colour at 3.00 and 2.40 px and a wrong High at 0.72 px. Readings taken: local `main` was behind GitHub and lacked the thin-truth-check tool, so the branch was fast-forwarded to `origin/main`, which has it (PR 81); "text-coloured" for the hand-style box means a coverage of 0.5 or more, because at 60 px almost nothing reaches black.
2026-12-19, branch `thin-sweep-diagnosis`: diagnosis finished (`docs/archive/THIN-SWEEP-DIAGNOSIS.md`); four causes: the dot of one letter counts as a patch and as no letter (250 and 200 px), a blurred stroke's colour replaces the typed one (100 px), strokes are measured as background and half-ink strokes are read as the text colour (60 px); JPEG plays no part in these files. Readings taken: "distance to text" is to the nearest pixel the app counted as text; the finder's steps were printed from a scratch copy of the core that is not committed; the JPEG effect was also measured on copies saved again in memory, because the files themselves are quality 100.
2026-12-24, branch `outline-option-c`: round 1 of the outline experiment on the development set ("Text with an outline, shadow or glow" in `docs/DETECTOR-EVAL.md`). With 24 px every rule that was run holds; 48 px misses rule 3. Outside the judged rules, 52 of 144 wide checks are wrong PASSes, all outlines half a letter high. Not run: the held-out set, the real pictures, and the two patch sets in full (over 20 minutes; a sample was compared). No step was stopped.
2026-12-24, branch `sure-gradient-word`: fix 3 of `docs/archive/SURE-VERDICT-DESIGN-2.md`, round 1 ("A typed gradient compared with the next word" in `docs/DETECTOR-EVAL.md`). Missed: 11 of the 42 stay wrong FAILs, 15 numbers changed with the whole line in the box, and 10 right FAILs were lost on the photo gradP1-v. The code is reverted, the held-out set was not drawn, and no step was stopped. A second round, or none, waits for Adam.
2026-12-24, branch `outline-held-out`: the held-out set of the outline experiment, scored once ("The held-out set: result" in `docs/DETECTOR-EVAL.md`). FAIL misses rule 2 (2 wrong FAILs on text rescued by a solid outline, none allowed). PASS holds in every rule that was run (0 wrong PASSes of 1,260). Rule 5 was not run: the areas files of the real pictures have no ticked box and no typed colour. No step took over 20 minutes.
2026-12-25, branch `outline-held-out`: rule 5 of the outline experiment, run once on 12 real areas with Adam's hand answers. It holds: no PASS. The two areas that should PASS stay CAN'T CONFIRM (text over 40% of the box). The older note above about the areas files was true of copies that were saved again later on 2026-12-24.
2026-12-25, branch `small-letter-pass-diagnosis`: PASS by letter height (`docs/archive/SMALL-LETTER-PASS-DIAGNOSIS.md`). Both lines of `photo-contrast-small.jpg` (21 and 22 px) are 6.88:1 against the plain blue, so the hand answer FAIL needs another look. A 24 px minimum would lose 2,678 right typed PASSes to stop 525. The first run used a newer JPEG decoder than the evaluation tool and was thrown away.
2026-12-25, branch `outline-pass-page`: option C's PASS wired into core, WASM and the page. Compared with `main` on the 42 corpus lines and a sample of the outline, gradient, sky, shadow, patch and neighbour development sets, each typed, estimated and ticked: 2,472 checks, 2,321 identical. The other 151 are ticked areas in a typed colour that now PASS, with every number the same; none of them goes against the truth of its set. 9 of the 151 are corpus lines, none with a real outline.
2026-12-25, branch `rotated-boxes-build`: turned boxes, round 1 on `slant-dev` ("Turned boxes from Find text" in `docs/DETECTOR-EVAL.md`). Missed at both thresholds: 146 of 155 angles within 2 degrees (148 needed), and one line of rule 3c. All misses are the script font. At 3 degrees four corpus images change too. Every other rule holds. The held-out set was not drawn, and no step was stopped. The first scoring attempt found no maps, because step 2's had been deleted; they were made again.
2026-12-25, branch `rotated-boxes-build`: turned boxes, round 2, 5 degrees only. All rules held on `slant-dev`; on `slant-held-out`, scored once, serif (55 of 60) and script (29 of 36) missed the 95% angle rule and one line missed rule 3c. The turning code is taken out (last in a31d6ea) and there is no round 3. No step was stopped.
2026-12-26, branch `gradient-word-diagnosis`: stopped before any measurement (`docs/archive/GRADIENT-WORD-DIAGNOSIS.md`). The docs give only totals for the 11 wrong FAILs of the gradient fix, round 1, not a list, and no evaluation flag reports which letters were found in a typed gradient. Two decisions wait for Adam. No long step was run.
2026-12-26, branch `gradient-word-diagnosis`: finished after Adam's two answers (`docs/archive/GRADIENT-WORD-DIAGNOSIS.md`). All 11 have one cause: the end of the typed gradient is searched for no further than half a box past the box, and the real end is further away. Readings taken: the last commit of PR 130 has the code reverted, so d673306 was read; the other fading `word` boxes of the same set were printed too, for comparison. No step took over 20 seconds, so the 20-minute guard was never near. The scratch worktree is deleted.
2026-12-26, branch `gradient-limit-costing`: counted what CAN'T CONFIRM at the gradient search limit would cost (`docs/archive/GRADIENT-LIMIT-COSTING.md`). It removes all 42 wrong FAILs (and all 11 of round 1), and loses 13 of 1,909 right FAILs and 163 of 1,949 right PASSes. The 20-minute guard was set on every run and never reached: the longest took 3 min 36 s, on 2 of 16 cores, and no run used all cores. The scratch worktree is deleted.

## 2026-12-28: "Add area" and "Add missing text" (report before the change)

Branch `ui-add-area-buttons`, page only. Measured in headless Chromium on the 400x200 fixtures, with a stub in place of
the model. Both buttons run the same function, so every answer is the same for both unless it says otherwise.

- **Name and description.** "Add area" and "Add missing text". Neither has a description.
- **Where the box lands.** With no areas: the whole image (0,0 400x200). Otherwise the first free place from the top left,
  30% of the width by 15% of the height (120x30), then smaller sizes down to 5%.
- **Selected and open.** Yes, the new area is selected and its card is open.
- **Scrolled into view.** No. At 320 px wide the prompt button leaves the new box above the window.
- **Focus.** Stays on the button. **Announced:** nothing. About a second later the estimate may say
  "Area 1: could not estimate the text colour. Set it yourself.", which is the first sign of a new area.
- **No free space.** A box over the whole image is added on top of the others, with no message.
- **Several clicks.** After a search: 0,0 then 120,0, no overlap. Before a search: every click adds another box over the
  whole image, so all of them overlap, and nothing says so until two of them have a colour.
- **Before any search.** Only "Add area" shows. The prompt box shows after a search or while there are areas.
- **While a search runs.** The area is added. When the search ends, focus moves to the Result heading or to "Find text",
  and another area can be selected, even if the user is moving the new box. After a click before the search, every found
  line overlaps the whole-image box, so none is added.
- **Keyboard only.** Works after finding the box: one Shift+Tab from the prompt button, more tabs from the header. Arrow
  keys then move it and Shift with them resizes it. A whole-image box cannot move until it is made smaller.

Reasons to go past the defaults of the task:

1. The first area must be a small box too. A box over the whole image cannot be moved with the arrow keys, and leaves no
   place for a second click. This replaces "The first still covers the image" in `docs/DECISIONS.md`.
2. A search that ends must leave the focus and the selected area alone while the user is on a box, because the focus is
   now there after a click.

## 2026-12-28: "Make the box larger" removed, and blank gaps in the area card (report only)

Branch `remove-make-box-larger`, page only. The button of PR 150 is gone; the reasons are in `docs/DECISIONS.md`.

**The gaps are reproduced, and not fixed here.** `photo-contrast-4.jpg`, one area turned by 1 and 5 degrees, a check held back by 1.5 to 2.5 s.

- **Cause:** `holdPlace` in `web/main.js`. When an area loses its result while one of its own controls has the focus, the card keeps the old
  height as `min-height`, so the field in use does not move. A drag on the image leaves the focus in the card, so it does this too.
- **Above "Text colour":** the empty result keeps the height of the old sentence, 86 px (47 px after a FAIL).
- **Above "Position, size and angle":** the figures keep 102 px for one line, "No result yet." When there were no figures, that line adds 40 px.
- **Not a layout shift there:** after a FAIL nothing in the card moved. The shifts measured, 0.013 to 0.023 each way, come mostly from the
  overall result above the list, which loses and regains lines. With the focus on the box in the image no room is kept: "Text colour" moves up 57 px and back.
- A turned box is not needed for it. The room shows only while a check takes more than 500 ms, and goes when the result returns.

## 2026-12-29: image size limit (slice image-size-cap)

Branch `image-size-cap`, page only. No step reached the 20-minute guard.

- **One load path.** `web/main.js`, the `change` event of the file input, which calls `decodeImage` in `web/image-file.js`. A file dropped
  on the input takes the same path. There is no drop or paste handler, and an areas file never opens an image.
- **Real files, Chromium only.** 8001x8000 JPEG, PNG, AVIF, WebP and BMP were refused in 33 to 156 ms. 8000x8000 PNG and JPEG loaded in under 1 s.
- **Not checked.** Firefox and Safari, a real iPhone photo, and running out of memory for real. The words that count as "out of memory" come from
  known browser messages; a browser that says something else gets the general message. The HEIC reader gives no such reason when it runs out.
- **Known.** A check that was already running when a file is refused clears the message when it ends, as it does for every other error.
- **Two tests changed on purpose.** An image the worker cannot read no longer replaces the one there is (`stale-results.spec.js`). "Not checked:
  the image could not be read." now shows only when the checker loaded late (`not-checked.spec.js`, same assertion, reached that way).

## 2026-12-30: no errors while a colour is typed (slice ui-colour-field-typing)

Branch `ui-colour-field-typing`, page only. No step reached the 20-minute guard.

- **Two instructions disagreed.** The brief wants an error, with `aria-invalid`, after leaving the field with "12". The page changed it
  back to the last valid colour, and tests said so. The brief was followed: "12" stays. The changed tests are listed in the pull request.
- **Half a pixel at 320 px.** The overall result is a line shorter without a result, and scrolling makes up for whole pixels only. It now
  keeps its height while a colour is typed.
- **Known.** A blank gap stays in the open card while an error waits to be corrected, because letting it go would move the card.

## 2026-12-30: security headers and launch basics (slice launch-basics)

Branch `launch-basics`, page and config, plus the file list of `cargo site`. No step reached the 20-minute guard.

- **Blocked by the policy at first:** the inline styles, the `blob:` worker that checks for module workers, and the `blob:`
  scripts of the model runtime. The last one made Find text fail. The app was changed, not the policy.
- **A worker's import from `blob:` is not in the page's console.** Only an event inside the worker says so, so the test
  listens in the workers too.
- **Not checked:** the headers and the 404 page on Netlify itself, and Firefox and Safari.

## 2026-12-30: restyle (slice restyle-1)

Branch `restyle-1`, page only. No step reached the 20-minute guard.

- **The mockup image did not reach the session.** The page was built from the written values and layout in the brief.
- **Layout shift was worse at first** after an image was opened (0.34 to 0.36 at 1440 px), from the extra padding. Slimmer chips, a
  smaller hint and a taller empty box on phones fixed most of it. The rest came from the unseen image status jumping across
  the page, as it did before. Now, opening an image and three areas: 0.34 to 0.17 at 1440 px, 0.58 to 0.54 at 768 px and 0.44 to
  0.36 at 320 px. The empty page: 0.003 to 0.002, 0.005 to 0.005 and 0.
- **"100.00%" was cut off** in the new figures box at 320 px. The columns are now as wide as their text there.
- **Checkboxes stay 24 px.** The mockup has 20 px, but two tests ask for at least 24 px, and an assertion is never loosened.
