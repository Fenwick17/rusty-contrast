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
- the suggestion states: before searching (the section is hidden), suggestions
  shown with both High and Low confidence, no suggestions, and the photographic
  warning;
- the areas file controls (Save areas and the Load areas file input) and the
  load confirmation dialog;
- the text detection model panel: idle, the download dialog open, downloading
  with the progress element, ready, and the hash-mismatch error state;
- the dark theme;
- forced-colors emulation;
- a 320 CSS px viewport and a 200% zoom emulation.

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
- the automatic suggestions (`web/tests/suggestions.spec.js`): Find text on the
  generated `text_rows` PNG gives three suggestions with the expected colour,
  position and size; Add as area creates an area that matches the suggestion and
  the live analysis runs; Dismiss removes a suggestion without adding an area;
  Add all creates every area; the real image gives three failing areas; the
  gradient and photo show the photographic warning and no suggestions; the blind
  spot shows "No text found. This is not a pass. You can still add areas
  yourself."; and a keyboard-only run reaches the find button, the list, Add as
  area, Dismiss and Add all with the expected focus moves and announcements;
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
  0.5, with every request to the local origin.

## Checklist

Legend for **Coverage**: **A** = automated, **D** = built into the design and
checked by the implementation, **M** = left for the manual audit.

| Success criterion | Level | How this UI meets it | Coverage |
| --- | --- | --- | --- |
| 1.1.1 Non-text Content | A | The canvas is `role="img"` with a label stating the image size, area count and overall result. The heatmap is decorative (`aria-hidden`) and its information is in the failing-regions tables. Status icons are `aria-hidden` because adjacent text carries the meaning. | A, D |
| 1.3.1 Info and Relationships | A | `main`, headed sections, `fieldset`/`legend`, a real `ol` for areas, `dl` for numbers and a `table` with `caption`, `th scope="col"` for regions. The areas file controls are grouped in their own `fieldset` with a `legend`. | A |
| 1.3.2 Meaningful Sequence | A | Source order is the visual order: settings, result, image, then the areas list. | M |
| 1.4.1 Use of Colour | A | Status uses icon + text + line style (solid/dashed/dotted), never colour alone. The selected area has `aria-pressed`, bold text and the visible word "selected". Staleness has a text note and a dashed border. Warnings and errors are text. Each colour swatch shows a colour chip, the hex value as visible text and the share as a percentage, so colour is never the only cue. Each suggestion shows a colour chip (decorative), the hex value as text, the position and size as text and "High confidence" or "Low confidence: reason" as text. Suggestions on the canvas use a dotted outline and an `S` label, distinct from area boxes. | D, M |
| 1.4.3 Contrast (Minimum) | AA | Text pairs are checked with axe in light and dark themes and cross-checked with our own CLI flat-mode check (4.5:1 or better for the overall badge, pass/fail badges, buttons, selected area button and summary text). | A |
| 1.4.4 Resize Text | AA | Text uses relative units and the system font; the 200% zoom test requires no loss and no horizontal overflow. | A, M |
| 1.4.10 Reflow | AA | Single-column layout below 900 CSS px, wrapping controls and tables, and no horizontal page overflow at 320 CSS px. The image canvas and each failing-regions table wrapper may scroll internally; the table wrapper is keyboard focusable, named and shows the focus ring. | A |
| 1.4.11 Non-text Contrast | AA | Box outlines, drag previews, handle buttons and focus rings use two tones (black and white) so at least one is 3:1 against any image or theme background. Inputs and buttons have visible borders. | D, M |
| 2.1.1 Keyboard | A | Every action has a keyboard path: tab through real buttons and inputs; each area box is focusable with a roving tabindex; plain or Ctrl+arrow moves by the step size, Shift+arrow resizes from the top-left, Shift+Alt+arrow resizes from the bottom-right, and Delete/Backspace removes the area and returns focus to Add area. The Add area button creates an area without dragging. Find text automatically, Add as area, Dismiss, Add all and Dismiss all are real buttons; the suggestion list is the keyboard path and the canvas suggestions are not focusable. Save areas is a button, Load areas is a labelled file input, and the load confirmation is a native `<dialog>` with ordinary buttons, Escape to cancel and focus returned to the file input. The text detection model panel has Download, Remove and Cancel buttons and a native `<dialog>` with ordinary buttons; the progress element is labelled and its value is exposed as text. | A |
| 2.1.2 No Keyboard Trap | A | The keyboard-only test tabs from the file input through the settings and area controls to the result; no control traps focus. | A |
| 2.3.3 Animation from Interactions | AAA (targeted as good practice) | There are no non-essential animations; `prefers-reduced-motion: reduce` removes transitions and scroll animation. | D, M |
| 2.4.3 Focus Order | A | Focus follows the source order described above. The selected area's box on the canvas is the only box with `tabindex="0"`; the others are reached by selecting them in the areas list or by clicking them. After a delete, focus always returns to the Add area button. After a search, focus moves to the Suggestions heading (`tabindex="-1"`). After Add as area or Dismiss, focus moves to the next suggestion's Add as area button, or to Find text automatically when the list is empty. Opening the load confirmation moves focus to its heading; closing it returns focus to the Load areas input. Opening the model download confirmation moves focus to its heading; closing it returns focus to the Download text detection model button; cancelling a download returns focus to that button. | A |
| 2.4.7 Focus Visible | AA | Every interactive element, including the focusable area boxes, gets a two-tone outline plus outer halo on `:focus`/`:focus-visible`. | A |
| 2.4.11 Focus Not Obscured (Minimum) | AA | Focus rings use an offset and outer halo; no sticky overlay covers the focused control. The area boxes sit above the canvas and their rings are not clipped by the stage. | D, M |
| 2.5.7 Dragging Movements | AA | Drawing, moving and resizing have non-drag alternatives: the Add area button, number inputs, arrow-key movement and Shift/Shift+Alt arrow-key resizing. | A, M |
| 2.5.8 Target Size (Minimum) | AA | All buttons, inputs and selects, the disclosure summaries and the eight resize handles are at least 24x24 CSS px. Handles are real buttons with a 24x24 bounding box. Colour swatches are buttons with a 2.5 rem minimum height and a 1.5 rem chip plus text, so they exceed 24x24 CSS px. | A |
| 3.1.1 Language of Page | A | `<html lang="en">`. | A |
| 3.2.1 On Focus | A | Focusing a control does not change context or submit anything. | M |
| 3.3.1 Error Identification | A | Failures are in a `role="alert"` element and name the area or setting. A rejected areas file (malformed JSON, wrong schema version, wrong image size, a box outside the image, an invalid colour) uses the same element and says what is wrong. | A |
| 3.3.2 Labels or Instructions | A | Every input has a visible label; related inputs are grouped with `fieldset`/`legend` or an ARIA group; help text is visible. Each suggestion names its number, colour, position, size and confidence; the Add as area and Dismiss buttons name the suggestion they act on. The Load areas file input has a visible label and the Save areas button has visible text. | A |
| 3.3.3 Error Suggestion | AA | Known core errors are mapped to actionable text, for example "Area 2 extends past the right edge of the image; reduce the width to 100 or less." Unit-tested. | A |
| 4.1.2 Name, Role, Value | A | Canvas role and label; buttons, inputs, tables and lists have names and states; the selected area exposes `aria-pressed`; each focusable area box exposes a name with its current geometry, `role="group"` and `aria-roledescription="adjustable area"`. The load confirmation is a native `<dialog>` with `aria-labelledby` and `aria-describedby`, so its role, name and description are exposed. The model download confirmation is the same pattern; the `<progress>` element has a visible label and an `aria-describedby` value text. | A |
| 4.1.3 Status Messages | AA | Results use `role="status"` with `aria-live="polite"`; errors use `role="alert"`. A dedicated polite live region (`#area-announcements`, `role="status"`, `aria-live="polite"`, `aria-atomic="true"`, rendered in the initial HTML and visually hidden with the clip technique) announces every keyboard move and resize once after a 400 ms debounce as "Area X changed. Width W, height H, position x X0, y Y0.", and announces a delete with the remaining count. Applying a colour swatch announces "Area N colour set to #xxxxxx" through the same region. Saving the areas file announces "Saved N areas" and a confirmed load announces "Loaded N areas" through the same region. The focused box's `aria-label` is updated on the same debounce, so it does not double-announce, and it states the current geometry whenever the box receives focus. Identical text is not rewritten, so rapid renders do not repeat announcements and the debounced result is announced once. The Suggestions section has its own polite live region (`#suggestions-status`, `role="status"`, `aria-live="polite"`, `aria-atomic="true"`) that says "N suggestions found.", "No text found. This is not a pass. You can still add areas yourself." or the photographic warning. The text detection model panel has its own polite live region (`#detector-status`, `role="status"`, `aria-live="polite"`, `aria-atomic="true"`) rewritten on state changes and at 0, 25, 50, 75 and 100 percent, so a progress tick does not announce on every chunk. | A, M |

## Design notes

- **Two-tone outlines** (`web/canvas.js`): every box is stroked dark and then
  light, sharing an outer edge. On a light image the dark stroke is visible; on
  a dark image the light stroke is visible. This avoids a single status colour
  having to contrast with arbitrary image pixels.
- **Two-tone focus** (`web/index.html`): a dark outline with a light outer
  box-shadow. In forced-colors mode both are replaced by the system `Highlight`
  colour. The focusable area boxes use the same ring; they sit above the canvas
  and are not clipped by the stage.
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
  users can reach its scrollbar.
- **Colour swatches** (`web/main.js`): each swatch is a button showing a colour
  chip, the hex value and the share as a percentage. Its accessible name is
  "Use colour #rrggbb, N.N percent of the image". Swatches are disabled until an
  area is selected, with the visible hint "Select an area to use a colour".
  Applying one sets the selected area's colour, re-runs the analysis, announces
  "Area N colour set to #xxxxxx" through the polite live region and keeps focus
  on the swatch. When the image looks photographic, a note says so and the
  swatches stay visible.
- **Suggestions** (`web/main.js`, `web/canvas.js`): the "Find text automatically"
  button runs once on press, never on load. The Suggestions section is hidden
  before the first search. Each suggestion is a list item with a decorative
  colour chip, the hex value as text, the position and size as text and the
  confidence as text (with the reason when low). Add as area, Dismiss, Add all
  and Dismiss all are real buttons. The canvas draws suggestions with a dotted
  two-tone outline and an `S` label on a black badge, so they cannot be confused
  with area boxes; they are not focusable and the list is the keyboard path.
  Accepting a suggestion creates a normal area through the same path as Add
  area, selects it and runs the live analysis. Dismissed suggestions are removed
  from the list and the canvas for that search; changing the image clears them.
  The search message is announced through `#suggestions-status`.
- **Errors** (`web/errors.js`): the core keeps CLI flag names; the page rewrites
  the known shapes into plain-language instructions. Unknown errors pass
  through unchanged.
- **Areas file** (`web/areas-file.js`, `web/main.js`): Save areas downloads a
  small JSON file with a `Blob` and an object URL; Load areas is a labelled file
  input. The file holds the image name and size, the integer area boxes and the
  analysis settings, never image pixels. Loading validates the JSON, the schema
  version, the image size, every box's bounds and every colour (through the core
  parser exported as WASM `parse_colour`). A rejection uses the existing
  `role="alert"` element and changes nothing. A valid file opens a native
  `<dialog>` with a heading, a description and Replace/Cancel buttons; focus
  moves to the heading, Escape cancels, and focus returns to the file input.
  Saving and a confirmed load announce through `#area-announcements`.
- **Text detection model panel** (`web/detector-ui.js`): the status is a polite
  `role="status"` live region. It is rewritten on state changes and at 0, 25,
  50, 75 and 100 percent, so a progress tick does not announce on every chunk.
  The `<progress>` element has a visible label and an `aria-describedby` value
  text that updates on every tick. "Download text detection model" opens a
  native `<dialog>` with a heading, a plain-language description and
  Download/Cancel buttons; focus moves to the heading and returns to the
  invoking button on close. While downloading, the panel shows the progress
  element and a Cancel download button; cancel returns focus to the download
  button and announces that nothing was stored. "Remove downloaded model" is
  enabled only when the model is ready. The panel never claims a compressed
  size it cannot know: it shows the raw total computed from the manifest and
  says "usually about 4 MB with compression".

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
- Tab to the Text detection model panel. Open the download dialog with Enter,
  confirm with Download, and cancel a download with the Cancel download button.
  Confirm focus moves to the dialog heading on open, returns to the invoking
  button on close, and returns to the download button after a cancel.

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
- In the Text detection model panel, confirm the status live region announces
  "not downloaded", the download milestones, "ready" and errors once each, and
  that the progress element's label and value text are read.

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
  dark images, and that badges keep their icon + text distinction.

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
