# Rotated areas: design

Status: design only. No code, tests or experiments have been written for it.
Goal: let a user rotate an area box so that slanted text is measured on its own
pixels, not on the background corners an upright box picks up.
Adam's decisions of 2026-12-15 are built in below and listed in section 7.

## 1. Data model

- `angle` is in degrees, clockwise on screen (y points down), and turns the box
  about its centre `(x + w/2, y + h/2)`.
- `x`, `y`, `w` and `h` stay the **unrotated** box. At angle 0 the area is
  exactly today's box, and moving or resizing works in the box's own frame.
- Range follows Photoshop's Free Transform (section 3): -180 to 180, with
  -180 treated as 180. The interface uses whole degrees. The angle is stored as
  an ordinary number, so decimals can be added later without a format change.
- Areas file: stays at `schema_version` 1. Each area gets an optional `angle`
  (a number, in degrees), added the same additive way as `colour_suggested`. A
  missing `angle` means 0 and loads exactly as today. `angle` is saved only when
  it is not 0, so files with no rotation are unchanged.
- Validation: when `angle` is present it must be a finite number from -180 to
  180. Anything else, such as a string, `null` or 200, gets a clear error naming
  the area, in the same style as the existing `outlined` error: "Area 2 has an
  angle of 200. Use a number of degrees from -180 to 180."
- How today's loader behaves (`web/areas-file.js`): it reads only the area
  fields it knows (`x`, `y`, `width`, `height`, `colour`, `colour_estimated`,
  `colour_suggested`, `outlined`) and ignores any others. An older page that
  opens a file with an `angle` therefore measures the upright box without a
  warning. This is accepted as part of the additive approach. The WASM request
  structs use `deny_unknown_fields`, so a new page talking to an old `.wasm`
  fails loudly rather than silently.
- The report gets an optional `angle` on `AreaBox`, left out when it is 0.

Every place an area is read or written:

| Layer | Places |
|---|---|
| core `flat.rs` | `FlatArea`, `validate_areas`, `areas_overlap`, `classify_area`, `area_pixels`, `check_area`, `check_estimated`, `measure`, `measure_found`, `measure_one_colour`, `analyse_flat`, `check_flat_again`, `not_measured`, the band map that feeds the heatmap |
| core, other | `report.rs` (`AreaBox`, `build_flat_report`), `memory.rs` (`AreaMemory` question keys must include the angle), `pixel_grid.rs` (`Grid::new`, `overlaps`), `text_finder.rs` (`estimate_area_colour`), `text_colour.rs` (`estimate_text_colour`), `detect.rs` (`candidate_lines_in_region`, `region_has_accepted_line`, `line_colour`), `text_model.rs` (`ModelBox`, later), `lib.rs` re-exports |
| wasm `lib.rs` | `parse_request` (`FlatRequest`, `AreaRequest`), `analyse_flat`, `estimate_text_colour`, `detector_boxes` (later) |
| web | `state.js` (all geometry, `HANDLES`), `canvas.js` (draw, move, resize), `main.js` (`buildRequest`, `rebuildList`, `handleAreaInput`, `renderBoxes`, `renderHandles`, `handleBoxKeydown`, `addArea`, `drawAreaCrop`, save and load), `areas-file.js` (`buildAreasFile` writes `angle` when not 0, `parseAreasFile` reads and validates it), `core-worker.js`, `find-text.js` (`areasOverlap`, `freeRect`), `detector.js`, `detector-ui.js`, `results.js`, `errors.js` |
| CLI | `area.rs` (`parse_area`), `args.rs` (`--area`), `main.rs` (`run_flat`), `output.rs`, `examples/visual_check.rs` (outlines, crops, sweeps) |

## 2. Core

**Which pixels are inside.** Take the rotated box's axis-aligned bounds,
clipped to the image. A pixel is inside when its centre `(px + 0.5, py + 0.5)`,
turned back by `-angle` about the box centre, gives local `(u, v)` with
`|u| <= w/2` and `|v| <= h/2`. A new `AreaMask { bounds, inside: Vec<bool> }`
carries this. At angle 0 every pixel of the box is inside and `bounds` is the
box, so the mask adds nothing.

**Two pixel sets (decision 1).**

Is the flat analysis only colour distance and a pixel radius? **No.** Only
the fallback, `classify_area` in `flat.rs`, works that way: text is within
`text_tolerance` per channel of the area colour, and edges are non-text pixels
within `edge_radius` (Chebyshev) of a text pixel. Before that fallback,
`check_area` asks the text finder, and the finder's answer decides the
measurement:

```rust
let found = (finder.in_image(None, memory).ok())
    .filter(more_text)
    .or_else(|| finder.starting_from(area.colour).ok().filter(more_text))
    .and_then(|found| {
        let checked = measure_found(frame, area, &found, config)?;
```

`measure_found` then takes every pixel's class from the finder:

```rust
let pixels: Vec<Pixel> = (found.text.iter().zip(&found.compare_with))
    .map(|(&is_text, &compare_with)| match compare_with {
        _ if is_text => Pixel::Text,
        Some(colour) => Pixel::Background(colour),
        None => Pixel::Edge,
    })
```

`check_estimated` and the hidden-letters check (`finder.has_solid_patch`) use
the finder as well. The finder assumes horizontal text (`text_finder.rs`):

```rust
/// A line of letters has at least this many shapes over this share of the
/// area's width.
const LINE_SHAPES: usize = 3;
const LINE_WIDTH: f64 = 0.50;
```

So the design is:

- **The one-colour path** (`classify_area`) classifies the **original** pixels
  inside the mask directly. It uses no copy and no mapping.
- **The finder paths** (finder-first measurement, `check_estimated`,
  `has_solid_patch`, and the estimator) run on an **upright copy**. The copy
  takes the nearest source pixel for each of its pixels, so it makes no new
  colours. The component-height cap, which is relative to the frame, gets the
  **original frame's** height, not the copy's. Copy pixels whose source is
  outside the image are marked outside.
- **Mapping back.** The contrast is always measured on original pixels; nothing
  measured is resampled. On the finder paths, each original pixel inside the
  mask takes `text` and `compare_with` from the copy pixel its centre falls in:
  local `(u, v)` goes to copy pixel `(floor(u + w/2), floor(v + h/2))`.
- **Edges at the mask boundary.** Only pixels inside the mask can be text,
  edge or background. On the one-colour path the edge radius is applied only
  among inside pixels: a text pixel just outside the mask makes no edge inside
  it and is not measured. This is today's rule at the box edge, so angle 0 is
  unchanged. On the finder paths, edges are the copy's `compare_with = None`
  pixels, mapped back. A letter cut by the slanted edge leaves its blended
  pixels inside counted as background, as an upright box does today.

**Each part:**

- Heatmap: the frame-sized band map is filled only for inside pixels, so pixels
  outside the rotated box stay `BAND_NON_TEXT`. `render_flat_heatmap` is
  unchanged.
- Estimator box and ring: the ring is the same box grown by
  `max(4, round(0.3 x h))` on all four sides in its own frame, minus the box,
  clipped to the image, and copied upright with it. `h` is the unrotated height.
- Palette: the estimator's in-box top-8 colours come from the upright copy.
  The whole-image `dominant_colours` call is unchanged.
- Crops (page and `visual_check`): crop the axis-aligned bounds and draw the
  rotated outline on top.
- Overlap: if both angles are 0, keep today's integer test, so touching areas
  still do not overlap. Otherwise use the separating-axis test on the two sets of
  four corners. Two boxes overlap only if they share area, so touching edges and
  corners are allowed, using a fixed 1e-9 tolerance. The web's `areasOverlap`
  uses the same rule.

**At angle 0** no copy is made, and every result, report JSON byte, heatmap
byte, region and warning must be identical to today. The parity tests in
section 5 hold this.

## 3. Interface

The model is Photoshop's Free Transform: a rotate handle on the canvas, a typed
angle field and keyboard shortcuts.

- **What Photoshop does, as far as it can be checked.** Adobe's help for
  Photoshop Elements gives the typed rotation range as -180 (anticlockwise) to
  180 (clockwise). Adobe's Photoshop help says only "enter degrees" and that
  Shift while dragging snaps to 15-degree steps. No Adobe source states the
  decimal precision, so this design uses whole degrees in the interface
  (decision A).
- Drawing still makes an upright box (angle 0).
- **Rotate handle:** a ninth handle, at least 24 x 24 px, outside the middle of
  the top edge. Dragging it turns the box about its centre in whole degrees, and
  Shift while dragging snaps to 15-degree steps. Like the resize handles, it has
  `tabIndex=-1`.
- **Angle field:** in "Position and size" (`type=number`, `min=-180`,
  `max=180`, `step=1`, the label "Angle (degrees)"). This is the main
  keyboard route and works without the drag (WCAG 2.5.7). An entry of -180 shows
  as 180 after it is applied. Values outside the range get an inline error.
- **Shortcuts (placeholders):** `[` and `]` turn the box by 1 degree, and with
  Shift by 15 degrees, only while the area box itself has focus. Arrow keys still
  move it. Adam will test them with NVDA and Orca by hand later. That test does
  not block any slice.
- **Focus:** rotating never moves focus. Typing in the field keeps focus in the
  field.
- **Overlaps (decision 5):** a rotation that makes boxes overlap is allowed. The
  existing "Areas X and Y overlap..." message is shown and the check does not
  run. A rotation that would push the box out of the image follows today's rule
  for moves.
- **Announcements:** debounced in the same way as moves and resizes, because
  holding a key repeats.
- **What a screen reader hears:**
  - after a rotation: "Area 2 rotated to 30 degrees." When it causes an
    overlap, the overlap message follows.
  - the area box's name: "Area 2, x 10, y 20, 100 by 40, rotated 30 degrees"
    (the rotated part is left out at 0)
  - the angle field: "Angle (degrees)", in Area 2's group, with the description
    "Or press [ and ] while the area is focused. Shift turns by 15 degrees."
  - the canvas label adds "1 rotated area" when there is one
- **320 px:** the angle field wraps in the position grid. The rotate handle is
  kept inside the stage by flipping it to the bottom edge when the top is
  clipped. Nothing scrolls sideways.

## 4. Detector: a later, separate slice (decision 6)

Update 2026-12-25: the full design of this slice is in [ROTATED-BOXES-DESIGN.md](archive/ROTATED-BOXES-DESIGN.md), which replaces the outline below.

For now the detector makes only upright boxes. Later:

- `boxes_from_map` fits an oriented box to each connected component (the
  minimum-area rectangle, or second moments) and `ModelBox` gains `angle`, which
  defaults to 0.
- Unclip grows the oriented box by the same distance on all four sides in its own
  frame. The ratio stays 1.2.
- Line merge joins only boxes whose angles differ by 5 degrees or less and whose
  centres line up in the rotated frame. `clamp_box` drops the angle if clipping
  would change the shape.
- Overlap resolution uses the separating-axis test and splits along the box's own
  axis. It still leaves pairs with more than 50% overlap alone.
- This needs its own pre-registered experiment in `docs/DETECTOR-EVAL.md`.
  Upright text must give exactly today's boxes, and the detection scores must not
  drop.

## 5. Tests

Expected values are worked out by hand, never taken from the tool's own output.
No corpus image has slanted text (decision 7), so the core fixtures are images
generated in code. Adam adds real rotated images later.

- **45-degree mask count:** in an 8 x 8 image, box `x=2 y=2 w=4 h=4`, centre
  (4, 4). At 45 degrees a pixel is inside when `|dx| + |dy| <= 2√2 ≈ 2.83`. That
  gives the 12 pixels at offsets (±0.5, ±0.5), (±0.5, ±1.5) and (±1.5, ±0.5). No
  pixel centre lies on the edge. The mask must hold exactly these 12 pixels.
- **45-degree measurement:** in a 20 x 20 image, box `x=4 y=4 w=12 h=12`, centre
  (10, 10), angle 45, default config (`text_tolerance` 12, `edge_radius` 2).
  Inside means `|dx| + |dy| <= 6√2 ≈ 8.49`, so 36 pixels per quadrant
  (`i + j <= 7` for offsets `i + 0.5`, `j + 0.5`): **144** in all.
  - Paint the 4 centre pixels (offsets ±0.5, ±0.5) black `#000000`, which is the
    area colour. These are the **4 text** pixels.
  - Paint the other inside pixels white. The edge pixels are the white pixels
    within Chebyshev distance 2 of a text pixel. That is the 6 x 6 block of
    offsets -2.5 to 2.5, all inside the mask, minus the 4 text pixels:
    **32 edge** pixels. That leaves **108 background** pixels (144 - 4 - 32).
  - Paint every pixel outside the mask `#777777`. Its luminance is about
    0.1845, so against black it would give 4.69:1. A leaky mask therefore shows
    as a worst ratio below 21.
  - Expect a text pixel count of 4, a background pixel count of 108, and a
    worst and median ratio of 21:1 (white against black,
    `(1 + 0.05) / (0 + 0.05)`).
  - One solid colour gives the finder no extra text (`adds_text` is false), so
    the one-colour path measures this. The test asserts that too.
- **30-degree bar:** generate a slanted bar of one text colour on one background
  colour, with a 20 x 4 box at 30 degrees around it. List the inside pixels by
  hand from the inequality above, and place the box so that no pixel centre lies
  within 0.05 px of an edge. The upright copy must give the bar colour, and the
  ratio must match a hand-computed WCAG value.
- **Thin strokes:** generated images of three 2 px wide strokes of one colour,
  such as `#1a4bd6` on white, laid out as a line of letters along the local
  u-axis. Box angles 10, 20 and 30 degrees. The estimator on the upright copy
  must return the stroke colour exactly: the copy only copies existing pixels,
  so the answer is the painted colour, with no arithmetic. A throwaway geometry
  check (not committed) over 20 sub-pixel placements found that a nearest-pixel
  copy **thins 2 px strokes to 1 px in some columns but never breaks them**,
  and **does break 1 px strokes**. The finder's stroke tests may still reject the
  thinned strokes, so this test can fail. If it does, or for hairline text, the
  alternative is a copy at twice the size, still nearest-pixel and so still
  with no new colours, where every pixel size the finder uses is doubled to
  match. See open question F.
- **Height cap:** for a small box in a tall frame, the upright copy's estimate
  uses the frame height (a hand-built case where the two heights give different
  answers).
- **Angle 0 parity:** for every existing flat-check and estimator fixture, an
  angle-0 request gives byte-identical report JSON and heatmap.
- **Overlap:** two hand-placed boxes 0.5 px apart along the separating axis do
  not overlap; the same pair 0.5 px closer does; a pair touching only at a corner
  does not.
- **Areas file unit tests** (`node --test`):
  - a missing `angle` loads as 0
  - `angle: 0` loads as 0
  - a valid angle such as 30 loads as 30, and -180 loads as 180
  - a non-number (`"30"`, `null`, `true`) gives the error naming the area
  - out-of-range values (-180.5, 181, and `1e309`, which parses as Infinity)
    give the error naming the area
  - a round-trip: areas at 0 and 30 save with `angle` only on the second, stay
    at `schema_version` 1, and load back unchanged
- **Playwright:** rotate by handle (and Shift), by the field, and by `[`, `]`
  and Shift; the focused element stays the same; the announcement text; a
  rotation into overlap shows the message; 320 px with no sideways scroll; save
  and load.
- **axe:** angle 0, rotated, rotate handle hovered, focused box, invalid angle,
  overlap message, and 320 px.
- **Mutation scope:** the changed core files (`flat.rs`, `report.rs`,
  `memory.rs`, `pixel_grid.rs`, `text_finder.rs`, `text_colour.rs`,
  `detect.rs`, and later `text_model.rs`) in the existing workflow, with 0
  missed and no new exclusions.

## 6. Slices, in order

| # | Slice | Done when | Main risk |
|---|---|---|---|
| 1 | Core: `angle` on `FlatArea` and `AreaBox`, the mask, the upright copy for the estimator, original-pixel measurement, ring, band map, overlap, memory key; WASM request | Definition of done steps 1 to 5; mask-count, square, bar, thin-stroke, height-cap and parity tests pass; mutation run 0 missed; `cargo eval-detect --gradient --real` unchanged | On the finder paths, mapping the copy's `text` and `compare_with` back to original pixels misclassifies pixels at letter edges; thinned strokes in the copy fail the finder's stroke tests |
| 2 | Areas file and CLI: optional `angle` at `schema_version` 1 (saved only when not 0, validated on load), the optional sixth field on `--area`, rotated outlines in `visual_check` | Areas-file unit tests and round-trip; CLI tests | An older page silently measures a rotated area as upright |
| 3 | Web: handle, angle field, keys, announcements, overlap message, 320 px | Unit geometry tests; Playwright; axe 0 violations; `cargo web-test` | Focus or announcements break when boxes re-render; the handle clashes with resize handles |
| 4 | Detector oriented boxes (later, separate) | Pre-registered experiment passes; upright boxes identical; additive `detector_boxes` JSON | Noisy angles on short or upright lines; merge and overlap get harder |

## 7. Decisions and open questions

Decided by Adam on 2026-12-15:

1. The estimator uses an upright nearest-neighbour copy with the original
   frame's height for the cap; the contrast is measured on the original pixels
   inside the rotated box. The interaction is like Photoshop: handle, typed
   field and shortcuts.
2. Range as Photoshop's Free Transform; -180 and 180 are the same.
3. `[` and `]` (Shift: 15 degrees) are placeholders, active only while the box
   has focus. The angle field is the main keyboard route.
4. The areas file stays at `schema_version` 1 with an optional `angle`, saved
   only when it is not 0 (revised the same day).
5. Rotations that cause overlap are allowed and show the existing message.
6. No rotated boxes from the detector for now; slice 4 stays later.
7. No corpus image has slanted text; the core uses fixtures generated in code.

A. Decided: whole degrees in the interface (field, handle snap, `[` and `]`,
   Shift 15); stored as an ordinary number so decimals can come later.
C. and D. Removed: they no longer apply.

B. Treated as non-blocking: `[` and `]` stay as planned, and Adam tests them
   with NVDA and Orca by hand later.

Follow-up, not decided by Adam: say why an area is NOT RUN, for example
"NOT RUN: Area 2 overlaps Area 3", instead of "No result yet." It matters more
now that a rotation may cause an overlap. This is next candidate 4 in
`CLAUDE.md`.

Still open:

F. If the thin-stroke test fails, or hairline (1 px) text must be read, should
   the upright copy be made at twice the size with the finder's pixel sizes
   doubled? This is not needed before slice 1 starts.

## Recommendation

Build slices 1 to 3 in that order and leave slice 4 until real images show
that slanted text is common. In slice 1 the riskiest step is giving the original
pixels their text or background class from the upright copy. It needs the
generated bar fixture and the angle-0 parity tests before anything else in the
slice, because those prove the change cannot alter a result anyone gets today.
Question F is answered by slice 1's thin-stroke test; no open question blocks starting.
Estimate: slice 1 touches about 9 files (7 core, 1 WASM, plus tests), slice 2
about 5 (`areas-file.js`, 4 CLI files), slice 3 about 8 (`state.js`,
`canvas.js`, `main.js`, `find-text.js`, `index.html`, CSS, and 2 or 3 test
files), and slice 4 about 3 (`text_model.rs`, the WASM `lib.rs`,
`DETECTOR-EVAL.md`). That is roughly 25 files in total, or about 22 without the
detector slice.
