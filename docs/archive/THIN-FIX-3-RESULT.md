# Result: fix 3 (C1), thin typed text needs more to fail

2026-12-20, branch `thin-fix-3`. One round, nothing tuned. Rules and sets: `docs/DETECTOR-EVAL.md`, "Fix 3", with the hidden-letters reading in force. The rule:
`docs/THIN-FIX-DESIGN.md`, "Fix 3". `main` is 454cf0d. The fix was commit 7bef867.

**Rules 1 to 5 hold. Rule 6 fails: on sweep E, two right FAILs of `main` become CAN'T CONFIRM, and none may be lost. The code is reverted and fix 3 stops. There is no second round.**
Sweep F was not opened.

## Rules 1 to 5

| | Sweep A with its copies | Drawn sets | Box sizes | Corpus | B | C | D | Db |
|---|---|---|---|---|---|---|---|---|
| 1. New wrong High | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 2. New wrong PASS | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, typed (limit) | 0 (0) | 3 (15) | | | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, estimated (limit) | 0 (0) | 0 (18) | | | 0 | 0 | 0 | 0 |
| 3. Downgrades (limit) | 0 (1) | 0 (96) | | | 0 | 0 | 0 | 0 |
| 4. Cells changed | | | 0 | 0 | | | | |
| Estimated results identical | yes | yes | yes | yes | yes | yes | yes | yes |

- B, C, D and Db are design data, not held-out evidence.
- Box sizes and corpus have no true background, so there the rows mean only that no verdict changed.
- `photo-contrast-small.jpg` line 2 at 0.7 was allowed to change and did not.

**Rule 5 holds.** Sweep A, 100 px, typed at 4.5:1. The numbers shown do not change, and at 3:1 all stay PASS.

| Picture | Box | Failing | `main` | Fix 3 |
|---|---|---|---|---|
| As it is | Model | 13.68% | wrong FAIL | CAN'T CONFIRM |
| | Hand-style | 11.79% | wrong FAIL | CAN'T CONFIRM |
| Quality 90 | Model | 12.88% | wrong FAIL | CAN'T CONFIRM |
| | Hand-style | 12.18% | wrong FAIL | CAN'T CONFIRM |

**All four changes on the drawn sets,** typed, FAIL to CAN'T CONFIRM, all PNG:

| Picture | Box | Failing | On `main` |
|---|---|---|---|
| `low-serif-small-vanish-photo` | word | 5.37% | right FAIL |
| `readable-serif-small-vertical-photo` | tight | 9.56% | **wrong FAIL** |
| `high-contrast-10-101418-sharp-1block` | neat | 14.70% | right FAIL (hidden letters) |
| `high-contrast-10-ffffff-sharp-1block` | grown | 9.89% | right FAIL (hidden letters) |

- Typed wrong FAIL on the drawn sets: 12 before, 11 after.
- One of the row of 34 in `docs/archive/HIDDEN-LETTERS-READING.md` becomes CAN'T CONFIRM: 34 before, 33 after.

## Rule 6: sweep E

### The truth, written down before scoring

Worked out from the clean photo and black text (`#000000`) only, with a script of its own that does not use the app. The text is "Thin", Lato Hairline, 100 px. The box is the one
drawn by hand, 205 x 110. The end of the word crosses a dark part of the photo. True background is every pixel more than 2 px from a letter that can be seen in the difference between
the two pictures.

| True background (pixels) | Typical ratio | Worst | Below 4.5:1 | Below 3:1 | True verdict, both thresholds |
|---|---|---|---|---|---|
| 19,609 | 20.82 | 1.48 | **12.74%** | **9.65%** | **FAIL** |

- Counting a letter from 10, 15 or 25 levels of change gives 12.74 to 12.78% and 9.65 to 9.69%. The whole box, letters included, gives 12.67% and 9.53%.
- What fix 3 must do, typed: **FAIL at both thresholds.** A FAIL of `main` that becomes CAN'T CONFIRM is a lost verdict, and none is allowed.

### The result: rule 3 fails

`main` and the fix in the same run, once, typed colour only.

| Limit | `main` | Fix 3 | Typical | Worst | Failing (true share) |
|---|---|---|---|---|---|
| 4.5:1 | right FAIL | **CAN'T CONFIRM** | 20.82 | 1.06 | 12.96% (12.72%) |
| 3:1 | right FAIL | **CAN'T CONFIRM** | 20.82 | 1.06 | 10.63% (9.65%) |

- Lost verdicts: **2 of 2**. New wrong PASS: 0. No estimate was scored.
- The evaluation tool puts the true share at 4.5:1 at 12.72%, not 12.74%. The verdict is the same.

**Why.** The failing share alone does not tell the two cases apart. On sweep A, blur makes 11.79 to 13.68% of the background fail where the truth is 0%. On sweep E, 12.96% fails and it is real.
Both are thin, followed text, so fix 3 treats them the same.

## What is left

- The wrong FAIL at 100 px on sweep A stays in the app. Fixes 3 and 4 have both stopped.
- Sweep E has been opened and is no longer held-out. Sweep F is still blind.
- The change to the evaluation tool stays: it reads boxes drawn by hand when a picture has them.
