# Design: gradients the person types, and showing the ones that are found

2026-12-20, branch `gradient-typed-design`. **Design only.** No product code was changed and the app was not run on any image. It follows `docs/GRADIENT-BASELINE.md`.
The pictures of gradP1, gradP2, gradP3 and sweep F were not opened. Numbers marked **forecast** are reasoned from the baseline and can be wrong.

## Summary

| | What | Effect | Main risk |
|---|---|---|---|
| G1 | The person sets two colours and a direction | The 18 of 36 checks with no result can be checked; the doubled failing share of `2 s` should go | The span is put in the wrong place. The text must match it, or nothing is measured |
| G2 | A found gradient is shown as two colours, with the weakest part | No single colour beside a gradient | The colours read from the image can be wrong (5 of 18 in the baseline), so they say "about" |
| G3 | Why pale gradients give Low | Options only | Not diagnosed yet |

**This reverses a decision.** `docs/DECISIONS.md` "Gradient text" says the page does not let the user enter a gradient. Adam approved the
reversal on 2026-12-20. The first build branch records it there and in `CLAUDE.md`.

## G1: a typed gradient

### What is stored

`FlatArea` gets `gradient: Option<Gradient>`: `from`, `to` and `direction` (`top_to_bottom`, `left_to_right`, `bottom_to_top`, `right_to_left`). `from` is where the
direction starts. The reverses are turned into the first two with the colours swapped, so there is one code path. An area without a gradient takes exactly today's path.

**Position** is measured along the direction at pixel centres. With the gradient starting at `s` and `L` px long, the pixel in row `i` has `t = (i + 0.5 - s) / L`, limited to 0 to 1.
Each channel is `from + t * (to - from)`, rounded, halves up. This is a straight line in sRGB, as CSS and image editors draw it by default. On a turned area,
"top" is the top of the area's own box, as it was before it was turned.

### Where the gradient starts and ends (the span)

The box is looser than the text (by 3 to 32% on the model boxes of the baseline), so the box itself is the wrong span. There are two ways to propose one:

1. **The finder's text bounds.** If `in_image` finds the text with nothing rejected, the span is from the first to the last row (or column) of that text.
2. **A search with the typed colours.** This is needed because the finder finds nothing on N v, N s and 2 v. Every span that starts up to half a box before the box and ends up to half a box
   after it, and is at least half a box long, gets a score. Each pixel of the box adds `13 - d` when `d`, its largest channel difference from the colour expected there, is at most 12
   (`text_tolerance`), and otherwise nothing.

**Which one wins:** the finder's bounds, unless the best span of the search scores more than 10% higher. 10% is about one level per pixel. The search has to be able to win, because:

- The finder's text can include bits of the photo. That is probably what happens on `2 s`.
- A box can cut the text, or hold one word of a line.
- CSS `background-clip: text` runs the gradient over the whole line box, which is taller than the letters. The letters then show only the middle of it. A span longer than the letters is
  therefore allowed and is correct: the colours are checked against the pixels either way.

**Cost.** At most 200 positions and 200 pixels at each are looked at, evenly spaced, against 256 steps of the gradient. Starts and ends go in 64 steps each, then in single pixels round the
best. Forecast: about 11 million small steps, whatever the size of the image.

### Does the text have this gradient?

All three must hold. Otherwise nothing is measured.

| Check | Why |
|---|---|
| The typed direction scores at least **twice** the best span of the opposite direction | Plain sky or text of one colour scores the same both ways; a real gradient does not. Twice is the margin Method C uses |
| Every eighth of the length of the matched text has at least `MIN_SHAPE_PIXELS` matched pixels | A gradient of three colours typed as two matches at its ends and not in the middle |
| At least **half** of the matched pixels are in shapes that look like letters (today's checks) | A sky with the same gradient matches too, as one thick shape |

If the opposite direction scores at least twice the typed one, the reason is `gradient_reversed` and the page offers to swap the colours. This is a real mistake: `truth.md` has three of the six
pictures upside down.

The factor of two has room. For white to `#cfd8dc`, the weakest pair in the baseline, the hand estimate is about 4 to 1 (forecast, letters only). A pale background that matches both ways
brings it down. N s is the likeliest to miss it.

### What is text, and what each background pixel is compared with

1. **Text** is every pixel within 12 of the colour expected at its position. The letter checks of the finder then run as they are, with one change: the check for a colour edge inside a stroke looks
   at the difference from the expected colour, so the gradient itself is not an edge but a patch behind a letter still is.
2. **A shape that fails the letter checks** is left out of the measurement. It is neither text nor background, and the area can then never pass.
3. **Edges:** pixels up to `edge_radius` (2 px) from text are not measured, as today.
4. **Background** is everything else in the area. Each pixel is compared with the typed gradient's colour **at the nearest text pixel**, not at its own row. Above and below the letters there
   is no text at its own row, and the truth script works the same way.

**Nearest is by straight distance here.** Today's `Grid::nearest` counts a diagonal step as one and prefers the pixel above, so it can be up to 5 rows off at 5 px. That does not matter
when a patch of text is averaged, but here it would shift the colour. A new exact distance function is used for typed gradients only.

### Results

| Situation | Result | Reason |
|---|---|---|
| Matches, nothing rejected, at most 5% below the limit | PASS | |
| Matches, more than 5% below | FAIL | (today's `thin_text_fail` note still applies) |
| Matches, some shapes rejected, more than 5% of the rest below | FAIL | |
| Matches, some shapes rejected, at most 5% below | CAN'T CONFIRM | `text_not_separated` |
| Would pass, but something of the matched colours is far thicker than the strokes | CAN'T CONFIRM | `letters_may_be_hidden` |
| The colour changes by more than 12 levels over 2 px | CAN'T CONFIRM | `steep_gradient` |
| Ticked as outlined, shadow or glow | CAN'T CONFIRM | `outlined_fill_passes` or `outlined_fill_fails` |
| The two directions are the wrong way round | CAN'T CONFIRM, no numbers | `gradient_reversed` (new) |
| Any check in the table above fails | CAN'T CONFIRM, no numbers | `gradient_not_matched` (new) |

- **Steep** is judged on its own here. Today's rule (12 levels over 4 px) exists because the gradient is not known. Here the only doubt is the span: if it is 2 px out, the colour must stay within
  the tolerance. Black to white needs letters at least 43 px long in the direction of the change.
- **The 40% text share limit does not apply.** In a tight box heavy letters go over it (N s is about 43%), and matching a colour at every position is stronger evidence than one colour.
- **No numbers when it does not match.** They would come from a span that is known to be wrong.
- `too_close_to_call` does not apply, as for any typed colour today.

### Report, areas file and command line

All additive; every `schema_version` stays 1.

- **Report:** `gradient: { from, to, direction, seen_from, seen_to }`. The last two are the colours at the first and last row of the letters, left out when not measured. `colour` is
  `from`, because the field is required. `text_colours` is left out: it means "read from the image". `gradient_parts` is described in G2.
- **Request (WASM):** an area has `colour` or `gradient`. Both, or neither, is an error. `estimated` with `gradient` is an error.
- **Areas file:** `"colour": null, "gradient": { "from", "to", "direction" }`. An older page then loads the area as "colour not set", never as one wrong colour. A colour and a gradient
  together are rejected with a message.
- **CLI:** the colour part of `--area` also takes `#ffffff:#ffcc00:down` (or `up`, `right`, `left`).
- The messages that name the text colour (`outlined_*`, `letters_may_be_hidden`) say "the gradient" instead.

| New reason | Message |
|---|---|
| `gradient_not_matched` | "The text in this area does not match this gradient, so it was not measured. Check the two colours and the direction, draw the box closer to the text, or use one colour." |
| `gradient_reversed` | "The gradient seems to run the other way. Swap the two colours, or change the direction." |

### The page

**The way in.** A button "Set gradient colours" under the "Text colour" field of every area, whatever its state. It replaces the one colour field with:

```
Gradient text colours                  (group)
Direction            [Top to bottom v]
Start colour (top)   [#ffffff] [picker]
End colour (bottom)  [#ffcc00] [picker]
[Use these colours]
[Not a gradient: use one colour]
```

- **Filled in from** the found gradient (G2), or the two Low suggestions, or left empty. With filled-in colours the text "Read from the image. Check them." is shown.
- **Nothing changes until "Use these colours"** is pressed, so opening the fields never turns an estimate into a typed colour. The button then goes, and later edits apply as you type, like the one
  colour field.
- **Direction** is a native select: "Top to bottom", "Left to right", "Bottom to top", "Right to left". The place in the labels follows it: "Start colour (left)".
- **"Not a gradient: use one colour"** brings back the one colour field with the colour and marker it had before, or empty. It changes only what is typed, and the app still follows
  a gradient it sees. The result then says: "You chose one colour, but the picture shows a gradient, so each part is compared with its own colour."
- **A wrong hex** gets `aria-invalid` and the text "Enter a hex colour, such as #ffcc00." Until both are valid the area is UNVERIFIED: "Set both gradient colours for Area 1 to check it."
- **`gradient_reversed`** shows a button "Swap the two colours".
- **When the letters show only part of it** (`seen_from` or `seen_to` more than 12 from what was typed): "The letters show only part of this gradient, from #… to #…. That part was measured."
- **Other controls.** Moving the box never replaces typed colours. "Estimate text colour" replaces them only with a High answer and says so, as today. A palette swatch goes to the gradient field used last,
  or the start colour.

**Screen readers and keyboard**

- The group is a `fieldset` whose legend has the area number, visually hidden. Names: "Area 1 start colour (top), hex", "Area 1 start colour (top) picker", "Area 1 gradient direction".
- "Set gradient colours" moves focus to the start colour. "Not a gradient" and "Swap the two colours" move it to the text colour and the start colour before their button goes.
- Announced at once, because the person did it: "Area 1 gradient set: #ffffff at the top to #ffcc00 at the bottom.", "Area 1 now uses one text colour.", "Area 1 gradient colours swapped."
  Opening the fields is not announced: the moved focus reads the group.

**320 px.** One column: each label on its own line, with the hex field and the 44 px picker under it. Buttons wrap and take the full width. No sideways scrolling, checked with DejaVu Sans, which is wider.

### Tests first, by hand

On white unless it says otherwise. **Bars:** ten bars 4 px wide and 100 px high with 8 px between them, black at the top to `#c8c8c8` (200), so row `i` is grey `2i + 1`. On white, grey 117 is 4.61:1 and 119 is
4.48:1, so rows 59 to 99 fail at 4.5:1. Grey 149 and up fails at 3:1, which is rows 74 to 99. The text is 112 x 100 px.

| Case | Worked out | Expected |
|---|---|---|
| Tight box, black to 200, down | 4 of every 8 px between bars are measured, so each row counts the same: 9 x 4 x 100 = 3,600 px. 41 of 100 rows fail, 26 at 3:1 | FAIL, 41.00% and 26.00%; worst 1.69, typical 5.92 |
| Box 20 px looser all round (152 x 140) | 21,280 px less ten blocks of 8 x 104 = 12,960 measured. Rows 59 to 101: 43 x 72. Rows 102 to 119: 18 x 152. Together 5,832 | FAIL, **45.00%**. A span taken from the box would give another number |
| Same, typed 200 to black, up | The same gradient | The same numbers |
| Typed 200 to black, down | Over the letters, typed scores 1,680 and the opposite 52,000 (4,000 px x 13) | `gradient_reversed`, no numbers |
| Black to 100 | Row `i` is grey `i + 1`; the lightest, 100, is 5.92:1 | PASS, 0%, worst 5.92 |
| Gradient longer than the letters: rows -50 to 149 | Row `i` is grey `51 + i`. The letters' own span would score 6,760, the right one 52,000. Rows 68 to 99 fail | FAIL, 32.00%; seen `#333333` to `#969696` |
| Bars of one colour, 100, typed black to 200 | The best spans score 6,920 and 6,760, so about the same both ways | `gradient_not_matched` |
| Bars black, then 200 half way, then black again; typed black to 200 | The same both ways, and the lower half never matches | `gradient_not_matched`, never a verdict |
| Black to white over 40 px, and over 43 px, on `#ff0000` so that both ends show | 255 / 40 x 2 = 12.75; 255 / 43 x 2 = 11.86 | `steep_gradient` at 40 only |
| Black to 100 with a 60 x 60 block of the matching colours beside the bars | Thicker than 0.22 of the height, so it is rejected; the bars alone pass | CAN'T CONFIRM, never PASS |
| A background pixel level with row 30, 5 px from a bar | Nearest text is row 30, grey 61 | Compared with 61, not with row 25 |
| The picture and its tight box turned by 90 degrees, typed as before | The same pixels in the upright copy | The same verdict |
| No gradient | | Every existing test is unchanged |

**Page tests** (Playwright, axe in each state): the way in from no colour, a typed colour, Low and a found gradient; names, labels and places for the four directions; nothing is sent before
"Use these colours"; invalid hex; focus and announcements of each button; moving the box keeps the colours; save and load; loading a file with both a colour and a gradient; 320 px
with wide fonts. **Unit tests:** `requestArea`, the areas file, and a file from before this change.

## G2: showing a gradient that was found

### The colours

When the colour is an estimate and the report says the text changes from end to end, the one colour field and picker are not shown. In their place:

```
Text colour
Gradient found in the image
[chip] about #ff3f2d on the left
[chip] about #ffc701 on the right
Estimated from the image. Check them.
[Set gradient colours]  [Not a gradient: use one colour]
```

- Today's sentence "The text colour changes from about…" is removed from the result for these areas, so the colours are there once. It stays for a typed single colour and for `mixed` text.
- The single colour stays inside the area, because the check needs it, and in the saved file. It is not shown or announced.
- **The estimate must say it is a gradient.** Today the announcement comes before the check and names one colour. `estimate_area_colour` already has the two colours and drops them. It gets an additive
  `text_colours` field. The announcement becomes: "Area 1: gradient text found, about #ff3f2d on the left to about #ffc701 on the right." It is delayed and grouped, as today.
- The chips are hidden from screen readers; the hex and the place are text. The group is named "Area 1 text colours, estimated from the image".

### The range and the weakest part

Every background pixel belongs to the third of the text (along the change) that its nearest text pixel is in. The report gets `gradient_parts`, for found and typed gradients: for each third its
`part` (`start`, `middle`, `end`, where start is the top or left), `median_ratio`, `failing_pct` and `background_pixel_count`. A third with no background is left out. `mixed` text has none.

**Weakest** is the third with the largest failing share, then the lowest typical ratio, then the first. **The range** is the lowest and the highest typical ratio of the thirds.
The lowest and highest single pixel would say nothing: the worst point is 1.00 on 10 of the 12 baseline rows.

- Some part fails: "Typical contrast runs from 2.40:1 to 15.90:1 along the text. The weakest part is the bottom: 100.00% of the background next to it is below 4.5:1."
- No pixel fails: "Typical contrast runs from 7.57:1 to 18.80:1 along the text. The weakest part is the bottom."

These two are examples of the wording. The sentence is ordinary text under the numbers, not a live region. The ratios are cut down to two decimals with `formatRatio`. The places are
top, middle and bottom, or left, middle and right. The row keeps its "typical" ratio, badge and FAIL reason, and CAN'T CONFIRM keeps its own words above the sentence. No verdict changes.

**Tests by hand** (the tight bars above): the thirds have 34, 33 and 33 rows. Failing rows are 0, 8 and 33, so 0%, 24.24% and 100%. Typical is 15.91, 5.83 (row 50, grey 101) and 2.41 (row 83,
grey 167), which the page shows as 15.90, 5.82 and 2.40. The weakest is the bottom, because its failing share is the largest. Also: equal shares decided by the typical ratio; both equal, so the first; a
third without background; `mixed` without parts; left to right. Page: exact words for both sentences, no single hex anywhere in the area or its announcements, axe, 320 px.

**Not solved.** On `2 s` the grey-blue end was 39 to 71 levels off in 5 of 6 checks, so the page will show a wrong hex there, with "about" and "Check them". G2 does not make it better.

## G3: why pale gradients give Low (options, nothing to build)

**What the baseline shows**

- It is not the contrast ratio. N h is found every time at a true ratio of 1.32:1. N v (1.95:1) and 2 v (5.54:1) never are.
- **Likely cause 1, the finder.** A pixel must be more than 48 levels from its surroundings in one channel. Red to yellow differs from almost any photo in a channel. White on haze does not, so only
  the yellow part of N v may stand out, and letters that are cut off half way do not look like letters. White to `#cfd8dc` has the same trouble along its whole length on N.
- **Certain cause 2, the fallback.** When the finder gives up, Method C looks for one colour, and High needs twice the score of the runner-up. A gradient is many colours of about the
  same score, so it can hardly ever be High. Low is the honest answer there.
- **Not known:** why 2 v fails where 2 s, on the same photo, does not. Cause 1 alone does not explain it.

| | Option | Forecast, of the 18 Low checks | Risk |
|---|---|---|---|
| D0 | Find out which check stops each one (read-only) | None fixed, but the other rows become more than guesses | None |
| D1 | Leave detection alone. Low text offers "Set gradient colours", with the two suggestions filled in (part of G1) | All 18 can be checked, by typing. Both suggestions are text colours in 16 and one is background in 2. They are 12 to 79 levels short of the true ends, so they need correcting | None for verdicts: nothing is automatic |
| D2 | Run the G1 search from the two Low colours, stretched to the ends that fit best, and offer the result as a suggestion | At most 16, probably 8 to 12 | A sky is often a pale gradient from top to bottom. It must stay a suggestion and never be High |
| D3 | Lower the limit of 48, for gradients only | Perhaps the 12 of photo N. Not 2 v, if cause 1 is not its cause | High. Letting in text that does not stand out was tried for skies (choice F2) and lost 134 of 692 right fails |
| D4 | Let Method C join neighbouring colours into one gradient | Up to 18 | High. It removes the rule that stops wrong High answers |

**Recommendation:** D1 now, as part of G1. Then D0 as its own small task. Decide on D2 after that. Not D3 or D4.

## Registered rules

These are copied to `docs/DETECTOR-EVAL.md` when they are approved, before the first run. Words as in "Fixes for thin text": *wrong High*, *wrong PASS*, *wrong FAIL*, *new*.
`main` has no typed gradient, so there **any** wrong PASS is a new one.

**Design data:** gradN and grad2, all pictures, with copies at quality 90 and 75 and both boxes: 36 checks at two limits, so 72 verdicts. The typed colours are the stated ends **as drawn**
(`turned` in `truth.json`). **Held out and blind:** gradP1, gradP2 and gradP3, the same way: 5 pictures, so 60
verdicts. Sweep F is not used at all.

1. **No new wrong High and no new wrong PASS on any set**, estimated or typed, held-out included.
2. **Existing sets unchanged.** The corpus, the drawn sets, the sweeps opened so far (A to E, Db), the box sizes, and the estimated route on gradN and grad2: no cell and no number changes at full
   precision. Only the new fields (`gradient_parts`, and `text_colours` of the estimate) are left out of the comparison.
3. **Typed gradients match the truth on gradN and grad2.** All of:

   | | Allowed |
   |---|---|
   | Verdict | The true one in all 72. CAN'T CONFIRM is a miss |
   | Failing share | Within 2.0 points |
   | Typical ratio | Within 5% of the truth, or 0.05 if that is more |
   | Worst ratio | Within 0.05 |

   Already known: a straight line between the typed ends is up to 0.84 points from the drawn truth (2 h), before the app does anything.
4. **The wrong way round.** N s, 2 v and 2 s typed as `truth.md` states them (36 verdicts): never PASS or FAIL.
5. **A right PASS survives.** Every true verdict on gradN and grad2 is FAIL, so they cannot show this. The typed route therefore also runs on the existing gradients of two colours, down and
   across, in `gradient-dev` (fills `subtle`, `vertical`, `sideways`, `vanish`) and `steep-dev` (`steep`, `sink`), with the colours they were drawn with: no wrong PASS on either; on
   `gradient-dev`, PASS on at least 90% of the readable neat boxes and at most 2% wrong FAIL on all readable boxes. `steep-dev` is otherwise only reported.
6. **Held-out, once, only if 1 to 5 hold.** The truth of the five pictures is written down and committed first. Rules 1 and 3 apply, with all 60 verdicts. The estimated route is reported and has no rule.

**The held-out pictures** (Adam, 2026-12-20, before any code or run). All are "Victory" in Anton, 220 px, no effects, gradient from top to bottom over the bounds of the letters, quality 100.

| Picture | Ends, top and bottom | Where the word is |
|---|---|---|
| P1 v | `#ffffff`, `#ffcc00` | Left edge over a pale gap in the clouds, the rest over dark forest |
| P1 s | `#ffffff`, `#cfd8dc` | The same |
| P2 v | `#ffffff`, `#ffcc00` | Over light grey cloud |
| P2 s | `#ffffff`, `#cfd8dc` | The same |
| P3 v | `#ffffff`, `#ffcc00` | The photo of P1, but all over dark forest |

- **P3 v was added because it may be a true PASS**, which no other picture here is sure to have. The truth step decides.
- The direction is checked against the pixels in the truth step, as for gradN and grad2, and the colours are typed as drawn. A picture that differs from the table is reported.
- If a clean photo does not line up with the one under the text (over 1.0 level off on average outside the word), that is reported and worked around as for grad2: the letters are the pixels that
  differ between pictures of the same photo. For P1 and P2 that is v against s. For P3 v it is P3 v against P1 v, which shows both words. If the two words overlap, P3 is left out and reported.
- **What this set does not cover:** left to right, any font but Anton, small text, and a pale gradient (s) that passes. P1 and P3 share a photo, so they are not fully independent.

**Constants, fixed now:** tolerance 12 (the setting), 10% (finder or search), 2 times (direction), one half (letters), eighths, half a box beyond the box, 2 px (steep), thirds.

**Stop.** Nothing is tuned after a result. At most two rounds, the second registered before it runs. If rule 6 fails, G1 is rejected and there is no further held-out run. G2 has only rule 2 and its own
tests, so it can ship without G1 (then without "Set gradient colours").

**Running it.** Heavy jobs run with `nice -n 19`, with no core or time limit (Adam, 2026-12-20).

**Likeliest to fail:** rule 3 on N s. Its haze is close to the text colours, so letters can run into it and be rejected, which can give CAN'T CONFIRM where the truth is FAIL.

## Order of work

1. G1 core, WASM, CLI and the evaluation, tests first. Then the rules above. No page yet.
2. G1 page, only if every rule held.
3. G2, core and page.

Each is its own branch and pull request, with the mutation run on GitHub, which starts by itself.

## Adam's decisions, 2026-12-20

Made before any code or run.

1. **Approved:** the registered rules and constants, and reversing the "no gradient picker" decision in `docs/DECISIONS.md`.
2. **Held-out pictures:** gradP1, gradP2 and gradP3, in Adam's local folder of high-quality images, with their clean photos, areas files and blocks in `truth.md`. They stay out of the repository and blind
   until rule 6.
3. **Clean photos:** `gradP1.jpg` and `gradP2.jpg` come from the same document as the text pictures, with only the text hidden. `gradP3.jpg` is an exact copy of `gradP1.jpg`, with the word moved onto dark
   forest in the text picture. If one differs from the photo under its text, it is reported and worked around as for grad2.
4. **Design data:** typed gradients may also be tested on `gradient-dev` and `steep-dev`.
5. **"Not a gradient: use one colour"** only changes what is typed, and the app still follows a gradient it sees. The wording must say what is happening, as in "The page" above.
6. **Heavy jobs** run with `nice -n 19` with no core or time limit. This replaces the two-minute limit.
7. **Mutation runs** happen automatically on each pull request.
