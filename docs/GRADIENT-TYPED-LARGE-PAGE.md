# The page for typed gradients on large letters

2026-12-22, branch `gradient-typed-large-page`. Design: section 3 of `docs/GRADIENT-TYPED-LARGE-DESIGN.md` and "The page" of `docs/GRADIENT-TYPED-DESIGN.md`. This is the checklist of every new text and
announcement, for the manual NVDA and Orca check. "Area 1" stands for the number of the area.

**No numbers change.** Only the page changed; the core, WASM, CLI and evaluation tool did not. So no evaluation was run and no evaluation picture was opened.

## Visible text

| Text | When it appears |
|---|---|
| "Set gradient colours" (button) | Under "Text colour" of every open area, and in the group of a found gradient. Gone while the gradient fields show |
| "Gradient text colours" (name of the group) | After "Set gradient colours", in place of the text colour |
| "Gradient colours can be checked only on large text: letters at least 64 px tall in the image." | In the group, always |
| "Read from the image. Check them." | In the group, when the colours were filled in from a found gradient or two suggestions, until one is changed |
| "Direction", with "Top to bottom", "Left to right", "Bottom to top", "Right to left" | In the group, always |
| "Start colour (top)", "End colour (bottom)" | In the group, always. The place follows the direction: top, bottom, left or right |
| "Not set" (placeholder) | In an empty colour field |
| "Enter a hex colour, such as #ffcc00." | Under a colour that is not valid, after leaving the field or pressing "Use these colours". Goes as soon as the colour is valid |
| "Use these colours" (button) | In the group until it is pressed with two valid colours. After that, edits apply as they are made |
| "Not a gradient: use one colour" (button) | In the group, always. The found group already had a button of this name |
| "Set both gradient colours for Area 1 to check it." | In the result, while the group is open, nothing can be measured and a colour is missing or not valid |
| "Choose “Use these colours” to check Area 1." | In the result, when the area has no other colour and both colours are valid but not used yet |
| "Swap the two colours" (button) | In the result, when the gradient runs the other way (`gradient_reversed`) |
| "The letters show only part of this gradient, from #333333 to #969696. That part was measured." | In the result, when an end of the letters is more than 12 levels from the colour typed |

These come from the core and are new on the page. The badge is "CAN'T CONFIRM" for each:

| Text | When it appears |
|---|---|
| "This text is too small to check against a gradient: letters must be at least 64 px tall in the image. Make it larger, or use one colour." | `gradient_text_too_small`. No numbers are shown |
| "The gradient seems to run the other way. Swap the two colours, or change the direction." | `gradient_reversed`. No numbers are shown |
| "The text in this area does not match this gradient, so it was not measured. Check the two colours and the direction, draw the box closer to the text, or use one colour." | `gradient_not_matched`. No numbers are shown |
| "Some of the letters could not be told apart from the picture, so this can't be confirmed. Check the two gradient colours and the direction, or draw the box closer to the text." | `text_not_separated` |
| "The contrast is close to the limit, so this can't be confirmed. Check the two gradient colours and the direction, or look at it by eye." | `too_close_to_call` |
| "Part of the background may have the same colours as the gradient, and could hide some letters. This cannot be confirmed. Look at the image: if any letter is hard to read, the contrast fails there." | `letters_may_be_hidden` |

A typed gradient also uses texts the page already had: PASS, FAIL and its reason, the "weakest part" sentence, the steep message and the outline messages.

## Heard but not seen

| Name or description | Of |
|---|---|
| "Area 1 Gradient text colours", with the hint about 64 px as its description | The group |
| "Area 1 gradient direction" | The direction |
| "Area 1 start colour (top), hex" and "Area 1 end colour (bottom), hex", described by the existing help about hex colours, then "Read from the image. Check them." and the error when they show | The colour fields |
| "Area 1 start colour (top) picker" and "Area 1 end colour (bottom) picker", with ", not set" while there is no valid colour | The pickers |
| The visible text and "(Area 1)" | Each new button |

## Announcements

All are in the existing live region, at once, because the person did it.

| Announcement | When | Focus |
|---|---|---|
| None | "Set gradient colours" | Moves to the start colour, which should read the group and its hint |
| "Area 1 gradient set: #ffffff at the top to #ffcc00 at the bottom." ("on the left", "on the right" across) | "Use these colours" with two valid colours | Moves to the start colour, because the button goes |
| None | "Use these colours" with a wrong colour | Moves to the first wrong colour, which is described by its error |
| "Area 1 end colour (bottom): Enter a hex colour, such as #ffcc00." | Leaving a field with a wrong colour | Not moved |
| "Area 1 gradient colours swapped." | "Swap the two colours" | Moves to the start colour, because the button goes |
| "Area 1 now uses one text colour." | "Not a gradient: use one colour" | Moves to the text colour |
| "Area 1 end colour (bottom) set to #ffcc00" | A palette swatch while the group is open. It goes to the gradient colour used last, or the start colour | Not moved |
| "Area 1: replaced the gradient colours with estimated #ffbe00." | "Estimate text colour" with a high answer, over typed gradient colours | Not moved |
| "Area 1: gradient colours replaced, gradient text found, about #ffdd00 at the top to about #ff9e00 at the bottom." | The same, when the image shows a gradient | Not moved |

The result itself is announced by the summary under "Result", as for any check.

**To check by ear:** whether the hint is read on entering the group, and whether moving the focus cuts off "gradient set" or "swapped".

## Choices the design left open

- **Added wording:** "Choose “Use these colours” to check Area 1.", because "Set both gradient colours" would be wrong when both are filled in. Also the three announcements about a wrong colour, a swatch
  and an estimate that replaces the gradient.
- **A half-typed colour** keeps the last result until the field is left, as for one colour. An emptied field is UNVERIFIED at once.
- **One suggestion only** does not fill a field, because it does not say which end it is.
- **After "Not a gradient: use one colour"** a gradient the app still finds is described in the result, not shown as two colours, until "Estimate text colour" is pressed.
- **If the box moved** while the gradient was in use, an estimate from before is made again. A typed colour is kept.
