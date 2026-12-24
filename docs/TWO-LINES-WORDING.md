# Wording for a box that holds two lines

2026-12-24, branch `two-lines-wording`. The checklist of the new text, for the manual NVDA and Orca check. "Area 1" stands for the number of the area.

**Wording only.** No verdict, number or constant changed, and nothing in the core, WASM or CLI. So no evaluation was run. The core already gave the reason (`other_text_in_area`), but the page showed "CAN'T CONFIRM" without it.

There is one new text:

> The box may hold part of another line of text. Draw one area for each line.

## Seen

| Where | When |
|---|---|
| In the open result of the area, above the three figures, like the other "CAN'T CONFIRM" reasons | The result is "CAN'T CONFIRM" because the box seems to hold two lines in different colours |
| In "Measurement details", at the top, where the reason for a FAIL is | The same |

## Heard but not seen

| Text | Of |
|---|---|
| The same sentence, as the description | The button of the row of Area 1, open or closed |

The closed row does not show the sentence, as with the other "CAN'T CONFIRM" reasons. There is no new announcement and no new control. The sentence goes when the box holds one line.

"Full report (JSON)" keeps the core's own message: "This box seems to hold two lines in different colours. Draw one area for each line."

**To check by ear:** the sentence is read after the name of the row's button, and again when reading through the open result. Check that this is not too much.
