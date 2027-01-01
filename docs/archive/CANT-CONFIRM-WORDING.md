# Wording for two causes of CAN'T CONFIRM

2026-12-24, branch `explain-cant-confirm-reasons`. The checklist of the changed texts, for the manual NVDA and Orca check. Why: `docs/archive/IMAGE2-TOO-CLOSE-DIAGNOSIS.md`.

**Wording only.** No verdict, number or constant changed, and nothing in the core, WASM or CLI. So no evaluation was run.

## An estimated colour that is too close to call

Reason code `too_close_to_call`. The message starts with what was measured:

| Measured | Start of the message |
|---|---|
| No background pixel fails | "None of the background next to the text is below 4.5:1, but more than 5% of it is only just above." |
| Some of it fails | "4.20% of the background next to the text is below 4.5:1 (at most 5% may be)." |

Then, always:

> The text colour is estimated from the image, so this is too close to call. Increase the contrast a little, or check the text by eye.

- The numbers are the report's own: the failing share, the threshold and the limit. "Only just above" means under 1.1 times the threshold (4.95:1 for 4.5:1).
- With some failing, the share can be under the limit (3% to 5%, or less with much of the rest only just above) or over it (5% to 15%, only for very thin text).
- **Before:** "... Increase the contrast a little, or set the text colour yourself to get a result." Setting the colour does not always give a result, because the 40% limit below can stop it. The page no longer says so.
- **Where:** in the open result of the area, above the three figures, as before. The closed row does not show it.
- **Not changed:** a typed gradient with this reason keeps its own message, which asks to check the two colours and the direction.

## A typed colour that covers too much of the box

> This colour covers 47.48% of the box (at most 40% may be covered), so it may be the background, not the text. Draw the box larger, by about a quarter of the letter height on each side, or check the colour.

- **Changed on 2026-12-25:** it now says how much larger. Before: "Draw the box larger so it holds more of the background, or check the colour." The amount is from
  `docs/archive/TEXT-SHARE-LIMIT-DIAGNOSIS.md`: boxes grown by a quarter of the letter height gave the two real lines a PASS.
- **Before that:** "This colour covers more than 40% of the box, so it may be the background, not the text. Draw the box a little larger, or check the colour."
- **Where:** under the row of the area, open or closed, as before. A screen reader reads it as the description of the row's button.
- A larger box is safe advice: it lowers the share of a real text colour and raises that of a background colour (`docs/CONFIRM-LIMIT-NOTE.md`, "Checking the advice").

There is no new control and no new announcement. "Full report (JSON)" and the CLI keep the core's own messages, so the old sentence about setting the colour is still in the report.

## To check by ear

- [ ] The too close message is read when moving through the open result, and the numbers and "4.5:1" are clear.
- [ ] The box message is read after the name of the row's button, and is not too long as a description.
- [ ] Neither message is announced on its own when the result changes.
