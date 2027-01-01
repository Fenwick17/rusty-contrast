# Result: fix 2 (2a, 2b, 2c), a dot is not a patch and not a stranger

2026-12-20, branch `thin-fix-2`. One round, nothing tuned. Rules and sets: `docs/DETECTOR-EVAL.md`, "Fixes for thin text", with the hidden-letters reading in force. The rule:
`docs/THIN-FIX-DESIGN.md`. `main` is 989d503; its core is the one the stored results of fix 1 and of `docs/archive/HIDDEN-LETTERS-READING.md` were made with, so those are the "before".

**Rule 1 fails: two new wrong High. The code is reverted. Sweeps D and Db were not run or opened, so they are still blind.**

## Rules 1 to 5

| | Sweep A with its copies | Drawn sets | Box sizes | Corpus | Sweep B | Sweep C |
|---|---|---|---|---|---|---|
| Estimates | 36 | 1,200 | 378 | 378 | 8 | 8 |
| **1. New wrong High** | **2** | 0 | 0 | 0 | 0 | 0 |
| 2. New wrong PASS | 0 | 0 | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, typed (limit) | 0 (0) | 0 (15) | | | 0 | 0 |
| 3. Lost verdicts, estimated (limit) | 0 (0) | 0 (18) | | | 0 | 0 |
| 3. Downgrades (limit) | 0 (1) | 0 (96) | | | 0 | 0 |
| New wrong FAIL (no rule) | 0 | 0 | 0 | 0 | 0 | 0 |
| 4. Cells changed | | | 0 | 0 | | |

- Typed wrong PASS on the drawn sets is 6 before and after.
- **5 holds.** Sweep A as it is, 250 and 200 px, both boxes: typed PASS at both thresholds, estimated High `#000000` and PASS.
- Box sizes and corpus have no true background, so their wrong PASS and wrong FAIL rows mean only that no verdict changed.
- Sweeps B and C are design data now, not held-out evidence.

## The two wrong High

| Sweep A, 200 px, quality 75 | `main` | Fix 2 |
|---|---|---|
| Estimate, both boxes | none | **High `#000214`** (black is right: 20 off in blue, 16 allowed) |
| Estimated verdict at 4.5:1 and 3:1 | not measured | right PASS |

- It comes from 2b. 2a does not touch estimates, and 2c only gives Low.
- The dot was the only thing that stopped an answer. With the dot kept, the finder answers as it already does on `main` for the copies at 150 px (`#000317`) and 100 px
  (`#00031b`, and `#000413` at quality 90): High, with blue too strong. The design recorded that fault under "Known before the run". Fix 2 does not cause it, but lets it through in one
  more place, and rule 1 counts that.

## What changed otherwise

Every changed cell is at 250 or 200 px in sweep A and its copies, or at 250 px in sweep B.

| | Sweep A as it is | Quality 90 | Quality 75 | Sweep B |
|---|---|---|---|---|
| Typed CAN'T CONFIRM to right PASS | 8 | 4 | 0 | 4 |
| No High colour to right High | 4 | 4 | 2 | 2 |
| No High colour to wrong High | 0 | 0 | **2** | 0 |

- On the copies the typed worst point was 1.01 (pixels of the letters). It becomes 4.21 to 4.93.
- **The drawn sets do not test this fix.** All 1,200 checks are the same, typed and estimated, as the design expected. They show no harm, but also nothing about patches
  the size of a dot. Only D and Db can show that.

## Not run

Rule 6. Nothing was written down about the true verdicts of D and Db, because that needs their pictures.

## What is left, for Adam

- The plan allows a second round with **2a alone**, because 2b broke the rule. 2a can only take away a typed CAN'T CONFIRM, so it cannot give a wrong High.
- Rule 5 as written also asks for an estimated High at 250 and 200 px. 2a cannot do that, so that part has to be dropped for round 2, before it runs.
- 2b would need the blue shift on re-saved copies dealt with first. That is a separate problem, already on `main`.

## Where it is

The code and its hand-computed tests are in commit ec857e8, reverted by the next one. All its tests passed. Per-case results are in `target/detector-eval/thin-fix-2/`, not committed.
