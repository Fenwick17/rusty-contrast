# Clearer wording of results and gradient fields

2026-12-22, branch `results-wording`. The checklist of every new or changed text, for the manual NVDA and Orca check. "Area 1" stands for the number of the area.

**Wording only.** No verdict, number, constant or match rule changed, and nothing in the core, WASM or CLI. So no evaluation was run. The JSON report keeps its fields (`worst_ratio`, `regions`) and its own messages.

## Results

| Text | When it appears | Before |
|---|---|---|
| "Worst single pixel" | The second of the three figures of a measured area | "Worst point" |
| "One pixel can be far worse than the rest. The verdict uses the failing share." | Under the three figures, always | New |
| "Fails nearly everywhere around the text." | In "Measurement details", in place of the whole failing regions table, when all three parts of the rule below hold | The table, often with one row the size of the area |
| "... draw the box closer to the text, or use one colour. A box that covers other text or empty background can also cause this." | When a typed gradient does not match the text (`gradient_not_matched`) | Without the last sentence. The page adds it; the core message is the same |
| "The heatmap is decorative; the measurement details of each area give its information as text." | Under the heatmap settings | "... the failing regions table lists its information as text." There is not always a table now |

**The rule for the sentence.** All of these must hold; otherwise the table stays:

1. The status of the area is FAIL.
2. The box of one region covers at least 80% of the bounding box of the area in the image, also for a turned area. Two regions that cover the area together do not count.
3. The failing share of the area is at least 80%, as measured and not as rounded on the page.

Both limits are fixed and must not be changed after a run. The sentence also takes the place of any smaller regions and of "N more failing regions not listed"; all listed regions stay in the full report.

## Gradient fields

| Text | When it appears | Before |
|---|---|---|
| "Start colour (top of the letters)", "End colour (bottom of the letters)" | In the group, always. The place follows the direction: top, bottom, left or right | "Start colour (top)", "End colour (bottom)" |
| "Use the colours you can see at the edges of the letters in the image, not the colours from your design file." | Under Direction, always | New |

## Heard but not seen

| Name, description or announcement | Of |
|---|---|
| "Area 1 start colour (top of the letters), hex" and "... picker", and the same for the end colour | The colour fields and pickers |
| The "Use the colours you can see..." line, as the description | The Direction field |
| "Area 1 end colour (bottom of the letters): Enter a hex colour, such as #ffcc00." | Announced after leaving a field with a wrong colour |
| "Area 1 end colour (bottom of the letters) set to #ffcc00" | Announced after a palette swatch |

With the sentence there is no table and no "Failing regions in Area 1" region to reach. If the focus is on the table when the sentence takes its place, it moves to "Measurement details".

**To check by ear:** whether the longer field names are still easy to follow, and whether the note under the three figures is read after them.

## Decision (Adam, 2026-12-22)

The first version asked only for part 2. The box of a region can cover the area while many pixels in it pass, because failing pixels that are near each other join into one region. On three corpus lines the sentence showed with
only 35.3% (`photo-contrast-5.jpg`), 36.8% (`photo-contrast-6.jpg`) and 54.7% (`photo-contrast-1.jpg`) of the background failing, and a PASS could have shown it too. Adam added parts 1 and 3, so these three lines keep the
table. The tests check their shares with hand-built values; the corpus was not run again.

## Text that does not need its outline, shadow or glow (2026-12-25)

| Text | When it appears | Before |
|---|---|---|
| "PASS: the text colour has enough contrast with the picture at every distance checked from the letters, so the result does not depend on the outline, shadow or glow. Check by eye that the text is easy to read." | In the open result, above the three figures, when text marked as having an effect gets a PASS (`effect_not_needed`) | "CAN'T CONFIRM" with the message for marked text below |

This one is not wording only: the verdict is new ("A pass for text that does not need its effect" in `docs/DECISIONS.md`). It is plain text and is not announced. The status on the row is icon and word, as for any PASS.

Two more texts for marked areas, wording only:

| Text | When it appears | Before |
|---|---|---|
| "This colour covers 58.82% of the box (at most 40% may be covered), ... Draw the box larger, by about a quarter of the letter height on each side, or check the colour." | Under the row, when only the 40% limit stops a marked area in a typed colour. It describes the row's button, as for an area that is not marked | Only the message below, which stays in the open result |
| "Confirm the estimated colour if it matches the letters. It is then checked as if you typed it." and the button "Confirm this colour" | In the open result, after the message, when a marked area has an estimated colour. The hint describes the button | No button; the user had to type the colour again |

The message for marked text that is not confirmed (`outlined_fill_passes`, `outlined_fill_fails`), in the open result above the figures:

> On its own, the text colour #ffffff has enough contrast with what is around it. This page cannot see the outline, shadow or glow itself. It gives a PASS only when a colour you typed or confirmed has enough contrast with the picture at every distance checked from the letters, so the effect is not needed. Otherwise the result is CAN'T CONFIRM.

- The first sentence is as before. It says "does not have" when the colour fails, and "the gradient" for a gradient.
- **Before**, the rest said that the effect changes how the text looks, or may make it easier to read, and that the tool can never confirm such text. That is no longer true.
- Text that depends on its effect keeps its own message. "Full report (JSON)" and the CLI keep the core's older words.
