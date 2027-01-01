# Result: typed gradients on large letters

2026-12-21, branch `gradient-typed-large`. `main` is 711ee77. Design: `docs/GRADIENT-TYPED-LARGE-DESIGN.md` (approved by Adam). Rules: "Typed gradients on large letters" in `docs/DETECTOR-EVAL.md`,
committed before any code (8c25f57). The truth of the re-saved copies was committed before the method code (9638beb), the generator of the new held-out set before scoring (57ec4bb), and the held-out
truth before its run (f07814b).

**Every rule holds.** One run, nothing tuned. Core, WASM, CLI and areas-file support are kept; the page is the next branch. Sweep F was not opened.

| Rule | Result | |
|---|---|---|
| 1. No new wrong High, no wrong PASS | **holds** | 0 wrong PASS in 264 photo checks, the design sets and the 4,500 held-out checks; the estimated route is unchanged |
| 2. Existing sets unchanged | **holds** | All 12 result files byte for byte the same as `main` (corpus, sweeps A to E and Db, copies, both background audits, the estimated route on gradN, grad2 and gradP) |
| 3. Photos match the truth | **holds** | 132 of 132 verdicts within every limit, copies scored against their own pixels |
| 4. The wrong way round | **holds** | 0 of 132 swapped checks are PASS or FAIL |
| 5. Design sets | **holds** | Large readable neat PASS: 60 of 60 (`gradient-dev`), 59 of 60 (`gradient-held-out`). Wrong FAIL 0 of 360 in each. Small checks: 1,380 of 1,380 CAN'T CONFIRM, `steep-dev` included |
| 6. New held-out set | **holds** | No wrong PASS. Large readable neat PASS 175 of 180 (97.2%). Wrong FAIL 2 of 1,440 large and near readable checks (0.14%). Small: 1,200 of 1,200 CAN'T CONFIRM. Backwards: 0 of 360 judged |

Rules 3, 4 and 5 came out as the design forecast. The P3 v copies, which missed in G1b against the old truth, are within 0.05 of their own truth.

## Rule 6 in detail

`gradient-large-held-out`: "Deep dive" on 1280 x 720, JPEG quality 70, five fonts never used before, capitals of 32 to 128 px. True tallest letters: small 31 to 53 px, near 62 to 67, large 74 to 145.

| Large readable neat checks | PASS |
|---|---|
| PNG | 90 of 90 |
| JPEG | 85 of 90 |

- The five without a PASS are all JPEG at 96 px: four script (`letters_may_be_hidden`) and one mono (`text_not_separated`). None at 72 px, which the design named likeliest to fail.
- By font: bold serif, heavy and sans 36 of 36; mono 35; script 32.
- **Near (62 to 67 px), readable:** 108 PASS (all right), 230 `gradient_text_too_small`, 19 `gradient_not_matched`, 3 `letters_may_be_hidden`. No FAIL.
- **Wrong FAIL on readable checks:** 2, both mono 128 px, vertical, on the photo, `shifted` box (6.60% and 7.31% found, none failing in truth).
- **Small:** 1,099 `gradient_text_too_small`, 72 `gradient_reversed`, 29 `gradient_not_matched`.
- **Backwards:** 312 `gradient_reversed`, 48 `gradient_text_too_small`.

## Found, outside the rules

- **42 wrong FAILs in the `low` group,** all with the `word` box on the `vanish` fill (5.83% to 25.10% found where the truth is 0%), 38 large and 4 near; and 1 wrong FAIL on a trap (`loose` box). The `word` box holds only "Deep", the light end of a gradient that runs into the background along the line. No rule counts the low group (G1b did not either), and a wrong FAIL is not a false pass, but these are wrong verdicts. The design sets show the same in one check (`gradient-held-out`, heavy, vanish, `word`).
- **`steep-dev` large (reported only):** 15 of 20 neat boxes PASS; 4 wrong FAIL of 120, all `shifted` boxes, as in G1b.
- **The design's block case.** The design expected bars 50 px high beside an 80 x 80 block of their colours to be `gradient_text_too_small`. Worked by hand, the half rule decides first: 2 x 2,000 letter pixels is under 2,000 + 6,400, so it is `gradient_not_matched` (also never a PASS). The test keeps that case with that answer and adds an 80 x 20 block (1,600 px), which is too thick for a letter and leaves the tallest letter at 50: `gradient_text_too_small`.
- **A CLI fixture.** The letters of `gradient_lines_400x300.png` are 60 px high, so its typed-gradient test is now "too small". `gradient_large_400x200.png` draws the same line twice as large (120 px) for a CLI PASS.
- **The truth of the copies** is in `docs/DETECTOR-EVAL.md`. Worked out again, the truth of the pictures as they are is the same, except grad2 (its clean photo changed; at most 0.011 points).
- **Time** on Adam's machine, at `nice -n 19`: existing sets 2 min 13 s per binary; photos and design sets a few minutes; the held-out set 57 s wall clock (857 s of CPU).

Numbers: `target/detector-eval/gradient-large/` on Adam's machine (`main/`, `new/`, `held/` and `log/`).
