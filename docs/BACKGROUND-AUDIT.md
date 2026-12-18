# Background audit

Run on 2026-12-18, branch `background-audit` from `main` (265a452). Read and test
only: no change to `contrasty-core`, the 5% rule or any threshold.

## Method (fixed before the runs)

**Box sizes** (`cargo eval-detect --background-audit <folder>`). Lines: every
labelled corpus line on its labelled box, and the H1/H2 lines on the model boxes
of their areas files (matched as in `docs/CONFIRM-LIMIT-NOTE.md`). The truth
colour is typed (`estimated: false`), with the settings the earlier audits used.
Width and height are both multiplied by 0.7, 0.8, 0.9, 1.0, 1.1, 1.2 and 1.3
about the centre of the box, rounded, and clipped to the image. Recorded:
typical, worst point, failing %, verdict. A change is always against size 1.0.

**Why a verdict changed.** The measured background pixels of the two sizes are
compared: *came in* (outside the old box), *went out* (outside the new box) and
*reclassified* (in both boxes, but counted at only one size). Failing pixels that
came in or went out get the first group that fits: inside the labelled box of
another line; within 2 px of a text-coloured pixel outside the box (a cut letter);
3 or 4 px from a text pixel; within 32 per channel of the text colour; other picture.

**Cut letters.** At every size, the measured pixels within 2 px of a text-coloured
pixel just outside the box are counted, and the verdict is worked out without them.

**Drawn sets** (`--background-audit-sets`). 200 cases of each of `gradient-dev`,
`sky-dev` and `patch-dev` (sharp pictures only), as PNG and JPEG, with one of the
text's true colours typed. Truth comes from Python, not from the app: pixels more than 2 px
from the drawn letters, against the true text colour. For `gradient-dev` it is the
stored truth (letters are mask over 0.5). The other two do not store a mask, so
`tools/detector-eval/background-truth.py` draws it again (letters are mask over 0) and
stops if the mask does not fit the stored picture exactly.

## Which pixels are background

All in `crates/contrasty-core/src/flat.rs` unless named.

- **Only the box is measured, never a ring.** The ring round the box
  (`text_colour.rs`) is used to estimate the colour. A typed colour does not use it.
- **One-colour route** (`classify_area`, line 1137; used when the finder adds nothing):
  a pixel within 12 per channel of the text colour is text (1153); any other pixel within
  2 px (Chebyshev) of a text pixel *inside the box* is edge and left out (1164 to 1175);
  **everything else in the box is background**, against the typed colour.
- **Followed route** (`measure_found`, 835; used when the finder adds at least 8 pixels,
  728): text is what the finder followed. A pixel more than 2 px from it is background, compared
  with the text colour *read next to it* (`text_finder.rs` `describe`, 861 to 884),
  also when a colour was typed. Text up to the margin outside the box (a quarter of the
  shorter side, at least 8 px, 258) also makes edges.
- **Pixels matching the text colour are always text**, also when they are background.
  Only a much thicker patch turns a pass into CAN'T CONFIRM (684).
- **There is no blend removal in the measurement.** The 2 px band is the only protection
  against blurred letter edges. The blend rule belongs to the colour estimate.
- Failing % is failing background over all background in the box (927), so every
  background pixel counts the same, however far from the letters.

| Not background, but can be counted | Real background, but can be left out |
|---|---|
| Letters or strokes that never reach the typed colour (defect 1) | Background of the text's colour, also behind letters (risk 2) |
| Text in another colour, or another line | Background the finder follows as text (defect 3) |
| An outline, shadow or glow wider than 2 px | The 2 px band: narrow gaps and the inside of small letters |
| Blurred edges 3 or 4 px out (`docs/RATIO-AUDIT.md`) | The 2 px band round specks of the text's colour |
| A panel or object in the box but not behind the text (risk 1) | Anything just outside a tight box |
| The edge of a letter cut by the box, on the one-colour route (risk 3) | |

## Box size

54 lines (42 corpus, 12 H1/H2), 378 checks. At size 1.0: 12 PASS, 41 FAIL,
1 CAN'T CONFIRM. **6 lines change verdict** at some size (12 of the 324 resized checks):
2 corpus lines and 4 H1/H2 lines. No FAIL becomes a PASS.

| Size | PASS to FAIL | PASS to CAN'T CONFIRM | FAIL to CAN'T CONFIRM | CAN'T CONFIRM to PASS |
|---|---|---|---|---|
| 0.7 | 1 | 1 | 1 | 0 |
| 0.8 | 1 | 0 | 1 | 0 |
| 0.9 | 0 | 0 | 1 | 0 |
| 1.1 | 0 | 0 | 1 | 1 |
| 1.2 | 0 | 0 | 1 | 1 |
| 1.3 | 2 | 0 | 1 | 1 |

- Largest change in typical: +4.19 (`photo-contrast-5.jpg` line 3, size 0.7, 6.52 to 10.72).
- Largest change in failing %: +25.47 points (`photo-contrast-small.jpg` line 2, size 0.8;
  defect 3). Largest without a defect: +18.91 (H2 line 4, size 1.3).
- The median line moves by at most 0.07 in typical and 0.08 points in failing %.
- The worst point moves most, by up to 12.84 (H2 line 1, size 0.7). It is often one pixel.

Failing % at each size (bold is over the 5% limit) and the verdict:

| Line | 0.7 | 0.8 | 0.9 | 1.0 | 1.1 | 1.2 | 1.3 |
|---|---|---|---|---|---|---|---|
| `flat-contrast-1.jpg` 1 | 0 pass | 0 pass | 0 pass | 0 pass | 0 pass | 1.96 pass | **6.09** fail |
| `photo-contrast-small.jpg` 2 | **14.12** fail | **26.84** fail | 0 pass | 1.37 pass | 3.55 pass | 4.99 pass | **5.41** fail |
| H1 2 | 0 can't | 0 pass | 0 pass | 0 pass | 0 pass | 0 pass | 0 pass |
| H2 1 | 0.07 can't | 0 can't | 0 can't | 0 can't | 0 pass | 0 pass | 0 pass |
| H2 4 | 0.46 can't | 0.76 can't | 3.92 can't | **11.33** fail | **19.13** fail | **25.40** fail | **30.24** fail |
| H2 6 | **37.10** fail | **35.55** fail | **35.21** fail | **35.32** fail | **28.32** can't | **34.76** can't | **40.02** can't |

Why:

- **`flat-contrast-1.jpg` line 1:** a black panel starts just below the line and holds line 2.
  All 4,417 failing pixels that came in are that panel. It is not behind line 1.
- **`photo-contrast-small.jpg` line 2, larger:** 335 failing pixels of the photo round the
  line came in, none next to a letter. It is 5.41% at 1.3 and 4.99% at 1.2.
- **`photo-contrast-small.jpg` line 2, smaller:** nothing came in. At 0.8 the finder took
  1,022 pixels that were background at 1.0 as text (text went from 525 to 1,547 px in a smaller box), and
  the background left was compared with their colours. Defect 3.
- **H1 line 2 and H2 line 1:** nothing fails enough to matter. Only the 40% text-share limit moves:
  42.8% text at 0.7 for H1 line 2; 42.8% at 1.0 and 35.0% at 1.1 for H2 line 1.
- **H2 line 4:** the failing background is round the word, not between its letters. Of the
  failing pixels lost at 0.9, 4,221 of 4,341 are picture away from any letter. The share drops
  under 5%, and 59.6% text then stops a pass.
- **H2 line 6:** always over 5%. From 1.1 the finder takes 54,854 background pixels as
  text (43,716 of them failing), and calls it a steep gradient. Defect 3.

## Drawn sets against the true background

600 cases, 1,200 checks. "Confirmed" is PASS or FAIL.

| Set | Confirmed | Typical within 0.1 / 0.5 | Failing % within 1 / 5 points | Wrong FAIL | Wrong PASS | CAN'T CONFIRM |
|---|---|---|---|---|---|---|
| gradient | 347 | 160 / 266 | 251 / 289 | 3 | 2 | 53 |
| sky | 377 | 315 / 371 | 330 / 363 | 9 | 0 | 23 |
| patch | 77 | 33 / 64 | 31 / 45 | 22 | 2 | 323 |

- **Wrong FAIL, 34.** In all 22 patch cases the failing pixels are letter strokes or their
  edges, none true background (defect 1). In 5 sky cases and 1 gradient case
  the same pixels pass against the typed colour, so only the colour read next to them fails
  (defect 2). Of the other 4 sky cases, 3 are JPEGs where letter pixels and their edges are most of what fails
  and 1 mixes both. The other 2 gradient cases are one gradient text
  checked against one typed colour, with something of nearly its colour behind it.
- **Wrong PASS, 4.** Two are at the limit (5.2% and 5.6% true, 4.7% and 3.3% measured). Two
  are 10 px text with four hidden letters (18.4% and 8.6% true, 0.2% and 4.5% measured), the
  gap already recorded in `docs/DECISIONS.md` "Letters hidden by their own colour".
- **Left out.** On the patch pictures with hidden letters 8.2% of the true background is left
  out, nearly all because it has the text's colour. On the sky pictures it is 0.4%.

## Defects (not fixed)

Tests in `crates/contrasty-cli/tests/background_audit.rs`, marked `should_panic` so the suite
stays green. They report when the defect is fixed; the mark must then be removed.

1. **Strokes of small or thin text are counted as background.** A stroke thinner than a pixel never
   reaches the typed colour. More than 2 px from a full-colour pixel it is measured as background,
   and fails against its own colour. Drawn white text at 12.95:1 gives FAIL with 6.25% failing.
   Needs something else in the box that stops the finder. Pushes towards FAIL.
   Test: `the_strokes_of_a_letter_are_not_background`.
2. **With a typed colour, background is compared with a blurred stroke.** When the finder
   adds the faint strokes, the background next to them is compared with their diluted colour, not
   the typed one. That rule is meant for gradients (`docs/DECISIONS.md` "Gradient text") but also reaches
   text of one colour. The same drawn text gives a worst point of 2.97 and FAIL. Pushes towards FAIL.
   Test: `background_is_compared_with_the_typed_colour`.
3. **With a typed colour, the finder can take background as text.** It depends on the box:
   `photo-contrast-small.jpg` line 2 passes at 1.0 and fails at 0.7 and 0.8; H2 line 6 goes from FAIL to
   CAN'T CONFIRM at 1.1. The text in the photo is outlined; the box was not ticked as outlined here.
   Test: `a_smaller_box_does_not_hold_more_text`.

## Risks (no fix)

1. **A loose box measures things that are not behind the text.** Every background pixel
   counts the same, so a panel or a brighter part of the photo can decide the verdict (2 lines
   from PASS to FAIL at 1.3). A loose box can also dilute a problem next to the letters.
2. **Background of the text's colour is not measured.** The pass is usually stopped by the
   patch rule, not by the failing %, so the numbers shown are too good.
3. **Letters cut by the box.** On the one-colour route a letter just outside the box makes no
   edge inside it. This is the recorded rule (`docs/ROTATION-DESIGN.md`, "Edges at the mask
   boundary"). It occurs in 143 of 378 checks, changes failing % by up to 5.27 points (H2 line 5,
   size 0.7) and changes no verdict.
4. **A tight box cannot be confirmed** because of the 40% text-share limit (already in
   `docs/CONFIRM-LIMIT-NOTE.md`): 3 of the 6 lines that change are affected.

## What is correct

- On the 34 plain patch checks (no hidden letters) no true background is left out and no
  true background fails.
- On the sky pictures 99.6% of the true background is measured.
- 48 of 54 lines keep their verdict from 0.7 to 1.3, and no FAIL becomes a PASS.

## Limits of this audit

Only upright boxes and typed colours were checked, not the page's own estimates. The sample
is 200 cases a set. The truth for `gradient-dev` is the stored one, so its mistakes cannot be split by pixel.
The corpus has no true mask, so "why" there rests on the app's own classes.
