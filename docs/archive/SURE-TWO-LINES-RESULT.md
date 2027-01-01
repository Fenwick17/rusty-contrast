# Result: fix 1, two lines in one box

2026-12-23, branch `sure-two-lines`. Round 1, one run, nothing tuned. Rules and readings: `docs/DETECTOR-EVAL.md`, "Two lines in one box". The fix: `docs/archive/SURE-VERDICT-DESIGN-2.md`, "Fix 1".
`main` is 62906eb. The fix was commit 626c5f7, its tests 9be9588.

**Rules 1, 3, 5 and 6 hold. Rule 2 fails for typed colours (29 stay, at most 26 may). Rule 4 fails on both shadow sets (3.16% to 5.66% lost, at most 1% may be). The code is reverted.**
`neighbour-held-out` is drawn but was not scored. Sweep F was not opened.

## The rules

| Rule | Limit | Typed | Estimated | |
|---|---|---|---|---|
| 1. The 28 sure wrong FAILs that stay | 0 | 0 | 0 | holds |
| 2. The rest of "strong by faint" that stays | 10% | **29 of 266 (10.90%)** | 9 of 228 (3.95%) | **fails** |
| 3. Lines alone, right PASS lost | 1% | 0 of 708 | 0 of 740 | holds |
| 3. Lines alone, right FAIL lost | 1% | 0 of 800 | 0 of 692 | holds |
| 4. Sets of one line, right verdicts lost | 1% per set | see below | see below | **fails** |
| 5. Corpus, labelled boxes that fire | 0 of 42 | 0 | 0 | holds |
| 5. Corpus, box sizes that fire | 7 of 378 | 0 | 0 | holds |
| 6. New PASS or FAIL, or a changed number | 0 | 0 | 0 | holds |

## Rule 2: what stays

| | Neat | Grown 10% | Grown 25% | Grown 50% | Moved | Small | Large | PNG | JPEG |
|---|---|---|---|---|---|---|---|---|---|
| Typed, 29 | 8 | 10 | 6 | 2 | 3 | 28 | 1 | 17 | 12 |
| Estimated, 9 | 3 | 2 | 3 | 0 | 1 | 8 | 1 | 4 | 5 |

All 38 are in the font `serif`.

## Rule 4: right verdicts lost, per set

| Set | Typed | Estimated | |
|---|---|---|---|
| `gradient-dev` | 1 of 2,084 (0.05%) | 1 of 1,943 (0.05%) | holds |
| `gradient-held-out` | 0 of 2,126 | 0 of 1,864 | holds |
| `gradient-large-held-out` | 0 of 7,112 | 0 of 6,495 | holds |
| `patch-dev` | 0 of 2,942 | 0 of 7,929 | holds |
| `patch-held-out` | 0 of 3,149 | 0 of 7,520 | holds |
| `shadow-dev` | **29 of 664 (4.37%)** | **29 of 512 (5.66%)** | **fails** |
| `shadow-held-out` | **21 of 664 (3.16%)** | **19 of 527 (3.61%)** | **fails** |
| `sky-dev` | 17 of 2,098 (0.81%) | 17 of 1,712 (0.99%) | holds |
| `sky-held-out` | 0 of 2,191 | 0 of 1,890 | holds |
| `steep-dev` | 1 of 1,338 (0.07%) | 5 of 1,158 (0.43%) | holds |
| `steep-final` | 0 of 1,562 | 0 of 1,263 | holds |
| `steep-held-out` | 5 of 1,194 (0.42%) | 4 of 1,068 (0.37%) | holds |
| `text-variety` | 0 of 279 | 0 of 255 | holds |

The 98 lost on the shadow sets are all right FAILs of plain text, with no effect on it. 96 are on the "moved" box and 2 on the "neat" box. Why the test fires there was not looked into.

## Reported without a limit, `neighbour-dev`

| | Typed, `main` | Typed, fix 1 | Estimated, `main` | Estimated, fix 1 |
|---|---|---|---|---|
| Wrong FAIL | 459 | 121 | 317 | 17 |
| Wrong PASS | 0 | 0 | 178 | 178 |
| Right PASS | 1,848 | 1,287 | 1,922 | 1,377 |
| Right FAIL | 2,355 | 1,903 | 1,951 | 1,515 |

- Boxes with part of a second line lose 561 of 1,140 right PASS and 452 of 1,555 right FAIL typed, and 545 of 1,182 and 436 of 1,259 estimated.
- The test fired on 2,632 of the 9,600 checks. A truly empty band was there in 662 of them (25%).
- Rule 1 on `neighbour-held-out`: not measured.
