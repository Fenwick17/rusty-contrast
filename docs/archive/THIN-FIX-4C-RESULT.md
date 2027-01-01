# Result: fix 4c, followed thin text measured against the typed colour

2026-12-20, branch `thin-fix-4c`. One round, nothing tuned. Rules and sets: `docs/DETECTOR-EVAL.md`, "Fix 4c", with the hidden-letters reading in force. The rule:
`docs/THIN-FIX-DESIGN.md`, 4c. `main` is c47bb9b. It was run again on every set, and gave the stored results of fix 2a exactly. The fix was commit f00a3f4.

**Two rules fail: the worst point in sweep A is 0.68 off, and there is one new wrong FAIL. The code is reverted and all of fix 4 stops. Sweeps E and F were not opened**, because
the held-out round is only for a fix that holds rules 1 to 5.

## Rules 1 to 5

| | Sweep A with its copies | Drawn sets | Box sizes | Corpus | B | C | D | Db |
|---|---|---|---|---|---|---|---|---|
| 1. New wrong High | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 2. New wrong PASS | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, typed (limit) | 0 (0) | 1 (15) | | | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, estimated (limit) | 0 (0) | 0 (18) | | | 0 | 0 | 0 | 0 |
| 3. Downgrades (limit) | 0 (1) | 0 (96) | | | 0 | 0 | 0 | 0 |
| **New wrong FAIL (limit 0)** | 0 | **1** | 0 | 0 | 0 | 0 | 0 | 0 |
| 4. Cells changed | | | 0 | 0 | | | | |
| Estimated results identical | yes | yes | yes | yes | yes | yes | yes | yes |

- B, C, D and Db are design data, not held-out evidence.
- Box sizes and corpus have no true background, so there the rows mean only that no verdict changed.
- Typed wrong PASS on the drawn sets is 6 before and after. Typed wrong FAIL is 12 before and **13** after.

## Rule 5 fails: sweep A as it is, 100 px, typed

| Box | | Verdict at 4.5:1 | At 3:1 | Typical | Worst | Failing at 4.5:1 |
|---|---|---|---|---|---|---|
| Truth | | PASS | PASS | 5.60 | 5.20 | 0% |
| Model | `main` | **wrong FAIL** | PASS | 5.34 | 3.84 | 13.68% |
| | 4c | right PASS | PASS | 5.60 | **4.52** | 0% |
| Hand-style | `main` | **wrong FAIL** | PASS | 5.35 | 3.84 | 11.79% |
| | 4c | right PASS | PASS | 5.58 | **4.52** | 0% |

Verdict, typical and failing share hold. The worst point may be 0.05 off and is 0.68 off. It is also only 0.02 above the limit of 4.5.

**Why.** The level strokes of Lato Hairline are thinner than its upright ones (0.99 and 1.20 px in `docs/THIN-SWEEP.md`). The full amount here is 1.15, the level strokes hold 1.00, and that is
87%, under the limit of 90%. So the rule takes them for faded strokes and compares the background next to them as before. At 150, 200 and 250 px some strokes also
fall under the limit (from 82%), but there they reach black, so it does no harm. The hand values in the design had only upright stems, so they did not show this.

## The new wrong FAIL

`sky-dev`, `bold-small-200-6b0f1a-drawn`, box "moved", JPEG, typed `#6b0f1a`. True failing share 0%, true typical 4.76 and worst 4.59.

| | Verdict | Failing | Typical | Failing pixels: background | Beside a letter | Letter ink |
|---|---|---|---|---|---|---|
| `main` | right PASS | 3.36% | 4.99 | 67 | 62 | 26 |
| 4c | **wrong FAIL** | 5.29% | 4.81 | 106 | 112 | 26 |

`main` reads a text colour that is too dark, which hides part of the fault. 4c uses the right colour, so the typical ratio is closer to the truth. But the true contrast is just over the limit, and
JPEG noise and blurred edges then push more pixels under it. Without following the text, the share is 5.77%.

## The row of 34

Typed FAIL only because thin strokes of visible letters were measured as background (`docs/archive/HIDDEN-LETTERS-READING.md`): **34 before, the same 34 after.** In only one of them is the text followed,
and only that one has another number. The others go by the plain route, which 4c does not touch.

## What changed otherwise

- Sweep A at quality 90, 150 px: worst 4.77 to 4.89. B at 100 px: worst 9.62 to 12.53. C at 100 and 150 px: only the typical ratio, up to 1.00 higher. No verdict changed.
- The failing share of 33 drawn checks changed: down in 26, up in 7. One verdict changed, the one above.
- `photo-contrast-small.jpg` line 2 at 0.7 was allowed to change and did not: FAIL, 14.12%. Why was not looked into.
- Four typed wrong FAILs stay, all at 4.5:1: sweep A at 60 px, and its copy at 100 px and quality 90, both boxes each.

## What is left

- The wrong FAIL at 100 px stays in the app. Fix 3 (C1) would make it CAN'T CONFIRM. It is approved, and the files of sweep E that it waited for now exist.
- 4d is not built. The design says that all of fix 4 stops when 4c fails.
