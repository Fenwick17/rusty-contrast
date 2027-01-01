# Design: fixes for thin text

2026-12-19, branch `thin-fix-design`. **Design only.** No product code was changed and the app was not run on any image.
Adam approved fixes 1 to 3 the same day with the changes marked **Adam, 2026-12-19**, all made before any run. Fix 4 was added then and is not approved to build.
It follows `docs/archive/THIN-SWEEP-DIAGNOSIS.md` (causes and option names). Code is in `crates/contrasty-core/src/`.

## Summary

| | Fix | Effect | Main risk | Order |
|---|---|---|---|---|
| 1 | E1: a hairline colour is High only if the strokes reach it | High becomes Low | Right answers on small gradient text are lost (about 16, see below) | 1st |
| 2 | A2, B2 and B3: a dot is not a patch and not a stranger | CAN'T CONFIRM becomes PASS; no colour becomes High or Low | New wrong PASS or High. **No set we have can measure the PASS risk** | 2nd |
| 3 | C1: thin typed text needs over 15% to fail, when the text was followed | FAIL becomes CAN'T CONFIRM | Right FAILs are lost (at most 1 on the drawn sets) | 3rd |
| 4 | The typed colour is what thin text is measured against (design only, separate) | Right numbers at 100 and 60 px; a FAIL can become PASS at 100 px | New wrong PASS on fading text | Not scheduled |

The 60 px typed FAIL (5.11% / 7.79%) stays. It is option D, which fixes 1 to 3 leave alone. Fix 4 is the design for it.

## How the constants were chosen

From the design set only: sweep A, the corpus and H1/H2, and the drawn sets. Pixels were counted with a throwaway script, next to
results stored earlier. The script only imitates the finder (it gives the 314 pixels and `#384454` of the diagnosis again), so every
number marked **forecast** can be wrong.

**The held-out set is not fully blind.** `truth.md` lists what Find text returned on sweeps B and C, and it was read for this design. So it
is known that both 60 px colours are wrong, that B-250 got no colour, and that C-250 got the right one. No constant was chosen from this,
and no pixel of B or C was looked at.

## Fix 1: E1, when a hairline colour may be High

**Rule.** In `estimate_area_colour`, when the finder has an answer whose usual stroke depth is at most 1 (a hairline):

- *Strongest* = the colour `unblurred` already reads: the median of the quarter of the text pixels in the area that stand out most. This
  is the darkest colour of dark text and the lightest of light text.
- High needs both: the reported colour is within **12** per channel of the strongest, and at least **20%** of the text pixels are within 12 of the strongest.
- Otherwise Low, also when Method C was High. The suggestions are the strongest colour, then today's colour. If they are within 12 of each other, only the first is given.

Deeper strokes, the drop-shadow answer and Method C's own answers (no finder answer) do not change.

**Why these values.** 12 is the tolerance for "the same colour" (`DEFAULT_TEXT_TOLERANCE`). Stroke depth 1 is the limit `patch` already uses for hairlines. 20% is new:

| Sweep A, hairline sizes | Reported to strongest | Share at the strongest |
|---|---|---|
| 100 px: as it is, quality 90, quality 75 | 0, 0, 1 | 29%, 26%, 29% |
| 60 px: as it is, quality 90, quality 75 | 43, 34, 40 | 15%, 18%, 16% |

The first test separates them widely, the second only just (18% against 26%).

**Why not all thin text (depth 2).** Fading text is also lighter in most places than at its strongest, and the two cannot be told apart. On the small
boxes of `gradient-dev`, depth 2 would turn 67 answers into Low, of which 61 gave a right verdict in the stored run of 12 December. Depth 1: 17 and 16 (forecast).
An exemption for a change from end to end does not work: the 60 px word itself reads as a change from top to bottom.

**What it cannot do.** It does not find the true colour. Both suggestions at 60 px are wrong (about `#1b2129` and `#384454`). Text whose
strokes are all equally diluted still gives a wrong High.

**Code.** `text_finder.rs`: `describe` works out the strongest colour and both tests (new field `FoundText::faint: Option<Rgb8>`, the strongest
colour when a hairline fails them); `estimate_area_colour` uses it. `flat.rs` does not read it.

**Tests first, by hand** (grey values on a surrounding of 200; ten strokes 1 px wide and 40 px high, so 400 pixels and a strongest quarter of 100):

| Case | Worked out | Expected |
|---|---|---|
| 7 strokes of 100, 3 of 40 | Commonest 100. The strongest 100 pixels all come from the 120 of grey 40. 60 apart | Low, `#282828` then `#646464` |
| 6 strokes of 0, 4 of 100 | Commonest 0, strongest 0, 240 of 400 = 60% | High, `#000000` |
| Distance 12, then 13 (share met) | Limit is 12 | High, then Low |
| 20 of 100 pixels, then 19 (distance met) | Limit is 20% | High, then Low |
| First case with strokes 3 px wide | Depth 2, not a hairline | High, as today |

### The note on the page (Adam, 2026-12-19)

> This text is very thin, so the detected colour may be off. Check it or type your own.

- **Reason code:** `very_thin_text`. `TextColourEstimate` gains `reason: Option<EstimateReason>`, set only when this fix turns an answer into Low. The WASM JSON gains
  `"reason": "very_thin_text" | null`. It is about the estimate, so it is not an `AreaReason` and not in the report.
- **Where:** a paragraph above "Possible text colours (low confidence)", and it stays next to the colour field after a suggestion is chosen, with today's "Chosen from a
  low-confidence suggestion. Check it." It goes when the person types or picks another colour, and when the box changes or is estimated again.
- **State:** one field on the area for the page only, like `colourCandidates`. It is not saved in the areas file and not sent to the check.
- **Screen readers:** the note is ordinary text, not a live region, and its id is in the `aria-describedby` of the colour field and of the suggestion group. What is announced:

| When | Announcement |
|---|---|
| A box settles (automatic) | "Area 1: " and the note, in place of "could not estimate the text colour. Set it yourself.", delayed and joined as today |
| "Estimate text colour" pressed, no typed colour | The same, at once |
| The button pressed over a typed colour | Today's words. The colour stays and no note is shown |
| Find text with several lines | Nothing extra. The summary counts the area as having no colour, and the note is read at its field |
| A suggestion is chosen | Today's words. The note is not announced again and focus goes to the field, as today |

**Page tests first** (`low-confidence-suggestions.spec.js`, `estimate-ui.spec.js`, WASM JSON test, with a stubbed estimate):

1. Low with the reason shows the exact note; Low without it, High and None do not.
2. The colour stays "Not set" and the area UNVERIFIED until something is chosen.
3. The note stays after a suggestion is chosen, and goes after typing, after a move and after a new High estimate.
4. The field's description contains the note while it is shown, and no missing id when it is not.
5. One announcement after the delay for a settled box, at once for the button, none added after Find text. Focus does not move when the note appears.
6. axe passes with the note shown, and the page does not scroll sideways at 320 px.
7. The WASM JSON holds `very_thin_text` for the first hand case above and `null` for the second.

## Fix 2: a dot is not a patch and not a stranger

**Small shape.** A joined shape whose width and height are both at most **10%** of the tallest shape. The tallest shape counts as no taller than the area, so a
long thin thing in the picture does not make everything else "small".

**2a. Patch test (A2).** `has_solid_patch` ignores small shapes when it looks for the deepest pixel. The usual stroke depth is worked out as today, so the rule can
only remove a warning, never add one.

**2b. Letter test (B2).** A shape that fails only `is_too_thick` is kept as a letter when all of these hold:

- the usual stroke depth of the text is at most 2 (`THIN_DEPTH`) and the shape is small;
- its median colour is within 24 (`JUMP`) of the median colour of the tall shapes (`TALL_SHARE`);
- all the shapes kept this way are together at most **20%** of the text pixels (`1 - EXPLAINED_SHARE`). If they are more, none is kept.

The tests for sharp edges, long runs and colour changes inside still apply to the shape.

**2c. Low instead of nothing (B3).** When the finder still drops something, has no single line of letters and sees no outline, and Method C has no colour either,
`estimate_area_colour` gives the finder's commonest colour as **Low**, if:

- the dropped pixels are at most 20% of the text pixels; and
- the kept text holds that colour and is a line of letters by today's test (`is_a_line_of_letters`).

An answer that exists today is never replaced.

**Round 2 (Adam, 2026-12-20, before the run): 2a alone.** 2b broke rule 1 in round 1 (`docs/archive/THIN-FIX-2-RESULT.md`), so 2b and 2c are left out. The estimated High that the
experiment asked for at 250 and 200 px is dropped for this round, because 2a only removes a typed warning and cannot give a colour. What is left of rule 5 is the typed PASS at both
thresholds, in sweep A as it is. The full registration is in `docs/DETECTOR-EVAL.md`, "Fix 2, round 2".

**Why 10%.** The dot is the only thing that trips either test in sweep A. Its size against the tallest letter is 7.2%, 7.6%, 7.4% and 6.9% at 250, 200, 150 and 100 px.
A patch of the same colour that touches a stroke joins that letter and is no longer small, so 2a can only excuse something that stands alone and is the size of a dot.

**What could go wrong.** A solid patch that covers only a dot, a comma or a much smaller line in the same box is no longer reported. **The drawn sets do not test this:** in all 275 stored
`letters_may_be_hidden` results the largest patch is more than 25% of the tallest letter. Only the hand tests and the held-out sets look at it.

**Code.** `text_finder.rs`: a new `Grid`-level helper for small shapes, used by `has_solid_patch` and `letters`; `Letters` also reports how many pixels were
dropped; `estimate_area_colour` for 2c. `StandingOut` (`memory.rs`) gains the Low colour. One new constant, `SMALL_SHAPE = 0.10`.

**Tests first, by hand.** Upright strokes 100 px high in an area 120 px high, so small means at most 10 px:

| Test | Case | Worked out | Expected |
|---|---|---|---|
| 2a | Strokes 2 px wide, separate block 10 x 10 | Depth 5, limit 2.25 x 1 + 1 = 3.25; 10% | Not a patch (today: patch) |
| 2a | Block 11 x 11 | Depth 6; 11% | Patch |
| 2a | Block 10 x 10 touching a stroke | Joined shape is 100 px high | Patch |
| 2a | A 1 px line beyond the area, 300 px high, block 20 x 20 | Tallest counts as 120, not 300: 16.7%, not 6.7% | Patch |
| 2a | Today's tests: blocks of 21 and 40 with strokes 60 px high | 35% and 67% | Patch, as today |
| 2b | Four strokes 3 px wide (1,200 px), block 10 x 10 | Depth 5, limit max(1.75 x 2, 2 + 2) = 4; 100 of 1,300 = 7.7% | Kept |
| 2b | Block 11 x 11 | 11% | Dropped |
| 2b | Three blocks of 10 x 10, then four | 300 of 1,500 = 20.0%; 400 of 1,600 = 25% | Kept, then all dropped |
| 2b | Block 24 levels from the strokes, then 25 | Limit is 24 | Kept, then dropped |
| 2b | Strokes 5 px wide and 140 high, block 14 x 14 | Usual depth 3, not thin; depth 7 over 5.25 | Dropped, as today |
| 2c | Four strokes 3 px wide, 90 px apart, block 11 x 11 level with them | 121 of 1,321 = 9.2% dropped. Method C: fill at most 1,321 / (273 x 100) = 4.8%, under 5% | Low, the strokes' colour |
| 2c | Dropped 300 of 1,500, then 301 of 1,501 | 20.0%, 20.05% | Low, then no colour |

## Fix 3: C1, thin typed text needs more to fail

**2026-12-20:** built, held rules 1 to 5, lost two right FAILs on sweep E and was reverted, so fix 3 stops. See `docs/archive/THIN-FIX-3-RESULT.md`.

**Rule.** In `check_area`, for a typed colour that is not ticked as outlined, when the finder's text was used and is thin (`found.thin`, depth at most 2): a FAIL with at most
**15%** failing (`THIN_FAIL_FACTOR`, 3 x the 5% limit) becomes CAN'T CONFIRM (new reason `thin_text_too_close`). The numbers shown do not change. It is the rule
`trust` has for estimated colours. It never makes a PASS, and it applies at 4.5:1 and at 3:1.

**Only when the text was followed.** That is the case at 100 px. From the stored 1,200 drawn checks (FAIL with 5 to 15% failing, thin by the script):

| | Wrong FAILs reached | Right FAILs lost |
|---|---|---|
| **Followed text (this rule)** | 4 | 1 |
| Plain route as well (would also reach 60 px) | 9 more | 10 more |

**Outlined areas must be left out first.** Their message is chosen from the fail mark after the check. C1 would clear that mark and turn "the fill
fails" into "the fill passes". Test it.

**Wording.** Today's `too_close_to_call` message ends "or set the text colour yourself", which is wrong for someone who just did. So the typed case gets its own
reason and message: "Some of the background measures below the limit, but this text is so thin that blurred strokes may be the cause. Check it by eye, or make the text thicker."

**Code.** `flat.rs`: the thin part of `trust` becomes a small function, used by `trust` and `check_area`; the new reason. `web/results.js`: the reason joins `CANNOT_CONFIRM`. No
new constant.

**Tests first, by hand:**

| Case | Worked out | Expected |
|---|---|---|
| Thin, limit 5%: 5.0, 5.01, 15.0, 15.01% failing | 3 x 5 = 15 | PASS, CAN'T CONFIRM, CAN'T CONFIRM, FAIL |
| Thin, limit 2%: 6.0, 6.01% | 3 x 2 = 6 | CAN'T CONFIRM, FAIL |
| Thick (depth 2.5), 5.01% | Not thin | FAIL |
| Plain route, thin, 10% | Not followed | FAIL |
| Thin, 10%, ticked as outlined | Fill fails | CAN'T CONFIRM with `outlined_fill_fails` |

### What C1 does not fix

- **The numbers.** At 100 px the page still shows 13.68% failing (truth 0%), typical 5.34 (truth 5.60) and worst 3.84 (truth 5.20).
- **The verdict.** The right answer there is PASS. C1 gives CAN'T CONFIRM.
- **60 px.** The typed FAIL (5.11% / 7.79%) and the worst point of 1.11 stay, because the text is not followed there.
- **Over 15%.** A wrong FAIL above 15% stays a FAIL.

## Fix 4 (design only): measure thin text against the typed colour

**2026-12-20:** 4c was built, broke two rules in its one round and was reverted, so all of fix 4 stops. See `docs/archive/THIN-FIX-4C-RESULT.md`.

Separate from fixes 1 to 3: its own branch, baseline and result. It must not be built or run without Adam's approval. It applies only to a typed colour that is not ticked as outlined. Estimated
colours do not change. 4c and 4d are scored one after the other, 4c first.

**Ink.** How far a pixel is from the local background (`TextFinder::local`) towards the typed colour, along the straight line between them: 0 is background, 1 the typed colour,
limited to 0 to 1. **Stroke amount** of a pixel: the unbroken run of pixels with at least **0.1** ink through it, added up along its row and along its column; the smaller sum counts. For a straight
stroke this is its width in pixels, however it lies on the pixel grid. Blur shares ink between pixels and keeps the sum; fading lowers it. At 60 px the sums
are 0.72, 0.72, 0.72 and 0.76. At 100 px they are 0.2 + 1.0 and 0.5 + 0.7, both 1.2.

### 4c. Followed text (100 px)

**Why not simply always the typed colour.** That is C3: 23 wrong PASSes on fading text. 2A failed its round 1 and would not reach this case, because the text reads as two colours.

**Rule.** In `check_area`, when the followed text is used, is thin (depth at most 2), is not steep and holds at least **8** pixels of the typed colour:

1. The *full amount* is the median stroke amount of the text pixels that have the typed colour.
2. For each background pixel, take the text pixels `describe` already reads near it and the median of their stroke amounts.
3. If that is at least **90%** of the full amount, the stroke is blurred, not faded: compare the pixel with the typed colour. Otherwise compare it as today.

It can turn a FAIL into a PASS. When nothing fails any more, "the text is two colours" is not shown if every pixel was compared with the typed colour.

### 4d. Strokes counted as background (60 px)

**Rule.** When the finder's text holds fewer than **8** pixels of the typed colour, today's route is kept unless all of these hold:

- nothing was rejected, it is not steep, and it is a hairline (depth at most 1);
- at least **80%** of its pixels are within RGB distance **24** of the line from the local background to the typed colour; and
- at least **80%** of its pixels have a stroke amount of at least **90%** of the median (it does not fade).

If they do, its pixels are text, the usual 2 px round them are left out, and everything else is compared with the typed colour. The status, from the new numbers:

| New failing share | Today's result | Result |
|---|---|---|
| Over 5% | Any | FAIL |
| At most 5% | PASS | PASS |
| At most 5% | FAIL or CAN'T CONFIRM | CAN'T CONFIRM, new reason `strokes_below_colour` |

So 4d never makes a PASS: hardly any pixel shows that the typed colour is really there. Message: "This text is so thin that its strokes never reach the colour you set, so this
cannot be confirmed. The numbers are for the colour you set."

**Constants.** 0.1 is the ink limit of `docs/THIN-TRUTH-CHECK.md`, 8 is `MIN_ADDED_TEXT`, 24 is `JUMP`, 80% is `EXPLAINED_SHARE`, and the depths are those used above. New: **90%**. Text
at 90% ink hides little: white at 90% on black is `#e6e6e6`, 16.8:1 in place of 21:1 (1.25 times), about what 2A allowed.

**What could go wrong**

- 4c: a thick stroke that fades can have the same amount as a thin full one, in fonts with thick and thin strokes. That is a possible wrong PASS.
- 4c: diagonal strokes measure up to 1.4 times their width, so a fade of up to about a third can go unseen on them.
- 4d: someone types black for hairline text that is really grey. Both give the same pixels, so a right FAIL can become CAN'T CONFIRM.
- Re-saved copies: ink is read along the line only, so colour smear matters less than for 1B. This is not measured.

**Code.** `text_finder.rs`: stroke amount, the full amount and the 90% test; `describe` gives each compared pixel its local amount. `flat.rs`: `check_area` and `measure_found` choose the
colour; the count of 8 in `holds` for typed colours; the 4d status table; the new reason. `web/results.js`: the reason joins `CANNOT_CONFIRM`.

**Tests first, by hand** (grey 130 background, black typed; ink 0.2, 0.5, 0.7, 1.0 is grey 104, 65, 39, 0; 130 is 5.46:1 against 0 and 3.89:1 against 39):

| Test | Case | Worked out | Expected |
|---|---|---|---|
| 4c | Stems of ink 0.2 + 1.0, others of 0.5 + 0.7 | 1.2 and 1.2, 100% | Every pixel against black, 5.46:1, 0% fail: PASS |
| 4c | The second stem fades to 0.2 + 0.8 | 1.0 of 1.2 = 83% | Against the read colour, as today |
| 4c | Amount 1.08, then 1.07, of 1.2 | Limit is 1.08 | Typed colour, then as today |
| 4c | 8 typed pixels, then 7 | Limit is 8 | Rule applies, then not |
| 4c | Strokes 5 px wide; colour estimated; ticked as outlined | Out of scope | As today |
| Amount | Stem 3 px wide and 40 high, full ink; crossbar 2 px high and 20 wide | min(3, 40); min(20, 2) | 3 and 2 |
| 4d | Stems 0.48 + 0.24 (grey 68, 99) and 0.12 + 0.60 (114, 52), no black pixel | 0.72 and 0.72 | Strokes are text, 0% fail: FAIL becomes CAN'T CONFIRM |
| 4d | The same on grey 100 | 3.55:1 against black | FAIL stays |
| 4d | The same picture where today's result is PASS | 0% fail | PASS stays |
| 4d | 8 equal stems of 0.72 and 2 of 0.36, then 7 and 3 | 80% and 70% at full amount | Rule applies, then not |
| 4d | 80% of pixels within 24 of the line, then 79%; distance 24, then 25 | Limits | Applies, then not |

**Registered rules.** Rules 1 to 4 and 6 of the experiment below, and the same sets, with typed and estimated colours. Also:

- Estimated results are identical to the baseline.
- No more wrong FAILs than the baseline on any set.
- The numbers are right in sweep A as it is, on both boxes: typical and worst point within 0.05 of the truth in `docs/THIN-SWEEP.md`, and at most 0.5% failing.

| Part | Must happen in sweep A | Cells that may change |
|---|---|---|
| 4c | 100 px typed: PASS at both thresholds | Typed `photo-contrast-small.jpg` line 2 at 0.7, a wrong FAIL: to PASS or CAN'T CONFIRM. In `--real`, that line only |
| 4d | 60 px typed: CAN'T CONFIRM at 4.5:1, PASS at 3:1 | None |

One round each. If 4c fails, all of fix 4 stops. If only 4d fails, 4c can ship alone. Nothing is tuned.

## Registered experiment

For fixes 1 to 3; fix 4 uses the same sets and the rules it names.

One fix at a time, each on its own branch from `main`, in the order above. A fix that ships becomes part of the next baseline. The rules are copied to `docs/DETECTOR-EVAL.md` before the first run.

**Words.** *Wrong High*: High and more than 16 off in any channel. *Wrong PASS*: PASS when over 5% of the true background fails. *Wrong FAIL*: FAIL when at most 5% does.
*Right result*: a right PASS or FAIL. *New*: not so on `main` for the same check.

**Sets**

| Set | Checks |
|---|---|
| Sweep A, 6 pictures | Model and hand-style box, typed and estimated, 4.5:1 and 3:1 |
| Sweep A saved again in memory, quality 90 and 75 (Pillow, 4:2:0, as in the diagnosis), 12 pictures | The same |
| Drawn sets of the background audit | 600 cases as PNG and JPEG, 1,200 checks, typed **and** estimated |
| Box sizes: 54 lines at 0.7 to 1.3 | 378 checks, typed; and the estimated colour at each |
| Corpus, `--gradient --real` | 378 boxes |
| **Held out:** sweeps B and C, 8 pictures | As sweep A. Boxes that do not overlap the word are ignored. Truth comes from the clean photos |
| **Held out, fully blind:** sweeps D, E and F | As sweep A. See "Held-out sweeps D, E and F" |

**Rules. All must hold, or the fix does not ship:**

1. No new wrong High on any set.
2. No new wrong PASS on any set.
3. Losses, rounded down, for each of: drawn sets, sweep A with its copies, held-out. **Adam, 2026-12-19, before any run:** the two kinds are counted separately.
   - **Lost verdicts:** at most 2% of today's right PASS and FAIL results, typed and estimated counted separately. Typed on the drawn sets: 2% of 763 is **15**. On the held-out set it
     rounds down to 0, so one lost result fails the rule.
   - **Downgrades:** at most 10% of today's right estimated High results become Low. The verdict that goes with the colour is not counted again as lost. High to no colour at
     all is a lost verdict, not a downgrade.
   - *Right High* is High within 16 of the text's colour. Gradient text has no single colour, so there it is High with a right verdict.
   - **Adam, 2026-12-19, before fix 1 runs:** "A right verdict that depended on a wrong High is neither a lost verdict nor a downgrade. It is listed separately in the results."
4. Box-size table and corpus: nothing changes except the cells named below.
5. The fix does what it is for (next table), on both boxes.
6. Held-out, once per round, and only when 1 to 5 hold. `main` and the fix are scored in the same run. Rules 1 to 3 apply.

| Fix | Must happen in sweep A | Cells that may change |
|---|---|---|
| 1 | 60 px is not High, as it is and at quality 90 and 75. 100 px stays High as it is | Estimated colour of `photo-contrast-small.jpg` line 2 (the one hairline in the corpus), at any box: High to Low only |
| 2 | 250 and 200 px: typed PASS at both thresholds; estimated High within 16 of `#000000` and PASS | None |
| 3 | 100 px typed at 4.5:1: CAN'T CONFIRM | Typed `photo-contrast-small.jpg` line 2 at 0.7 (14.12%): FAIL to CAN'T CONFIRM. In `--real`, the same change for that line only |

**Known before the run**

- **Fix 1 should now pass rule 3, but that is not certain.** The forecast is about 17 downgrades on the drawn sets, so it needs at least 170 right High results there. They
  have not been counted on today's `main`.
- The pixel counts suggest that `main` already gives wrong High colours on re-saved copies: at 100 px the reported blue is 19 and 27 off at quality 90 and 75. The fixes do not
  correct that, and rule 1 counts only new ones.

**Stop.** Nothing is tuned after a result. At most two rounds per fix:

- Fix 1: no second round is planned. If rule 3 fails, it stops.
- Fix 2: if 2b or 2c breaks a rule, round 2 is 2a alone. If 2a breaks one, it stops.
- Fix 3: no second round. The plain route is left to fix 4.
- If a held-out rule fails, the fix is rejected and there is no further held-out run for it.

### Held-out sweeps D, E and F (Adam, 2026-12-19)

- **Fix 2 must not ship until sweepD (the dot patch) exists and its truth block is written in `truth.md`.** Its held-out round waits for that.
- **Fix 3 must not run at all until sweepE exists.**
- Sweeps D, E and F are fully blind. Nobody opens their pictures, areas files or truth blocks until the rules for that fix are committed, and then only in its held-out round.
- Fix 1 is scored on B and C; fix 2 on B, C, D and F; fix 3 and fix 4 on all five. This assumes that E is thin text that truly fails and F the word with two dots, as asked for below.

**Tool work first** (evaluation tool only): `--thin-sweep` must accept the held-out sweeps by name, ignore the stray boxes and read the re-saved copies; `--background-audit-sets` must also
score estimated colours. `main` is measured first, on every set except the held-out ones.

## Adam's decisions (2026-12-19)

1. Fixes 1 to 3 are approved with the changes above. Fix 3 covers followed text only.
2. High-to-Low downgrades have their own 10% limit. Lost PASS and FAIL verdicts keep 2%. Wrong High stays at zero.
3. A downgraded hairline colour still gives its suggestions, now with the note.
4. Fix 4 is design only.

## Needed from Adam

1. **sweepD**, before fix 2 ships: "Thin" in Lato Hairline at 250 px, with a small thing of the text's colour in the photo where the dot is.
2. **sweepE**, before fix 3 runs: Lato Hairline at 100 px where about 5 to 15% of the box is too dark for black text.
3. **sweepF**: a word with two dots, such as "Mini", at 250 px.

Each needs its clean photo, untouched areas files and a truth block (word, font, size, colour).
