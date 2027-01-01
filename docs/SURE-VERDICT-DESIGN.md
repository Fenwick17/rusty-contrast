# Design: a PASS or FAIL you can rely on

2026-12-22, branch `sure-verdict-design`. **Design only.** Adam decided the open questions the same day (section 8). No product code was changed and nothing was run on any picture.
The counts marked **stored** come from result files that earlier runs left in `target/detector-eval/` (`gradient-large/new`, `gradient-large/held`, `edge-band-sets.json`). Everything marked
**forecast** can be wrong.

**Goal (Adam).** A result shown as PASS or FAIL must be close to a guarantee. Anything less certain becomes CAN'T CONFIRM with a reason, such as "likely fail, check by eye". A wrong PASS is worst,
then a wrong FAIL.

## Summary

- **A verdict is "sure" only if it passes eight conditions** (section 3). The main ones: the text was clearly found, the failing share is well away from 5%, both ways of measuring agree, and the
  verdict
  survives 14 small changes to the colour, edge, box and JPEG quality.
- **The 14 changes are not enough alone.** They catch chance errors. They cannot catch a mistake that is the same every time, such as reading a black outline as the text. The other conditions are for
  those.
- **Most known wrong verdicts have a condition that should stop them,** but only some of that can be shown from stored results. The largest open question is close lines of text (section 1, row 8).
- **The cost:** by what can be counted now, about 1 in 10 right typed verdicts become CAN'T CONFIRM. The real cost will be higher. The rules allow up to 1 in 4 typed and about 1 in 3 estimated.
  Text under 18 px tall gets no PASS or FAIL, except perhaps with a typed colour on a clean flat background (section 3).
- **It can only be close to a guarantee.** Zero mistakes in 1,000 sure verdicts means "at most about 0.3% wrong", and only for pictures like the ones tested (section 7).

## 1. Every known source of a wrong verdict

"Typed" is the true colour typed in; "estimated" is the page's own colour. The drawn sets are the 1,200 checks of the background audit: today 6 wrong PASS and 12 wrong FAIL typed, 0 and 16 estimated.

### Wrong PASS

| # | Source | Count | Colour | Condition that should stop it |
|---|---|---|---|---|
| 1 | **A neighbouring line** in another colour is read as the text | **178 of 800** drawn boxes | Estimated | 7 |
| 2 | Letters hidden by a patch of their own colour, on 10 and 16 px text | 4 of the 6. Two of them fail only 0.2% as measured, so no margin helps | Typed | 6 |
| 3 | The true share is just over 5% (5.17% and 5.56% true, 4.69% and 3.29% measured) | 2 of the 6 | Typed | 3 |
| 4 | Hidden letters in the larger held-out patch set | 361 of 10,164 boxes with hidden letters; 276 in a hairline font, 217 at 12 px. Before thin fix 2a | Typed | 6 for the 217; 2 should stop the other 144, not shown |
| 5 | A small blob of the text's colour covers a dot, a comma or much smaller text | Known trade of thin fix 2a. Not counted | Typed | None |
| 6 | Outlined, shadowed or glowing text that was not ticked | Not counted | Both | 7, in part |
| 7 | A gradient typed the wrong way round, or on small letters | 0 of 492 and 0 of 2,580 | Typed | Already CAN'T CONFIRM |

### Wrong FAIL

| # | Source | Count | Colour | Condition that should stop it |
|---|---|---|---|---|
| 8 | **A strong line with a faint line next to it** | **303 of 800** in December; 228 were left after the check that was tried then. **The cause of the 228 was never traced** | Estimated | 7, but not shown |
| 9 | The same, both lines strong | 14 of 800; 6 left | Estimated | 7 |
| 10 | **Estimated colour wrong** (a cloud taken as the text) | **10 of the 16.** They show 78 to 92% failing | Estimated | 2. All 10 colours came from the fallback method |
| 11 | Background compared with a blurred stroke, not the typed colour | 6 of the 12 typed, 4 of the 16 estimated | Both | 4 |
| 12 | JPEG noise or blurred edges when the true ratio is just over 4.5:1 | 4 of the 12 typed (5.44%, 12.7%, 13.2%, **34.8%**), 1 of the 16 (5.52%) | Both | 2, 3 and 5 |
| 13 | One colour typed for text that is a gradient, in a loose box | 2 of the 12 (23.7%, 24.7%; true 1.66%) | Typed | 2 |
| 14 | A stripe near the text, in a loose box, true share 4.91% | 1 of the 16 (16.7%) | Estimated | 2 |
| 15 | **Thin text, 100 px** (1.2 px strokes) | Typed: 4 of 4 checks at 4.5:1 as it is and at quality 90 (11.8 to 13.7%; true 0%). Estimated: 2 at quality 75 (15.5%, 15.8%) | Both | 4 |
| 16 | **Thin text, 60 px** (0.72 px strokes) | Typed: 2 of 2 (5.1%, 7.8%; true 0%) | Typed | 3 |
| 17 | **The light end of a fading gradient,** when the box holds only the first word | **42** in the last held-out set, plus 1 in an older one (5.8 to 25.1%; true 0%) | Typed gradient | 3 |
| 18 | Other typed gradients: `shifted` and `loose` boxes | 7 (5.5 to 10.0%) | Typed gradient | 3 |
| 19 | A small box makes the finder take background as text | 1 real line, at 0.7 and 0.8 of its size (14.1%, 26.8%) | Typed | 5 |

Not wrong verdicts, but related: the 34 typed FAILs that are right only by luck (thin strokes measured as background), and a found gradient whose failing share was about double the truth in 6 of 18
checks. Both had the right verdict.

### Can a loose box give a wrong verdict?

**Yes, both kinds.** (Stored, except the neighbour rows, which are in `docs/DETECTOR-EVAL.md`.)

| Set | Loose or grown box: wrong PASS | Wrong FAIL |
|---|---|---|
| Drawn, one colour, typed | 1 loose, 3 grown | 2 loose, 3 grown |
| Drawn, estimated | 0 | 1 loose, 8 grown |
| Drawn, typed gradient (7,800 checks) | 0 | 1 loose |
| Close lines, estimated | Most or all of the 178. The boxes left after the December check were all grown by 50% | Yes; boxes not split |
| Real lines, typed, box 1.1 to 1.3 times the size (54 lines) | 0 | 2, both at 1.3 (6.09% and 5.41%) |

- One of the two real ones, `flat-contrast-1.jpg` line 1, is **a right measurement of the wrong thing**: a black panel under the line comes into the box. The numbers are true for the box, not for the
  text.
- Tight, moved and one-word boxes give wrong verdicts too (4 tight and 3 moved wrong FAILs typed; the 42 one-word boxes). A loose box is not special.

### Why a margin alone is not enough (stored, drawn sets)

| Sure if | Typed: right PASS / FAIL kept | Wrong PASS / FAIL left | Estimated: wrong FAIL left |
|---|---|---|---|
| Today | 372 / 405 | 6 / 12 | 16 |
| PASS at most 3%, FAIL at least 10% | 360 / 384 | 2 / 9 | 15 |
| PASS at most 1%, FAIL at least 25% | 336 / 338 | 2 / 1 | 10 |

The 10 estimated ones stay even at 50%. This is why margins are only one condition.

## 2. The changes a verdict must survive

One change at a time, 14 in all. **Fixed now; none may be tuned after a run.**

| Change | Values | How |
|---|---|---|
| Text colour (2) | All channels +8, and all channels -8, held to 0 to 255 | Only the colour that the background is compared with moves. The text pixels stay as found, so text is not lost by the change itself. A gradient moves both ends |
| Edge radius (2) | 3 px and 4 px. The normal measurement is 2 px | Measured again with the same text |
| Box (8) | In and out by 6% and by 12% of its shorter side, on every side (at least 2 and 4 px). Moved 12% up, down, left and right (at least 4 px) | Everything again, the text search and the colour estimate included. Kept inside the image |
| JPEG (2) | Saved again at quality 90 and 75, colour at half size (4:2:0) | Everything again on the copy |

**Why these values**

- **8 levels** is half of the 16 that counts as a right colour, and more than an eyedropper is normally off. Of 788 High colours on one-colour text, 691 (88%) were within 8. By hand: `#767676` on
  white is 4.54:1; 8 levels
  lighter is 4.06 and 8 darker 5.10. So for a mid grey, anything between about 4.0 and 5.0 is not sure.
- **The exact case.** `#767676` on white is a true PASS, and a flat design must be able to get it. The two colour changes are skipped when all of these hold: the colour was typed (not confirmed or
  chosen), at least
  95% of the measured background is within 2 levels of its median, and at least 20% of the text pixels are within 2 levels of the typed colour.
- **3 and 4 px** are already measured on all 1,200 drawn checks. Used alone they take away 5 right PASS, 15 right FAIL and 2 wrong FAILs (stored).
- **6% and 12%** are close to the steps of the box-robustness set. 12% is the step where most of its wrong High colours appear. Larger errors in the box are not covered.
- **90 and 75** are the qualities already used for every re-saved copy.

**The JPEG step has to be our own code.** Browsers save JPEGs differently, so using theirs could give different verdicts in different browsers. The plan is a small, fixed JPEG round trip in
`contrasty-core`
(8 x 8 blocks, the standard tables, 4:2:0, blocks lined up with the image). It needs no dependency and nothing leaves the device. Before it is used it needs:

- tests on blocks worked out by hand, for the transform, the rounding, the colour at half size and the edges of the image;
- the mutation run on GitHub, with its survivors reviewed for this code;
- **identical results in every browser:** the same picture gives the same bytes in Chromium, Firefox and WebKit, and in the CLI. So it uses whole-number arithmetic only.

## 3. When a verdict is sure

All eight must hold. Otherwise the result is CAN'T CONFIRM.

| # | Condition | Fixed numbers |
|---|---|---|
| 1 | **The colour can be trusted.** Typed, confirmed or chosen by the user; or estimated as High and still High, within 16 levels of the same colour, after all 8 box changes and both JPEG copies | 16 |
| 2 | **The text was clearly found.** The finder separated the text, dropped no shape as "not a letter", and the text has the area's colour. The fallback estimate (Method C alone) is never enough | |
| 3 | **The failing share is well away from the limit.** PASS: at most 3%. FAIL: at least 10%. FAIL for any gradient, typed or found: at least 30%. With another limit than 5%, these scale: 0.6, 2 and 6 times | 3 / 10 / 30% |
| 4 | **Both ways of measuring agree** (FAIL, text of one colour). The share is also at least 10% when every background pixel is compared with the one text colour, not with the stroke next to it | 10% |
| 5 | **Stable.** After each of the 14 changes the failing share is on the same side of 5% and the result is not CAN'T CONFIRM. One exception: the 40% text-share limit may trip on the two smaller boxes | 5% |
| 6 | **Large enough.** The tallest letter found is at least 18 px tall in the image. In the exact case (section 2) a smaller limit may apply, see below | 18 px |
| 7 | **No known risk:** see below | |
| 8 | **Nothing else stops it.** Every CAN'T CONFIRM of today stays | |

**The size limit (condition 6)** is about how reliably this tool can measure, not about WCAG. WCAG has no smallest size, and small text still needs 4.5:1. CAN'T CONFIRM is not a FAIL: it says nothing against the text.

- **The exact case may get a smaller limit:** a typed colour on a clean flat background, where at least 95% of the measured background is within 2 levels of its median.
- **The smaller limit is not known yet and is not guessed.** Stage 1 (section 5) reports how verdicts behave by letter height, and the limit is registered from that. Until then, and if the data is too thin, it is 18 px here too.

**Known risks (condition 7).** Any one of these stops both PASS and FAIL:

- **Letters cut by the box.** The check from December with its 10% limit (branch `neighbour-text-check-draft`). It took the 178 wrong PASSes down to 8.
- **Off-centre text.** An empty strip above or below the found text takes at least 40% of the box height. This is for the last 8. By geometry, a line alone in a box grown by 50% has strips of about
  25%; a faint line that was
  not found leaves about 60%. Not tested.
- **Several text colours without a steady direction,** which suggests two lines or two styles.
- **The finder thinks the text is outlined,** also when the colour is typed or confirmed. Today only an estimate is stopped by this.

**Why condition 4 matters.** Fix 3 failed because the failing share cannot tell blurred thin text (true 0%, measured 13.68%) from thin text that really fails (true 12.74%). The two ways of measuring
may tell them
apart: on the first one the plain way gives 1.87% (`docs/archive/THIN-SWEEP-DIAGNOSIS.md`). On the second its share is not known. On the drawn sets, condition 4 alone halves the typed wrong FAILs, 12 to 6,
and
costs 23 right ones (stored).

**Why 30% for gradients.** The highest wrong FAIL on typed gradients is 25.10%. At 30% none of the 50 is left, and 1,145 of 1,909 right FAILs stay (stored). At 10%, 22 wrong ones are left. The cause
of the 42 was never traced. A narrower
condition might cost less, but it would be a guess today.

### Forecast on the drawn sets

Without the 366 checks on boxes with hidden letters, which should never be sure. Only conditions 3, 4, 6 and the edge changes can be worked out from stored results; for an estimated colour, only 3
and 6.

| | Today: right PASS / FAIL | After those conditions | Wrong PASS / FAIL left |
|---|---|---|---|
| Typed | 372 / 364 | 346 / about 320 | 0 / 4 |
| Estimated | 348 / 315 | 334 / about 300 | 0 / 15 |

- **The 4 typed ones** (rows 12 and 13) should fall to condition 2: letters were measured as background there, so the finder had not separated them.
- **The 15 estimated ones:** 10 fall to condition 2, because `docs/archive/ESTIMATED-COLOUR-DIAGNOSIS.md` traced them all to the fallback. So does row 14. The other 4 are row 11, for condition 4.
- **What conditions 1, 2, 5 and 7 cost is not known.** Condition 2 is likely the most expensive: 489 of 1,035 High colours came from the fallback, though many of those are on hidden-letters boxes.

## 4. What the page says

**PASS and FAIL look as they do today, and keep their figures and reasons.** Only fewer results get them. The page never uses the word "guarantee".

| Result | First line | When |
|---|---|---|
| PASS, FAIL | As today | Sure |
| CAN'T CONFIRM, leaning to fail (never for `text_too_small`) | **"Likely fail, check by eye."** | The normal measurement fails, and no change gave a PASS |
| CAN'T CONFIRM, all others | **"No clear answer. This is not a pass."** | Everything else |

**There is no "likely pass".** People would read it as a pass, and a wrong PASS is the worst mistake. Two of the six wrong PASSes measure only 0.2% failing and would look like very safe ones.

After the first line comes one reason, the first that applies in this order. Today's reasons come first and keep their words.

| New reason code | Words |
|---|---|
| `text_too_small` | "This tool cannot measure letters this small reliably (under 18 px tall in this image). This does not mean that the text fails. Use a larger version of the image if you have one." The number is the limit that was used |
| `other_text_in_area` | "The box may hold part of another line of text. Draw it closer to this line." |
| `text_not_clear` | "Some of the text could not be told apart from the picture. Draw the box closer to the text." |
| `methods_disagree` | "Two ways of measuring this text give different answers. This happens with thin or blurred letters." |
| `near_the_limit` | "4.20% of the background is below 4.5:1, and at most 5% may be. That is too close to be sure." |
| `changes_with_colour` | "A slightly different text colour would change the answer. Check that the colour is exact." |
| `changes_with_box` | "Moving or resizing the box a little changes the answer. Draw it closer to the text." |
| `changes_with_edges` | "The answer depends on the blurred edges of the letters." |
| `changes_with_jpeg` | "Saving the image as a JPEG would change the answer. Use the original image if you have it." |

- **An estimated colour** also gets "Confirm this colour", as outlined text does today. Confirming removes only the doubt about the colour. The other conditions still apply.
- **While it checks,** the row says "Checking". It never shows a PASS that then goes away. There is one announcement, when the final result is known.
- **The whole image:** FAIL if any area is a sure FAIL, then CAN'T CONFIRM, and PASS only if every area is a sure PASS.
- **The thin-text note** ("This text is very thin...") goes, because those cases are now CAN'T CONFIRM.
- **The report** gets two additive fields, `leaning` (`fail` or nothing) and the new reason codes. `status` stays `unverified` and the schema version stays 1.
- The colour's origin (typed, confirmed, chosen or estimated) has to reach the core, for the exact case. Today a confirmed colour is the same as a typed one.
- axe, the keyboard, 320 px and the manual NVDA and Orca check apply as always.

## 5. Rules to register

They are copied to `docs/DETECTOR-EVAL.md` and committed before any code. The words *right*, *wrong* and *hidden-letters box* are those already used there. Truth is that of the box. On the
close-lines sets it is that of the line, as registered there.

**A. No wrong sure verdict**

1. Zero wrong PASS and zero wrong FAIL among sure verdicts on **every** set in section 6, typed and estimated, held-out included. One is enough to fail.
2. No result becomes PASS or FAIL that is not the same today, and no number changes. This rule only takes certainty away.

**B. At most this many right verdicts may be demoted**

| Set | Right verdicts today | At most demoted |
|---|---|---|
| Drawn sets, typed, without hidden-letters boxes | 372 PASS, 364 FAIL | 25% of each: **93 and 91** |
| Drawn sets, estimated, the same | 348 PASS, 315 FAIL | 35% of each: **121 and 110** |
| Typed gradients, large letters (two stored files) | 1,949 PASS, 1,909 FAIL | 15% and 50%: **292 and 954** |
| Corpus, 42 labelled boxes, typed | 11 PASS, 31 FAIL (not judged) | **3 and 7** |
| Corpus, 42 labelled boxes, estimated | 9 PASS, 22 FAIL (not judged) | **3 and 9** |
| New held-out, typed / estimated | Counted in the run | 30% / 40% of the right PASS and of the right FAIL |

Right verdicts on hidden-letters boxes and those with "right verdict, wrong reason" are reported and have no limit. The thin sweeps are reported too: sweep E's two right FAILs may become "likely
fail".

**C. The new held-out set, `sure-held-out`**

- **4,000 drawn pictures with one box each,** because several boxes on one picture are not independent. Half are true PASS and half true FAIL. A quarter of each half has a true ratio within 25% of
  the limit.
- Each picture draws its own mix at random from fixed shares: font (10 not used before), letter height 12 to 200 px, box (neat, tight, cut, loose, grown 50%, moved, one word), background, fill, a
  close second line (20%),
  thin strokes (15%), a patch (10%), an outline or shadow (10%), PNG or JPEG quality 60 to 95. Pictures with an outline, shadow or glow are
  reported apart and do not count in rule A, here and in the existing sets: they have no true verdict, and the user is asked to tick them.
- **It must be big enough to say something:** at least 1,000 sure PASS and 1,000 sure FAIL typed, and at least 600 of each estimated. If not, the round fails.

**What zero mistakes would then mean** (the "3 divided by N" rule, 95% confidence):

| Sure verdicts, none wrong | The true rate of mistakes is at most about |
|---|---|
| 100 | 3% |
| 600 (estimated, each kind) | 0.5%, or 1 in 200 |
| 1,000 (typed, each kind) | 0.3%, or 1 in 333 |
| 3,000 | 0.1%, or 1 in 1,000 |

The bound holds for pictures drawn the same way, not for the world. The existing sets do not add to N, because the conditions were chosen with them in view.

**D. Real pictures, held out:** zero wrong sure verdicts on Adam's new pictures (section 6). Their share of sure verdicts is reported and has no limit.

**Order and stop.**

1. **Stage 1: count only, no fix.** If a condition cannot do its job, stop and come back to this design **before** registering.
   - Run today's `main` on the design sets with the conditions recorded, and trace rows 8 and 17.
   - **Letter height in the exact case:** for the opened sets, a table by height (under 10, 10 to 11, 12 to 13, 14 to 15, 16 to 17, 18 px and over) with the checks, right and wrong PASS and FAIL, and
     CAN'T CONFIRM. Also how many small letters miss the test that 20% of the text pixels are near the typed colour. The limit is proposed from this table and registered in step 2.
   - **Time:** one full check on the median corpus area, in a release build, and from it whether 2 seconds for the 14 changes is plausible. If not, the plan for the changes comes back to Adam.
2. Register, build, and run A and B on the design sets.
3. Only if they hold: the held-out sets, once, with the truth written down first.

- Typed and estimated colours are judged apart. **If only the estimated part fails, the typed part ships** and an estimated colour is never sure until the user confirms it. This is decided now, not
  after the result.
- Nothing is tuned after a result. At most two rounds, and the second needs new held-out data.
- **Speed is a limit of its own:** the 14 changes may add at most 2 seconds for the median corpus area on Adam's machine. It has not been measured; stage 1 does that. They run only when conditions 1 to 4, 6 and 7 hold,
  and stop at the first change that fails.

**Likeliest to fail:** rule A on the close-lines set (row 8), then rule A on the hidden letters of row 4, then rule B for estimated colours.

## 6. The data

### Already opened: design data, no longer evidence

| Set | Size |
|---|---|
| Corpus (17 pictures, 42 lines), H1 and H2 (12 lines), their box sizes | 54 lines |
| Background audit: `gradient-dev`, `sky-dev`, `patch-dev` | 1,200 checks |
| `neighbour-dev`, `shadow-dev`, `steep-dev`, `text-variety` | 960, 1,200, 300 and 300 files |
| Opened as held-out in earlier work: `gradient-held-out`, `steep-held-out`, `steep-final`, `sky-held-out`, `shadow-held-out`, `patch-held-out`, `gradient-large-held-out` | 300 to 3,840 files each |
| Thin sweeps A to E and Db; gradient photos gradN, grad2 and gradP1 to P3 | 11 gradient photos |

Rule A runs on all of them.

### Still unopened

- **`neighbour-held-out`:** the drawing script has it, but it was never drawn. It is the held-out test for rows 1, 8 and 9.
- **Sweep F:** a thin word with two dots. One picture, so it can show a fault but proves nothing.

### Needed from Adam (for the held-out round, gathered in stages)

1. **30 or more of your own designs, each exported twice:** once with the text and once without, otherwise the same, at full quality. The clean copy gives the true background. About 100 lines of text; what they allow to be claimed is below. Please include thumbnails, overlays, small text, close lines in different colours, shadows, and lines that truly pass as well as fail. For each: the exact text colours, and whether
  it has an outline, shadow or glow.
2. **15 real thumbnails** saved from where you use them, without a clean copy. You judge these by eye.
3. **40 photos of your own without text,** not used in this project before, as backgrounds for the drawn set.

They stay on your machine. Please do not describe or test them before the rules are committed, so that they stay blind.

Nothing is needed for stage 1 or for building. Each stage is scored once, after the rules are committed and the code is frozen, and nothing is changed because of it.

**What the real set allows to be claimed.** N is the number of *sure* verdicts, not lines, and PASS and FAIL are counted apart. With none wrong:

| Sure verdicts of one kind | The true rate of mistakes is at most about |
|---|---|
| 10 | 26% |
| 30 | 10% |
| 60 | 5% |
| 100 | 3% |

- With 100 lines split between PASS and FAIL and some not sure, expect 30 to 40 of each: a claim of about 7 to 10%, or about 4 to 5% for both kinds together.
- Lines from the same design are alike, so the real evidence is weaker than the count suggests. 30 designs are closer to 30 independent tests than to 100.
- The 15 thumbnails have no measured truth. They can show a fault but support no figure.
- Until the real pictures are scored, **no claim is made about real pictures,** only about drawn ones.

## 7. What cannot be guaranteed

- **Never 100%.** Zero mistakes in a test only gives a limit such as 0.3%.
- **The numbers are for drawn pictures.** Real ones can have a fault that no set has. With 100 sure verdicts on real lines the most that can be said is 3%, and fewer are likely (section 6).
- **A mistake that repeats survives every change.** Before the sky fix, the sky was read as the text of `cursive-overlap.jpg` line 1 in 8 of 9 boxes. A black outline was read as the text
  even when three box sizes had to agree (Method H).
- **A verdict is about the box, not the design.** A loose box round a panel, or a box on one word of a fading line, can be right about the box and misleading about the text.
- **The typed colour is believed.** A wrong colour typed in with care gives a wrong answer, unless hardly anything in the picture has that colour.
- **Outlines, shadows and glows that the finder does not see** can still give a sure verdict.
- **A small thing over a dot or a comma** is not reported (row 5).
- **Damage already in the file stays.** Saving again shows whether *more* JPEG noise would matter. It cannot undo noise that is there.
- **Text that Find text misses gets no verdict at all.** "Is any text missing?" stays the only protection.
- **The 5% rule is this tool's own.** WCAG has no such allowance, so a sure PASS means "passes this check", not "conforms to WCAG".

## 8. Adam's decisions, 2026-12-22

1. **Changed: the 18 px limit applies except in the exact case** (typed colour, at least 95% of the measured background within 2 levels of its median, a clean flat background). For that case stage 1 reports how
   verdicts behave by letter height on the data we have. The smaller limit is registered from that evidence, never guessed. The limit is about measurement reliability, not WCAG, and CAN'T CONFIRM is not a FAIL.
2. **Yes:** "likely fail" is shown, "likely pass" never.
3. **Yes:** text that looks outlined stays CAN'T CONFIRM after "Confirm this colour". Outlined text is then never PASS or FAIL, so **measuring outlined text is the next item** after this work.
4. **The caps in rule B are accepted as written.**
5. **Yes:** if the estimated part fails, the typed part ships alone, and an estimated colour is never sure until it is confirmed.
6. **The pictures are deferred to the held-out round** and gathered in stages. Section 6 says what a set of that size allows to be claimed.

Also added at Adam's request: the time measurement in stage 1 (section 5), and what the JPEG round trip in the core needs before it is used (section 2).
