# Design: three fixes for thin text

2026-12-19, branch `thin-fix-design`. **Design only.** No product code was changed and the app was not run on any image.
It follows `docs/THIN-SWEEP-DIAGNOSIS.md` (causes and option names). Code is in `crates/contrasty-core/src/`.

## Summary

| | Fix | Effect | Main risk | Order |
|---|---|---|---|---|
| 1 | E1: a hairline colour is High only if the strokes reach it | High becomes Low | Right answers on small gradient text are lost (about 16, see below) | 1st |
| 2 | A2, B2 and B3: a dot is not a patch and not a stranger | CAN'T CONFIRM becomes PASS; no colour becomes High or Low | New wrong PASS or High. **No set we have can measure the PASS risk** | 2nd |
| 3 | C1: thin typed text needs over 15% to fail, when the text was followed | FAIL becomes CAN'T CONFIRM | Right FAILs are lost (at most 1 on the drawn sets) | 3rd |

The 60 px typed FAIL (5.11% / 7.79%) stays. It is option D, which is left alone. C1 could reach it, at a cost (question 1).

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
colour when a hairline fails them); `estimate_area_colour` uses it. `flat.rs` does not read it. No page change.

**Tests first, by hand** (grey values on a surrounding of 200; ten strokes 1 px wide and 40 px high, so 400 pixels and a strongest quarter of 100):

| Case | Worked out | Expected |
|---|---|---|
| 7 strokes of 100, 3 of 40 | Commonest 100. The strongest 100 pixels all come from the 120 of grey 40. 60 apart | Low, `#282828` then `#646464` |
| 6 strokes of 0, 4 of 100 | Commonest 0, strongest 0, 240 of 400 = 60% | High, `#000000` |
| Distance 12, then 13 (share met) | Limit is 12 | High, then Low |
| 20 of 100 pixels, then 19 (distance met) | Limit is 20% | High, then Low |
| First case with strokes 3 px wide | Depth 2, not a hairline | High, as today |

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

## Registered experiment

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

**Rules. All must hold, or the fix does not ship:**

1. No new wrong High on any set.
2. No new wrong PASS on any set.
3. At most 2% of today's right results are lost (rounded down), counted separately for typed and for estimated colours, and for each of: drawn sets, sweep A with its
   copies, held-out. A verdict that becomes "no colour" is lost. Typed on the drawn sets: 2% of 763 is **15**. On the held-out set 2% rounds down to 0, so one lost result fails the rule.
4. Box-size table and corpus: nothing changes except the cells named below.
5. The fix does what it is for (next table), on both boxes.
6. Held-out, once per round, and only when 1 to 5 hold. `main` and the fix are scored in the same run. Rules 1 to 3 apply.

| Fix | Must happen in sweep A | Cells that may change |
|---|---|---|
| 1 | 60 px is not High, as it is and at quality 90 and 75. 100 px stays High as it is | Estimated colour of `photo-contrast-small.jpg` line 2 (the one hairline in the corpus), at any box: High to Low only |
| 2 | 250 and 200 px: typed PASS at both thresholds; estimated High within 16 of `#000000` and PASS | None |
| 3 | 100 px typed at 4.5:1: CAN'T CONFIRM | Typed `photo-contrast-small.jpg` line 2 at 0.7 (14.12%): FAIL to CAN'T CONFIRM. In `--real`, the same change for that line only |

**Known before the run**

- **Fix 1 may fail rule 3.** The forecast loss is 16 right verdicts. The limit is 2% of the right estimated verdicts on the drawn sets, which have not been counted
  on today's `main`. It is about 16 if 70% are right.
- The pixel counts suggest that `main` already gives wrong High colours on re-saved copies: at 100 px the reported blue is 19 and 27 off at quality 90 and 75. The fixes do not
  correct that, and rule 1 counts only new ones.

**Stop.** Nothing is tuned after a result. At most two rounds per fix:

- Fix 1: no second round is planned. If rule 3 fails, it stops.
- Fix 2: if 2b or 2c breaks a rule, round 2 is 2a alone. If 2a breaks one, it stops.
- Fix 3: round 2 is the plain route as well, only if Adam asks for it (question 1).
- If a held-out rule fails, the fix is rejected and there is no further held-out run for it.

**Tool work first** (evaluation tool only): `--thin-sweep` must accept sweeps B and C, ignore the stray boxes and read the re-saved copies; `--background-audit-sets` must also
score estimated colours. `main` is measured first, on every set except the held-out one.

## Needed from Adam

Questions:

1. **Fix 3 at 60 px.** Keep it to followed text (recommended), or include the plain route? That would also make the 60 px typed FAIL CAN'T CONFIRM, but on the drawn sets it loses 10 right FAILs to reach
   9 wrong ones.
2. **Fix 1 and gradients.** Is a right verdict on hairline fading text that becomes "no colour, pick one" a loss? This design says yes, so fix 1 may fail on it.
3. **Low at 60 px.** Both suggestions there are wrong. Offer them anyway (as written), or show no suggestion?

Images that would help, none of them required to start:

1. **A small patch over a dot**, for the risk in fix 2 that no set measures: "Thin" in Lato Hairline at 250 px, black, placed so that a small dark thing in the photo sits where the dot is, with the clean photo.
2. **Thin text that truly fails**, for fix 3: Lato Hairline at 100 px where a little of the box (about 5 to 15%) is too dark for it, with the clean photo.
3. **A word with two dots**, such as "Mini", at 250 px: its dots are a larger part of the text than one dot.

Truth values: none are missing. Those of sweeps B and C are worked out from the clean photos during the held-out run. Please leave any new result on B and C out of `truth.md` until then.
