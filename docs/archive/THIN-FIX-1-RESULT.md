# Result: fix 1 (E1), hairline colours

2026-12-19, branch `thin-fix-1`. One round, nothing tuned. Rules and sets: `docs/DETECTOR-EVAL.md`, "Fixes for thin text". Baseline:
`docs/archive/THIN-FIX-BASELINE.md`. The rule and the note on the page: `docs/THIN-FIX-DESIGN.md`.

**Every rule holds, so fix 1 can ship.**

## Rules 1 to 5

| | Sweep A with its copies | Drawn sets | Box sizes | Corpus |
|---|---|---|---|---|
| Estimates | 36 | 1,200 | 378 | 378 |
| 1. New wrong High | 0 | 0 | 0 | 0 |
| 2. New wrong PASS | 0 | 0 | 0 | 0 |
| 3. Lost verdicts, typed (limit) | 0 (0) | 0 (15) | | |
| 3. Lost verdicts, estimated (limit) | 0 (0) | 0 (18) | | |
| 3. Downgrades (limit) | 0 (1) | 40 (100) | | |
| Right verdicts from a wrong High, now gone | 0 | 4 | | |
| Wrong High removed | 6 of 12 | 11 of 71 | 0 of 11 | 0 of 5 |
| 4. Cells changed | | | 0 | 0 |

- **5. Holds on both boxes.** 60 px is Low as it is and at quality 90 and 75. 100 px as it is stays High `#000000`.
- The suggestions at 60 px are `#1b2129` and `#384454`, as forecast. Neither is right (black).
- All 40 downgrades are on gradient text, 4.0% of the 1,007 right High results. The forecast was 17. Each took a right verdict with it, which rule 3 does not count again.
- The 4 right verdicts from a wrong High are 3 on the patch set and 1 on the sky set. The wrong High removed there are 10 and 1.
- Also on gradient text: 3 High results that could not be judged are now Low.
- Wrong FAILs with an estimated colour fall from 94 to 91 on the drawn sets and from 14 to 2 on sweep A with its copies.
- `photo-contrast-small.jpg` line 2 was allowed to change and did not.

## Rule 6: held-out sweeps B and C

`main` (3fe9c5f) and the fix, 4 pictures and 8 estimates each. Both truth blocks could be read.

| | Sweep B | Sweep C |
|---|---|---|
| New wrong High | 0 | 0 |
| New wrong PASS | 0 | 0 |
| Lost verdicts, typed, of | 0 of 12 | 0 of 12 |
| Lost verdicts, estimated, of | 0 of 10 | 0 of 14 |
| Downgrades, of right High | 0 of 4 | 0 of 6 |
| Right verdicts from a wrong High, now gone | 2 | 0 |
| Wrong High, before and after | 2, 0 | 2, 2 |

- B at 60 px: High `#c2c2c4` is now Low, with that one suggestion. The 2 verdicts that went are PASS at 3:1, one per box.
- **C at 60 px stays a wrong High**, `#444548`, on both boxes. The fix does not catch it. The design says that evenly diluted strokes still give a wrong High; whether that is
  the cause here was not looked into.
- `main` was run a second time on B and C, only because its first run could not save its per-case file. The totals were the same. The fix was run once.

Sweeps D, E and F were not opened.
