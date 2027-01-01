# The 40% text-share limit: what it costs and what it saves

2026-12-25, branch `text-share-limit-diagnosis`. Investigation only: no code, constant or test changed, and no picture was drawn. Earlier note: [CONFIRM-LIMIT-NOTE.md](../CONFIRM-LIMIT-NOTE.md).

## Answers

1. **On text whose colour is typed correctly, the limit mostly stops right PASSes.** Without it, 111 checks in the gradient sets would become a right PASS and 19 a wrong one. In option C, 229 would become a right PASS and 2 a wrong one.
2. **What it saves is a wrongly typed colour.** With the background's colour typed on the corpus, 5 of 42 lines would become a wrong PASS. Nothing else stops them.
3. **A larger box works on the real pictures.** Tests 3 and 4 become PASS, and option C agrees. Test 4b stays without a PASS.
4. **Options (b) and (c) can both add wrong PASSes,** and each needs a new registered experiment. Option (a) needs nothing.
5. **Option C's ring check on unticked areas** would change 2 of the 11 corpus PASS lines, both because their letters are under 24 px, not because a ring fails.

## 1. Where it is and what it is for

All in `crates/contrasty-core/src/flat.rs`:

- `DEFAULT_MAX_TEXT_SHARE = 0.40` (line 72).
- `reliability()` (line 1277) makes the result `low` above the limit. `area_status()` (line 1297) then turns a pass into CAN'T CONFIRM. A fail stands.
- `measure_one_colour()` (line 1139) is the only measurement that uses it.

Set in slice 4 (2026-12-03, commit `cc358fb`). `docs/DECISIONS.md`, "Reliability signals":

> `--max-text-share` (default 0.40) is the share above which the separation is unreliable

> `unverified` means reliability is low and the measured result would otherwise pass. A failing area stays `fail` regardless of reliability

**No evaluation behind the number 40% was found.** The later test (rule S, `docs/CONFIRM-LIMIT-NOTE.md`) tried to relax the limit and failed. Its conclusion:

> Typing the background colour on a tight box is exactly the case the limit catches, and the stroke test cannot tell the gaps between large letters from letters.

**What it protects against.** Every pixel of the typed colour counts as text and is not measured. If the typed colour is really the background, the part that matters is never measured, and the result can be a PASS.

**Who meets it:**

- **A typed colour:** yes, when the finder adds no text of its own, which is the usual case for solid text.
- **An estimated colour:** no. Text that was found is measured another way, and without found text a pass is never confirmed. So **image 2 was stopped by two rules**: its estimate by the 4.95:1 margin (too close to call), and its typed colour by this limit (47.48%).
- **Option C:** yes, because its PASS also needs a PASS from the ordinary check.
- **The "depends on its outline" message** for a ticked area is not shown above the limit either.

## 2. How many checks hit it

**How this was counted.** The saved results say which checks had no reason code, but not the share or the verdict without the limit. So the same boxes on the existing pictures were checked again with today's core, once with the limit at 40% and once with it off (`max_text_share` 1.0). The small program for this is outside the repo. It gave the recorded result again on every check that could be compared: all 5,184 outline checks, the failing share of all 1,131 stopped checks in the drawn sets, and the corpus totals (100 pass, 278 fail).

"Stopped" means that the limit alone turned a PASS into CAN'T CONFIRM. "Right" and "wrong" are against each set's own truth.

### Corpus

| Checks | Over 40% | Stopped | Would be right PASS | Would be wrong PASS |
|---|---|---|---|---|
| 378 boxes, true colour typed | 8 | 0 | 0 | 0 |
| 42 labelled boxes, **background's colour** typed | 12 | 5 | 0 | **5** |

- The 8 are boxes of `photo-contrast-1.jpg` line 2. They fail anyway.
- The 5 are `flat-contrast-1.jpg` line 1, `photo-contrast-7.jpg` lines 1 to 3 and `photo-text-black.jpg` line 2 (53.7% to 77.5% of the box). A sixth, H2 line 1, is a local picture. It was not run again; the rule S run recorded 52.1%.

### Outline sets (option C, ticked, colour typed, smallest letter 24 px)

| Set | Checks | Over 40% | Stopped | Would be right PASS | Would be wrong PASS |
|---|---|---|---|---|---|
| Development | 2,592 | 324 | 59 | 59 | 0 |
| Held-out | 2,592 | 533 | 170 | 168 | 2 |

- **Main group only:** "should PASS" that gets PASS would go from 87.2% to 92.5% (development) and from 77.0% to 92.4% (held-out), with no wrong PASS.
- **The 2 wrong ones** are `wide-bold-96-water` (PNG, neat and moved box). They belong to the known gap of solid outlines half a letter high (decision 8), where 48 are already wrong today.
- **All 229 are in the neat or the moved box,** in the bold and heavy fonts. With the grown box, the same pictures already get PASS in 227 of them (2 of those are the wrong ones). The other 2 depend on the effect.
- **The same boxes without the tick** (not option C): 254 stopped, of which 232 should PASS and 22 should be CAN'T CONFIRM.

### Gradient sets (one colour typed)

All 130 stopped checks are solid text, which these sets also contain. A typed gradient does not use the limit.

| Set | Checks | Stopped | Would be right PASS | Would be wrong PASS |
|---|---|---|---|---|
| `gradient-dev` | 2,520 | 34 | 26 | 8 |
| `gradient-held-out` | 2,520 | 13 | 13 | 0 |
| `gradient-large-held-out` | 7,560 | 36 | 32 | 4 |
| `steep-dev` | 1,800 | 31 | 25 | 6 |
| `steep-held-out` | 1,800 | 16 | 15 | 1 |
| `steep-final` | 1,800 | 0 | 0 | 0 |
| **All** | **18,000** | **130** | **111** | **19** |

**The 19 are close calls.** They are trap pictures where 5.5% to 8.1% of the background truly fails (limit 5%) and the check finds 3.4% to 5.0%. The colour is right and the text is found. The limit stops them by luck, because the lettering is heavy, not because it sees the problem.

### Other drawn sets, for completeness

| Sets | Checks | Stopped | Right PASS | Wrong PASS |
|---|---|---|---|---|
| Sky, shadow, neighbour and patch (development and held-out), and text variety | 38,156 | 227 | 227 | 0 |

In the patch sets, 695 more checks over the limit hide a patch of the text's colour. Without the limit they stay CAN'T CONFIRM, because the newer check "letters may be hidden" catches all of them. For that danger the limit is no longer needed.

These sets come from the count of 2026-12-22. `gradient-typed`, `bars-held-out` and the 1,200-check audit sample are not in the tables; the audit repeats pictures that are.

## 3. The real pictures with a larger box (reported, not judged)

Ticks and colours as in the rule 5 run. The text is 95 px high in all three, so the boxes grew by 23 px on every side. **The page's advice does not name an amount:** it says "Draw the box larger so it holds more of the background". The quarter comes from the drawn sets' "grown" box.

| Picture | Box | Share | Option C (ticked) | Same area without the tick | Typical | Failing |
|---|---|---|---|---|---|---|
| Test 3 | saved | 44.2% | CAN'T CONFIRM, not sure | CAN'T CONFIRM (limit) | 14.59 | 0.48% |
| Test 3 | grown | 29.8% | **PASS** | PASS | 12.88 | 0.64% |
| Test 4 | saved | 48.1% | CAN'T CONFIRM, not sure | CAN'T CONFIRM (limit) | 9.47 | 0% |
| Test 4 | grown | 31.9% | **PASS** | PASS | 9.39 | 0% |
| Test 4b, shadow | saved | 47.9% | CAN'T CONFIRM, depends on the effect | FAIL | 3.46 | 57.03% |
| Test 4b, shadow | grown | 32.6% | CAN'T CONFIRM, depends on the effect | FAIL | 2.39 | 80.08% |

- All three agree with the hand answers (PASS, PASS, CAN'T CONFIRM). Three pictures are too few for a rate.
- With the limit off, tests 3 and 4 also become PASS in option C on the saved boxes. Nothing else stops them.
- Option C is not in the page. There, a ticked area is still always CAN'T CONFIRM.

## 4. Options

| Option | Risk of a wrong PASS | New registered experiment? |
|---|---|---|
| **(a) Leave it.** The page already says why and asks for a larger box | None added. The user can still get one by following the advice on a close call: with the largest box of the set, all 19 are a PASS today, and right for that box | No |
| **(b) Measure the share over a window that the core grows** | **Real.** The typed background stays caught in the 4 cases tested earlier (a larger box raised its share); `photo-text-black.jpg` line 2 and H2 line 1 were not tested. But the 19 close calls would get through: grown by a quarter of the text height their share falls to 32% or less (by arithmetic, not run), while the failing share still comes from the user's box | **Yes** |
| **(c) Raise the limit** | **Real, and it depends on the number.** See below | **Yes** |

**Option (c) in numbers.** How many of the stopped checks would get through at each limit:

| Limit | Right, gradient sets (111) | Right or wide, option C (229) | Wrong, close calls (19) | Wrong, background typed (5, and H2 line 1) |
|---|---|---|---|---|
| 45% | 44 | 111 | 6 | 0 |
| 50% | 87 | 186 | **19** | 0 |
| 55% | 97 | 219 | 19 | 2 (1 and H2 line 1) |
| 60% | 103 | 225 | 19 | 4 (3 and H2 line 1) |

- The lowest share of a typed background is 52.1%, so 50% leaves little room, and 6 cases are too few to set a number.
- These pictures are what suggests the number, so they cannot also prove it. An experiment needs pictures that were not used here, with wrong colours typed on tight boxes.
- For (b), measuring the contrast over the grown window too is a different option. The answer would then be about a box the user did not draw, which can include the next line of text.

## 5. Option C's ring check on unticked areas (reported only)

The question was to answer this from existing results. There are none: the rings were only ever run on ticked areas. So the corpus was checked once with today's core, colour typed, 24 px as the smallest letter.

| Corpus | PASS today | Stay PASS | Become CAN'T CONFIRM |
|---|---|---|---|
| 42 labelled boxes | 11 | 9 | **2** |
| 378 boxes | 100 | 79 | 21 |

- **The 2 lines are `photo-contrast-small.jpg` 1 and 2.** Their letters are too small to judge (under 24 px). Every ring passes on them. So the height rule changes them, not the rings, although Adam's hand answer for both is FAIL.
- **The 21 boxes:** 18 are those two lines again. The other 3 are 2 boxes of `cursive-overlap.jpg` line 1 (a ring with too few pixels) and 1 of `photo-text-black.jpg` line 3 (the first ring fails and a later one passes).
- **Without the 24 px rule,** no line of the 11 and 3 of the 100 boxes would change.

## Limits

- The drawn sets repeat the same pictures in several boxes and as PNG and JPEG, so the counts are checks, not independent pictures. They say nothing about how often users meet the limit.
- Wrongly typed colours were tested on the corpus only.
- No step came near 20 minutes.
