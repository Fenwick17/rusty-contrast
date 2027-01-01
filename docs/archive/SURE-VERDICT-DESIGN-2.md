# Design 2: a PASS or FAIL you can rely on

2026-12-23, branch `sure-verdict-design-2`. **Design only. Adam approved it the same day (section 10).** No product code changed and nothing was run on any picture.
It follows `docs/SURE-VERDICT-DESIGN.md` ("design 1") and the count that stopped it, `docs/SURE-VERDICT-COUNT.md` ("the count"). What this file does not change in design 1 still stands.

**Where the figures come from.** Figures marked **stored** were worked out again from the result files of the count, with the count's own definitions. Right verdicts that were sampled are weighted back up to their full number.
**Expected** means worked out from stored figures. **Unknown** means just that.

## Summary

1. **Three causes get their own small fix,** each with numeric rules and at most two rounds: two lines in one box, letters hidden behind bars, and the typed gradient compared with the next word.
2. **A strict "empty band" test would miss the 28 close-lines FAILs.** Their fonts leave no empty row between the lines. This design asks for two colours that each keep to their own rows instead (section 2).
3. **The 15 hairline FAILs:** an *estimated* colour on thin text can no longer give a sure FAIL. The user confirms the colour first.
4. **The gate gets lighter:** from 14 changes to 6 for a FAIL and 4 for a PASS. No condition is dropped completely, because each one stops a wrong verdict or covers a risk that the count could not test.
5. **It still costs a lot.** Expect about 10 to 40% of right PASSes and 35 to 70% of right FAILs to become CAN'T CONFIRM. More than half of those FAILs would read "Likely fail".
6. **Time:** 2 seconds for every area is likely for a PASS and unlikely for a FAIL on the slowest pictures without faster code (section 5).

## 1. Adam's decisions, 2026-12-22, and where they went

| Decision | Section |
|---|---|
| 1. A direct test for two lines in one box, reason `other_text_in_area` | 2, fix 1 |
| 2. "Letters may be hidden" also when the finder found the text | 2, fix 2 |
| 3. "Likely fail" is accepted for faint FAILs, with a rule that they are mostly true. Letter-shape check for a typed colour | 3 and 4 |
| 4. The time limit is for every area, and no verdict depends on the speed of the machine | 5 |
| 5. 18 px stays. The small-letter set is later work | Unchanged |

## 2. Three causes, three fixes

**For all of them:**

- The rules below are copied to `docs/DETECTOR-EVAL.md` and committed **before any code or run**. At most two rounds each.
- Every number is one the code or an earlier registered check already uses, or it is fixed here with its reason. None is tuned.
- Fixes 1 and 2 only turn a PASS or FAIL into CAN'T CONFIRM, and never change a number. Fix 3 does change numbers.
- Each has its own held-out set, drawn after the code is committed and run once. A second round needs new held-out data.
- "Lost" means that a right verdict became CAN'T CONFIRM.

### Fix 1: two lines in one box

**The fault:** both lines are found and both are measured, so a strong line fails because of the faint line beside it. 228 estimated and 266 typed wrong FAILs are left after the December check. 28 of each would be sure.

**Why not simply look for an empty band.** The 28 are 21 boxes on 16 pictures, some both as PNG and JPEG, and all are in the serif or the script font. By the fonts' own measurements, the space between the two lines is:

| Font of the set | Line spacing 0.8 | Line spacing 1.0 |
|---|---|---|
| Serif | 16 and 7 px of overlap | 0 px, and 1 px of overlap |
| Script | 46 and 19 px of overlap | 30 and 13 px of overlap |
| Bold, light | 4 to 14 px of overlap | 1 to 5 px free |
| Comic | 1 px of overlap to 2 px free | 5 to 18 px free |

(Two sizes each: 80 and 32 px.) The tail of a "g" reaches into the next line. So an empty band exists in **none of the 28**. It is also common in ordinary text of one colour on two lines, where nothing is wrong.

**The test.** It looks at the text that the finder follows in the image alone, for typed and estimated colours. It fires when all four hold:

1. **Two colours.** The text is split into connected parts of at least 8 pixels, where each step changes by at most 24 levels. Parts within 24 levels of each other form a group. The two largest groups differ by more than 48.
2. **Each is flat.** In each group, the median colours of the upper and the lower half of its parts differ by at most 24. This is the guard for gradients: a top-to-bottom gradient that passes it changes by about 48 at most over a letter, so it can hardly give two groups more than 48 apart.
3. **Each is a line.** Each group reaches across at least half the width of all the text. A few dots or one coloured word do not. (The number of shapes cannot be used: a script line can be one shape.)
4. **Each has its own rows.** The rows that hold the middle half of each group's pixels (25% to 75%) do not overlap. This stands in for the empty band and allows tails to cross.

8, 24, 48 and one half are existing constants of the finder; "the middle half" is fixed here. The evaluation also reports how often a truly empty band is there.

- **Result:** CAN'T CONFIRM, `other_text_in_area`: "This box seems to hold two lines in different colours. Draw one area for each line."
- **It cannot see** a faint line that the finder did not find. That is the cause of the 178 wrong PASSes, so the December check for cut letters and the off-centre check are still needed (section 3).
- **Someone may want both lines in one box.** They get CAN'T CONFIRM too. The advice is right for them as well.

| Rule | On `neighbour-dev` and the opened sets | On `neighbour-held-out` |
|---|---|---|
| 1. The 28 | None is a FAIL any more, typed and estimated | Reported |
| 2. The rest of row 8 | At most 22 of the 228 and 26 of the 266 stay (10%) | At most 10% stay, counted the same way |
| 3. Lines that stand alone | At most 1% of the right PASS and of the right FAIL lost | At most 2% |
| 4. All sets of one line, gradients included | At most 1% lost per set | |
| 5. Corpus | None of the 42 labelled boxes; at most 2% of the 378 box sizes | |
| 6. Safety | No new PASS or FAIL, no number changes | The same |

Right verdicts on boxes that do hold part of a second line are also lost. They are counted and reported, without a limit, because CAN'T CONFIRM is the wanted answer there.

**Likeliest to fail:** rule 2, when the box shows only the tails of the other line. They may not reach across half the width.

### Fix 2: letters hidden behind bars, when the finder found the text

**The fault:** 14 wrong PASSes, from 3 pictures. Bars behind solid script letters are joined to the letters and never measured. 10.8 to 37.8% of the background fails, and 0% is measured.

**Why today's check does not help.** It runs only when the finder did *not* find more text than the one colour. It also looks for the exact text colour within 12 levels, and these bars are 14 to 15 levels away.

**The change.** For every PASS where the finder found the text, look for something far thicker than the strokes **in the text that was found**, not in the pixels of one colour. It is the same function with the same limits (more than 2.25 times the usual stroke plus 1 pixel, and larger than a dot).
Typed gradients already work this way. The result is CAN'T CONFIRM, `letters_may_be_hidden`. A FAIL stays a FAIL.

**Should it see the 14?** By arithmetic, probably. The bars are 41, 54 and 71 px wide, so 21, 27 and 36 px deep. The check then fires if the script strokes are thinner than about a quarter of the letter height, which is likely but was not measured.
The danger is that the bars themselves raise the "usual stroke".

| Rule | Opened sets | New set `bars-held-out` |
|---|---|---|
| 1. The 14, typed and estimated | None passes | |
| 2. The 3 hidden-letters PASSes that only the JPEG step stops (section 3) | Reported. It decides whether the JPEG step can go for a PASS | |
| 3. Hidden letters where the finder found the text | Reported | At most 2% of the boxes with a hidden area pass |
| 4. Right PASS lost | At most 2% per set, and at most 5% for any font | At most 2%, and 5% for any font |
| 5. Corpus | None of the 42 labelled boxes; at most 2% of the 378 | |
| 6. Safety | No FAIL changes, no new PASS, no number changes | The same |

`bars-held-out` has five new fonts, letters of 48 to 160 px, 1 to 4 bars 7 to 24 levels from the text, thin, normal and heavy strokes, PNG and JPEG. Half has no bars.

**Known blind spots:** a bar no thicker than the strokes, and very heavy letters.

### Fix 3: a typed gradient compared with the next word

**The fault:** 42 wrong FAILs when the box holds only the first word of a fading line. The count found two causes, and the fix has one part for each:

- **A. Compare only with text inside the box.** A background pixel is compared with the nearest matched text *inside* the box. Text outside it only keeps its own blurred edge from being measured. This is already how the truth of the set is defined.
- **B. Do not trust letters that were not matched.** Some letters of the word are measured as background, because the place of the gradient is slightly off. Take the shapes that stand out, are not matched and pass the finder's letter tests.
  If the area fails with them and would not fail without them, it is CAN'T CONFIRM, `text_not_separated`. They are never simply left out, because a shape like that can also be a real object behind the text.

Part A alone is not enough: without the next word's pixels, 16 of the 42 still fail. Without both causes the failing share is 0.94% at most, so all 42 should go.

| Rule | Opened sets | New set `first-word-held-out` |
|---|---|---|
| 1. The 42 | None is a FAIL | At most 1% of the true PASSes is a FAIL |
| 2. Wrong PASS on typed gradients | 0, as today | 0 |
| 3. Right verdicts lost | At most 1% of the PASS, at most 3% of the FAIL | At most 2% and 5% |
| 4. Nothing outside the box | The same numbers wherever no matched text lies outside the box and part B does not apply | |
| 5. Other areas | Typed and estimated single colours are byte-identical | |
| 6. The registered rules of typed gradients | All still hold | |

`first-word-held-out` has new fonts, words and colours, four directions, boxes on the first, middle and last word, and as many true FAILs as true PASSes.

**Danger:** this is the only fix that can create a PASS. So rule 2 allows none, and one is enough to stop it.

### The 15 hairline FAILs

**The fault:** 3 blurred pictures in the light font, letters of 20 and 36 px. The estimate is far from the truth (`#a78a86` for `#4a0d16`), because blur mixed the colour of every stroke. The finder is sure of it, and 36 to 100% of the background fails. No change shows the mistake.

**What to do: do not try to repair the estimate.** Rebuilding a colour that no pixel has is a new method, and six of those have failed here. Take the certainty away instead:

- **An estimated colour never gives a sure FAIL when the finder calls the text thin** (strokes at most 2 deep, its existing constant). The result is CAN'T CONFIRM, new reason `colour_not_sure`: "These letters are so thin that their colour in the image may not be the real one. Check the colour and confirm it."
- **It never says "Likely fail",** because all 15 would then say something untrue.
- "Confirm this colour" or a typed colour lifts it. If the user confirms the wrong colour, the FAIL is still wrong.
- **Rules:** none of the 15 is a sure FAIL; at most 5% of the right estimated FAILs lost on each opened set and on the corpus sizes; no PASS changes.
- **Not known:** the stroke depth was not stored, so it is not shown that all 15 count as thin, or what this costs. If it fails, there is no second method. By Adam's earlier decision the typed part then ships alone.

## 3. A lighter gate

**How the choice was made.** A step may go only if it stops **no wrong verdict in any opened set** that the others miss. An opened held-out set could only stop a removal. It never chose a number, and no limit was moved.

"Wrong let in" is what would become sure without the step. "Right won back" is in percentage points, typed / estimated, on the development sets.

### The 14 changes

| Change | Wrong let in without it | Right won back | Decision |
|---|---|---|---|
| Edge 3 and 4 px (2) | None in any set | 0 to 1 | **Drop** |
| Box 6% in and out, and the four moves (6) | 1 close-lines FAIL, which fix 1 must take | 0 to 2 | **Drop** if fix 1 holds |
| Box 12% in and out (2) | With no box changes at all: 21 wrong FAILs, and 2 wrong PASSes on the opened held-out sets | 2 to 3 PASS, 2 to 5 FAIL | **Keep** |
| Text colour +8 and -8 (2) | 1 wrong PASS and 1 wrong FAIL | Under 1. Takes almost no time | **Keep** |
| JPEG 90 and 75 (2), for a FAIL | Wrong FAILs. Typed: 3 on the development sets, 1 in the audit. Estimated: 1, and 5 on the opened held-out sets | 2 / 4 | **Keep for a FAIL** |
| The same, for a PASS | None on the development sets or the audit; **3 hidden-letters PASSes** on `patch-held-out` | **10 / 11** | **Drop only if fix 2 stops those 3.** Otherwise it stays |

That leaves 4 changes for a PASS and 6 for a FAIL.

### The 8 conditions

| Condition | What it does alone (stored) | Decision |
|---|---|---|
| 1. The estimated colour stays the same | Nothing here that the others miss. Costs 2 to 6 points. But the count had no truth for real photos, where moved boxes are known to give wrong High colours | **Restrict** to the two 12% boxes. The JPEG copies no longer count: they cost 5 to 20 points and stopped nothing |
| 2. The text was clearly found | Without it: 21 wrong PASSes and 20 wrong FAILs typed, on the development sets | **Keep for a PASS. Add a second way for a typed FAIL,** below |
| 3. Margins 3 / 10 / 30% | Without it: 126 more wrong FAILs typed, 84 estimated | **Keep,** also the 30% for gradients. A typed gradient may go to 10% only if fix 3 holds and the new count has no wrong verdict |
| 4. Both ways of measuring agree | Without it: 38 wrong FAILs typed, 7 estimated. Costs nothing | **Keep** |
| 5. Stable after the changes | See above | **Restrict** |
| 6. 18 px | Without it: 6 or 7 wrong PASSes, up to 24 wrong FAILs. Costs 4 points of PASS | **Keep** (decision 5) |
| 7. Known risks | Cut letters: without it 28 wrong FAILs. Off-centre: 7 wrong PASSes. Mixed colours: 21 wrong PASSes on opened held-out sets. Outlined: not judged | **Keep all, and add fix 1.** "Mixed colours" costs 4 to 7 points and is looked at again after fix 2, because 17 of its 21 are the same bars |
| 8. Everything that stops a result today | | **Keep** |

### Can a typed colour count as clearly found?

**Yes, for a FAIL only.** Faint text does not stand out by 48 levels, so the finder cannot see it. But the user has given its colour, so its pixels can be picked out directly. The question is whether they look like letters.

- **The letter check.** Take the pixels within the usual tolerance (12) of the typed colour and give them to the finder's existing letter tests: sharp edges, even strokes, no overlong run, nothing dropped, and a line across at least half of the box. If they pass, condition 2 is met. All other conditions stay.
- **Why never for a PASS.** Something of the text's colour behind the letters would be in the same pixels. Letters that are missed push a result towards FAIL, not towards PASS.
- **What it may win back, at most.** Typed right FAILs that are sure: from 44 to 64% in the audit, 46 to 61% on the development sets and 11 to 20 of 31 on the corpus. The stored files only say whether the finder dropped a shape, so this is an upper limit.
- **The danger is known.** With that upper limit, **6 wrong FAILs** get in: one colour typed for text that is a gradient. The "line" part of the check has to stop them. That is not shown.
- **Rules:** no wrong sure FAIL in any opened set; at least 5 points won back in the audit, otherwise it is not worth its code.
- **Round 2, decided now.** If it lets one in, use a simpler way: a typed FAIL is clearly found when at least **95% of the background fails**. That is the 5% rule turned round, not a tuned number. The largest failing share of any typed wrong FAIL is 62.5%.
  It would give 56% in the audit and 58% on the development sets, with no new wrong verdict in the stored files.

## 4. What it costs, and the new rule B

### Expected share of right verdicts that stay sure

Stored, with the gate of section 3 and no JPEG step for a PASS. The cost of fix 1, fix 2 and the hairline rule is **not** in it.

| | Audit | Development sets | Opened held-out | Corpus |
|---|---|---|---|---|
| Typed PASS | 60% (was 51) | 71% (60) | 85% (79) | 8 of 11 (8) |
| Typed FAIL | 44% (43) | 46% (45) | 29% (29) | 11 of 31 (11) |
| Typed FAIL with the letter check, at most | 64% | 61% | 46% | 20 of 31 |
| Estimated PASS | 65% (41) | 73% (56) | 89% (61) | 8 of 9 (5) |
| Estimated FAIL | 47% (40) | 47% (40) | 37% (26) | 9 of 22 (9) |
| Typed gradient PASS / FAIL | | 77 / 30% (65 / 30) | 77 / 43% (74 / 43) | |

If the JPEG step has to stay for a PASS, the audit gives 52% typed and 51% estimated. **The lighter gate mostly helps PASS. It hardly helps FAIL,** because faint text is the main reason there.

### Rule B: at most this many right verdicts may be demoted

| | PASS | FAIL |
|---|---|---|
| Audit, typed | 45% (167 of 372) | 45% (163 of 364) with the letter check, 60% (218) without |
| Audit, estimated | 40% (139 of 348) | 60% (189 of 315) |
| Development sets, typed and estimated | 35% | 60% |
| Typed gradients, development sets | 30% | 75% |
| Corpus, typed | 4 of 11 | 21 of 31 |
| Corpus, estimated | 2 of 9 | 14 of 22 |
| New held-out set, typed and estimated | 45% | 70% |

**These limits were set after seeing the count,** a little above the expected cost. Meeting them on opened sets proves nothing; they only stop the fixes from costing much more. Only the last row is a test, and its 70% needs the letter check for a typed colour. They are also much looser than the 25% and 35% that Adam accepted for design 1.

If the JPEG step stays for a PASS, the audit limits are expected to be missed. Then this comes back to Adam.

### Rule C: "Likely fail" must mostly be true

- **When it is shown:** the normal measurement fails, no change gives a PASS, and the reason is not `other_text_in_area`, `colour_not_sure`, `text_too_small` or another known risk.
- **The rule:** at least **90%** of the "likely fail" results are true FAILs. Typed and estimated are judged apart, on the development sets together, on the audit and on the new held-out set. On every single set with both kinds and at least 50 such results, at least 80%.
- **Today, stored:**

| | Typed | Estimated |
|---|---|---|
| Development sets | 89% | 89% |
| The same without close lines, which fix 1 should take | 94% | 93% |
| Audit | 96% | 91% |
| Opened held-out sets | 96% | 96% |

- **So it is just missed today, and depends on fix 1.**
- **The share depends on the mix.** `patch-dev` has no true FAIL at all, so all 28 of its "likely fail" results are wrong. On a page where nearly all text is fine, more of them would be wrong than the table says.

## 5. Time

- **The limit:** the changes add at most **2 seconds for each of the 42 corpus areas**, in WASM, on Adam's machine. It is a test of the code before it ships. **The page has no time limit,** so a slow computer gives the same answer later.
- The order of the steps is fixed. The check stops at the first one that fails, so the reason is always the same too.
- **While it runs** the row says "Checking" and has a Cancel button. After Cancel the area has no result ("Check cancelled. This is not a pass.") and can be checked again. A half-finished check never gives a verdict.

**Expected in WASM,** from about 9 s for all 14 changes on the slowest area:

| | Full checks | Median area | Slowest area |
|---|---|---|---|
| PASS | 2 | about 0.3 s | **about 1.8 s** |
| FAIL, or a PASS if JPEG stays | 4 | about 0.6 s | **about 3.5 s, over the limit** |

**If it is too slow, in this order:**

1. **Make the finder faster with the same results.** The slow areas are slow because of the picture, not their size. Every result must be byte-identical. This is its own branch.
2. **Drop JPEG 75 for a FAIL.** On the development sets and the audit it lets nothing in. On an opened held-out set it lets in 3 estimated wrong FAILs, so only if the hairline rule stops those.
3. **Stop there and ask Adam.** The two 12% boxes and JPEG 90 stop real mistakes and are not dropped for speed. The choice is then a higher limit, or CAN'T CONFIRM for areas over a fixed amount of *work* (counted in steps, not in seconds).

## 6. Branches, in order

Each is small and can be merged alone. Adam merges.

| # | Branch | What | Changes results today? |
|---|---|---|---|
| 1 | `sure-two-lines` | Fix 1: rules first, then code, then runs | Fewer verdicts |
| 2 | `sure-hidden-found` | Fix 2, the same way | Fewer PASSes |
| 3 | `sure-gradient-word` | Fix 3, the same way | Typed gradients only |
| 4 | `sure-thin-estimate` | The hairline rule | Fewer estimated FAILs |
| 5 | `sure-faster-finder` | Speed, byte-identical | No |
| 6 | `sure-jpeg-copy` | The JPEG round trip in the core, with the tests of design 1 (section 2 there) | No |
| 7 | `sure-count-2` | The new count, with the letter check in the evaluation tool only. **Stop and report** | No |
| 8 | `sure-gate-core` | Rules A, B and C registered, then the gate in the core, **switched off** | No |
| 9 | `sure-held-out` | The held-out set, once | No |
| 10 | `sure-page` | "Checking", Cancel, the new wording, and the gate switched on | **Yes** |

- **A failed fix does not stop the others.** Its cause stays a known fault. But branch 8 needs zero wrong sure verdicts, so after two failed rounds of fix 1 or fix 2 this comes back to Adam.
- **1 to 4 are worth having without the gate,** because each removes wrong verdicts that the page shows today. The mutation run on GitHub covers each change of the core.

## 7. The new count, and new data

### What branch 7 runs again

After each fix, only the sets that its rules name. Then the full count once, about 80 minutes, with the gate of section 3:

1. **Wrong verdicts that stay sure, on all 14 opened sets and the audit.** It must be zero for typed and for estimated. One stops the work.
2. **The 3 hidden-letters PASSes** without the JPEG step for a PASS. This settles the step.
3. **The cost** against rule B, and "likely fail" against rule C.
4. **The letter check:** what it really wins back and lets in.
5. **The stroke depth** of every estimate, stored this time.
6. **The time** of all 42 corpus areas in WASM, each full check timed and not worked out.

### New held-out data

| Set | For | Made by |
|---|---|---|
| `neighbour-held-out` | Fix 1. The script exists, and it was never drawn | Drawn |
| `bars-held-out`, `first-word-held-out` | Fixes 2 and 3 | Drawn, new scripts |
| `sure-held-out` | The whole gate, once | Drawn. **5,500 pictures** instead of 4,000: 2,000 true PASS and 3,500 true FAIL |
| Adam's pictures, as in design 1 (30 or more designs with a clean copy, 15 thumbnails, 40 photos without text) | The final round | Adam. **Nothing is needed before branch 9** |

- **Why more true FAILs:** only about 3 in 10 may stay sure, and 1,000 sure typed FAILs are needed for the claim "at most about 0.3% wrong". The other minimums of design 1 stay.
- **`sure-held-out` also needs** new fonts, two-line boxes with overlapping tails, bars, light fonts that are blurred, and one-word boxes on gradients. So each fix is tested again on pictures that its own rules never saw.
- **Sweep F** and Adam's local pictures stay unopened.

## 8. What cannot be guaranteed

- **Not 100%, ever.** Zero mistakes in 1,000 sure verdicts means at most about 0.3%, and only for pictures drawn like the test.
- **Nothing here is shown to work yet.** The fixes come from causes that were traced, but not one was run.
- **The opened sets are no longer evidence.** This gate was chosen with their results in view, so good figures on them are expected.
- **Fix 1 misses** a faint line that the finder does not see, two lines within 48 levels of each other, and a short second line. The December check covers part of that: it left 8 of the 178 wrong PASSes, and the off-centre check has to stop those.
- **Fix 2 misses** bars as thin as the strokes. A new pattern behind the text could fool the finder in the same way, with the same answer after every change.
- **An estimated colour can be wrong and stable.** The thin rule covers blurred thin strokes only. A colour that is wrong for another reason, such as an outline that was not ticked, can still give a sure verdict.
- **A typed or confirmed colour is believed,** also when it is wrong.
- **"Likely fail" will sometimes be wrong,** about 1 in 10 by its own rule and more often where most text is fine.
- **The count has no true answer for real photos.** Only Adam's pictures can test those, and about 100 lines allow a claim of a few percent, not 0.3%.
- **The time figures** are for one machine and one area. A page with five areas takes five times as long.

## 9. The six points for approval

1. **Fix 1 without a strictly empty band:** two colours that each keep to their own rows.
2. **The hairline rule:** thin text with an estimated colour gets no FAIL until the colour is confirmed.
3. **The lighter gate,** and the JPEG step for a PASS going only if fix 2 stops the 3 known cases.
4. **The new limits of rule B,** which are much looser than before, and 90% for "likely fail".
5. **The time:** faster code first, and then a question to you, rather than dropping a check that stops real mistakes.
6. **The order of the branches,** starting with `sure-two-lines`.

## 10. Adam's decisions, 2026-12-23

1. **All six points in section 9 are approved as written.**
2. **Branch 7 (`sure-count-2`) is a checkpoint.** With its real numbers, Adam decides whether the gate is built and switched on at all. Branches 8 to 10 do not start before that decision.
3. **Branches 1 to 4 are worth shipping on their own,** whatever is decided about the gate.
