# Result: typed gradients, round 2 (G1b)

2026-12-21, branch `gradient-typed-g1b`. `main` is b6acfd9. Method: option A of `docs/GRADIENT-G1-ROUND2-DESIGN.md`. Rules: "Typed gradients, round 2 (G1b)" in `docs/DETECTOR-EVAL.md`, committed
before the code and the run (dca2caa). The held-out truth was committed before scoring (fbf9165).

**Rules 1 to 5 hold, but rule 6 fails, so it does not ship.** One run, nothing tuned. The code is reverted; commit 6ba2c71 is the last one that has it. This was the last round: typed gradients stop.
Sweep F was not opened.

| Rule | Result | |
|---|---|---|
| 1. No new wrong High, no wrong PASS | **holds** | 0 wrong PASS in 2,388 typed checks, and 0 in the 1,440 held-out ones |
| 2. Existing sets unchanged | **holds** | All 11 result files are byte for byte the same as on `main` |
| 3. Typed gradients match the truth | **holds** | 72 of 72 within every limit. Furthest failing share 1.67 points off (2.0 allowed) |
| 4. The wrong way round | **holds** | 36 of 36 are CAN'T CONFIRM, all `gradient_reversed` |
| 5. A right PASS survives | **holds** | PASS on 109 of 120 readable neat boxes (90.8%; 90% needed). Wrong FAIL on 7 of 720 (0.97%; 2% allowed) |
| 6. Held-out | **fails** | Photos: 8 worst ratios more than 0.05 off. Drawn: PASS on 84 of 120 readable neat boxes (70.0%) |

Rules 3 and 5 came out exactly as the design forecast (72, 109 and 7). As the design said, they only checked that the code does what the copy did.

## Rule 6: the held-out photos

All 60 verdicts are right (48 FAIL, 12 PASS) and none is a wrong PASS. 52 of 60 are within every limit of rule 3. The furthest failing share is 0.55 points off.

The 8 misses are all P3 v saved again, at both limits:

| Copy | Box | Worst found | Truth | Off |
|---|---|---|---|---|
| quality 90 | model and hand | 5.45 | 5.59 | 0.14 |
| quality 75 | model and hand | 5.42 | 5.59 | 0.17 |

The verdict (PASS) and the typical ratio are right in all eight. As registered, a copy is scored against the truth of the picture as it is. Saving again changes the background pixels themselves,
so the worst one is darker in the copy. Every other check is within every limit.

## Rule 6: the drawn set `gradient-held-out`

No wrong PASS in 1,380 checks. Wrong FAIL on 2 of 720 readable boxes (0.28%): small bold serif, sideways, JPEG, 5.77% and 5.91% found where none fails.
PASS on 84 of 120 readable neat boxes. The 36 without a PASS are 35 `gradient_not_matched` and 1 `letters_may_be_hidden`.

| Readable neat boxes that PASS | `gradient-dev` (design) | `gradient-held-out` |
|---|---|---|
| Large, PNG | 30 of 30 | 30 of 30 |
| Large, JPEG | 30 of 30 | 29 of 30 |
| Small, PNG | 26 of 30 | **14 of 30** |
| Small, JPEG | 23 of 30 | **11 of 30** |

By font, held-out: heavy 24 of 24, bold serif 21, mono 15, light 12, script 12 (each of 24). On the design set light and script had 19 and 22.

- **Large text works** on unseen pictures: 59 of 60 neat boxes pass, and every photo verdict is right.
- **Small text does not,** and not only in JPEG: small PNG drops from 26 to 14 of 30. Option A was chosen with the design pictures in view (nine forms were tried), and it does not carry over to other
  fonts and colours. That is the risk the design named in "How far to trust this".

## The estimated route on the held-out photos (no rule)

60 checks. High on 50, all right. Low on 10: two pictures at quality 90 with both boxes, and one picture as it is with the hand box, at both limits. Of the 50 High, 12 are right PASS and 38 right FAIL; no wrong verdict.

## Also found

- **Every hand-worked test of both designs came out as written,** including the 3% limit (2.35% PASS, 4.69% CAN'T CONFIRM, 5.86% FAIL) and the colour edge inside a stroke (`gradient_not_matched`).
- **Whole numbers.** The match was worked out exactly in whole numbers and rounded up to a whole level, as registered. With it the results are those the design forecast.
- **Time against G1,** on the same machine: typed photos 260 s of CPU against 249 s (+4%), drawn sets 265 s against 231 s (+15%).
- **A boundary bug in G1's scoring.** Its own test failed: a number exactly on a limit of rule 3 (4.2 against 4.0, 5%) was counted as off, because `4.2 - 4.0` is a little over 0.2 in floating point.
  The scoring now allows 1e-9 for that. No check here is within 1e-6 of a limit, so it changed no result. It is in 6ba2c71 with the rest of the code.
- **The clean `grad2.jpg` changed** after the truth of gradN and grad2 was written down. With the new one grad2 lines up and its truth moves by at most 0.011 points of failing share; no verdict
  changes. Rules 3 and 4 used the committed truth, as G1 did.
- **P2 does not line up** with its clean photo (1.87 levels), so its letters come from P2 v against P2 s, as registered. The top of the word is white in both, so it counts as background in the
  truth. Nearly all of P2's background fails anyway, and every P2 check was within the limits.

## What this leaves

- An area keeps one colour. A gradient that the app finds is still followed and shown (G2). "Set gradient colours" is not built.
- What could come next is Adam's decision, outside these rounds: for example typed gradients for large text only, with its own design and rules. Small text is where 4.5:1 applies and the
  check matters most, so that would be a smaller feature.

Numbers: `target/detector-eval/gradient-g1b/` on Adam's machine (`g1b/`, `held/`, `main/` and the logs).
