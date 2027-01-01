# The baseline when a FAIL on hidden letters is right

Run on 2026-12-19, branch `hidden-letters-reading`, core of `main` at e1ef39b (with thin text fix 1). Scoring only: no product code, threshold or verdict changed.
The decision and the words are in `docs/DETECTOR-EVAL.md`, "Hidden letters: what 'wrong FAIL' means from now on".

## Answer

| Drawn sets, 1,200 checks | Typed, old | Typed, new | Estimated, old | Estimated, new |
|---|---|---|---|---|
| Right PASS | 374 | 372 | 348 | 348 |
| Right FAIL | 389 | 405 | 508 | 561 |
| Wrong PASS | 4 | **6** | 0 | 0 |
| Wrong FAIL | 34 | **12** | 91 | **16** |
| Right verdict, wrong reason | | 6 | | 22 |
| Cautious | | 275 | | |
| CAN'T CONFIRM | 399 | 124 | 88 | 88 |
| Not measured (no High colour) | 0 | 0 | 165 | 165 |

- **No wrong FAIL is left on the patch set**, typed or estimated. The 16 left with an estimated colour are 15 on the sky set (10 with a wrong colour) and 1 on the gradient set.
- **Wrong PASS rises by 2, typed.** Two PASS results on boxes with hidden letters counted as right before.
- Only the patch set changes. It has 400 checks, 366 of them on boxes with hidden letters.

## Patch set

| | Typed, old | Typed, new | Estimated, old | Estimated, new |
|---|---|---|---|---|
| Right PASS | 28 | 26 | 32 | 32 |
| Right FAIL | 25 | 41 | 193 | 246 |
| Wrong PASS | 2 | 4 | 0 | 0 |
| Wrong FAIL | 22 | 0 | 75 | 0 |
| Right verdict, wrong reason | | 6 | | 22 |
| Cautious | | 275 | | |
| CAN'T CONFIRM | 323 | 48 | 61 | 61 |
| Not measured | 0 | 0 | 39 | 39 |

**The four wrong PASSes, all typed, all 10 or 16 px text:**

| Picture | Box | File | Counted before as |
|---|---|---|---|
| `high-contrast-16-ffffff-sharp-4block` | grown | JPEG | right PASS |
| `script-10-101418-sharp-1round` | grown | JPEG | right PASS |
| `high-contrast-10-ffffff-sharp-4cloud` | grown | PNG | wrong PASS |
| `bold-10-ffffff-sharp-4round` | neat | PNG | wrong PASS |

With an estimated colour the first two are CAN'T CONFIRM and the last two a right FAIL.

## Right verdict, wrong reason

| FAIL on a box with hidden letters | Typed | Estimated |
|---|---|---|
| All | 47 | 268 |
| Over 5% only because of visible letters **joined to the patch** (this category) | 6 | 22 |
| Over 5% only because of visible letters, but **not only joined ones** (counted as right FAIL) | 34 | 0 |
| Still over 5% without any visible letter | 7 | 246 |

- The 22 estimated ones were all wrong FAILs before. They are on 60, 130 and 300 px text. Of the 6 typed ones, 5 were right FAILs and 1 a wrong FAIL.
- **The 34 are a different fault.** They are on 10 and 16 px text. No failing pixel is background: the thin strokes of visible letters are measured as background.
  Before, 17 of them were wrong FAILs. They no longer show as an error in the totals, so **a fix for thin strokes must be read from this row, not from the wrong FAILs**.

## Sets that do not change

None has a label for hidden letters. The sweeps have no hidden letters, so `letters_may_be_hidden` there stays CAN'T CONFIRM and is not "cautious". Old and new are the same in every cell.

| Sweeps | Colour | Right PASS | Right FAIL | Wrong PASS | Wrong FAIL | CAN'T CONFIRM | Of these, "may be hidden" |
|---|---|---|---|---|---|---|---|
| A as it is | typed | 12 | 0 | 0 | 4 | 8 | 8 |
| | estimated | 10 | 0 | 0 | 0 | 2 | 0 |
| A, quality 90 | typed | 14 | 0 | 0 | 2 | 8 | 4 |
| | estimated | 10 | 0 | 0 | 0 | 2 | 0 |
| A, quality 75 | typed | 16 | 0 | 0 | 0 | 8 | 0 |
| | estimated | 10 | 0 | 0 | 2 | 0 | 0 |
| B | typed | 12 | 0 | 0 | 0 | 4 | 4 |
| | estimated | 8 | 0 | 0 | 0 | 0 | 0 |
| C | typed | 12 | 0 | 0 | 0 | 4 | 0 |
| | estimated | 14 | 0 | 0 | 0 | 2 | 0 |

| Drawn | Colour | Right PASS | Right FAIL | Wrong PASS | Wrong FAIL | CAN'T CONFIRM |
|---|---|---|---|---|---|---|
| Gradient | typed | 197 | 145 | 2 | 3 | 53 |
| | estimated | 197 | 114 | 0 | 1 | 10 |
| Sky | typed | 149 | 219 | 0 | 9 | 23 |
| | estimated | 119 | 201 | 0 | 15 | 17 |

The box sizes and the corpus have no true background, so their verdicts are only counted.

| Set | Colour | Checks | PASS | FAIL | CAN'T CONFIRM | No High colour |
|---|---|---|---|---|---|---|
| Box sizes, 42 corpus lines | typed | 294 | 73 | 221 | 0 | |
| | estimated | 294 | 62 | 161 | 30 | 41 |
| Box sizes, 12 H1/H2 lines | typed | 84 | 9 | 64 | 11 | |
| | estimated | 84 | 16 | 61 | 4 | 3 |
| Corpus, `--gradient --real` | typed | 378 | 100 | 278 | 0 | |
| | estimated | 378 | 81 | 208 | 35 | 54 |

## What it means for later fixes

- **Limits of rule 3 on the drawn sets** (2% of right PASS and FAIL, rounded down), if only those two count: typed 2% of 777 is 15, as before. Estimated 2% of 909 is 18; with the
  old words on today's `main` it is 2% of 856, 17.
- **Not decided:** is it a lost verdict when a fix turns "right verdict, wrong reason" into CAN'T CONFIRM? Option P1 of the diagnosis would do that to 22 cases, over the limit of 18.

## How it was run

- The drawn sets were run again. All 1,200 verdicts, estimates and old labels are the same as the stored ones of fix 1.
- The other sets were not run again: the core has changed only by a test since their stored results, and the reading does not touch them.
- "Old" is today's `main`, with fix 1. `docs/archive/THIN-FIX-BASELINE.md` is from before it, so its estimated numbers differ (94 wrong FAILs there, 91 here).
- The category was corrected once after the first run, because it did not ask whether a letter is joined to the patch. See the registered text.
- Letters count as joined when their ink touches the widest place the patch can be. For clouds this can call too many joined, and can also hide visible letters under the patch.
- Sweeps D, Db, E and F were not opened.

      python3 tools/detector-eval/background-truth.py    # again if truth.json is older than this branch
      cargo eval-detect --background-audit-sets          # about 80 s on half of the cores
