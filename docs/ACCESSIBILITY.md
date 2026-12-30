# Accessibility

Target: **WCAG 2.2 AA** for the browser UI, in light and dark themes and in
forced-colors mode. This page **targets WCAG 2.2 AA, manual audit pending**. It
is not a conformance claim: automated checks cover part of the target, and the
manual audit below has not been completed yet.

The sources of truth are `docs/DECISIONS.md` and `ROADMAP.md`. If this file and
those disagree, `docs/DECISIONS.md` wins.

## What is automated

`@axe-core/playwright` runs with the WCAG tags `wcag2a`, `wcag2aa`, `wcag21a`,
`wcag21aa` and `wcag22aa`. No rule is disabled. Zero violations are required in:

- the empty state, the loaded state with two areas and results, a focused area
  box, and the error state;
- the palette states: swatches disabled with the "Select an area to use a
  colour" hint, swatches enabled, and the photographic note;
- the suggestion states: before searching (the section is hidden), classical
  suggestions with the note pointing to the explicit model button, suggestions
  shown with both High and Low confidence, no suggestions, and the photographic
  warning;
- the areas file controls (Save areas and Open areas file, in the More menu) and the
  load confirmation dialog;
- the text detection model controls: idle, the download dialog open, downloading
  with the progress element, ready, and the hash-mismatch error state;
- the find-text model flow: the inline photo prompt with its download button,
  the explicit model prompt, the running state with Cancel detection, model
  suggestions with the permanent note, no text found, missing model files, and
  an unsupported browser;
- the dark theme;
- forced-colors emulation;
- a 320 CSS px viewport and a 200% zoom emulation;
- rotated areas (`web/tests/rotation.spec.js`): angle 0, a rotated area, its box
  focused, the rotate handle hovered and focused, an invalid angle, the overlap
  message after a turn, and 320 px.

The Playwright suite in `web/tests/` also covers:

- a keyboard-only run of the whole flow (focus the file input, add an area with
  the Add area button, edit the number inputs, wait for the debounced result and
  read it) with no mouse events (`accessible-interaction.spec.js`);
- the focusable area boxes (`area-box-keyboard.spec.js`): Tab from the areas
  list reaches the selected box and shows a focus indicator; plain and Ctrl
  arrows move by the step size (1, 10 or 50) and clamp to the image; Shift and
  Shift+Alt arrows resize to hand-computed rectangles; arrow keys inside a
  number input do not move or resize; a burst of moves announces once after the
  debounce with the standard "Area X changed. Width W, height H, position x X0,
  y Y0." message; the live region exists before any area and is polite, atomic
  and visually hidden; and Delete, Backspace and the list Delete button remove
  the area and focus the Add area button;
- the two Add area buttons (`add-area.spec.js`): the same name and description, the new box
  selected, in view, focused and announced, two clicks without an overlap, no free space,
  the keyboard alone, a search that ends while a box is in use, and axe before a search,
  after one and with no free space;
- 24x24 CSS px minimum target size for every button, input, select, disclosure
  summary and resize handle via `getBoundingClientRect`
  (`accessible-interaction.spec.js`);
- a visible focus indicator (computed outline or box-shadow) on every rendered
  interactive element (`accessible-interaction.spec.js`);
- no horizontal page overflow at 320 CSS px (`accessible-interaction.spec.js`
  and `accessibility.spec.js`);
- no mid-word breaks in the failing-regions table at the default width and at
  320 CSS px (`accessible-interaction.spec.js`): every header and cell word is
  measured with a Range, must stay on one line and must fit its cell, the first
  header's accessible name is "Region", and the table's scroll wrapper is
  keyboard focusable, named and shows a focus ring;
- unit tests for the actionable error mapping (`web/tests/unit/errors.test.js`);
- the dominant-colour swatches (`palette.spec.js`): the parity fixture lists
  navy, pale and white with hand-computed shares; the swatches are disabled
  until an area is selected and the hint is visible; clicking a swatch sets the
  selected area's colour, re-runs the analysis and announces the change; the
  real image's top colours are within 12 per channel of navy, pale and white;
  and a gradient is not a flat graphic and shows the photographic note;
- a dogfood test that screenshots the results panel and measures key
  text/background pairs with our own CLI in flat mode, requiring 4.5:1 or better
  (`web/tests/dogfood.spec.js`). The current figures are recorded by that test
  and printed as contrast-pair annotations;
- the flat graphics search (`web/tests/find-text-classical.spec.js`): it adds
  areas with the expected colour, position and size; a low-confidence colour is
  offered, not measured; a photo shows the photographic warning and adds
  nothing; the blind spot says no text was found, not a pass; and a
  keyboard-only run ends with focus on the Result heading;
- the areas JSON file (`web/tests/areas-file.spec.js`): Save downloads
  `<image name>.areas.json` and announces "Saved N areas"; a reloaded page loads
  the same image and file, the confirmation dialog is accepted, and the areas,
  colours and report are identical; a wrong image size, a box outside the image,
  malformed JSON and an unknown `schema_version` are rejected in the
  `role="alert"` element with nothing changed; cancelling the dialog changes
  nothing; and the dialog is a native `<dialog>` with its heading focused, not
  `window.confirm`;
- the local text detection model (`web/tests/detector.spec.js`): no model file
  is requested before the dialog is confirmed; the download shows progress,
  stores the files and survives a reload with no model request; cancelling
  stores nothing and returns focus to the download button; a tampered file is
  rejected and nothing is stored; removing clears the cache; and `detectText`
  finds a box for each labelled line on `photo-contrast-2.jpg` with IoU at least
  0.5, with every request to the local origin;
- the find-text model flow (`web/tests/find-text-model.spec.js` and
  `web/tests/find-text-model-accessibility.spec.js`): Find text asks before
  downloading and makes no model request until the dialog is confirmed;
  confirming downloads and searches once; declining returns focus and changes
  nothing; found lines become areas; a second search adds nothing; a line that
  overlaps the user's own area is skipped; an area can be added without an
  overlap; cancel and a second press are handled; no text found never claims a pass;
  missing files reset the panel; unsupported browsers show the reason and the
  manual fallback; a worker failure and an image too small are reported; Save
  areas and Open areas file round-trip a not-set colour; the final message is
  announced once; and focus is not lost to the page body after cancel. States that are hard to reach with the real model use a test-only
  stub of `./detector.js` served through `page.route`;
- the estimated-colour states (`web/tests/estimate-ui.spec.js`): a High
  estimate pre-fills the colour and shows the marker, Low and None leave the
  colour not set and unverified, one search can mix both, editing with the text field
  or the picker removes the marker, clearing returns to not set, Save and Load
  round-trip the marker and a user-set colour, the announcement's singular and
  plural forms, axe in the estimated area state, and a
  keyboard-only run with focus never lost to the page body;
- the low-confidence suggestions (`web/tests/low-confidence-suggestions.spec.js`):
  a hand-drawn box on `photo-text-black.jpg` line 1 offers a candidate within 16
  per channel of the truth, choosing it sets the colour, shows the chosen note,
  moves focus to the colour input and announces it; `photo-contrast-small.jpg`
  line 1 offers two candidates with one near the truth; the first button is the
  higher-scoring candidate and is named "option 1 of 2"; a typed colour survives
  a box move and the explicit button and hides the suggestions; High and None
  show none; the keyboard path works; the areas file round-trips
  `colour_suggested`; the model summary counts possible colours; and axe runs
  with the suggestions visible;
- the other possible colour (`web/tests/other-possibility.spec.js`): choosing it and
  going back, when it is not offered, focus, announcements, the keyboard, saving,
  no pass on outlined text, and axe, height and overflow at 1440, 390 and 320 px;
- the hand-drawn estimate flow (`web/tests/estimate-areas.spec.js`): a drawn
  box on the real `photo-contrast-4.jpg` gets a High estimate within 16 per
  channel with the marker; an empty-sky box stays not set with the per-area
  message; a typed colour survives a box move; the Estimate button replaces a
  typed colour and announces it; a box moved from a High line to empty sky
  clears the old estimate; the estimate is announced once per settled change;
  axe in the estimated, not-set, user-colour and cleared states; and a
  keyboard-only run with focus never lost;
- outlined text (`web/tests/outlined-text.spec.js`): the checkbox works from the
  keyboard, keeps focus, has the area number in its name and is at least 24 px;
  the "Can't confirm" badge and message pass axe; the message for text that depends on
  its effect is plain text before the figures, is not announced, keeps focus and fits 320 px;
- the resize hint and the checking label (`web/tests/resize-hint.spec.js`): the hint shows
  only with its two messages, for upright and turned boxes, and is not announced; the label shows only
  while a check runs, moves nothing, has 4.5:1 contrast in both themes, and passes axe;
- the crop finding: a crop around the box
  matches the full frame on 32 of 34 labelled boxes and differs on two because
  the estimator's component-height cap is relative to the frame height, which is
  why the page uses the full frame.

## Checklist

Legend for **Coverage**: **A** = automated, **D** = built into the design and
checked by the implementation, **M** = left for the manual audit.

| Success criterion | Level | How this UI meets it | Coverage |
| --- | --- | --- | --- |
| 1.1.1 Non-text Content | A | The canvas is `role="img"` with a label stating the image size, area count and overall result. The heatmap is decorative (`aria-hidden`) and its information is in the failing-regions tables. Status icons are `aria-hidden` because adjacent text carries the meaning. | A, D |
| 1.3.1 Info and Relationships | A | `main`, headed sections, `fieldset`/`legend`, a real `ol` for areas, `dl` for numbers and a `table` with `caption`, `th scope="col"` for regions. The areas file controls are grouped in their own `fieldset` with a `legend`. | A |
| 1.3.2 Meaningful Sequence | A | Source order is the visual order: settings, result, image, then the areas list. | M |
| 1.4.1 Use of Colour | A | Status uses icon + text + line style (solid/dashed/dotted), never colour alone. The selected area row has `aria-current`, a thick left bar and resize handles on the image. Staleness has a text note and a dashed border. Warnings and errors are text. Each colour swatch shows a colour chip, the hex value as visible text and the share as a percentage, so colour is never the only cue. Each classical suggestion shows a colour chip (decorative), the hex value as text, the position and size as text and "High confidence" or "Low confidence: reason" as text. Each model suggestion shows its position and size as text and says it came from the text detection model, with no confidence number; a High estimate shows a colour chip plus "Estimated text colour #rrggbb" as text, and Low or None says "Text colour not estimated." An area with an estimated colour shows the visible text "Estimated from the image. Check it." next to the colour field and "Colour estimated from the image." in its result, so the marker is never colour alone. A low-confidence suggestion button shows a colour chip plus the visible text "Use #rrggbb" and the visible label "Best guess" on the first candidate or "Other possibility" on the second, so the candidate is never colour alone. Suggestions on the canvas use a dotted outline and an `S` label, distinct from area boxes. | D, M |
| 1.4.3 Contrast (Minimum) | AA | Text pairs are checked with axe in light and dark themes and cross-checked with our own CLI flat-mode check (4.5:1 or better for the overall badge, pass/fail badges, buttons, selected area button and summary text). | A |
| 1.4.4 Resize Text | AA | Text uses relative units and the Lexend font, with the system font as fallback; the 200% zoom test requires no loss and no horizontal overflow. | A, M |
| 1.4.10 Reflow | AA | Single-column layout below 900 CSS px, wrapping controls and tables, and no horizontal page overflow at 320 CSS px. The image canvas and each failing-regions table wrapper may scroll internally; the table wrapper is keyboard focusable, named and shows the focus ring. | A |
| 1.4.11 Non-text Contrast | AA | Box outlines, drag previews, handle buttons and focus rings use two tones (black and white) so at least one is 3:1 against any image or theme background. Inputs and buttons have visible borders. | D, M |
| 2.1.1 Keyboard | A | Every action has a keyboard path: tab through real buttons and inputs; each area box is focusable with a roving tabindex; plain or Ctrl+arrow moves by the step size, Shift+arrow resizes from the top-left, Shift+Alt+arrow resizes from the bottom-right, and Delete/Backspace removes the area and returns focus to Add area. The Add area button creates an area without dragging. Find text, Add missing text and Search without the model are real buttons, and each area row is a button that opens or closes its details. Low-confidence colour suggestions are real buttons in the tab order; Enter chooses one and moves focus to the colour input. Cancel detection stops a search. Save areas is a button, Load areas is a labelled file input, and the load confirmation is a native `<dialog>` with ordinary buttons, Escape to cancel and focus returned to the file input. The text detection model panel has Download, Remove and Cancel buttons and a native `<dialog>` with ordinary buttons; the progress element is labelled and its value is exposed as text. | A |
| 2.1.2 No Keyboard Trap | A | The keyboard-only test tabs from the file input through the settings and area controls to the result; no control traps focus. | A |
| 2.3.3 Animation from Interactions | AAA (targeted as good practice) | There are no non-essential animations; `prefers-reduced-motion: reduce` removes transitions and scroll animation. | D, M |
| 2.4.3 Focus Order | A | Focus follows the source order described above. The selected area's box on the canvas is the only box with `tabindex="0"`; the others are reached by selecting them in the areas list or by clicking them. After a delete, focus always returns to the Add area button. Choosing a low-confidence colour suggestion moves focus to that area's colour input. Opening the load confirmation moves focus to its heading; closing it returns focus to the More button. Opening the model download confirmation moves focus to its heading; closing it returns focus to the button that opened it (Find text or the button in the footer), and so does cancelling a download. Starting a model run moves focus to Cancel detection; cancelling, an error or a search that adds nothing returns focus to Find text, and a search that adds areas moves focus to the Result heading. | A |
| 2.4.7 Focus Visible | AA | Every interactive element, including the focusable area boxes, gets a two-tone outline plus outer halo on `:focus`/`:focus-visible`. | A |
| 2.4.11 Focus Not Obscured (Minimum) | AA | Focus rings use an offset and outer halo; no sticky overlay covers the focused control. The area boxes sit above the canvas and their rings are not clipped by the stage. | D, M |
| 2.5.7 Dragging Movements | AA | Drawing, moving and resizing have non-drag alternatives: the Add area button, number inputs, arrow-key movement and Shift/Shift+Alt arrow-key resizing. | A, M |
| 2.5.8 Target Size (Minimum) | AA | All buttons, inputs and selects, the disclosure summaries and the eight resize handles are at least 24x24 CSS px. Handles are real buttons with a 24x24 bounding box. Colour swatches are buttons with a 2.5 rem minimum height and a 1.5 rem chip plus text, so they exceed 24x24 CSS px. | A |
| 3.1.1 Language of Page | A | `<html lang="en">`. | A |
| 3.2.1 On Focus | A | Focusing a control does not change context or submit anything. | M |
| 3.3.1 Error Identification | A | Failures are in a `role="alert"` element and name the area or setting. A rejected areas file (malformed JSON, wrong schema version, wrong image size, a box outside the image, an invalid colour) uses the same element and says what is wrong. | A |
| 3.3.2 Labels or Instructions | A | Every input has a visible label; related inputs are grouped with `fieldset`/`legend` or an ARIA group; help text is visible, except the hex format, which is only the description of the colour fields. An area whose text colour is not set shows "Set the text colour for Area N to check it." and its colour field has the placeholder "Not set"; when low-confidence candidates exist the message becomes "Choose a possible text colour or set the text colour for Area N to check it." The candidate group is labelled "Possible text colours (low confidence)", carries the help text "These are guesses. A guess can be the outline or the background instead of the text. Check each one against the image.", and each button shows "Use #rrggbb" plus "Option 1" or "Option 2" and is named "Use #rrggbb as the text colour for Area N (option 1 of 2)" or "(option 2 of 2)". An area with an estimated colour shows "Estimated from the image. Check it." next to the colour field, and an area whose colour was chosen from a suggestion shows "Chosen from a low-confidence suggestion. Check it."; the colour input's `aria-describedby` includes that marker so it is read with the field. Each area has an "Estimate text colour" button named "Estimate text colour for Area N". The Load areas file input has a visible label and the Save areas button has visible text. | A |
| 3.3.3 Error Suggestion | AA | Known core errors are mapped to actionable text, for example "Area 2 extends past the right edge of the image; reduce the width to 100 or less." Unit-tested. | A |
| 4.1.2 Name, Role, Value | A | Canvas role and label; buttons, inputs, tables and lists have names and states; each area row exposes `aria-expanded` and the selected one `aria-current`; each focusable area box exposes a name with its current geometry, `role="group"` and `aria-roledescription="adjustable area"`. The load confirmation is a native `<dialog>` with `aria-labelledby` and `aria-describedby`, so its role, name and description are exposed. The model download confirmation is the same pattern; the `<progress>` element has a visible label and an `aria-describedby` value text. | A |
| 4.1.3 Status Messages | AA | Results use `role="status"` with `aria-live="polite"`; errors use `role="alert"`. A dedicated polite live region (`#area-announcements`, `role="status"`, `aria-live="polite"`, `aria-atomic="true"`, rendered in the initial HTML and visually hidden with the clip technique) announces every keyboard move and resize once after a 400 ms debounce as "Area X changed. Width W, height H, position x X0, y Y0.", and announces a delete with the remaining count. Applying a colour swatch announces "Area N colour set to #xxxxxx" through the same region. Choosing a low-confidence suggestion announces "Area N text colour set to #rrggbb from a suggestion. Check it." immediately through the same region. Saving the areas file announces "Saved N areas" and a confirmed load announces "Loaded N areas" through the same region. The focused box's `aria-label` is updated on the same debounce, so it does not double-announce, and it states the current geometry whenever the box receives focus. Identical text is not rewritten, so rapid renders do not repeat announcements and the debounced result is announced once. The toolbar has a polite live region (`#find-text-model-status`) for a search: "Preparing image", "Looking for text on this device", "Detection cancelled. Nothing changed.", the specific errors, and the result such as "Found 5 lines of text. 4 have an estimated colour. 1 needs a text colour." The text detection model panel has its own polite live region (`#detector-status`, `role="status"`, `aria-live="polite"`, `aria-atomic="true"`) rewritten on state changes and at 0, 25, 50, 75 and 100 percent, so a progress tick does not announce on every chunk. | A, M |

## Design notes

- **Two-tone outlines** (`web/canvas.js`): every box is stroked dark and then
  light, sharing an outer edge. On a light image the dark stroke is visible; on
  a dark image the light stroke is visible. This avoids a single status colour
  having to contrast with arbitrary image pixels.
- **Two-tone focus** (`web/index.html`): a dark outline with a light outer
  box-shadow. In forced-colors mode both are replaced by the system `Highlight`
  colour. The focusable area boxes use the same ring; they sit above the canvas
  and are not clipped by the stage.
  Checkboxes share a smaller ring in the same two tones (2px black, 1px from the
  box, 5px white halo).
- **Focusable area boxes** (`web/main.js`): one absolutely positioned element
  per area, matching the drawn rectangle. Only the selected area's box has
  `tabindex="0"`; the others are `-1` and are reached by selecting them in the
  areas list or by clicking them. Focusing a box selects it. Each box has
  `role="group"`, `aria-roledescription="adjustable area"`, an accessible name
  that states the area number and current geometry, and `aria-describedby`
  pointing at the visible keyboard help. `role="application"` is deliberately
  not used; screen-reader browse modes may still swallow arrow keys, which is a
  manual-audit item.
- **Target size**: `.resize-handle` is a 24x24 button positioned with
  `clamp(12px, …%, calc(100% - 12px))`, which keeps it inside the stage and
  prevents narrow-viewport overflow. Pointer drags start from the real button;
  the keyboard uses Shift or Shift+Alt plus the arrow keys on a focused area
  box, or the number inputs. Handles stay out of the tab order.
- **Status announcements** (`web/results.js`): `setBadge` and `setText` only
  write when the value changed, so the polite live region is not spammed by
  rendering during a drag. Keyboard moves and resizes use a separate polite
  live region (`#area-announcements`) with a 400 ms debounce and one message
  format, "Area X changed. Width W, height H, position x X0, y Y0."; the focused
  box's `aria-label` is updated on the same debounce, and a delete is announced
  immediately with the remaining count.
- **Failing regions table** (`web/results.js`): each area lists its report
  regions as text (region number, position and size in image pixels, worst
  ratio, severity). The heatmap is decorative. The first header is the visible
  symbol `#` with the visually hidden word `Region` as its accessible name, and
  the last is `Severity`. Words never break mid-word: the table sits in a
  `.regions-scroll` wrapper that scrolls horizontally at narrow widths, and the
  wrapper is a focusable `role="region"` with an accessible name so keyboard
  users can reach its scrollbar. When an area fails, with one region
  over at least 80% of it and at least 80% of its background failing, the sentence "Fails nearly everywhere around the text." takes the
  table's place ([RESULTS-WORDING.md](RESULTS-WORDING.md)).
- **Colour swatches** (`web/main.js`): each swatch is a button showing a colour
  chip, the hex value and the share as a percentage. Its accessible name is
  "Use colour #rrggbb, N.N percent of the image". Swatches are disabled until an
  area is selected, with the visible hint "Select an area to use a colour".
  Applying one sets the selected area's colour, re-runs the analysis, announces
  "Area N colour set to #xxxxxx" through the polite live region and keeps focus
  on the swatch. When the image looks photographic, a note says so and the
  swatches stay visible.
- **Found text** (`web/find-text.js`, `web/main.js`): Find text runs on press,
  never on load. Each found line becomes a normal area. The result, for example
  "Found 5 lines of text. 4 have an estimated colour. 1 needs a text colour.",
  is written once to the polite live region under the toolbar. Focus moves to
  the Result heading, or back to Find text when nothing was added. The first
  area that needs a colour is open until the check ends; then the one that most needs
  attention is, unless the user has opened, changed or moved to an area. This moves no focus and
  is not announced. After a search, or
  while there are areas, a box under the image asks the user to check the boxes,
  with an Add area button. It is not announced. The measurement
  details of an area with an estimated colour say "Estimated colours can be wrong,
  especially for outlined or shadowed text."
- **Gradient text and unconfirmed results** (`web/results.js`): the colours of
  a gradient are given as hex text with a decorative chip each, and the text
  says which end is which. "Can't confirm" is a word, and the
  reason follows as normal text, never colour alone. The reason for a box with
  two lines also describes the row's button
  ([TWO-LINES-WORDING.md](TWO-LINES-WORDING.md)).
- **Found gradient** (`web/main.js`, `web/explain.js`): a group named "Area 1 text
  colours, estimated from the image" takes the place of the colour field. No
  single colour is shown or announced beside it: the announcement, after the
  check, is "gradient text found, about ... to about ...". When the field had
  focus, focus moves to "Set gradient colours". "Not a gradient: use one
  colour", in the closed "Gradient colours" section, moves it back to the
  field. The sentence about the weakest part is ordinary text in "Measurement
  details". The
  manual NVDA and Orca check of this group is still to do.
- **Typed gradient** (`web/gradient.js`, `web/main.js`): a `fieldset` with the
  area number in its legend and the 64 px limit as its description. The labels
  name the place of each colour, errors are text linked to their field, and
  focus moves before a control it is on goes away. Every new text and
  announcement, for the manual NVDA and Orca check that is still to do, is in
  `docs/GRADIENT-TYPED-LARGE-PAGE.md`.
- **Estimated text colour** (`web/main.js`, `web/results.js`): a High estimate
  from `estimate_text_colour` pre-fills the area's colour and sets
  `colourEstimated`. The area shows a visible text marker, "Estimated from the
  image. Check it.", next to the colour field; the marker is text, not colour,
  and the colour input's `aria-describedby` includes it so it is read with the
  field. The area result says "Colour estimated from the image." Editing the
  colour with the text field or the picker, or clearing it, removes the marker
  and makes the colour the user's; clearing returns the area to "not set". The
  marker is announced when the area is added, without moving focus. Low and
  None estimates leave the colour not set and the area unverified. The page
  passes the full frame to the estimator, not the crop, because the estimator's
  component-height cap is relative to the frame height (see
  `docs/DECISIONS.md`).
- **Low-confidence suggestions** (`web/main.js`, `web/results.js`): a Low
  estimate with candidates stores the candidate hex colours on the area as a
  UI-only list. While the area has no colour, a group under the colour field is
  labelled "Possible text colours (low confidence)" and says "These are guesses.
  A guess can be the outline or the background instead of the text. Check each
  one against the image." Each candidate is a real button with a
  colour chip, the visible text "Use #rrggbb" and the visible label "Option
  1" or "Option 2". Its accessible name is "Use #rrggbb as the text colour for
  Area N (option 1 of 2)" or "(option 2 of 2)". Choosing one sets the colour, clears the
  candidates, shows "Chosen from a suggestion. Check it." in
  place of the estimated marker, moves focus to the colour input and announces
  the choice immediately. A typed colour, a High estimate or a chosen
  suggestion hides the group; clearing the colour lets the next estimate offer
  the candidates again. The area result stays UNVERIFIED and says "Choose a
  possible text colour or set the text colour for Area N to check it." while
  candidates exist. The candidates are not saved in the areas file; only the
  optional `colour_suggested` marker is.
- **The other possible colour** (`web/main.js`): after a High estimate with
  another candidate, a button after the "Estimated" note reads "Not right? Try
  #rrggbb", with a decorative swatch and the area number in its name. It is at
  least 44 px high. Choosing it moves focus to the colour input and is announced
  at once; the button then offers the first colour. A new offer after an automatic
  estimate is not announced. If the button goes while it has focus, focus moves
  to the colour input. A chosen colour, from here or from the Low options, has the
  "Confirm this colour" button until it is confirmed or typed; confirming moves
  focus to the colour input and is announced at once.
- **Finding text with the model** (`web/main.js`, `web/detector-ui.js`): when the
  model is not stored, Find text opens the download `<dialog>`, and focus returns
  to Find text when it closes. While a search runs, Find text is disabled with
  `aria-describedby` pointing at the run status, and Cancel detection is
  focused. Cancelling or an error returns focus to Find text.
  An area whose text colour is not set shows UNVERIFIED and "Set the text colour
  for Area N to check it."; its colour field is empty with the placeholder
  "Not set", and it is not sent to the analysis, so no colour is guessed.
- **Errors** (`web/errors.js`): the core keeps CLI flag names; the page rewrites
  the known shapes into plain-language instructions. Unknown errors pass
  through unchanged.
- **Areas file** (`web/areas-file.js`, `web/main.js`): Save areas downloads a
  small JSON file with a `Blob` and an object URL; Open areas file is a labelled
  file input. Both are in the More menu. The file holds the image name and size, the integer area boxes and the
  analysis settings, never image pixels. Loading validates the JSON, the schema
  version, the image size, every box's bounds and every colour (through the core
  parser exported as WASM `parse_colour`). A rejection uses the existing
  `role="alert"` element and changes nothing. A valid file opens a native
  `<dialog>` with a heading, a description and Replace/Cancel buttons; focus
  moves to the heading, Escape cancels, and focus returns to the file input.
  Saving and a confirmed load announce through `#area-announcements`.
- **More menu** (`web/more-menu.js`): a disclosure, not an ARIA menu, because it
  holds a file input and help text. The button has `aria-expanded`; Escape closes
  the panel and returns focus to the button, an action closes it with focus on
  the button, and a click or Tab elsewhere closes it without moving focus.
- **Text detection model** (`web/detector-ui.js`): the status, in the footer, is a polite
  `role="status"` live region. It is rewritten on state changes and at 0, 25,
  50, 75 and 100 percent, so a progress tick does not announce on every chunk.
  The `<progress>` element has a visible label and an `aria-describedby` value
  text that updates on every tick. "Download text detection model" opens a
  native `<dialog>` with a heading, a plain-language description and
  Download/Cancel buttons; focus moves to the heading and returns to the
  invoking button on close. While downloading, the toolbar shows the progress
  element and a Cancel download button; cancel returns focus to the download
  button and announces that nothing was stored. "Remove model", in the
  footer and the More menu, works only when the model is ready. A download error is
  also shown at the top of the page, as plain text that is not a second live region. The page never claims a compressed
  size it cannot know: it shows the raw total computed from the manifest and
  says "usually about 4 MB with compression".
- **Fail reasons and confirming a colour** (`web/explain.js`, `web/results.js`): the reason
  for a FAIL is a paragraph under the row, outside the row button so its name stays short, and
  the button points at it with `aria-describedby`. It starts with "Fail:", so colour is not the
  only cue. The "typical" label sits above the ratio so the row is no wider at 320 px. "Confirm
  this colour" carries a visually hidden "(Area N)". Pressing it moves focus to the area's colour
  field before the button is removed, and announces "Area N text colour confirmed as #rrggbb." at
  once, as other direct actions do.
- **Text-share reason** (`textShareReason` in `web/explain.js`): a typed colour that covers
  more of the box than the limit gets its reason in the same paragraph under the row, read as
  the row button's description, never in its name. It is two short sentences, why and what to
  do, next to the "Can’t confirm" badge. The row's gaps are 0.5rem at 480 px and
  below so it fits at 320 px in wide fonts. Every measured result that cannot be confirmed uses
  CAN’T CONFIRM, also in the overall badge, the summary and the canvas label; UNVERIFIED is kept
  for an area whose colour is not set, so the two states never share a word.
- **Colour tokens** (`:root` in `web/styles.css`, 2026-12-30): one light and one dark set. Worked out with the WCAG formula on
  the page, card and inset backgrounds: text, muted text and danger text are at least 4.5:1; control borders (`--border`),
  the accent and the border of "Delete" are at least 3:1. `--line`, the edge of cards and chips, is decoration and lower. So are
  the edges of the Fail badge and the callout, which carry their meaning in words. Check the numbers again when a value changes.
- **Icons** are decoration beside a word: inline SVG with `aria-hidden`, or a CSS mask with no text. With forced colours the
  masks are drawn in `CanvasText`. Checkboxes stay 24 px, not the
  20 px of the mockup, because the tests ask for at least 24 px.

## Manual audit (project owner)

These checks are deliberately left manual. Record the result and date here
before making any conformance statement.

### Keyboard only

- Use only Tab, Shift+Tab, Enter, Space and the arrow keys from page load to a
  finished result.
- Confirm the tab order is logical, there is no trap, and the two-tone focus ring
  is always visible and never hidden by the image or the areas panel.
- Tab from the areas list to the selected area's box. Move with the arrow keys
  and Ctrl+arrows, resize with Shift+arrows and Shift+Alt+arrows, change the
  step size, and delete with Delete and Backspace. Confirm focus returns to the
  Add area button after every delete and that the announcement fires once after
  a burst of key presses.
- Tab to Download text detection model in the footer. Open the download dialog with Enter,
  confirm with Download, and cancel a download with the Cancel download button.
  Confirm focus moves to the dialog heading on open, returns to the invoking
  button on close, and returns to the download button after a cancel.
- With no model stored, press Find text. Confirm the download dialog opens,
  Cancel returns focus to Find text, and Download searches by itself afterwards.
  Start a search and cancel it; confirm focus returns to Find text.
- Search a photo. Confirm focus moves to the Result heading and the first line
  that needs a colour is open, shows UNVERIFIED and can be given a colour. On an
  estimated line, edit the colour and confirm the "Estimated from the image.
  Check it." marker disappears; clear it and confirm the line is UNVERIFIED.
- Press Find text again and confirm nothing is added and the message says so.
  Press Add area under the image. Confirm focus is on the new box, "Area N added. Drag it
  over the text, or move it with the arrow keys." is read, and the arrow keys move it.
- Confirm both Add area buttons are read with the same name and description. Make one box
  cover the image and press each: "No free space for a new area. Delete a box or make one
  smaller, then try again." is read and focus stays on the button.
- Read on from the image after a search. Confirm "Check the boxes. If text
  was missed, add an area and move it over the text. Delete any box that is not text, or
  it will count in the result." is read, then delete every box. Confirm focus is on Add area.
- Open More with Enter. Confirm it is read as expanded, that each action and its
  help are read, and that Escape closes it with focus on More. Open an areas file
  and cancel the dialog; confirm focus is on More.

- Rotated areas: focus an area box and press `]`, `[`, Shift+`]` and
  Shift+`[`. Confirm the box turns by 1 and 15 degrees, focus stays on the box,
  and the arrow keys still move it left, right, up and down on screen. Open
  Position, size and angle, type an angle, and confirm focus stays in the field; type
  200 and leave the field, and confirm the error is shown and the box does not
  turn. Confirm a turned box's focus ring is visible.

### Screen reader (NVDA on Windows, Orca on Linux)

- The canvas image role announces the image size, number of areas and overall
  result.
- A result change announces once after the debounce, not once per drag frame.
- Focus an area box and confirm the name states the area number and geometry,
  the role description says "adjustable area", and the keyboard help is read.
  Check whether NVDA browse mode passes the arrow keys to the box; if it does
  not, switch to focus mode. This is the main screen-reader risk in the design.
- An overlap or invalid value announces immediately through the alert role.
- Navigate the areas list and the failing-regions table: captions, column
  headers, rows and the selected state must be understandable.
- On an empty page, confirm "No image loaded." is read in the header and that
  "Choose an image" is the only control for it. Choose an image and confirm the
  focus is on Change image.
- In an open area, confirm the figures are read as "Typical contrast (middle
  value)", "Worst single pixel" and "Failing", once each, that the outline
  checkbox reads its hint, and that the colour field reads the hex format, which
  is not shown on screen.
- Confirm the status live region in the footer announces
  "not downloaded", the download milestones, "ready" and errors once each, and
  that the progress element's label and value text are read.
- On a photo, confirm the inline prompt is read once, the run announces
  "Preparing image" and "Looking for text on this device", the final suggestions
  message is read once (not twice), and cancelling announces "Detection
  cancelled. Nothing changed." Confirm a model suggestion says it came from the
  text detection model and that the permanent note is read. On a flat graphic,
  confirm the explicit model prompt is read once and that the classical
  suggestions' note pointing to the explicit button is read.
- On a High estimate, confirm the suggestion's "Estimated text colour #rrggbb"
  is read as text, the extra note sentence is read, and the area's "Estimated
  from the image. Check it." marker is read with the colour field. Confirm the
  marker announcement is read once and does not move focus.

- Focus an area box with Keyboard help closed and confirm its short keyboard
  description is read. Confirm each section under Help and notes announces whether it is
  expanded or collapsed.

- Move through the area rows. Confirm each reads its number, ratio and status, and
  whether it is expanded or collapsed. Confirm the error message is read once when
  two areas overlap, and that it does not cover the focused control.

- Rotated areas (the `[` and `]` keys are placeholders and this check decides
  whether they stay). With NVDA in browse mode and in focus mode, and with Orca,
  focus an area box and press `[` and `]`. Record whether the screen reader
  passes the keys to the box or uses them itself (NVDA browse mode may not pass
  them). Confirm that after a burst of presses one announcement is read, such
  as "Area 1 rotated to 15 degrees.", and, when the turn makes two areas
  overlap, that the overlap sentence follows it and the alert is not read in a
  confusing order. Confirm the box name ends with ", rotated 15 degrees" and
  leaves it out at 0, that the image's name says "1 rotated area", and that the
  Angle (degrees) field is read with its group "Area 1 position and size", its
  description about `[` and `]`, and, when invalid, its error.

- [ ] A failing area's row reads its reason as a description; "Confirm this colour"
  moves to the colour field and announces the confirmed colour once.
- [ ] A CAN’T CONFIRM row for a typed colour over the text-share limit reads "This colour
  covers 56.25% of the box (at most 40% may be covered)... Draw the box larger, by about a quarter
  of the letter height on each side, or check the colour." as its description, after the name.
- [ ] A CAN’T CONFIRM result for an estimated colour close to the limit reads "None of the
  background next to the text is below 4.5:1..." or "4.20% of the background..." in the open
  result, and does not announce it. Both texts: [CANT-CONFIRM-WORDING.md](CANT-CONFIRM-WORDING.md).
- [ ] Ticked text that depends on its effect reads "Can't confirm: without its outline, shadow or
  glow, this text would not have enough contrast with the picture. Check by eye that the effect goes
  all the way round every letter." in the open result, before the figures. Ticking the box does not
  announce it, and the focus stays on the checkbox.
- [ ] Ticked text that passes without the help of its effect reads "Pass: the text colour has enough
  contrast with the picture at every distance checked from the letters, so the result does not depend
  on the outline, shadow or glow. Check by eye that the text is easy to read." in the open result,
  before the figures. Ticking the box does not announce it, and the focus stays on the checkbox.
- [ ] Other ticked text that is not confirmed reads one of the three short messages in
  [RESULTS-WORDING.md](RESULTS-WORDING.md) ("On its own, #ffffff ..."), in the open result, before the
  figures. The colour is clear when it is read, and nothing is announced.
- [ ] "area 1: text share 58.8% exceeds the 40.0% limit" is read only inside "Measurement details".
- [ ] Ticked text that only the 40% limit stops reads "This colour covers 58.82% of the box... Draw
  the box larger, by about a quarter of the letter height on each side, or check the colour." as the
  description of its row, after the name, and does not announce it.
- [ ] Ticked text with an estimated colour has "Confirm this colour (Area 1)" in the open result, with
  the description "Confirm the estimated colour if it matches the letters. It is then checked as if
  you typed it." Pressing it moves to the colour field and announces the confirmed colour once.

- [ ] An area that is "Not run" for a reason reads it as the description of its row, after the name:
  "Not checked: Areas 2 and 3 overlap.", or "Not checked while Areas 2 and 3 overlap." on the others.
- [ ] The reason moved on 2026-12-29. Texts: every "Not checked: ..." and "Not checked while ..." line,
  and "Drag a handle on the image, or change the size in Position, size and angle." with the one about
  no background. Old place while the focus was in the card: after the outline checkbox, before
  "Position, size and angle". New place, always: right after the area's row, before "Text colour". Check
  that it is read once, in that place, and that the focus stays in the field when it appears.
- [ ] Typing a colour announces nothing until the field is left. Then the overall
  result is announced once if it changed.
- [ ] Typing "12" in a colour field shows and says no error. Enter, or leaving the field, says
  "Area 2: the colour is not valid." once, and "12" stays. "Not checked: the colour is not valid." is
  then under the field and the end of its description; check that it is not also read out by itself.
  Correcting it removes the error silently. A character that can never be part of a colour, such as
  "x", shows the error at once but says nothing until Enter or leaving the field.
- [ ] When an automatic estimate makes an overlap, only the alert says which areas overlap.
- [ ] "Drag a handle on the image, or change the size in Position, size and angle." is read when moving
  on from "Draw the box larger, ..." under the row of the selected area, and from "Not checked: this
  area has no background left to compare with. Draw it larger." It is not announced by itself, and
  the row's button does not read it.
- [ ] While a slow check runs, "Checking this area…" in the gaps of the open area is never read, and
  "Checking…" is still announced.
- [ ] An unknown address, such as `/nothing-here`, reads the title "Page not found - Contrasty", the heading "Page not
  found", "There is no page at this address." and the link "Go to Contrasty".
- [ ] With JavaScript off, "Contrasty needs JavaScript to check an image. Turn it on for this site, then reload the page.
  The check runs on your device, and nothing you open leaves it." is read after the heading and tagline.

### 200% zoom

- Set browser zoom to 200% at a 1280 CSS px window. All controls remain usable,
  text is not clipped, and there is no two-dimensional page scrolling. The image
  and the failing-regions tables may scroll inside their own regions if they are
  larger than the viewport. The model panel's progress element and buttons stay
  usable.

### 320 CSS px reflow

- At 320 CSS px width there is no horizontal page scrolling and no content is
  lost. Controls wrap instead of clipping. The image canvas and the
  failing-regions table wrappers may scroll inside their own regions; the table
  wrapper is reached with Tab and shows the focus ring. The model panel's
  progress element and buttons wrap without horizontal scrolling.

### Forced colors

- Enable Windows high contrast or Firefox forced colors. Borders, the selected
  area, focus rings and the status icon + text remain visible; no information
  disappears because a background color was forced. The model progress element
  and buttons keep a visible border.

### Light and dark themes

- Visually confirm the two-tone box outlines and handle buttons on both light and
  dark images, and that badges keep their words.

### Reduced motion

- With `prefers-reduced-motion: reduce` there is no non-essential movement or
  transition. Any essential movement is documented here.

## Re-running the automated checks

```sh
cargo web-test
```

This builds the WASM package, runs the Node unit tests and then the Playwright
suite. The axe states, 320 px and zoom screenshots are written to
`target/web-test/`.
