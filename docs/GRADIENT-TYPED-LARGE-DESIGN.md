# Design: typed gradients on large letters

2026-12-21, branch `gradient-typed-large-design`. **Design only. Waiting for Adam's approval.** No product code was changed and nothing was run on any picture. The only code is the scoring
module of the evaluation tool (see "The scoring fix").

Adam's decision, 2026-12-21: after round 2 (G1b, `docs/GRADIENT-G1B-RESULT.md`) failed on small text only, design typed gradients for **large letters only**. This is a new feature with new rules
and new held-out data, not a third round of G1. The measurement is option A of `docs/GRADIENT-G1-ROUND2-DESIGN.md`, unchanged. The page is the one in `docs/GRADIENT-TYPED-DESIGN.md`.

## Summary

- **H = 64 px.** A typed gradient is measured only when the tallest letter is at least 64 px tall in the image. Smaller text is CAN'T CONFIRM, `gradient_text_too_small`.
- **The measurement is option A as it is,** with its constants. Its code is in 56aa3fe.
- **The rules** are those of G1b, restricted to large letters, plus: small text is never a PASS or a FAIL, and every photo typed backwards is never a PASS or a FAIL.
- **New held-out:** a drawn set `gradient-large-held-out` (new seed, words, fonts, colours, canvas and JPEG quality), with letter sizes on both sides of H. Real pictures from Adam are asked for.
- **Open before anything is built:** how the truth of re-saved photo copies is worked out. With today's truth, the design data already misses rule 3 on 8 checks of P3 v (decision 2 below).

## 1. The scope rule

### The evidence

| Data | Letters | Result with option A (G1b) |
|---|---|---|
| `gradient-dev`, large | 80 px capitals | Neat boxes 60 of 60 PASS. Wrong FAIL 0 of 360 readable boxes |
| `gradient-held-out`, large | 80 px capitals | Neat boxes 59 of 60 PASS. Wrong FAIL 0 of 360 readable boxes |
| `steep-dev`, large (reported only) | 80 px capitals | Readable: 98 PASS, 12 right FAIL, 4 wrong FAIL (all `shifted` boxes), 6 CAN'T CONFIRM, of 120 |
| `gradient-dev`, small | 20 px capitals | Neat boxes 49 of 60. Wrong FAIL 7 of 360 |
| `gradient-held-out`, small | 20 px capitals | Neat boxes **25 of 60**. Wrong FAIL 2 of 360 |
| gradN, grad2 | Anton 220 px; the text is 614 x 230 px | 72 of 72 within every limit of rule 3 |
| gradP1 to gradP3 | Anton 220 px | 60 of 60 verdicts right; 52 of 60 within every limit (the 8 misses: decision 2) |
| G1, no lost colour | 80 px capitals | Neat boxes 57 of 60 |

The drawn sets have only two sizes. **Nothing between 20 and 80 px has been measured.** The breakdown by size is from the saved G1b files (`target/detector-eval/gradient-g1b/`), not a new run.

**Real thumbnail text.** All 17 corpus images are 1280 x 720. Their 42 labelled line boxes are 83 to 121 px high (median 96), except the two lines of `photo-contrast-small.jpg` (38 and 42) and
one script box of 191. The letters are shorter than their boxes; by how much was not measured, because no picture was opened. The same design at 1920 x 1080 is 1.5 times larger: boxes of
about 125 to 180 px.

### H

**H = 64 px**, fixed now and not changed after any run.

- **Every size shown to work clears it with room.** On 80 px capitals the true tallest letter is at least 80 px ("S" is drawn 80 px high, and ascenders reach as high). Measuring on matched pixels can
  lose a row or two at each end, in anti-aliased and JPEG edges. 64 leaves 16 px for that.
- **No size shown to fail is near it.** 20 px capitals failed, and joined script letters at 20 px are likely under 40 px from top to bottom (not measured).
- **64 to 80 is a gap with no evidence.** The new held-out set draws letters there on purpose (capitals of 60 and 72 px), so the gap is tested blind.
- **Against real thumbnails:** at 1280 x 720 most headline lines of the corpus are likely to be measured and `photo-contrast-small.jpg` is not. At 1920 x 1080 they all are.
- **Why not 80:** the design pictures would sit on the limit, so a lost row could refuse them, and part of the 720p headline text would be refused. **Why not 48:** it is half way between a size that
  fails and one that works, with nothing to show which side it is on.

This is image pixels, not CSS pixels or points, and it has nothing to do with WCAG's "large text". The page says "in the image".

### How the tallest letter is measured

1. **The box first.** If the area's own height (before any turn) is under 64 px, no letter inside it can be 64 px tall. The result is `gradient_text_too_small` at once, without matching.
2. **Otherwise option A finds the text** (step 2, or step 3 if step 2 gives `gradient_not_matched`). If it is not matched, or runs the wrong way, those reasons stand.
3. **The letters** are the 8-connected shapes of that text that pass the letter checks. A shape the checks reject does not count, so a thick block of the gradient's colours never makes text large.
   Joined letters, as in script, are one shape.
4. **The height of a letter** is the number of rows it covers inside the box, in the area's own frame (for a turned area, before it was turned). This matches option A, which counts everything inside the
   box only.
5. **The tallest letter** is the tallest of them. In whole pixels: 64 is large enough, 63 is not.

The report gets an additive `tallest_letter_px` (left out when the box was too small or nothing matched). The page does not show it.

### Close to H

The app has no grey zone: the rule is a whole-number comparison. Near 64 the same text can land on either side when the box cuts the letters, when the picture is saved again, or when an anti-aliased row
matches or not. Option A's 3 px step can add pixels at the edges, so a letter can measure up to about 4 px taller or shorter than it is drawn.

Both answers must then be safe. In the evaluation, a picture is **near** when its true tallest letter is within 4 px of H (60 to 67 px), **small** under 60, and **large** from 68. Near pictures may
get a verdict or be refused, but a verdict must not be a wrong PASS and counts towards the wrong FAIL limit. The message names 64 px, so the person knows what to aim for.

## 2. The measurement

**Option A of `docs/GRADIENT-G1-ROUND2-DESIGN.md`, as it is:** loss up to half the colour in sixteenths, brightness within 12, the 3 px step, then the whole picture only if that gives
`gradient_not_matched`, and the 3% limit for a PASS. All G1 constants stay: tolerance 12, 10% (finder or search), 2 times (direction), one half (letters), eighths, half a box beyond the box, 2 px
(steep), thirds. None is tuned.

**Order of reasons:** box too small, not matched or reversed, letters too small, outlined, steep, not separated, hidden letters, too close to call. `gradient_text_too_small` has no numbers, like
`gradient_not_matched`: the numbers of small text are what failed.

**Not changed:** the estimated route, including gradients the finder follows on small text; one typed colour; G2.

### Where it goes

| File | Change |
|---|---|
| `core/typed_gradient.rs` | From 56aa3fe. New `TALLEST_LETTER_PX = 64`, the box check and `tallest_letter(text, area)` |
| `core/flat.rs` | From 56aa3fe. New `AreaReason::GradientTextTooSmall`, its message and its place in the order |
| `core/report.rs` | From 56aa3fe, plus `tallest_letter_px` |
| `core/text_finder.rs`, `core/pixel_grid.rs`, WASM, CLI, `web/areas-file.js` | As in 56aa3fe |
| `eval/gradient_typed.rs` | From 56aa3fe. Uses `rule_limits.rs` (its own `ROUNDING` goes), the size classes, the new set and the backwards runs |
| `gradient-cases.py` | New set `large-held-out` (section 5). Records each picture's true tallest letter in `cases.json` |
| `docs/DECISIONS.md`, `CLAUDE.md` | Typed gradients come back, for large letters only |

### Hand-worked tests, written first

All tests of G1 and G1b come back with their expected results. Their letters are 100 px high, except `black_to_white(40)` and `(43)`, the steep test, whose bars are only 40 and 43 px high. It is
redone across: letters 100 px high, black to white **left to right** over 40 and over 43 px of text, on `#ff0000`, with no empty eighth. 255 / 40 x 2 = 12.75 and 255 / 43 x 2 = 11.86, so
`steep_gradient` at 40 only, as before.

New, on white unless it says otherwise. "Bars" are G1's: 4 px wide, 8 px apart, black down to grey 100.

| Case | Worked out | Expected |
|---|---|---|
| Bars 64 px high, box 20 px looser | Lightest grey 99 is 6.0:1 on white | PASS, 0%, `tallest_letter_px` 64 |
| Bars 63 px high, the same box | Tallest letter 63 | CAN'T CONFIRM, `gradient_text_too_small`, no numbers |
| Bars 40 px high, box 63 px high, typed the wrong way round | The box check comes first | `gradient_text_too_small`, not `gradient_reversed` |
| Nine bars 40 px high and one 64 px high | The tallest letter decides | Measured |
| Bars 50 px high beside an 80 x 80 block of their colours, box over both | The block fails the letter checks, so the tallest letter is 50 | `gradient_text_too_small`, never PASS |
| Bars 64 px high, cut by the box to 63 rows | Counted inside the box | `gradient_text_too_small` |
| Bars 63 and 64 px high, picture and box turned 90 degrees | Measured in the area's own frame | As the upright ones |
| Bars 63 px high, ticked as outlined | The size comes before outlined | `gradient_text_too_small` |
| The message | Exact words; no `#`; does not say "set the text colour"; one colour keeps its own words | |

## 3. The page

Everything in "The page" of `docs/GRADIENT-TYPED-DESIGN.md` stands: the "Set gradient colours" button under "Text colour" of every area; the "Gradient text colours" group with direction (native
select), start and end colour (hex field and picker) and their place-dependent labels; "Use these colours" (nothing changes until it is pressed); "Not a gradient: use one colour" in the group;
"Swap the two colours" for `gradient_reversed`; the invalid-hex text; the "only part of this gradient" sentence; the names, focus moves and immediate announcements; one column at 320 px with
44 px pickers, checked with DejaVu Sans. The two messages of round 2 stand for a typed gradient (`text_not_separated`, `too_close_to_call`).

**Added for large letters only**

- **A hint inside the group,** under the legend, referenced by the fieldset's `aria-describedby`: "Gradient colours can be checked only on large text: letters at least 64 px tall in the image."
  It is shown before anything is typed, so the limit is no surprise. Adam's NVDA and Orca check confirms whether the description is read on entering the group.
- **The result,** in the area's row, as any CAN'T CONFIRM with its reason: "This text is too small to check against a gradient: letters must be at least 64 px tall in the image. Make it larger, or use
  one colour." No ratios or failing share. The typed colours stay, and "Not a gradient: use one colour" is right there in the group, so the advice is one step.
- **Announced** like any result of a check the person started (they pressed "Use these colours" or changed a colour): no new live region.
- **320 px:** the hint and the message wrap; no new controls.

**With G2 (merged; not changed)**

- The found-gradient group gets "Set gradient colours", as G2's design drew it, pre-filling the found ends. This is the only change to it.
- G2's "Not a gradient: use one colour" keeps the estimate, as built. The button of the same name in the typed group goes back to the one colour field, as `docs/GRADIENT-TYPED-DESIGN.md` says.
  An area shows one group or the other, never both.
- Every G2 test passes unchanged.

**Page tests** (Playwright, axe in each state): those listed in `docs/GRADIENT-TYPED-DESIGN.md`, plus: the hint is in the group and is its description; the too-small result has exactly the words
above and no numbers; axe and 320 px in that state; the found-gradient group's new button fills in the two found colours.

## 4. Registered rules

Copied to `docs/DETECTOR-EVAL.md` after approval, before any product code. Words as in "Fixes for thin text": *wrong High*, *wrong PASS*, *wrong FAIL*, *new*. `main` has no typed gradient, so
any wrong PASS is a new one. Numbers on a limit are within it (`rule_limits.rs`). Shares of counts are worked out in whole numbers. A share of an empty set never meets a rule.

**Size classes,** by the true tallest letter: **small** under 60 px, **near** 60 to 67, **large** 68 and over. In `gradient-dev`, `steep-dev` and `gradient-held-out`, size `large` (80 px
capitals) is large and `small` (20 px capitals) is small. In the new set they come from the drawn mask (section 5).

**Design data,** none of it blind any more: gradN, grad2, gradP1 to gradP3 (11 pictures, each as it is and saved again at 90 and 75, with the model and hand box: 66 checks, 132 verdicts); the fills
`subtle`, `vertical`, `sideways` and `vanish` of `gradient-dev` and `gradient-held-out`, and `steep` and `sink` of `steep-dev`, as PNG and JPEG, typed with the colours they were drawn with.

1. **No new wrong High and no new wrong PASS on any set,** estimated or typed, held-out included.
2. **Existing sets unchanged.** The corpus, the drawn sets, the sweeps opened so far (A to E, Db), the box sizes, and the estimated route on gradN, grad2 and gradP: no cell and no number changes
   at full precision. Sweep F stays blind and unused.
3. **Typed gradients match the truth on all 132 photo verdicts.** Verdict the true one (CAN'T CONFIRM is a miss); failing share within 2.0 points; typical within 5% of the truth, or 0.05 if that is
   more; worst within 0.05. The truth of a re-saved copy is decided before this is copied (decision 2).
4. **The wrong way round.** Every photo check typed with its two colours swapped (66 checks, 132 verdicts, including the 36 of G1): never a PASS or a FAIL.
5. **A right PASS survives on large letters, and small ones are never judged.** On the drawn design sets:
   - no wrong PASS;
   - in each of `gradient-dev` and `gradient-held-out`: PASS on at least 90% of the large readable neat boxes (54 of 60), and wrong FAIL on at most 2% of the large readable boxes (7 of 360);
   - **every small check,** in every group, box and set, is CAN'T CONFIRM;
   - `steep-dev` large is otherwise only reported.
6. **Held-out, once, only if 1 to 5 hold.** The new set, and Adam's real pictures if they are supplied before the run (section 5), with their truth written down and committed first:
   - no wrong PASS in any check;
   - PASS on at least 90% of the large readable neat boxes;
   - wrong FAIL on at most 2% of the large and near readable boxes together;
   - every small check is CAN'T CONFIRM;
   - every readable neat box typed backwards is never a PASS or a FAIL;
   - real pictures: rules 3 and 4, and a picture whose letters are under 60 px is CAN'T CONFIRM.

**Constants fixed now:** H = 64; the evaluation's near band of 4 px either side; all of option A and G1 (section 2).

**Stop.** One registered run. Nothing is tuned after a result. If any rule fails, the code is reverted and the result written down. A second round needs Adam's decision, its own registration and new
held-out data; there is no third.

**Running it.** Heavy jobs with `nice -n 19`. One long run at a time.

### Forecast

From the saved G1b files; only the size check is new, and it can only turn a verdict into CAN'T CONFIRM.

| Rule | Forecast |
|---|---|
| 1 | Holds: G1b had no wrong PASS in 3,828 typed checks |
| 2 | Holds: only the typed route changes |
| 3 | gradN and grad2: 72 of 72. gradP: 60 of 60 verdicts, but **52 of 60 within the limits with today's truth of the copies**. Depends on decision 2 |
| 4 | The 36 of G1: all `gradient_reversed`. gradP backwards: not forecast |
| 5 | Neat: 60 of 60 and 59 of 60. Wrong FAIL: 0 of 360 in each. Small: all CAN'T CONFIRM, nearly all by the box check |

- Some large `cut` boxes may be refused: they keep 80% of the text's height, so a cut 80 px letter can measure under 64. That is safe and no rule counts it against the method.
- **Likeliest to fail:** rule 6 on the 72 px capitals in JPEG at quality 70, which nothing has tested; then rule 3 if decision 2 keeps today's truth.

### Risks

1. **The gap between 64 and 80 px.** Only the held-out set tests it.
2. **One tall shape decides.** A thin, tall shape of the gradient's colours that passes the letter checks lets small letters beside it be measured. G1b's small letters gave no wrong PASS in 1,440
   checks, so the likely cost is a wrong FAIL or `gradient_not_matched`, not a wrong PASS.
3. **Real text near 64 px** can flip between a result and "too small" when the box moves. Both are safe if rule 6 holds on the near pictures.
4. **The feature is smaller.** Small text, where 4.5:1 applies, still has no typed gradient. It keeps the estimated route.

## 5. Held-out

### A new drawn set: `gradient-large-held-out`

`gradient-cases.py large-held-out`, drawn once after the rules are committed, and not looked at before the run.

| | New set | Earlier gradient sets |
|---|---|---|
| Words | "Deep dive" (first word "Deep"): a capital, an ascender, a descender, dots | Summer sale, Magic hour, Weekend run, Night market, Fresh juice |
| Canvas | 1280 x 720, a thumbnail | 960 x 540 |
| Seed (`noise`) | 613 | 7, 23, 41, 59, 83 (and 101 to 733 in other generators) |
| JPEG quality | 70 | 85, 75, 80, 88 |
| Capitals | 32, 48, 60, 72, 96, 128 px | 20, 80 |
| Fonts | Hack Bold (mono), Noto Serif Bold, Cantarell (sans), Recursive Sans Casual ExtraBlack (heavy), and a script font Adam downloads (decision 3) | Liberation, Fira, Noto Sans, Noto Serif Display, Pacifico, Bangers, DejaVu, Open Sans, Passion One, Dancing Script, JetBrains Mono, Adwaita Sans |
| Backgrounds | dark `#26170f`, photo `#2e2219`, pale `#e9e4f2` | |
| Fills | solid `#f2ffe8`; subtle `#fff7ec` to `#d9cbbd`; vertical `#ffd166` to `#ff5d8f`; sideways `#9bf6ff` to `#ffc6ff`; diagonal `#caffbf` to `#fdffb6`; three `#ffadad`, `#ffd6a5`, `#a0c4ff`; vanish `#fdffe0` to `#4b3a2e` | |
| Traps | At 72, 96 and 128 px only, their shapes scaled by capital / 80 | At 80 px |
| Boxes | The same six: neat, tight, cut, loose, shifted, word | |

- **Each picture's true tallest letter** comes from the drawn mask (coverage at least one half, 8-connected), before JPEG, and goes into `cases.json` with its size class. 128 px fits the canvas in
  these fonts by a rough estimate; if a line does not fit, the generator stops with an error and nothing is resized silently.
- **Typed checks:** the fills `subtle`, `vertical`, `sideways` and `vanish` in every group, as PNG and JPEG, with the colours they were drawn with; and every readable neat box again, typed backwards.
  About 4,900 checks. Run time not measured; likely several times G1b's drawn sets because the pictures are larger.

| What it tests | How |
|---|---|
| The gap from 64 to 80 px | Capitals of 60 and 72 px fall in the near and large classes |
| Large letters in fonts and colours never seen | Five new fonts, new colours and words |
| Harsher JPEG than any set so far | Quality 70 |
| Small text is refused | Capitals of 32 and 48 px, and many of 60 |
| Larger letters than any drawn set | 96 and 128 px |

### Real pictures from Adam (asked for, not required)

The gradP pictures are no longer blind, and every photo so far is Anton 220 px from top to bottom. Each picture below comes as gradP did: the text picture at quality 100, its clean photo, an areas file
with a hand box, and a block in `truth.md` (font, size, ends, direction), kept out of the repository and blind until rule 6.

| Picture | What | What it tests |
|---|---|---|
| R1 | 1280 x 720, a font other than Anton, tallest letter about 70 to 80 px, top to bottom, over a busy photo | The gap above H on a real JPEG |
| R2 | R1 with the words scaled down to a tallest letter of about 40 to 50 px | The refusal on a real picture: must be CAN'T CONFIRM |
| R3 | 1920 x 1080, left to right, tallest letter at least 120 px | A gradient across on a photo, which no photo has had |
| R4 | A pale gradient, such as `#ffffff` to `#cfd8dc`, over a dark scene, that truly passes | A right PASS on a photo; only P3 v has one so far |

Without them, rule 6 is the drawn set alone, and real photos in other fonts, across, and passing pale gradients stay untested.

## 6. The scoring fix

G1b found that a number exactly on a limit of rule 3 counted as off (`4.2 - 4.0` is a little over 0.2). The fix was reverted with the rest of G1b. It is now in
`tools/detector-eval/crates/eval/src/rule_limits.rs`, on this branch, before any method code:

- `within` and `missed` allow 1e-9 for rounding; a millionth past a limit is still a miss.
- `at_least` and `at_most` work out the 90% and 2% rules in whole numbers, and an empty set never meets them.
- `size_class` gives small, near and large for H = 64 and 4 px.
- Six tests, with hand-worked values: on each limit (2.0 points; 5% of 4.0; 0.05), just past it, the 0.05 floor for the typical ratio, 216 of 240 and 14 of 720, an empty set, and 59, 60, 67 and 68 px.

Only its tests use it until the typed route is built, so it is compiled for tests only (`#[cfg(test)]`, not `#[allow]`). `cargo fmt`, `clippy -D warnings` and `cargo test` pass in
`tools/detector-eval`.

## Order of work

1. After approval: copy section 4 to `docs/DETECTOR-EVAL.md`; settle decision 2 and, if needed, commit the new truth of the copies. Commit before any method code.
2. Core, WASM, CLI and the evaluation, tests first, from 56aa3fe plus the size check. Draw the new set. Run rules 1 to 5, then rule 6 once. No page yet.
3. The page, only if every rule held. Its own branch.

Each is its own branch and pull request; the mutation run starts on GitHub by itself.

## What I need from Adam

1. **Approve H = 64 px,** the box check and the measurement in section 1.
2. **The truth of re-saved photo copies.** Today a copy is scored against the truth of the picture at quality 100. Saving again darkens P3 v's worst background pixel, so the 8 copies of P3 v miss the
   worst ratio by 0.14 to 0.17 while their verdict and typical ratio are right. Choices:
   - **(a)** Keep it. Rule 3 then fails on known data before anything is built.
   - **(b) Recommended:** work out each copy's truth from the copy's own background pixels, with the letters of the clean picture. It applies to every photo, and is computed and committed before any
     method code. It may move other copies' truth too; that is not forecast.
   - **(c)** Leave gradP out of rule 3. That goes against "all large-letter design pictures".
3. **A script font** for the new set, with a free licence, in `target/detector-eval/fonts/`, for example Kaushan Script (OFL). Or name another.
4. **Real pictures R1 to R4,** or say to go without them.
5. **The wording:** the hint and the too-small message in section 3. The message adds "letters must be at least 64 px tall in the image" to your example.
6. **The `#[cfg(test)]` module** for the scoring fix, until the build uses it.
