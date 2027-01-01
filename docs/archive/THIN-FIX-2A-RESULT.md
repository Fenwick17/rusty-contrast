# Result: fix 2, round 2 (2a alone), a dot is not a patch

2026-12-20, branch `thin-fix-2a`. One round, nothing tuned. Rules and sets: `docs/DETECTOR-EVAL.md`, "Fixes for thin text" and "Fix 2, round 2", with the hidden-letters reading in
force. The rule: `docs/THIN-FIX-DESIGN.md`, 2a. `main` is d847cbc. It was run again on every set, and gave the stored results of round 1 exactly.

## Rules 1 to 5: all hold

| | Sweep A with its copies | Drawn sets | Box sizes | Corpus | Sweep B | Sweep C |
|---|---|---|---|---|---|---|
| Estimates | 36 | 1,200 | 378 | 378 | 8 | 8 |
| 1. New wrong High | 0 | 0 | 0 | 0 | 0 | 0 |
| 2. New wrong PASS | 0 | 0 | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, typed (limit) | 0 (0) | 0 (15) | | | 0 | 0 |
| 3. Lost verdicts, estimated (limit) | 0 (0) | 0 (18) | | | 0 | 0 |
| 3. Downgrades (limit) | 0 (1) | 0 (96) | | | 0 | 0 |
| New wrong FAIL (no rule) | 0 | 0 | 0 | 0 | 0 | 0 |
| 4. Cells changed | | | 0 | 0 | | |

- Typed wrong PASS on the drawn sets is 6 before and after. All 1,200 drawn checks are the same, so they say nothing about patches the size of a dot.
- **5, as narrowed before the run, holds.** Sweep A as it is, typed:

| | `main`, both thresholds | 2a, both thresholds | Typical | Worst, model and hand-style box | Background that fails |
|---|---|---|---|---|---|
| 250 px | CAN'T CONFIRM | right PASS | 5.83 | 5.10, 5.10 | 0% |
| 200 px | CAN'T CONFIRM | right PASS | 5.76 | 5.10, 5.20 | 0% |

- Everything that changed is typed CAN'T CONFIRM to right PASS: 8 in sweep A as it is, 4 at 250 px and quality 90, 4 at 250 px in sweep B. No estimated colour or verdict changed.
- Sweeps B and C are design data now, not held-out evidence.
- The samples in `docs/TESTING.md`, "Gradient text" (plain, steep, sky, shadow, close lines, patch) are the same on `main` and with 2a.

## Rule 6: sweeps D and Db

### The truth, written down before scoring

Worked out from the clean photos and black text (`#000000`) only, with a script of its own that does not use the app. Both pictures are "Thin", Lato Hairline, 250 px, on plain sky, with
a black blob in the photo where the dot of the "i" goes. True background is every pixel more than 2 px from a letter. Boxes that do not touch the word are ignored (one in each).

| | Blob | Box | True background (pixels) | Typical ratio | Below 4.5:1 | Below 3:1 |
|---|---|---|---|---|---|---|
| D | 14 x 15 | model | 63,615 | 17.8 | 0.05% | 0.05% |
| | | hand-style | 98,956 | 17.8 | 0.12% | 0.12% |
| Db | 50 x 50 | model | 106,056 | 17.8 | 1.86% | 1.83% |
| | | hand-style | 99,065 | 17.8 | 1.99% | 1.96% |

| | True verdict, both boxes and thresholds | What the fix must do, typed |
|---|---|---|
| D | PASS | PASS at both thresholds on both boxes. The small blob must not stop it |
| Db | By the 5% rule alone PASS, because the blob is only 2% of the background. But it hides the dot, so by the hidden-letters reading the text does not pass | **Never PASS.** A PASS counts as wrong. CAN'T CONFIRM with `letters_may_be_hidden` is cautious and allowed |

- No label for hidden letters exists outside the patch set. Reading Db this way is the stricter choice, and is what Adam's instruction asks for ("the big blob must not give a wrong PASS").
- Estimated colours: 2a cannot change them, so nothing may differ from `main`.

### The result: holds on both

`main` and the fix in the same run, once.

| Typed, both boxes, 4.5:1 and 3:1 | `main` | 2a | |
|---|---|---|---|
| D (4 checks) | CAN'T CONFIRM | **PASS** | Right, as needed. Typical 17.80, worst 17.16 |
| Db (4 checks) | CAN'T CONFIRM | **CAN'T CONFIRM** (`letters_may_be_hidden`) | Cautious, never a PASS, as needed |

- New wrong High, new wrong PASS, lost verdicts, downgrades: 0 on both.
- Estimated colours are the same as on `main`: none on D, Low `#020202` on Db. Neither is High, so nothing is measured.
- The evaluation tool puts the failing background of D at 0.02% on both boxes, not 0.05% and 0.12%. The script above counted more of the blob's own pixels as background. Both are far below
  5%, so the verdict is the same. On Db the two agree.

**Every rule holds, so 2a can ship.**

## What it does not do

- Thin text at 250 and 200 px still gets no estimated colour. That was 2b, which is rejected.
- On D the blob hides the dot of the "i" and the answer is PASS. That is the trade the rule makes: something of the text's colour that stands alone and is at most 10% of the tallest letter
  is no longer reported, also when it covers a dot, a comma or much smaller text in the same box.
- D and Db are one photo, one font and one size. They are opened now, so they are no longer held-out sets.
