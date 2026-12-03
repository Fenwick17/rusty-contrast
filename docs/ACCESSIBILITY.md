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

- the empty state, the loaded state with two areas and results, and the error
  state;
- the dark theme;
- forced-colors emulation;
- a 320 CSS px viewport and a 200% zoom emulation.

The Playwright suite in `web/tests/` also covers:

- a keyboard-only run of the whole flow (focus the file input, add an area with
  the Add area button, edit the number inputs, wait for the debounced result and
  read it) with no mouse events (`accessible-interaction.spec.js`);
- 24x24 CSS px minimum target size for every button, input, disclosure summary
  and resize handle via `getBoundingClientRect` (`accessible-interaction.spec.js`);
- a visible focus indicator (computed outline or box-shadow) on every rendered
  interactive element (`accessible-interaction.spec.js`);
- no horizontal page overflow at 320 CSS px (`accessible-interaction.spec.js`
  and `accessibility.spec.js`);
- unit tests for the actionable error mapping (`web/tests/unit/errors.test.js`);
- a dogfood test that screenshots the results panel and measures key
  text/background pairs with our own CLI in flat mode, requiring 4.5:1 or better
  (`web/tests/dogfood.spec.js`). The current figures are recorded by that test
  and printed as contrast-pair annotations.

## Checklist

Legend for **Coverage**: **A** = automated, **D** = built into the design and
checked by the implementation, **M** = left for the manual audit.

| Success criterion | Level | How this UI meets it | Coverage |
| --- | --- | --- | --- |
| 1.1.1 Non-text Content | A | The canvas is `role="img"` with a label stating the image size, area count and overall result. The heatmap is decorative (`aria-hidden`) and its information is in the failing-regions tables. Status icons are `aria-hidden` because adjacent text carries the meaning. | A, D |
| 1.3.1 Info and Relationships | A | `main`, headed sections, `fieldset`/`legend`, a real `ol` for areas, `dl` for numbers and a `table` with `caption`, `th scope="col"` for regions. | A |
| 1.3.2 Meaningful Sequence | A | Source order is the visual order: settings, result, image, then the areas list. | M |
| 1.4.1 Use of Colour | A | Status uses icon + text + line style (solid/dashed/dotted), never colour alone. The selected area has `aria-pressed`, bold text and the visible word "selected". Staleness has a text note and a dashed border. Warnings and errors are text. | D, M |
| 1.4.3 Contrast (Minimum) | AA | Text pairs are checked with axe in light and dark themes and cross-checked with our own CLI flat-mode check (4.5:1 or better for the overall badge, pass/fail badges, buttons, selected area button and summary text). | A |
| 1.4.4 Resize Text | AA | Text uses relative units and the system font; the 200% zoom test requires no loss and no horizontal overflow. | A, M |
| 1.4.10 Reflow | AA | Single-column layout below 900 CSS px, wrapping controls and tables, and no horizontal page overflow at 320 CSS px. The image canvas is the only region allowed to scroll internally. | A |
| 1.4.11 Non-text Contrast | AA | Box outlines, drag previews, handle buttons and focus rings use two tones (black and white) so at least one is 3:1 against any image or theme background. Inputs and buttons have visible borders. | D, M |
| 2.1.1 Keyboard | A | Every action has a keyboard path: tab through real buttons and inputs; arrow keys move, Shift moves 10 px, Alt+arrow resizes, Delete removes. The Add area button creates an area without dragging. A focused handle can also be resized with the arrow keys. | A |
| 2.1.2 No Keyboard Trap | A | The keyboard-only test tabs from the file input through the settings and area controls to the result; no control traps focus. | A |
| 2.3.3 Animation from Interactions | AAA (targeted as good practice) | There are no non-essential animations; `prefers-reduced-motion: reduce` removes transitions and scroll animation. | D, M |
| 2.4.3 Focus Order | A | Focus follows the source order described above. | A |
| 2.4.7 Focus Visible | AA | Every interactive element gets a two-tone outline plus outer halo on `:focus`/`:focus-visible`. | A |
| 2.4.11 Focus Not Obscured (Minimum) | AA | Focus rings use an offset and outer halo; no sticky overlay covers the focused control. | D, M |
| 2.5.7 Dragging Movements | AA | Drawing, moving and resizing have non-drag alternatives: the Add area button, number inputs, arrow-key movement and Alt+arrow resizing. | A, M |
| 2.5.8 Target Size (Minimum) | AA | All buttons and inputs, the disclosure summaries and the eight resize handles are at least 24x24 CSS px. Handles are real buttons with a 24x24 bounding box. | A |
| 3.1.1 Language of Page | A | `<html lang="en">`. | A |
| 3.2.1 On Focus | A | Focusing a control does not change context or submit anything. | M |
| 3.3.1 Error Identification | A | Failures are in a `role="alert"` element and name the area or setting. | A |
| 3.3.2 Labels or Instructions | A | Every input has a visible label; related inputs are grouped with `fieldset`/`legend` or an ARIA group; help text is visible. | A |
| 3.3.3 Error Suggestion | AA | Known core errors are mapped to actionable text, for example "Area 2 extends past the right edge of the image; reduce the width to 100 or less." Unit-tested. | A |
| 4.1.2 Name, Role, Value | A | Canvas role and label; buttons, inputs, tables and lists have names and states; the selected area exposes `aria-pressed`. | A |
| 4.1.3 Status Messages | AA | Results use `role="status"` with `aria-live="polite"`; errors use `role="alert"`. Identical text is not rewritten, so rapid renders do not repeat announcements and the debounced result is announced once. | A, M |

## Design notes

- **Two-tone outlines** (`web/canvas.js`): every box is stroked dark and then
  light, sharing an outer edge. On a light image the dark stroke is visible; on
  a dark image the light stroke is visible. This avoids a single status colour
  having to contrast with arbitrary image pixels.
- **Two-tone focus** (`web/index.html`): a dark outline with a light outer
  box-shadow. In forced-colors mode both are replaced by the system `Highlight`
  colour.
- **Target size**: `.resize-handle` is a 24x24 button positioned with
  `clamp(12px, …%, calc(100% - 12px))`, which keeps it inside the stage and
  prevents narrow-viewport overflow. Pointer drags start from the real button;
  the keyboard can use Alt+arrows or the number inputs instead.
- **Status announcements** (`web/results.js`): `setBadge` and `setText` only
  write when the value changed, so the polite live region is not spammed by
  rendering during a drag.
- **Failing regions table** (`web/results.js`): each area lists its report
  regions as text (region number, position and size in image pixels, worst
  ratio, severity). The heatmap is decorative.
- **Errors** (`web/errors.js`): the core keeps CLI flag names; the page rewrites
  the known shapes into plain-language instructions. Unknown errors pass
  through unchanged.

## Manual audit (project owner)

These checks are deliberately left manual. Record the result and date here
before making any conformance statement.

### Keyboard only

- Use only Tab, Shift+Tab, Enter, Space and the arrow keys from page load to a
  finished result.
- Confirm the tab order is logical, there is no trap, and the two-tone focus ring
  is always visible and never hidden by the image or the areas panel.
- Move and resize a selected area with the arrow keys, Alt+arrows, and the
  number inputs. Delete with Delete.

### Screen reader (NVDA on Windows, Orca on Linux)

- The canvas image role announces the image size, number of areas and overall
  result.
- A result change announces once after the debounce, not once per drag frame.
- An overlap or invalid value announces immediately through the alert role.
- Navigate the areas list and the failing-regions table: captions, column
  headers, rows and the selected state must be understandable.

### 200% zoom

- Set browser zoom to 200% at a 1280 CSS px window. All controls remain usable,
  text is not clipped, and there is no two-dimensional page scrolling. The image
  may scroll inside its own region if it is larger than the viewport.

### 320 CSS px reflow

- At 320 CSS px width there is no horizontal page scrolling and no content is
  lost. Controls wrap instead of clipping. The image canvas may scroll inside
  its own region.

### Forced colors

- Enable Windows high contrast or Firefox forced colors. Borders, the selected
  area, focus rings and the status icon + text remain visible; no information
  disappears because a background color was forced.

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
