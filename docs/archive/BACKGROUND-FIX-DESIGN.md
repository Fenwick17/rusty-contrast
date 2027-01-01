# Design: fixes for the three background defects

2026-12-18, branch `background-fix-design`. Adam approved round 1 of 2A (decisions in section 5).
Written before any code was changed or anything was run. Numbers come from `docs/BACKGROUND-AUDIT.md` and its two stored
result files (`target/detector-eval/background-audit.json` and `background-audit-sets.json`).
Statements marked **by hand** are worked out from the code. What is not known is called unknown.

## Summary

| | Recommended fix | Effect on a verdict | Order |
|---|---|---|---|
| Defect 2 | 2A: compare with the typed colour when the text found is one colour | FAIL to PASS possible | 1st |
| Defect 1 | 1B: a FAIL that rests on blurred strokes becomes CAN'T CONFIRM | never a new PASS | 2nd |
| Defect 3 | 3A: do not follow when the typed colour is already a whole line | both ways possible | 3rd |
| Risk 1 | Measure only within 16 px of the letters | changes what 5% means | not done (section 5) |

All fixes apply to typed colours only (`estimated: false`, not ticked as outlined). Estimated
colours must give the same report as today.

## 1. Defects and candidate fixes

Code is in `crates/contrasty-core/src/`.

### Defect 1: strokes of small or thin text are counted as background

**Cause.** `classify_area` (`flat.rs:1137`) calls a pixel text only within 12 per channel of the
typed colour (`flat.rs:1153`) and leaves out only 2 px round that (`flat.rs:1164` to `1175`). A
stroke that never reaches the typed colour is background. The finder could add it, but one
rejected shape anywhere drops all it found (`flat.rs:661`), and the plain route is used (`flat.rs:682`).

**Blurred stroke pixel**, used by both candidates. All of:

- not text, and within RGB distance 12 of the straight line from the typed colour to the local
  background (the median the finder already has, `TextFinder::local`), at most 0.9 of the way to
  the background. 12 and 0.9 are the values of `docs/RATIO-AUDIT.md`.
- joined to a text pixel through other such pixels (8 neighbours);
- the text is thin: usual stroke depth at most 2 (`usual_stroke_depth`, `THIN_DEPTH`).

| | 1A: leave them out | 1B: do not trust a FAIL that needs them (recommended) |
|---|---|---|
| Change | Blurred stroke pixels become edge | Measure as today. If the result is FAIL, and at most 5% fails without them, it becomes CAN'T CONFIRM (`too_close_to_call`) |
| Gain | Wrong FAIL becomes PASS | Wrong FAIL becomes CAN'T CONFIRM |
| Wrong PASS | **Possible.** The soft edge of a white cloud behind white letters lies on the same line of colours | Not possible: no PASS is ever made |
| Cost | Every thin typed area | Only areas that FAIL and are thin |

**What they could break:**

- `photo-text-black.jpg` line 3: FAIL at 5.55%. Without blend pixels it was 4.80% in the ratio
  audit, so it changes verdict if its strokes count as thin (unknown).
- `photo-contrast-small.jpg` line 2 at 1.3 (FAIL, 5.41%) and H2 line 4 at 1.0 (FAIL, 11.33%). Both
  fail on picture away from the letters, so they should not change.
- `patch-dev`, 10 and 16 px with cloud or round patches. 1A can hide real failures here; 1B can
  lose some of the 25 correct FAILs.
- `sky-dev` small and thin fonts: correct FAILs on pale cloud can become CAN'T CONFIRM with 1B.

**Reach.** 20 of the 34 wrong FAILs are on the plain route (17 patch, 3 sky JPEG). Another 5 patch
cases have strokes counted as background on the followed route, which neither candidate touches.

### Defect 2: background is compared with a blurred stroke

**Cause.** `measure_found` (`flat.rs:835`) always uses the colour `describe` read next to the pixel
(`text_finder.rs:861` to `884`). That patch is about one stroke wide (`patch`,
`text_finder.rs:1150`), so beside a faint stroke it holds only diluted pixels. Nothing asks whether
the text is a gradient at all.

**What must be kept.** On `gradient-dev`, 23 correct FAILs exist only because of the colour read
next to the pixel. They are all white text fading away ("vanish", 18 of them small), and all would
pass against the typed colour. So "always use the typed colour" would add 23 wrong PASSes and is ruled out.

**2A (recommended, round 1): ask whether the text is one colour.** The finder already decides this:
`found.colours` is empty when no part of the text differs from the first by more than 24
(`text_colours`, `text_finder.rs:911`).

- Empty: compare every background pixel with the typed colour.
- Not empty: today's rule. **This keeps gradients working**: each part is still compared with its
  own background, and the result still lists the two colours. Steep gradients are not touched.

**2B (round 2): 2A, and thin "gradients" must agree.** When the text is not one colour but
is thin (`found.thin`), blur and a fade look the same. Measure both ways. If the verdicts agree,
report today's result. If not, report CAN'T CONFIRM (`too_close_to_call`) with the typed-colour numbers.

**What they could break:**

- 2A: a fade of 24 levels or less counts as one colour. For white text that overstates the
  ratio by at most 1.24 times (by hand: `#ffffff` against `#e7e7e7`), so a true 3.64:1 could read
  4.5:1. Most exposed: `gradient-dev` "vanish" in the one-word box, and "subtle" near the limit.
- 2A: `sky-dev` `bold-small-200-6b0f1a-drawn` (JPEG, moved) is a correct PASS at 3.36% and would be
  5.77%, a new wrong FAIL, if its text counts as one colour (unknown).
- 2A: `photo-contrast-6.jpg` line 2 at 1.0, the only corpus line followed at its own size. Its
  36.82% may move; it must stay FAIL.
- 2B: up to 18 correct FAILs on small "vanish" text could become CAN'T CONFIRM.

**Limit of 2A, by hand.** It does not fix the audit's own drawn letters. Only their top bars are full
white, so the lower parts read as a gradient from top to bottom. 2B does: their stroke
depth is 2, which is thin, and 12.95:1 is shown. So 2A alone leaves that `should_panic` mark in place.

**Cost.** 2A: one condition, no extra time. 2B: a second measurement for thin, followed areas.

### Defect 3: the finder takes background as text

**Cause.** For a typed colour, `check_area` asks first for everything that stands out
(`in_image(None, ..)`, `flat.rs:663`). That joins up to six colours (`text_finder.rs:564` and
`585`) and is accepted when it holds one typed pixel and adds at least 8 others (`flat.rs:723` to
`736`). Nothing checks that the added pixels belong to the typed colour, and the 40% text-share
limit is not applied on this route. What stands out depends on the size of the box (`reach`), so the
answer flips with it. This can also hide failing background: for H2 line 6 at 1.1, 43,716 failing
pixels counted as text, and only the steep-gradient rule stopped a confirmed result.

**3A (recommended): a whole line in the typed colour needs no following.** Use the plain route when:

1. following from the typed colour itself adds nothing (`starting_from`, then `adds_text` is
   false), so the colour does not gradually continue; **and**
2. its pixels form a line of letters by today's test (no rejected or steep shape, at least 3
   shapes over at least half the width). The outline part of that test is left out, because the text
   of `photo-contrast-small.jpg` line 2 is outlined.

A gentle gradient continues gradually, so step 1 keeps today's route for it.

**3B (fallback): use the 40% limit here too.** Over 40% text on the followed route becomes CAN'T
CONFIRM. From the audit, this reaches `photo-contrast-small.jpg` line 2 at 0.7 (53%) and 0.8 (48%) and
H2 line 6 at 1.1 (43%), but not at 1.2 (38%) or 1.3 (35%).

**What they could break:**

- 3A: steep gradients on small text. A band of the typed colour can look like a line of letters,
  and then the text is compared with itself (the original gradient bug). Sets: `steep-dev`;
  `gradient-dev` "vertical" and "diagonal", small.
- 3A: thin solid text now read through the finder goes to the plain route, where defect 1
  applies. Most exposed: the 43 followed `sky-dev` PASSes that also pass against the typed colour.
- 3A may not reach H2 line 6 or joined script (`cursive-overlap.jpg`): fewer than 3 shapes means
  today's route.
- 3B: readable gradients in heavy fonts and tight boxes lose their PASS.

**Cost.** 3A follows the typed colour first, which today happens only when the image gives no
answer. It saves the longer search when it applies. 3B costs nothing.

## 2. Option for risk 1: measure only near the letters

**The option.** Background counts only within N px (Chebyshev) of a pixel counted as text. The 2 px
edge band stays out. The rest of the box is shown as not measured.

**N = 16, from 8, 16 and 32.** Blurred pixels lie 3 and 4 px out and are 3.8% blend on average
(6,671 of 174,998, ratio audit). Along a straight edge those 2 px are this share of the ring:

| N | Ring | Share that is 3 to 4 px out | Blend pixels in the ring, about |
|---|---|---|---|
| 8 | 6 px | 33% | 1.3% |
| **16** | 14 px | 14% | 0.5% |
| 32 | 30 px | 7% | 0.25% |
| Whole box today | | 15.9% | 0.61% |

16 is the smallest that keeps blur at today's level. 8 would use a quarter of the 5% limit on blur
alone. 32 covers the whole box for small text, so it would change nothing there. A fixed N has a
weakness: 16 px is wider than 10 px text is high, but does not reach the middle of the gaps in very
large letters.

**What it means for the 5% rule.** Today 5% is a share of the box, so drawing a larger box changes
it both ways. With N it is a share of the strip round the letters: roughly, one letter in twenty
on a bad background fails the line, whatever the box. Every stored percentage would change,
in both directions, and a correct PASS can become FAIL when the problem is close to the letters. The FAIL row
already says "of the background next to the text", which would then be exact.

**The box-size table it would give.** Same columns as the audit. Filled in only where it follows from
the audit: 0% stays 0%, and the text share (the cause of "can't") does not depend on N. "?" needs a run.

| Line | 0.7 | 0.8 | 0.9 | 1.0 | 1.1 | 1.2 | 1.3 |
|---|---|---|---|---|---|---|---|
| `flat-contrast-1.jpg` 1 | 0 pass | 0 pass | 0 pass | 0 pass | 0 pass | ? | ? |
| `photo-contrast-small.jpg` 2 | ? (defect 3) | ? (defect 3) | 0 pass | ? | ? | ? | ? |
| H1 2 | 0 can't | 0 pass | 0 pass | 0 pass | 0 pass | 0 pass | 0 pass |
| H2 1 | ? can't | 0 can't | 0 can't | 0 can't | 0 pass | 0 pass | 0 pass |
| H2 4 | ? | ? | ? | ? | ? | ? | ? |
| H2 6 | ? | ? | ? | ? | ? (defect 3) | ? (defect 3) | ? (defect 3) |

On the plain route a row stops changing once the box reaches 16 px past the letters on every side.

**It may not fix the two lines that prompted it.** At 1.3 the box of `flat-contrast-1.jpg` line 1 grows by only
16 px above and below, and the panel starts 5 to 10 px below the labelled box. N = 16 still
reaches it, and the share could even rise, because the 73 px added at each side would no longer dilute it. The box of
`photo-contrast-small.jpg` line 2 grows by 6 px above and below and 20 px at each side, so nearly
all of it stays within 16 px. The option helps most on large boxes such as H2 line 4.

## 3. Experiments

To be copied into `docs/DETECTOR-EVAL.md` before any run. Nothing below is tuned after a result.

### Shared by all

**Baseline.** The audit's numbers, from `main` at 05e5676:

- Drawn design set: 600 cases, 1,200 checks (PNG and JPEG). 34 wrong FAIL, 4 wrong PASS, 374 correct PASS, 389
  correct FAIL, 399 CAN'T CONFIRM. Wrong FAIL: FAIL with at most 5% truly failing. Wrong PASS: PASS with more.
- Box sizes: 54 lines at 0.7 to 1.3, 378 checks. 48 lines stable, 6 changing.

**Order of a round.** One commit with the fix on its own branch; `--background-audit-sets`; then
`--background-audit <folder>`; then, only if every rule holds, the held-out set once. Each fix is
measured on `main` as it is then; if an earlier fix was merged, its result is the new baseline.

**Rules for every fix.** All must hold:

- **R1.** No new wrong PASS: no check outside today's 4 becomes one.
- **R2.** Wrong FAIL goes down, to the number given for the fix.
- **R3.** At most 7 of the 389 correct FAILs (2%) and 7 of the 374 correct PASSes (2%) are lost.
- **R4.** In the 378 box-size checks only the cells named for the fix change verdict. The 48
  stable lines stay stable.
- **R5.** `cargo eval-detect --gradient --real`: with the given colour, no FAIL becomes PASS and no PASS is lost.
- **R6.** Estimated colours: the "automatic" rows of R5 and R7 are identical to `main`.
- **R7.** Held-out, once: `cargo eval-detect --gradient --held-out`, and the same with `--sky` and
  with `--patch` (each a fixed sample of 200 cases, 400 checks). With the given colour, for each set:
  no more wrong PASSes and no more wrong FAILs than `main`, and at most 2% of correct results lost.
  **None of the three sets is pristine.** All were run in December 2026 for earlier changes
  (`docs/DETECTOR-EVAL.md`), and `gradient-held-out` was then used as a development set for steep
  gradients. No background fix has seen them. The full `gradient-held-out` set is run by Adam on GitHub
  before merging.

**Stop.** At most two rounds per idea. If R7 fails, the fix is rejected, with no second held-out run.

### E2: defect 2

- **Constants:** 24 levels (`JUMP`), 8 parts (`PARTS`), thin at most 2 (`THIN_DEPTH`). None is new.
- **Round 1, 2A.** R2: wrong FAIL at most **31**. At most 5 can be fixed: the sky checks that pass
  against the typed colour (the sixth such check is a real gradient). At least 3 net must go. R4: no cell may change verdict, except
  `photo-contrast-small.jpg` line 2 at 0.7 and 0.8 (FAIL to PASS).
- **Round 2, 2B,** only if round 1 fails R2 alone. Same rules and number. `background_is_compared_with_the_typed_colour` must hold.
- If round 1 fails R1, the "one colour" test is not safe. Stop: 2B contains the same test.

### E1: defect 1

- **Constants:** RGB distance 12, 0.9 of the way, 8 neighbours, thin at most 2, limit 5%.
- **Round 1, 1B.** R2: wrong FAIL down by at least **10**, half of the 20 it can reach (34 to 24 if run
  first). R4: no cell may change. No check may become PASS, which is certain by design and is
  checked anyway. `the_strokes_of_a_letter_are_not_background` must hold.
- **Round 2, 1A,** only if Adam asks for a PASS instead of CAN'T CONFIRM. Same rules, R1 deciding.

### E3: defect 3

- **Constants:** 8 added pixels (`MIN_ADDED_TEXT`), 3 shapes, 50% of the width. 3B: 40%. None is new.
- **Round 1, 3A.** The drawn sets hardly show this defect, so its R2 is on the box sizes:
  `photo-contrast-small.jpg` line 2 is not FAIL at 0.7 and 0.8 (2 wrong FAILs to 0), and wrong FAIL on
  the drawn sets does not rise. R4: those two cells, and H2 line 6 at 1.1 to 1.3 (CAN'T CONFIRM to
  FAIL), may change. If all five do, 49 lines are stable.
  `a_smaller_box_does_not_hold_more_text` must hold.
- **Extra rule:** `--gradient --steep` (`steep-dev`, 400 checks): no new wrong PASS and no more wrong FAILs than `main`.
- **Round 2, 3B,** only if round 1 fails. The same rules, except that the H2 line 6 cells stay CAN'T CONFIRM.

### E4: the near-letters option (not to be run: Adam kept 5% as a share of the box)

- **Constant:** N = 16. One round. 8 and 32 are not tried afterwards.
- **Truth changes too:** the share of true background within 16 px of the drawn letters. It can be
  worked out for `sky-dev` and `patch-dev` (400 cases, 800 checks). `gradient-dev` has no stored letters, so
  it and the held-out set cannot judge this option.
- **Rules:** `main`'s verdicts are scored against the new truth first. Then R1 and R2 (fewer wrong
  FAILs than `main`), both against the new truth; R3; fewer than 6 lines change verdict from 0.7 to
  1.3; every verdict that changes at 1.0 is listed for Adam, and none may go from FAIL to PASS.

## 4. Which first

**2A first.** It is the smallest change (one condition in `measure_found`) and adds no constant.
No pixel leaves the measurement, so nothing can be hidden, and the set that could prove it
wrong, the 23 "vanish" FAILs, is already in the design set.

**Smallest experiment: E2 round 1.** One condition, two existing commands, then one held-out run.

Then 1B: it can fix the most wrong FAILs and cannot add a PASS. Then 3A: it has the widest reach and sends more text
down the plain route, so defect 1 should be handled before it.

## 5. Adam's decisions (2026-12-18)

1. **Near letters (risk 1).** No. The 5% stays a share of the box, so E4 is not run.
2. **Thin text.** CAN'T CONFIRM is enough: 1B, not 1A.
3. **Thin fading text.** Correct FAILs on small fading text may become CAN'T CONFIRM, up to the 7 of R3.
4. **Held-out sets.** `sky-held-out` and `patch-held-out` are added to R7. None is pristine.
5. **Full held-out run.** Adam runs it with the "Evaluation sets" workflow before merging.
6. **`photo-text-black.jpg` line 3.** Adam thinks this FAIL (5.55%) may be wrong: the failing pixels
   sit in gaps between letter parts and above short letters. It is a different defect, with its own
   diagnosis to follow. R4 stays strict for E2. (This replaces his first answer, that FAIL was acceptable.)
7. **If 2A passes** it ships alone, with the audit's test still marked. Then stop.

**Result of E2 round 1 (2026-12-18): failed R2, not shipped.** 32 wrong FAILs, limit 31. See
`docs/DETECTOR-EVAL.md`, "Background compared with a blurred stroke".

**Result of E1 round 1 (2026-12-18): failed R2, not shipped.** 30 wrong FAILs, limit 24. See
`docs/DETECTOR-EVAL.md`, "A fail that rests on blurred strokes".
