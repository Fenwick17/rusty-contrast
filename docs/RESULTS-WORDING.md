# Clearer wording of results and gradient fields

2026-12-22, branch `results-wording`. The checklist of every new or changed text, for the manual NVDA and Orca check. "Area 1" stands for the number of the area.

**Wording only.** No verdict, number, constant or match rule changed, and nothing in the core, WASM or CLI. So no evaluation was run. The JSON report keeps its fields (`worst_ratio`, `regions`) and its own messages.

## Results

| Text | When it appears | Before |
|---|---|---|
| "Worst single pixel" | The second of the three figures of a measured area | "Worst point" |
| "One pixel can be far worse than the rest. The verdict uses the failing share." | Under the three figures, always | New |
| "Fails nearly everywhere around the text." | In "Measurement details", in place of the whole failing regions table, when one region covers at least 80% of the area | The table, often with one row the size of the area |
| "... draw the box closer to the text, or use one colour. A box that covers other text or empty background can also cause this." | When a typed gradient does not match the text (`gradient_not_matched`) | Without the last sentence. The page adds it; the core message is the same |
| "The heatmap is decorative; the measurement details of each area give its information as text." | Under the heatmap settings | "... the failing regions table lists its information as text." There is not always a table now |

**The 80% rule.** The box of one region against the bounding box of the area in the image, also for a turned area. The limit is fixed. Two regions that cover the area together keep the table. The sentence also
takes the place of any smaller regions and of "N more failing regions not listed"; all listed regions stay in the full report.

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

## Question for Adam

The box of a region can cover the area while many pixels in it pass, because failing pixels up to about two cells (24 px) apart join into one region. On the 42 labelled corpus lines, with the true colours typed, 29 get the
sentence and all 29 are FAIL. On 26 of them 74% or more of the background fails, but on three it is 54.7% (`photo-contrast-1.jpg`), 36.8% (`photo-contrast-6.jpg`) and 35.3% (`photo-contrast-5.jpg`), where "nearly
everywhere" says too much. The rule does not look at the verdict either, so a PASS with a few scattered failing pixels could show the sentence. A possible fix is to ask for a high failing share too. The rule was built as given.
