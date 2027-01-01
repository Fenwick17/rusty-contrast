# Result: fix 1, two lines in one box, round 2

2026-12-23, branch `sure-two-lines-2`. The last round, one run, nothing tuned. Rules and readings: `docs/DETECTOR-EVAL.md`, "Two lines in one box, round 2".
`main` is 06f11fa. The fix is commit 0844b55. Round 1 failed and stays on record: `docs/archive/SURE-TWO-LINES-RESULT.md`.

**Every rule holds, on the opened sets and on both held-out sets. The code stays.** Sweep F was not opened.

## The rules

| Rule | Limit | Opened, typed | Opened, estimated | Held-out, typed | Held-out, estimated |
|---|---|---|---|---|---|
| 1. Sure wrong FAILs that stay | 0 | 0 of 28 | 0 of 28 | 0 of 25 | 0 of 24 |
| 2. The rest of "strong by faint" that stays | 10% | 11 of 255 (4.31%) | 2 of 228 (0.88%) | 4 of 276 (1.45%) | 1 of 267 (0.37%) |
| 3. Lines alone, right PASS lost | 1%, held-out 2% | 0 of 708 | 0 of 740 | 0 of 700 | 0 of 760 |
| 3. Lines alone, right FAIL lost | 1%, held-out 2% | 0 of 800 | 0 of 692 | 0 of 800 | 0 of 800 |
| 4. Boxes with no part of another line, right verdicts lost | 1% per set | at most 0.81%, see below | at most 0.99%, see below | 0 of 1,789 | 0 of 1,052 |
| 4. The same, plain pictures only | 1% | | | 0 of 600 | 0 of 531 |
| 5. Corpus, labelled boxes that fire | 0 of 42 | 0 | 0 | | |
| 5. Corpus, box sizes that fire | 7 of 378 | 0 | 0 | | |
| 6. New PASS or FAIL, or a changed number | 0 | 0 | 0 | 0 | 0 |

Held-out is `neighbour-held-out` for rules 1 to 3, `single-held-out` for rule 4 and both for rule 6.

## Rule 2, reported apart

| | Opened, typed | Opened, estimated | Held-out, typed | Held-out, estimated |
|---|---|---|---|---|
| Equally wrong alone, not counted | 11 | 0 | 0 | 0 |
| Of these, stay | 11 | 0 | 0 | 0 |
| Counted as in round 1 | 22 of 266 (8.27%) | 2 of 228 (0.88%) | 4 of 276 (1.45%) | 1 of 267 (0.37%) |
| Round 1 itself | 29 of 266 (10.90%) | 9 of 228 (3.95%) | | |

The 13 opened ones that stay are in the font `serif`, the 5 held-out ones in `light`. All 18 are small (32 px).

## Rule 4 per set, right verdicts lost

| Set | Typed | Estimated |
|---|---|---|
| `gradient-dev` | 1 of 2,084 (0.05%) | 1 of 1,943 (0.05%) |
| `gradient-held-out` | 0 of 2,126 | 0 of 1,864 |
| `gradient-large-held-out` | 0 of 7,112 | 0 of 6,495 |
| `patch-dev` | 0 of 2,942 | 0 of 7,929 |
| `patch-held-out` | 0 of 3,149 | 0 of 7,520 |
| `shadow-dev` | 1 of 465 (0.22%) | 1 of 349 (0.29%) |
| `shadow-held-out` | 1 of 456 (0.22%) | 1 of 362 (0.28%) |
| `sky-dev` | 17 of 2,098 (0.81%) | **17 of 1,712 (0.99%)** |
| `sky-held-out` | 0 of 2,191 | 0 of 1,890 |
| `steep-dev` | 1 of 1,338 (0.07%) | 5 of 1,158 (0.43%) |
| `steep-final` | 0 of 1,562 | 0 of 1,263 |
| `steep-held-out` | 5 of 1,194 (0.42%) | 4 of 1,068 (0.37%) |
| `text-variety` | 0 of 279 | 0 of 255 |
| `single-held-out` | 0 of 1,789 | 0 of 1,052 |

`sky-dev`, estimated, is on its limit: 18 would miss it.

Counted as in round 1, with the boxes that hold part of a headline:

| Set | Typed | Estimated |
|---|---|---|
| `shadow-dev` | 30 of 664 (4.52%) | 30 of 512 (5.86%) |
| `shadow-held-out` | 21 of 664 (3.16%) | 19 of 527 (3.61%) |

## Reported without a limit

| `neighbour-dev` | Typed, `main` | Typed, fix | Estimated, `main` | Estimated, fix |
|---|---|---|---|---|
| Wrong FAIL | 459 | 104 | 317 | 10 |
| Wrong PASS | 0 | 0 | 178 | 178 |
| Right PASS | 1,848 | 1,271 | 1,922 | 1,362 |
| Right FAIL | 2,355 | 1,903 | 1,951 | 1,515 |

| `neighbour-held-out` | Typed, `main` | Typed, fix | Estimated, `main` | Estimated, fix |
|---|---|---|---|---|
| Wrong FAIL | 507 | 18 | 476 | 15 |
| Wrong PASS | 0 | 0 | 0 | 0 |
| Right PASS | 1,605 | 1,126 | 1,717 | 1,237 |
| Right FAIL | 2,369 | 1,851 | 2,251 | 1,791 |

| Right verdicts lost on boxes with part of a second line | PASS, typed | FAIL, typed | PASS, estimated | FAIL, estimated |
|---|---|---|---|---|
| `neighbour-dev` | 577 of 1,140 | 452 of 1,555 | 560 of 1,182 | 436 of 1,259 |
| `neighbour-held-out` | 479 of 905 | 518 of 1,569 | 480 of 957 | 460 of 1,451 |

The test fired on 2,687 of the 9,600 checks of `neighbour-dev` and 2,887 of the 9,600 of `neighbour-held-out`.

## The fallback

Not needed, because no rule failed. It would have been to use the test only inside the "sure" gate.
