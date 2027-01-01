# Result: fix 2, letters hidden behind bars

2026-12-24, branch `sure-hidden-found`. Round 1, one run, nothing tuned. Rules: `docs/DETECTOR-EVAL.md`, "Letters hidden behind bars, when the finder found the text". The fix: `docs/archive/SURE-VERDICT-DESIGN-2.md`, "Fix 2".
The fix was commit 60897ae, its tests ee4cc72.

**Rule 1 fails: 4 of the 14 known wrong PASSes stay, typed and estimated. Every other rule that was judged holds. The code is reverted.**
`bars-held-out` is drawn but was not scored. Sweep F was not opened.

**Later, 2026-12-24:** the same code was adopted outside rule 1 (`docs/archive/SURE-HIDDEN-FOUND-ADOPT-RESULT.md`).

## The rules

| Rule | Limit | Typed | Estimated | |
|---|---|---|---|---|
| 1. The 14 that still pass | 0 | **4** | **4** | **fails** |
| 2. The 3 that only the JPEG step stops, still pass | reported | 2 of 2 | 1 of 1 | the step stays |
| 3. Hidden letters, opened sets | reported | below | below | |
| 3. Hidden letters, `bars-held-out` | 2% | not scored | not scored | |
| 4. Right PASS lost, opened sets | 2% per set, 5% per font | 0 | 0 | holds |
| 4. Right PASS lost, `bars-held-out` | 2%, 5% per font | not scored | not scored | |
| 5. Corpus, labelled boxes | 0 of 42 | 0 | 0 | holds |
| 5. Corpus, box sizes | 7 of 378 | 0 | 0 | holds |
| 6. Any other change (137,704 checks) | 0 | 0 | 0 | holds |

## Rule 1: which stay

All are `trap-script-*-solid-photo-patch`, JPEG. Typed and estimated are the same.

| Letter size | Stopped | Still PASS |
|---|---|---|
| 128 | 5 of 5 | |
| 96 | 1 of 5 (word) | neat, tight, loose, shifted |
| 72 | 4 of 4 | |

Why these four stay was not measured.

## What the fix changed

58 results of 137,704, all JPEG, all from a wrong PASS to "CAN'T CONFIRM". No right PASS was lost.

| Set | Typed | Estimated |
|---|---|---|
| `gradient-large-held-out` | 26 | 26 |
| `shadow-dev` | 1 | 1 |
| `shadow-held-out` | 2 | 2 |

## Rule 3: wrong PASSes on hidden letters, before and after

"Found" is the part where the finder's text was measured, which is all that the fix covers.

| Set | Typed | Typed, found | Estimated | Estimated, found |
|---|---|---|---|---|
| `gradient-dev` | 2 to 2 of 560 | 1 to 1 | 0 to 0 of 560 | 0 to 0 |
| `gradient-held-out` | 3 to 3 of 552 | 0 to 0 | 0 to 0 of 552 | 0 to 0 |
| `gradient-large-held-out` | 64 to 38 of 1664 | 31 to 5 | 31 to 5 of 1664 | 31 to 5 |
| `steep-dev` | 4 to 4 of 578 | 0 to 0 | 0 to 0 of 578 | 0 to 0 |
| `steep-final` | 6 to 6 of 556 | 0 to 0 | 0 to 0 of 556 | 0 to 0 |
| `steep-held-out` | 8 to 8 of 544 | 0 to 0 | 0 to 0 of 544 | 0 to 0 |
| `patch-dev` | 219 to 219 of 10368 | 33 to 33 | 27 to 27 of 10368 | 27 to 27 |
| `patch-held-out` | 361 to 361 of 10368 | 24 to 24 | 12 to 12 of 10368 | 12 to 12 |

## Rule 4: right PASSes lost, per set

| Set | Typed | Estimated |
|---|---|---|
| `gradient-dev` | 0 of 1148 | 0 of 1211 |
| `gradient-held-out` | 0 of 1216 | 0 of 1203 |
| `gradient-large-held-out` | 0 of 4364 | 0 of 4392 |
| `steep-dev` | 0 of 438 | 0 of 516 |
| `steep-final` | 0 of 653 | 0 of 617 |
| `steep-held-out` | 0 of 366 | 0 of 422 |
| `patch-dev` | 0 of 988 | 0 of 1011 |
| `patch-held-out` | 0 of 966 | 0 of 958 |
| `shadow-dev` | 0 of 62 | 0 of 14 |
| `shadow-held-out` | 0 of 32 | 0 of 3 |
| `sky-dev` | 0 of 867 | 0 of 655 |
| `sky-held-out` | 0 of 894 | 0 of 731 |
| `text-variety` | 0 of 159 | 0 of 154 |
| `neighbour-dev` | 0 of 1271 | 0 of 1362 |
| `neighbour-held-out` | 0 of 1126 | 0 of 1237 |
| `single-held-out` | 0 of 472 | 0 of 314 |
