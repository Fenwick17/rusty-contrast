# Baseline for the thin text fixes

Run on 2026-12-19, branch `thin-fix-eval-tools`, with the core of `main` at aa8b1aa. Measurement only: no product code was changed.
The rules, words and sets are in `docs/DETECTOR-EVAL.md`, "Fixes for thin text". They were committed before the first run.

**The held-out sweeps B to F were not run, and their pictures, areas files and truth blocks were not opened.**

## Answer

**Yes, the drawn sets hold enough right High results: 1,007, and fix 1 needs at least 170.** 10% of them is 100 downgrades, and the forecast is about 17.
Without the 279 gradient ones, which are right by their verdict and not by their colour, 728 are left (72 downgrades).

**One rule was unclear and Adam has decided it.** See "Decided before fix 1".

## Results

"No colour" is Low plus none. Only a High colour is measured, so an estimated row has fewer verdicts than checks.

### Sets with a true background

**Typed colour**

| Set | Checks | Right PASS | Right FAIL | Wrong PASS | Wrong FAIL | CAN'T CONFIRM |
|---|---|---|---|---|---|---|
| Sweep A as it is | 24 | 12 | 0 | 0 | 4 | 8 |
| Sweep A, quality 90 | 24 | 14 | 0 | 0 | 2 | 8 |
| Sweep A, quality 75 | 24 | 16 | 0 | 0 | 0 | 8 |
| Drawn: gradient | 400 | 197 | 145 | 2 | 3 | 53 |
| Drawn: sky | 400 | 149 | 219 | 0 | 9 | 23 |
| Drawn: patch | 400 | 28 | 25 | 2 | 22 | 323 |
| **Drawn, all** | 1,200 | 374 | 389 | 4 | 34 | 399 |

**Estimated colour: verdicts**

| Set | Right PASS | Right FAIL | Wrong PASS | Wrong FAIL | CAN'T CONFIRM |
|---|---|---|---|---|---|
| Sweep A as it is | 10 | 0 | 0 | 4 | 2 |
| Sweep A, quality 90 | 10 | 0 | 0 | 4 | 2 |
| Sweep A, quality 75 | 10 | 0 | 0 | 6 | 0 |
| Drawn: gradient | 226 | 125 | 0 | 1 | 13 |
| Drawn: sky | 119 | 202 | 0 | 15 | 17 |
| Drawn: patch | 32 | 196 | 0 | 78 | 65 |
| **Drawn, all** | 377 | 523 | 0 | 94 | 95 |

**Estimated colour: colours**

| Set | Estimates | Right High | Wrong High | High, not judged | No colour (Low + none) |
|---|---|---|---|---|---|
| Sweep A as it is | 12 | 6 | 2 | 0 | 4 (0 + 4) |
| Sweep A, quality 90 | 12 | 4 | 4 | 0 | 4 (0 + 4) |
| Sweep A, quality 75 | 12 | 2 | 6 | 0 | 4 (2 + 2) |
| Drawn: gradient | 400 | 345 | 9 | 11 | 35 (30 + 5) |
| Drawn: sky | 400 | 304 | 49 | 0 | 47 (47 + 0) |
| Drawn: patch | 400 | 358 | 13 | 0 | 29 (3 + 26) |
| **Drawn, all** | 1,200 | 1,007 | 71 | 11 | 111 (80 + 31) |

- Sweep A is true PASS everywhere, so it can show neither a right FAIL nor a wrong PASS. Each estimate there is measured at two thresholds.
- *High, not judged* is gradient text with CAN'T CONFIRM. All 9 wrong High in the gradient set are on text of one colour.
- 248 gradient answers are High and more than 16 from the one colour stored for the case. That is expected, and is not used by any rule.

### Sets without a true background

A right or wrong verdict cannot be given here. Rule 4 only asks whether a cell changes.

| Set | Colour | Checks | PASS | FAIL | CAN'T CONFIRM | Right High | Wrong High | No colour |
|---|---|---|---|---|---|---|---|---|
| Box sizes, 42 corpus lines | typed | 294 | 73 | 221 | 0 | | | |
| | estimated | 294 | 62 | 161 | 30 | 245 | 8 | 41 (38 + 3) |
| Box sizes, 12 H1/H2 lines | typed | 84 | 9 | 64 | 11 | | | |
| | estimated | 84 | 16 | 61 | 4 | 78 | 3 | 3 (3 + 0) |
| Corpus, `--gradient --real` | typed | 378 | 100 | 278 | 0 | | | |
| | estimated | 378 | 81 | 208 | 35 | 319 | 5 | 54 |

The wrong High at other box sizes are H1 line 4 (1.2, 1.3), H1 line 6 (1.3), `photo-contrast-small.jpg` line 1 (1.0 to 1.3) and line 2 (1.2, 1.3), and
`photo-text-cyan.jpg` line 2 (1.2, 1.3).

## Sweep A, cell by cell

The two boxes agree in every cell. Verdicts are at 4.5:1 and 3:1. An estimated colour in bold is a wrong High.

| Size | Quality | Typed | Estimate | Estimated |
|---|---|---|---|---|
| 250 | as it is | CAN'T CONFIRM, CAN'T CONFIRM | none | not measured |
| | 90 | CAN'T CONFIRM, CAN'T CONFIRM | none | not measured |
| | 75 | PASS, PASS | Low `#394553` | not measured |
| 200 | as it is | CAN'T CONFIRM, CAN'T CONFIRM | none | not measured |
| | 90 | PASS, PASS | none | not measured |
| | 75 | PASS, PASS | none | not measured |
| 150 | as it is | PASS, PASS | High `#000000` | PASS, PASS |
| | 90 | PASS, PASS | High `#00010e` | PASS, PASS |
| | 75 | PASS, PASS | **High `#000317`** | PASS, PASS |
| 100 | as it is | wrong FAIL, PASS | High `#000000` | CAN'T CONFIRM, PASS |
| | 90 | wrong FAIL, PASS | **High `#000413`** | CAN'T CONFIRM, PASS |
| | 75 | CAN'T CONFIRM, CAN'T CONFIRM | **High `#00031b`** | wrong FAIL, PASS |
| 60 | as it is | wrong FAIL, PASS | **High `#384454`** | wrong FAIL, wrong FAIL |
| | 90 | CAN'T CONFIRM, CAN'T CONFIRM | **High `#2f445c`** | wrong FAIL, wrong FAIL |
| | 75 | CAN'T CONFIRM, CAN'T CONFIRM | **High `#344966`** | wrong FAIL, wrong FAIL |
| Montserrat 250 | all three | PASS, PASS | High, within 2 of black | PASS, PASS |

- The design forecast that 100 px gives wrong High colours on copies, 19 and 27 off in blue. That is what happens. 150 px at quality 75 is wrong too (23 off).
- At 60 px on both copies, and at 100 px at quality 75, no pixel is close enough to black (`NoTextPixels`), so nothing is measured.

## Limits that follow for rule 3

| Group | Right typed verdicts | May be lost | Right estimated verdicts | May be lost | Right High | May become Low |
|---|---|---|---|---|---|---|
| Drawn sets | 763 | 15 | 900 | 18 | 1,007 | 100 |
| Sweep A with its copies | 42 | **0** | 30 | **0** | 12 | 1 |

## Decided before fix 1

**Does a right verdict count as lost when its wrong High colour becomes Low?** The rules say that the verdict is not counted again when a *right* High becomes Low.
They say nothing about a *wrong* High. Removing one is an improvement, but its verdict can still be right:

- 8 estimated PASS results on the copies of sweep A: 100 px at 3:1 (4) and 150 px at quality 75 (4). The limit there is 0, so fix 1 would fail rule 3 if it
  touched a single one of them and they counted as lost.
- 52 right verdicts on the drawn sets, where the limit is 18.

**Adam, 2026-12-19, before fix 1 runs:** "A right verdict that depended on a wrong High is neither a lost verdict nor a downgrade. It is listed separately in the results."

## Also seen

- **78 wrong FAILs on the patch set with an estimated colour** (22 with a typed one). All have hidden letters, 75 have the right colour, and 68 of them are CAN'T CONFIRM with the
  colour typed. The cause was not looked into. No rule counts new wrong FAILs for fixes 1 to 3.
- JPEG copies of the drawn sets give 47 wrong High, against 24 for the PNGs.

## Checks of the tool

- The typed results are the same as the stored ones from 18 December: sweep A, all 1,200 drawn checks and all 378 box sizes. The corpus gives 319, 5 and 54, as recorded in `CLAUDE.md`.
- Taking a sweep by name and ignoring a stray box were tried on renamed files of sweep A with a stray box added: one box ignored, and the same numbers as sweep A.
- The text colour of a sweep is read from its block in `truth.md`, from the line that starts with "text colour". Whether the blocks of B and C have that line was **not checked**,
  because they were not opened. If one does not, the run stops with a message before any result.

## How to run it

    cargo eval-detect --thin-sweep <folder> [--sweep B] [--copies]    # sweep A by default; --copies needs Pillow (13.0.0 here)
    python3 tools/detector-eval/background-truth.py                   # again if truth.json is older than this branch
    cargo eval-detect --background-audit-sets                         # 85 s on half of the cores
    cargo eval-detect --background-audit <folder>
    cargo eval-detect --gradient --real --each

Every case is in `target/detector-eval/baseline-main/`, which is not committed.
