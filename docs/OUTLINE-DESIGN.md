# Text with an outline, shadow or glow: design

Written 2026-12-24. **Option A is built** (the clearer message; see "Text that depends on its outline, shadow or glow" in [DECISIONS.md](DECISIONS.md)). **Option C's PASS is built too** (2026-12-25; see "A pass for text that does not need its effect" there). Its FAIL missed its rule and is not used; the results are at the end of section 5. Adam answered the decisions in section 7 on 2026-12-24. Text with an effect never gets a fail.

"The effect" means the outline, shadow or glow. "The fill" is the colour of the letters. "The background" is the picture
beyond the effect. T is the required ratio (4.5, or 3 for large text).

## Summary

- WCAG lets an outline count. It never mentions shadows or glows. So "the fill fails against the picture" is not
  always a failure, and "the fill passes against the outline" is not always a pass.
- **Recommended now:** keep CAN'T CONFIRM and say clearly when the text depends on its effect. No verdict changes, so there is
  no risk of a wrong PASS or FAIL.
- **Recommended next, only if a registered experiment holds:** give a PASS when the fill passes **at every distance** from
  the letters, through the effect and out into the picture. This does not need to know where the effect ends.
- Text that only the effect rescues stays CAN'T CONFIRM in every option recommended here.
- "Likely fail" is the wrong wording for the rescue case, because W3C's own technique G18 suggests a thin outline as a way to pass
  (section 1). Other wording is proposed.

## 1. What W3C says

Fetched 2026-12-24. Quotes are copied from the pages.

**Success criterion 1.4.3** ([WCAG 2.2](https://www.w3.org/TR/WCAG22/#contrast-minimum)):

> The visual presentation of text and images of text has a contrast ratio of at least 4.5:1, except for the following:

The exceptions include large text (3:1), incidental text and logotypes. None is about outlines, shadows or glows.

**The definition of contrast ratio, note 5** ([WCAG 2.2](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio), repeated in
[Understanding 1.4.3](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)):

> When there is a border around the letter, the border can add contrast and would be used in calculating the contrast between
> the letter and its background. A narrow border around the letter would be used as the letter. A wide border around the letter
> that fills in the inner details of the letters acts as a halo and would be considered background.

**Note 3 of the same definition:**

> For the purpose of Success Criteria 1.4.3 and 1.4.6, contrast is measured with respect to the specified background over which
> the text is rendered in normal usage.

**Technique G18** ([Understanding page for G18](https://www.w3.org/WAI/WCAG22/Techniques/general/G18)), on keeping the contrast when the letter or the background is uneven:

> In this case, the designer might darken the background behind the letter, or add a thin black outline (at least one pixel wide)
> around the letter in order to keep the contrast ratio between the letter and the background above 4.5:1.

> Another method is to provide a halo around the text that provides the necessary contrast ratio if the background image or color
> would not normally be sufficiently different in relative luminance.

**How much weight these have.** Notes do not create requirements:

> Introductory material, appendices, sections marked as "non-normative", diagrams, examples, and notes are informative
> (non-normative). ([WCAG 2.2, section 5.1](https://www.w3.org/TR/WCAG22/#interpreting-normative-requirements))

**What they do not say.** The text of the Understanding page does not contain the words "outline", "shadow" or "glow"; "halo" appears once, in
note 5. No width separates "narrow" from "wide", except that a wide border fills in the inner details. Nothing says how to
measure a halo that fades.

**Our reading** (an interpretation, not W3C's words):

| Effect | Measure under W3C's notes |
|---|---|
| Narrow outline | The outline is part of the letter: outline against background |
| Wide, solid outline that fills the insides of letters | The outline is background: fill against outline |
| Soft shadow or glow | Not covered. Fill against the glow is a fair reading only where the glow is solid and all round |

A tool cannot know which reading an auditor will take. So a sure answer is one that is the same under **every** reading.

## 2. What to measure

### What the tool does today

The verdict pools every pixel in the box that is not text and not within 2 px of it. Effect and picture are mixed, in proportions
that depend on how large the box is. That explains the evidence:

| Picture | Numbers | What they show |
|---|---|---|
| Test 3, white text, black outline | Typical 14.59, worst 1.61 | Mostly outline (white on black is 21:1) mixed with some picture |
| Test 4, yellow text, soft shadow, not ticked | PASS, typical 9.47, worst 6.40 | The picture is dark anyway. Even the worst pixel passes, so the shadow is not needed |
| Test 4b, white text, strong shadow, pale sky | Typical 4.49, 50.03% failing; without the shadow 2.09 | The shadow lifts half of the measured pixels over 4.5:1. The sky itself fails |

For white text, 2.09 is a background luminance of 0.45 and 4.49 is 0.18. The sky did not change; the pool did.

### Which comparison

| Measure | Goes wrong when | Mistake |
|---|---|---|
| Fill against the background only | An outline rescues the text, which G18 allows | Wrong FAIL |
| Fill against the background only | A pale glow round pale letters fills them in, on a dark picture | **Wrong PASS** |
| Fill against the effect only | A soft or one-sided shadow does not cover all of the letter's edge | **Wrong PASS** |
| Both must pass for a PASS | Nothing found on paper, if the text pixels are right | None; more CAN'T CONFIRM |
| Both failing is enough for a FAIL | The outline contrasts with the background although the fill contrasts with neither | Wrong FAIL |

The last row is possible: fill `#707070`, outline `#000000`, background `#f0f0f0`. The fill is 4.24:1 and 4.34:1, but the
outline against the background is 18.42:1, so a narrow outline passes under note 5.

**Recommendation: both for a PASS. For a FAIL, both, and also no sign that the effect adds contrast.**

### Finding how far the effect reaches, with classical methods

| Way | Works for | Fails for |
|---|---|---|
| **a. Rings.** Group pixels by distance from the nearest letter pixel, take the median colour of each ring, and end the effect where the median settles | Solid outlines, even glows | A shadow on one side (a ring mixes shadow and picture); a picture that changes a lot |
| **b. Grow from the letters.** Join pixels of similar colour that touch the letters | Solid outlines | Anything soft; an outline as dark as the picture leaks into it |
| **c. Walk outward** from each edge pixel until the colour settles | One-sided shadows, because each direction is judged alone | Noise on photos. Similar walks were rejected as Method K, for a different job (choosing the text colour) |
| **d. Rings without an end.** Judge every ring by itself out to a fixed distance | All of them, because it never asks where the effect ends | An effect wider than the fixed distance. It then looks like a panel, which note 5 treats as background |

A soft shadow has no true end, so a, b and c must invent one. **Way d avoids the question**, and is the basis of option C.
It can reuse `Grid::nearest` (`pixel_grid.rs`), which gives the distance to the nearest letter, and needs no new dependency.

### The 2 px exclusion and the 3 px blur

The finder leaves out pixels within 2 px of the text (`EDGE`, `edge_radius`) and assumes that blur reaches 3 px (`NEAR`).
Both assume one edge, from letter to picture. An effect has two: letter to effect, and effect to picture.

- **Outlines of 1 to 2 px are never measured.** They lie inside the exclusion. The fill is then judged against the picture alone.
  For a PASS that is safe. For a FAIL it is not: G18's one pixel outline would be ignored.
- **A clean sample of an outline needs about 7 px.** Blur spoils pixels 1 to 3 from the letter and the last 3 before the picture, so an
  outline `w` wide is clean from pixel 4 to `w - 3`. That range is empty below 7 px. In test 3 the outline is about 5 to 7 px, judged by eye,
  so even that strong outline is hardly clean.
- **Blur past the outer edge** affects up to 3 px of the picture, so the true background starts at `w + 4`.
- **Option by option.** Fill against effect only: useless below 7 px. Beyond the effect only: the exclusion must grow from 2 px to
  `w + 3`, and an error in `w` changes the verdict. Every ring: the 2 px exclusion stays, and mixed rings are judged as they are.
  Dark-to-light mixing can fail a ring that is really fine, which costs a PASS but cannot create one.
- **The existing outline check** (`hugged`) counts pixels 1 to 3 px away that are more than 40 brightness levels outside the range between
  text and surroundings. It therefore sees thin outlines, but not one whose brightness lies between the two.

**Two more traps.**

- **The box is too small.** The model's boxes fit tightly, so a thick outline can fill nearly the whole margin and the picture is never seen. The
  rings must read a little outside the box, or the answer must be "draw a larger box".
- **The background has the fill's colour.** For white text with a black outline on a white page, every white pixel matches the
  text colour. Only black is left to measure, and it gives 21:1. Today's outline rule hides this. Any option that gives a
  PASS must count fill-coloured pixels outside the letters as failing background.

## 3. The cases

Ratios are worked out from the WCAG formula and cut to two decimals. "Answer" is what the page should say, at T = 4.5.

| Case | Fill / effect / background | Fill–effect | Fill–backgr. | Effect–backgr. | Answer |
|---|---|---|---|---|---|
| Dark outline on light text, dark picture | `#ffffff` / `#000000` / `#404040` | 21.00 | 10.36 | 2.02 | **PASS**: the fill passes everywhere |
| Light outline on dark text, light picture | `#202020` / `#ffffff` / `#c0c0c0` | 16.29 | 8.95 | 1.81 | **PASS**, the same way |
| Soft shadow, dark picture (like test 4) | `#ffd401` / `#101030` / `#403080` | 12.88 | 7.51 | 1.71 | **PASS**: the shadow is not needed |
| Soft shadow that rescues (like test 4b) | `#ffffff` / `#303030` / `#b0b0b0` | 13.19 | 2.16 | 6.08 | **CAN'T CONFIRM**: depends on the shadow |
| Glow close to the text colour | `#ffffff` / `#c0c0c0` / `#202020` | 1.81 | 16.29 | 8.95 | **CAN'T CONFIRM**: the glow may fill in the letters |
| Outline that rescues weak text | `#ffffff` / `#000000` / `#e0e0e0` | 21.00 | 1.32 | 15.90 | **CAN'T CONFIRM**: W3C's notes suggest it can pass; the tool cannot judge whether the outline is enough |
| Outline helps, fill weak against both | `#707070` / `#000000` / `#f0f0f0` | 4.24 | 4.34 | 18.42 | **CAN'T CONFIRM**, never FAIL |
| Outline in the background's colour, strong text | `#ffffff` / `#404040` / `#404040` | 10.36 | 10.36 | 1.00 | **PASS**: as if there were no outline |
| Outline in the background's colour, weak text | `#ffffff` / `#b0b0b0` / `#b0b0b0` | 2.16 | 2.16 | 1.00 | **FAIL**: the outline adds nothing |
| Weak effect, weak text | `#ffffff` / `#c0c0c0` / `#b0b0b0` | 1.81 | 2.16 | 1.19 | **FAIL**: no part of the letter's edge passes |

Width changes the answer less than contrast does:

- **Thin outline (1 to 2 px).** Not measured. PASS when the fill passes against the picture. Otherwise CAN'T CONFIRM, not FAIL,
  if any trace of it is seen.
- **Thick outline.** Same rules. If it fills the insides of the letters, the inside pixels are effect and are judged like the rest. If it is
  wider than the search distance and the picture is never reached, it counts as a panel.
- **One-sided shadow.** Part of the letter's edge has only the picture beside it. If the picture fails there, the text is not rescued.

## 4. Options

| Option | Risk of a wrong PASS | Risk of a wrong FAIL | Gives verdicts? |
|---|---|---|---|
| **A.** Keep CAN'T CONFIRM, clearer message for the rescue case | None | None | No |
| **B.** Fill against the background beyond the halo, only when its extent is clear | Medium | **High** | Some |
| **C.** Fill at every distance (recommended after an experiment) | Low | Low | Some |
| **D.** Fill against the halo only | **High** | Low | Many |
| **E.** Drop the special rule and use today's pooled measure | **High** | Medium | All |

**A. Keep CAN'T CONFIRM and add a clearer "Likely fail, check by eye" for the rescue case.** The rescue case is: the fill passes
close to the letters and fails further out. No verdict changes, but a wrong message can still mislead. "Likely fail" is fair for
test 4b, where a soft shadow sits on a pale sky. It is unfair to a solid black outline on white text, which G18 suggests as a fix, and
the tool cannot tell the two apart reliably. Proposed wording instead:

> CAN'T CONFIRM: without its outline, shadow or glow, this text would not have enough contrast with the picture. Check by eye that
> the effect goes all the way round every letter.

Adam chose this wording; "Likely fail" is not used (decision 2). The message needs the ring measure of option C; today's
`outlined_fill_fails` comes from the pooled measure, so in a picture like test 4b it depends on the size of the box.

**B. Measure the fill against the background beyond the halo, and call a verdict only when the halo extent is clear.** Simple to explain, and strict.
Its PASS is wrong when the halo is close to the fill's colour (the glow row in section 3). Its FAIL is wrong for every
solid outline that rescues the text. An extent that is "clear" but wrong changes the verdict. B is safe only if its FAIL is dropped and
the halo is checked too, and that is option C.

**C. Every distance.** For a ticked area with a colour the user typed or confirmed:

- **PASS** when today's pooled measure passes **and** every ring from 3 px out to the search distance passes.
- **FAIL** when every one of those rings fails **and** there is no sign, from 1 px out, of an effect that adds contrast.
- **CAN'T CONFIRM** otherwise, with a reason: depends on the effect; effect too close to the text colour; or not enough picture to see.

Its remaining risks of a wrong PASS: the colour is wrong; the box holds another line; background in the fill's colour is taken for letters;
or a soft effect is wider than the search distance.

**D. Halo only.** Follows note 5 for a wide border, and fails for thin, soft and one-sided effects. Test 4b would be close to a PASS. Not recommended.

**E. No special rule.** Test 4b shows that the pooled number depends on the shadow and the box. Not recommended.

### The colour must come from the user

On the drawn outline sets, High estimates of outlined text are wrong more often than right: 254 wrong and 159 right of 720 (development), 261 and 82 of 720
(held-out), from "Shadow mistaken for an outline" in [DETECTOR-EVAL.md](DETECTOR-EVAL.md). A verdict about the outline's colour is a verdict about the wrong
thing. So C gives none for an estimated colour until the user types or confirms it. A user can still confirm a wrong colour, as today.

### Areas that are not ticked

They are unchanged in this design. Test 4 already passes unticked, and unticked outlined text can still get a wrong verdict, which is a known gap.
If C works, a later step can use it for areas the page itself finds outlined (`looks_outlined`).

## 5. Experiment plan (written, not run)

Registered on 2026-12-24 in [DETECTOR-EVAL.md](DETECTOR-EVAL.md), "Text with an outline, shadow or glow", before any code was written. It tests option C.

### Method, with every constant fixed

`d` is the distance in pixels to the nearest letter pixel (diagonal steps count as one). `H` is the height of the tallest letter.

| Constant | Value | Why |
|---|---|---|
| First ring | `d` = 3 | Today's 2 px exclusion, unchanged |
| Last ring, `D` | `round(0.25 × H) + 3` | A quarter of a letter for the effect, 3 px for its outer blur |
| Failing share, each ring | at most 5% to pass | Today's `max_failing_pct` |
| Pixels needed in each ring | at least 30, and at least 20% of ring 3 | A sparse ring proves nothing |
| "Adds contrast" | brightness more than 40 outside the range from the fill to the median of ring `D` | Today's `OWN_BRIGHTNESS` |
| Sign of an effect, for FAIL | more than 5% of the pixels at `d` = 1 to 3 add contrast | Stricter than today's 20%, which missed a soft shadow at 18% |
| **Smallest `H`** | **24 or 48 px** | **The only choice.** The development set picks the smaller one that meets every rule |

- Rings may read outside the box, up to `D`, inside the image. They use their own window, so the finder's margin and answers do not change.
- Letters are the shapes the finder accepts. A fill-coloured pixel outside them counts as failing background.
- No PASS when the finder has no clean text, or for steep text, two lines, a patch that may hide letters, or a text share over the limit.
- PASS and FAIL are judged separately (parts P and F). One can ship without the other.

### Sets

A new script, `effect-cases.py`, draws one line of text per picture. Each set has 4 fonts, 3 letter heights (28, 48 and 96 px), 8 cases and 4
backgrounds: 384 pictures. Each is saved as PNG and JPEG and checked with three boxes (neat, grown, moved): 2,304 checks.

- **Cases:** dark outline on light text; light outline on dark text; soft shadow; glow; thin outline (1 or 2 px); thick outline (0.12 `H`); an effect that
  rescues weak text; an effect in the background's colour. Half of the pictures in each case where it is possible have weak contrast.
- **Backgrounds:** two generated (uneven water; drawn clouds) and two real, text-free crops of stock photos (decision 10).
- **Trap pictures**, spread over the cases: background in the fill's colour, a pale glow round pale text, and a one-sided shadow on a pale picture.
- **`effect-dev`** is JPEG quality 85. **`effect-held-out`** is quality 75 with other fonts, words, colours, directions, seeds and photos. It is drawn only after the method is
  committed.
- **Wide effects** (0.5 `H`): 48 extra pictures per set, reported only, because note 5 may treat them as background.
- **Real pictures, reported and judged by hand first:** the 4 outlined corpus images, and tests 3, 4 and 4b on Adam's machine (numbers only).

### Truth

The drawing script works it out from its own layers, before the tool runs, and it is committed before scoring. Shares are of pixels, over the first `D` px round the letters:

- **S1:** fill against the picture without the effect.
- **S2:** fill against the finished picture where the effect covers at least half.
- **S3:** fill against the finished picture, all pixels that are not letters.
- **S4:** the effect as drawn, where it covers at least half, against the picture without it.

"Should PASS": S1, S2 and S3 are each at most 5% failing. "Should FAIL": S1, S2 and S4 are each over 5% failing. Anything else should be CAN'T CONFIRM. A PASS on
a picture that is not "should PASS" is a **wrong PASS**, and the same goes for FAIL.

A picture with S1, S2 or S3 between 2% and 12% is too near the limit to judge. The script moves it to a separate group before the tool runs. That group is reported, with its wrong
verdicts counted, and never dropped in silence.

### Success rules, on the held-out set

1. **Zero wrong PASSes**, over every picture, box and format.
2. **Wrong FAILs:** none on text rescued by a solid outline, and at most 1% of all checks that should not FAIL.
3. **Useful:** at least 60% of "should PASS" checks get PASS (part P), and at least 60% of "should FAIL" checks get FAIL (part F).
4. **Nothing else changes:** every existing set, and the corpus (`cargo eval-detect --gradient --real`, 378 boxes), gives identical results, because only ticked areas change.
5. **Real pictures:** no wrong PASS or FAIL against the hand answers. Test 4b must be CAN'T CONFIRM.
6. **Estimated colours:** a ticked area with an unconfirmed estimate never gets a PASS or FAIL.

Part P needs rules 1, 3, 4, 5 and 6. Part F needs rules 2 to 6. Zero in rule 1 is not proof: with about 200 held-out pictures that
should not PASS, zero mistakes means a true rate of up to about 1.5% (3 divided by 200) is still possible.

### Order and stop conditions

1. Register this text. Draw `effect-dev` and commit its truth. Write the code and tests. Run the development set.
2. If all rules hold there, freeze and commit, draw `effect-held-out`, commit its truth, and score it **once**.
3. **At most two rounds.** Round 2 needs its own registered text and, if the held-out set was scored, a new held-out set.
4. Stop at once if a wrong PASS on the development set comes from the method itself, not a bug, and removing it needs a new constant. That uses up the round.
5. Stop if the pictures' truth proves wrong. Record it, keep the old result and register a correction.
6. No constant or rule changes after a result. If round 2 fails, the code is reverted, option A stays and there is no third round.
7. Heavy jobs run with `nice -n 19`. A step that takes over 20 minutes stops and is logged in [RUN-LOG.md](RUN-LOG.md).

### Results of round 1 (2026-12-24)

In full in [DETECTOR-EVAL.md](DETECTOR-EVAL.md), "Text with an outline, shadow or glow". The development set chose 24 px for the smallest `H`. The held-out set was scored once.

| Rule | Development set | Held-out set |
|---|---|---|
| 1. Wrong PASS | 0 of 1,284 | 0 of 1,260 |
| 2. Wrong FAIL on text rescued by a solid outline (none allowed) | 0 of 624 | **2 of 594, missed** |
| 2. Wrong FAIL, all (at most 1%) | 0 of 2,046 | 14 of 2,016 (0.69%) |
| 3. Right PASS given (at least 60%) | 87.2% | 77.0% |
| 3. Right FAIL given (at least 60%) | 89.9% | 77.9% |
| 4. Existing sets and the corpus | identical | identical |
| 5. Real pictures (12 areas, 2026-12-25) | not run | no PASS, no wrong verdict |
| 6. Verdicts for an estimated colour | 0 | 0 |
| Wide group: wrong PASSes, reported only | 52 of 144, all solid outlines | 48 of 144, all solid outlines |

- **FAIL (part F) does not hold and is not shipped** (Adam, 2026-12-24, by decision 5). Option C's PASS is the only part carried forward.
- **PASS (part P) holds in every rule.** Zero wrong PASSes over about 200 pictures still allows a true rate of up to about 1.5%.
- **On the real pictures PASS did no harm and gave nothing.** Tests 3 and 4 should PASS and stay CAN'T CONFIRM, because the text fills 44% and 48% of its box, over the 40% limit for a typed colour.
- **Decision 8 matters for PASS:** an outline half a letter high gives a PASS although the text fails against the picture without it.
- When this was written nothing was wired into the page or WASM. **Since 2026-12-25 the PASS is**, and part 2 is in `docs/DECISIONS.md` without the fail.

**Note, 2026-12-25: correction of a hand answer, made after the run.** Adam's hand answer for `photo-contrast-small.jpg` lines 1 and 2 was FAIL. He gave it before the run, from the impression that white on blue fails. The measured contrast is 6.88:1 against the plain blue (about `#3056a7`), and Adam agrees that the correct hand answer under the 4.5:1 rule is PASS. He has not yet taken an eyedropper reading. Option C gave CAN'T CONFIRM on both lines, so this is a missed PASS, not a wrong PASS. The result of rule 5 is unchanged, and nothing else in rule 5 changed. The earlier answers stay as they were recorded.

## 6. Decision text

Part 1 is approved and in `docs/DECISIONS.md`. So is part 2 since 2026-12-25, for a pass only and with the limits Adam set; the text below is the draft.

**Part 1, with option A:**

> ## Text that depends on its outline, shadow or glow (date)
>
> Adds to "Outlined text (2026-12-12)". Evidence and W3C quotes: `docs/OUTLINE-DESIGN.md`.
>
> - **Still never a pass or a fail.** Text the user marks as having an outline, shadow or glow stays "CAN'T CONFIRM".
> - **The page says when the text depends on the effect.** When the text colour has enough contrast close to the letters and not further
>   out, the message says that without the effect it would not have enough contrast, and asks the user to check it by eye.
> - **It does not say "fail".** WCAG technique G18 suggests a thin outline or a halo as a way to meet 1.4.3.

**Part 2, only after the experiment holds. It replaces the first point of part 1:**

> - **A pass is possible when the effect is not needed.** The text colour must be typed or confirmed by the user and have enough contrast at
>   every distance measured, from 3 px to a quarter of the letter height plus 3 px.
> - **A fail is possible when the effect does not help:** the colour fails at every one of those distances and nothing next to the letters adds contrast.
> - **Everything else stays "CAN'T CONFIRM"**, including text that only its effect makes readable.

## 7. Decisions (Adam, 2026-12-24)

| # | Question | Answer |
|---|---|---|
| 1 | What does the tool do with text that only its effect rescues? | Always CAN'T CONFIRM |
| 2 | Which wording for that case? | "without its outline, shadow or glow, this text would not have enough contrast with the picture. Check by eye that the effect goes all the way round every letter." No "Likely fail" |
| 3 | Approve decision text part 1 (option A)? | Yes |
| 4 | Register and run the experiment for option C? | Yes, after option A |
| 5 | May the tool give FAIL for ticked text, or only PASS? | Test PASS and FAIL separately. Ship PASS alone if FAIL misses its rule |
| 6 | Verdicts for estimated colours on ticked areas? | No verdict until the user types or confirms the colour |
| 7 | May the measurement read a little outside the box? | Yes, ticked areas only |
| 8 | Is an effect wider than a quarter of the letter height background, like a panel? | Yes, with a look at the wide group's results before confirming it for soft effects |
| 9 | Draw the new picture sets? | Yes: two of 384 pictures, plus 48 wide ones in each |
| 10 | Which photos? | Four stock photos with no text on them, kept outside the repo and never committed. Development set: "bright building" and "dark busy night city". Held-out set: "bright snow" and "dark smooth purple city" |
| 11 | Change areas that are not ticked? | No, not now |

## What was not done

When this design was written, no code, test or experiment had been run. The test 3 and test 4 pictures were only looked at, so the outline width is an estimate by eye. Test 4b was not
opened; its numbers are from Adam's notes and [REAL-THUMBNAIL-TEST.md](REAL-THUMBNAIL-TEST.md). How often option C would give a verdict on real thumbnails is not known.
