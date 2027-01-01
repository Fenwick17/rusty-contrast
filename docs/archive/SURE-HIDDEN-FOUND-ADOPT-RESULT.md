# Result: adoption check of the hidden bars fix

2026-12-24, branch `sure-hidden-found-adopt`. One run, nothing tuned. Rules: `docs/DETECTOR-EVAL.md`, "Letters hidden behind bars: adoption check". Code: round 1's, `crates/` identical to 60897ae.

**Every rule holds, so the code stays. But the fix changed nothing on `bars-held-out`: it does no harm there, and it stops no wrong PASS there either.**
Sweep F was not opened.

## The rules

| Rule | Limit | Typed | Estimated | |
|---|---|---|---|---|
| A. `bars-held-out`, right PASSes lost | 0.5% | 0 of 2,600 | 0 of 2,560 | holds |
| B. `bars-held-out`, changes other than a wrong PASS stopped | 0 | 0 of 5,120 | 0 of 5,120 | holds |
| C. Corpus, labelled boxes changed | 0 | 0 of 42 | 0 of 42 | holds |
| C. Corpus, box sizes changed | 0 | 0 of 378 | 0 of 378 | holds |
| `bars-held-out`, wrong PASSes stopped | reported | **0 of 51** | 0 of 0 | |

## `bars-held-out`

| | Typed | Estimated |
|---|---|---|
| All changes | 0 | 0 |
| Right PASS lost, pictures without bars | 0 of 2,504 | 0 of 2,560 |
| Right PASS lost, bars but at most 5% of the background fails | 0 of 96 | 0 of 0 |
| Wrong PASS, before and after | 51 to 51 of 1,914 | 0 to 0 of 1,914 |

The 51 typed wrong PASSes, by what round 1 registered:

| Kind | Wrong PASS |
|---|---|
| Bars at most 12 levels from the typed colour, or not far thicker than the strokes (not covered by the fix) | 41 |
| All other hidden areas (round 1's rule 3 limit was 22) | 10 of 1,102 |

By file: 33 JPEG, 18 PNG. Why the fix did not fire on them was not measured.

## The opened sets, from round 1 (not run again)

| | Typed | Estimated |
|---|---|---|
| Of the 14 known wrong PASSes, stopped | 10 | 10 |
| Of the 14, still PASS (size 96: neat, tight, loose, shifted) | **4** | **4** |
| Changes, all a wrong PASS to CAN'T CONFIRM | 29 | 29 |
| Right PASSes lost | 0 | 0 |

137,704 checks in 16 sets and the corpus.

**Is the fix in the program that was run?** Yes. After the check, the same two programs ran on the three pictures of the 14: 72 checks, 0 different from round 1.
