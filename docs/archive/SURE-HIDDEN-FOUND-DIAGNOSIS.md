# Why the check for hidden bars missed four boxes

2026-12-24, branch `sure-hidden-found-diagnosis`. **Diagnosis only.** Nothing was changed, tuned or tried. It explains `docs/archive/SURE-HIDDEN-FOUND-RESULT.md`; the old result stands.
`bars-held-out` was not scored. Sweep F and Adam's local pictures were not opened.

## Answer

1. **The bars count as strokes.** The check learns the "usual stroke" from the middle lines of everything it found. At size 96 the bars supply just over a quarter of those pixels, so the check takes a bar for a normal stroke and its limit rises above the bar.
2. **Only size 96 is hit because its bars are an even number of pixels wide.** The middle line of an even width is 2 px thick and counts twice. At 72 and 128 the width is odd and it counts once.
3. **JPEG is not the reason.** The bars come through it the same at all three sizes.
4. **Counting each middle line once would probably stop the four, but only just.** The real weakness stays: the check fails whenever bars supply more than a quarter of the middle lines.
5. **A second round does not look worth using** for that change. But the gate, as designed, does not catch these four either (section 5).

## Method

- Verdicts come from the stored files. They hold no thickness, so a scratch program (not committed) compiled the unchanged core and printed what round 1's check compares. The measure and limits are the same code; round 1 only applied them to the text found.
- It agrees with the stored round 1 result on every JPEG box of the three pictures, typed and estimated.
- The committed drawing script gave the masks of letters and bars. The redrawn pictures are identical to the stored PNGs.
- More than the four boxes were read: the other two pictures, for question 2, and the four boxes made 12% smaller and larger, for question 5. No set was run.

**Terms.** *Depth* is the number of steps from the outside of a shape, so about half its width. A *middle pixel* is as deep as all its neighbours. The *usual stroke* is the depth at 75% of the sorted middle pixels. The *limit* is 2.25 times that, plus 1. The check fires when something is deeper than the limit.

## 1. The four boxes

`trap-script-96-solid-photo-patch`, JPEG. Typed and estimated give the same numbers, because the same text is found.

| Box | Usual stroke | Limit | Deepest (a bar) | Fires |
|---|---|---|---|---|
| neat, tight, loose | 15 | 34.75 | 27 | No |
| shifted | 27 | 61.75 | 27 | No |
| *word (was stopped)* | *10* | *23.5* | *27* | *Yes* |

- **The real stroke is 5 deep** (letters drawn without bars). With that, the limit would be 12.25 and all four would fire.
- **It fires only if the usual stroke is at most 11.** So at most 25% of the middle pixels may be deeper than 11.

| Box | Middle pixels deeper than 11 |
|---|---|
| neat, tight, loose | 25.5% |
| shifted | 26.9% |
| *word* | *24.4%* |

The four miss by 0.5 to 1.9 points, and `word` was caught by 0.6. A depth of 15 or 10 is neither a stroke nor a bar: it comes from the few pixels where the two join.

The box `cut` of this picture also stays a wrong PASS (27.7%, usual stroke 27). It is not one of the 14.

## 2. The other two sizes

Box `neat`, JPEG. "Share too deep" is the share of the middle pixels above the largest usual stroke that still fires.

| | 72 | **96** | 128 |
|---|---|---|---|
| Bar width, px | 41 | **54** | 71 |
| Bar depth | 21 | **27** | 36 |
| Bar middle lines that are 2 px thick | 0% | **100%** | 2% |
| Middle pixels at bar depth | 186 | **476** | 338 |
| All other middle pixels | 992 | **1,456** | 1,877 |
| Share too deep, neat | 17.0% | **25.5%** | 15.7% |
| Share too deep, all boxes of the 14 | 14.5 to 17.5% | **24.4 to 26.9%** | 15.2 to 17.0% |
| Usual stroke | 4 | **15** | 7 |
| Limit | 10 | **34.75** | 16.75 |
| Fires | Yes | **No** | Yes |

- The three pictures have the same design at three scales. Bar depth against stroke depth is alike (5.3, 5.4 and 5.1 times). Only odd or even differs.
- About two thirds of the letters' own middle pixels are in 2 px lines at every size (62 to 69%), so letters gain the same at each size and only the bars jump.

## 3. JPEG

The bars are drawn 15 levels from the text. Inside the bars, away from edges and letters:

| | 72 | 96 | 128 |
|---|---|---|---|
| Levels from the text, PNG | 15 | 15 | 15 |
| Levels from the text, JPEG, median | 15 | 15 | 15 |
| The same, 95% of pixels at most | 17 | 16 | 16 |
| Bar depth as drawn, and in the JPEG | 21, 21 | 27, 27 | 36, 36 |
| Bar pixels taken as text, JPEG | 100% | 100% | 100% |

- **Colour drift and thickness are the same at all three sizes.** The 96 bars do not survive differently.
- **The fault is there without JPEG.** Worked out from the drawing alone, letters plus bars at 96 have a usual stroke of 27 and a limit of 61.75.
- **What JPEG does do** is let the bars in. On PNG the text found is not used, and no typed check of these pictures is a PASS. JPEG softens the step between letter and bar, the finder follows it, and the bars count as text. That is the same for all three pictures.

## 4. Would a general change fix it?

Nothing here was built. The figures are arithmetic on the numbers above, for these pictures only.

### A. Count each middle line once, whatever its width

This corrects a real error in the measure and is not made for this picture. Share too deep, which must be at most 25%:

| | Now | Counted once |
|---|---|---|
| 96: neat, tight, loose | 25.5% | 21.5% |
| 96: shifted | 26.9% | 22.6% |
| 96: word | 24.4% | 19.9% |
| 72: the four boxes | 17.0 to 17.5% | 22.7 to 23.4% |
| 128: the five boxes | 15.2 to 17.0% | 21.0 to 23.4% |

- **All 14 would be stopped, but the other two sizes lose most of their margin,** because their letters are partly counted twice today.
- `shifted` made 12% smaller would be at 25.2%, so it would still pass.
- **Rules in danger:**
  - **Rule 3, most of all.** These pictures have three bars. `bars-held-out` has pictures with four, and by these figures one more bar of this shape would go over 25%.
  - **Rule 6.** The shipped check for typed colours and typed gradients uses the same measure. A changed usual stroke can also turn "CAN'T CONFIRM" back into a PASS. Keeping the change to the new check avoids that.
  - **Rule 4.** The usual stroke can fall in fonts whose thin strokes are odd and thick ones even.

### B. Read the usual stroke lower than at 75%

- At 70% or 65% it is 5 on all four boxes, so all four would fire. That number would be chosen after seeing this result.
- **Rule 4 is in danger, above all its 5% per font.** On `patch-dev`, the shipped check kept 97.6% of plain passes at 50% and 100% at 75%, and two fonts or sizes fell under 95%. At 75% a thin script font already kept only 88% on `patch-held-out`. 65% and 70% were never measured.
- Rule 5 is in danger for the same reason: letters with thick and thin strokes.

### C. Other limits

- **Bar depth against letter height.** The finder already drops a shape deeper than 0.22 of the tallest one. These bars are at 0.19 to 0.20. A lower number would drop heavy letters (rules 4, 5 and 6).
- **The factor 2.25.** With a usual stroke of 27, no factor of 1 or more can fire on a depth of 27.

**So no change is both safe and enough.** A is sound but thin, and B is a known cost.

## 5. A second round?

**Recommendation: do not use it for A or B.** A leaves the quarter limit in place and would meet it again on held-out pictures with more bars. B would be tuned to one picture and has already cost right PASSes. A second round also needs new rules and new held-out pictures.

A round would be worth it for a way to learn the stroke that bars cannot outvote. Nothing measured here points to one that is safe for fonts with thick and thin strokes.

**But "leave them to the gate" does not work as the gate stands:**

- In the stored count these four stay a PASS after every change of the box, the colour and the JPEG quality, and they meet all other conditions.
- Adding round 1's check to the gate would not help either. With the box 12% smaller and 12% larger, it does not fire on any of the four, typed or estimated. Its behaviour on the gate's JPEG copies was not checked.
- The design says one wrong verdict that stays sure stops the gate.

**The code of round 1 is reverted, so today all 14 are wrong PASSes, not 4.** Round 1 changed 58 results, all from a wrong PASS to "CAN'T CONFIRM", and lost no right PASS on the opened sets.

### For Adam to decide

1. **Leave the four as a known gap,** listed as a wrong PASS (recommended), or ask for a different way to learn the stroke.
2. **Whether round 1's code ships anyway,** with the four listed as not covered. It missed its own rule 1, so that is a product decision outside the rules, and it was never judged on held-out pictures.
3. **What the gate does with them.** Its rule of zero cannot hold while these four are in the count.
