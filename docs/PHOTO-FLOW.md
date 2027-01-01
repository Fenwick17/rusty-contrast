# The photo flow

## State of the photo flow (as of 2026-12-22, `main`)

1. **Detection.** One "Find text" button always runs the model, and found lines
   become areas at once (overlapping ones are skipped and counted). The classical
   detector is "Search without the model" in the More menu. The
   classical flat-versus-photo check (`palette.flat_graphic`, top-16 colours
   cover at least 70%) classes every real photo in the corpus as flat, so it
   cannot route photos. Fixing the gate (slice 5c.2-2d) was never done.
2. **The model.** PP-OCRv6 tiny DBNet, ONNX, Apache-2.0, 1,780,590 bytes, run by
   onnxruntime-web 1.31.1 (MIT, single thread) in a module Worker. Honest download
   16.7 MB raw (about 4 MB with brotli). Opt-in consent dialog, progress, cancel,
   Cache Storage (name versioned `-v1`; no update path yet), a remove button,
   SHA-256 verified before storing. RTen is the documented fallback runtime.
3. **Boxes.** `boxes_from_map` in `text_model.rs`: threshold 0.3, box threshold
   0.6, **unclip ratio 1.2** (chosen by a pre-registered experiment; 1.5 was the
   PaddleOCR default), 8-connected components, line merge (horizontal gap measured
   against the shorter box), then **overlap resolution** (split at the midpoint of
   the shared strip; leave pairs with more than 50% overlap or boxes that would
   become too small). Hand-drawn areas are never touched.
4. **Colour estimate** (`text_colour.rs`, "Method C"). Top 8 colours in the box
   on a 5-bit grid; each must pass the `detect.rs` component and fill-ratio
   tests; scored as inside share minus ring share (ring = `max(4, round(0.3 x
   box height))`); candidates within 24 per channel of the ring median
   (background-like) or within distance 12 of the line from the ring median to a
   stronger candidate (blend) are removed. **High** needs score at least 0.05 and
   at least 2x the runner-up; **Low** if valid but the margin is smaller; **None**
   if no candidate is valid. The result carries up to two `candidates`.
   Very thin text (stroke depth at most 1) is High only when enough of its pixels reach the
   colour; otherwise it is Low with a note (thin fix 1, `docs/archive/THIN-FIX-1-RESULT.md`).
   The page passes the full frame, not a crop (the component-height cap is
   relative to the frame).
5. **UI behaviour.** High pre-fills the area colour with "Estimated from the
   image. Check it." Low shows a group "Possible text colours (low confidence)"
   with up to two buttons ("Option 1", "Option 2"); choosing one sets
   the colour with "Chosen from a suggestion. Check it." High with another candidate shows
   "Not right? Try #rrggbb", which swaps to it and back (`docs/DECISIONS.md` "The other possible colour"). A chosen colour stays an
   estimate (`estimated: true`) until "Confirm this colour" or typing. None leaves
   the colour not set. An area with no colour is UNVERIFIED and never counts as a
   pass. Hand-drawn areas start with no colour and auto-estimate after a 600 ms
   settle; typed colours are never replaced automatically. Overlapping areas are
   rejected with "Areas X and Y overlap...". "No text found" is never a pass.
   After every search, and while there are areas, one box asks the user to check the boxes,
   with an "Add area" button, the same as in the header (`docs/DECISIONS.md` "One name for adding an area"). Only the selected area is open as a card
   (`docs/DECISIONS.md` "Calmer layout").
6. **Outlined text.** The user ticks "This text has an outline, shadow or glow"
   on an area (`outlined` in code and files covers all three). It then never fails. It
   passes only in a typed or confirmed colour (not a suggestion) that passes at every distance from the
   letters, for letters of at least 24 px (`effect_not_needed`, `docs/OUTLINE-DESIGN.md` option C, whose
   FAIL missed its rule and is not shipped). Otherwise it is "CAN'T CONFIRM", with a message saying whether
   the fill would pass on its own or needs the effect. The page cannot detect these effects.
7. **Areas file** (`schema_version` 1, additive only): `colour` may be null;
   optional `colour_estimated`, `colour_suggested` and `outlined` booleans; optional `angle`; and
   optional `gradient` (`from`, `to`, `direction`), which takes the place of a colour. The page
   sends and saves only `threshold`: the other check settings are always the core defaults, and old
   files' values for them are ignored (`docs/DECISIONS.md` "Advanced settings removed").

8. **Gradient text** (`text_finder.rs`, decision "Gradient text"). The finder
   reads all of the text from what stands out in the area and follows its colour
   along the letters, so text is compared with the background next to it and
   never with itself. `estimate_area_colour` tries it first (a clear answer is
   High) and Method C is the fallback. The page sends `estimated: true` for a
   colour it estimated; such an area is confirmed only when the text was clearly
   found, and is otherwise "CAN'T CONFIRM" with a reason (`too_close_to_call`,
   `text_not_separated`, `steep_gradient`, `looks_outlined`), except that a plain
   fail stands when the text was not found. Steep gradients (more than 12 levels
   over 4 px) are never confirmed. The page can take a typed gradient ("Set gradient colours").
   **Typed gradients work for large letters only** (at least 64 px tall in the image; smaller is
   "CAN'T CONFIRM", `gradient_text_too_small`): every registered rule held on 2026-12-21
   (`docs/archive/GRADIENT-TYPED-LARGE-RESULT.md`). Core, WASM, CLI, areas file and page
   (`docs/archive/GRADIENT-TYPED-LARGE-PAGE.md`) are built. Typing gradients at every size failed twice and stopped (see the rejected list).
   A gradient found from an estimate is shown as two colours and a "weakest part" sentence, never
   as one colour; "Not a gradient: use one colour" changes only the display (`docs/archive/GRADIENT-G2-RESULT.md`).
   When clouds or other things stand out too, the one colour that forms a clean line
   of letters is the text and the rest is background (decision "Text on a sky").
   When the only line of letters has a drop shadow, its colour is still the estimate, but the
   result stays "CAN'T CONFIRM" ("Shadow mistaken for an outline" in `docs/DETECTOR-EVAL.md`;
   adopted by Adam although it missed one part of its rule).
   **Known gap, wrong PASS:** close lines in different colours can give a wrong pass (178 of 800
   drawn boxes); see "Text from a neighbouring line" in `docs/DETECTOR-EVAL.md`.

8b. **Explained results** (decision "Explaining results on the page"). A FAIL row says why
   ("Fail: 45.76% of the background next to the text is below 4.5:1 (at most 5% may be).");
   the ratio on the row is labelled "typical" (the median). An estimated colour that looks
   outlined offers "Confirm this colour", which makes it a typed colour. Ratios are cut down to two
   decimals, never rounded up. A typed colour over 40% of its box says why it is "CAN'T CONFIRM".
   Every measured result the core marks `unverified` reads "CAN'T CONFIRM"; UNVERIFIED is only for
   an area with no colour or no result yet. A small FAIL of very thin typed text keeps its verdict
   and gets a note to check by eye (`thin_text_fail`). "Worst single pixel" (`worst_ratio`) does
   not decide the result; the page never measures its own overlay (`docs/OVERLAY-MEASURE-CHECK.md`).

9. **Hidden letters.** With a typed or confirmed colour, a pass becomes "CAN'T CONFIRM"
   (`letters_may_be_hidden`) when something of that colour is far thicker than the strokes
   of the text (decision "Letters hidden by their own colour"). Since 2026-12-24 the text the finder found is checked the same way,
   also for an estimated colour. A shape at most 10% of the tallest
   letter, such as a dot, does not count (thin fix 2a, `docs/archive/THIN-FIX-2A-RESULT.md`).

10. **Rotated areas** (`docs/ROTATION-DESIGN.md`). Core and WASM take an optional `angle` (slice
   1). The areas file (still `schema_version` 1) and the CLI `--area` sixth field carry it (slice
   2). The page (slice 3) has a rotate handle, an "Angle (degrees)" field and the `[` and `]`
   keys (placeholders until Adam's NVDA and Orca test), announces key turns, and estimates and
   checks overlap for turned areas. Drawing still makes an upright box. Slices 1 to 3 are merged
   (PR 65 to 67). Slice 4 (turned boxes from the detector) failed two registered rounds and is not adopted; see
   docs/archive/ROTATED-BOXES-DESIGN.md. The `[` and `]` keys still need Adam's manual NVDA and Orca test.

On the page an area still holds one colour. Text in several colours is found as a whole when
the colour is estimated. With a typed colour, a second colour counts as text only
when the finder clearly separates the text; otherwise it is measured as background.

## Measured performance (shipped configuration)

Corpus: 17 images, 42 labelled lines. "Correct" means every RGB channel within 16 of the truth.

- **Finder plus Method C, as the page works** (`cargo eval-detect --gradient --real`, 378 boxes: the
  42 lines at several box sizes): High right 319, High wrong 5, not High 54.
- **Method C alone, 42 model boxes:** 33 High (32 correct; the wrong one is `cursive-overlap.jpg`
  line 1, which the finder reads right), 8 Low (5 correct), 1 None.
- **Verdicts on the 1,200 drawn checks** (gradient, sky and patch sets; `docs/archive/HIDDEN-LETTERS-READING.md`,
  unchanged by every fix since):

  | | Right PASS | Right FAIL | Wrong PASS | Wrong FAIL |
  |---|---|---|---|---|
  | True colour typed | 372 | 405 | **6** | 12 |
  | Estimated colour | 348 | 561 | 0 | 16 |

  The rest are "CAN'T CONFIRM", have no High colour, or are right for the wrong reason. The close-lines
  gap above is a separate set and is not in this table.
- **Known wrong verdicts and colours, not fixed:** the close-lines wrong PASS; a wrong PASS when bars of nearly the
  text's colour behind the letters count as strokes (4 of 14 known boxes, `docs/archive/SURE-HIDDEN-FOUND-ADOPT-RESULT.md`); a PASS or FAIL on
  outlined text that the user did not tick; a wrong FAIL with a typed colour on hairline strokes of
  about 1.2 px and less (`docs/THIN-SWEEP.md`); three background defects with `should_panic` tests
  (`docs/BACKGROUND-AUDIT.md`); a wrong High colour on 60 px hairline text (`docs/archive/THIN-FIX-1-RESULT.md`).
- Method C alone is wrong or missing on `photo-contrast-small.jpg` lines 1 and 2 (black outline beats
  the white fill), `photo-text-cyan.jpg` line 1 (cloud colours), and `photo-contrast-1.jpg` line 2
  (None: the model box covers only part of a huge letter; the finder reads it; see next candidate 5).
- Of 9 Low or None lines on the first 40, the truth was the first candidate on 5 and the second on 3.
  That is why the page offers two suggestions.
- Local-only checks: a stock lake photo with five text lines went from 2 of 5
  colours at the start to 4 of 5; the script line "not to escape life," between
  two headline lines still gets no colour. The black "A very" line is Low (the
  right colour is the best guess).

**Near-invisible text (accepted detection gap).** Text that blends into the picture
can be missed by the model. This is accepted as long as the page prompts the user to add
the box ("If text was missed, add an area..." with "Add area" after every search). Do not start
detector work for it unless that prompt is removed or a real image shows it failing.

**Box sensitivity (known safety hole).** Moving the box a few percent can flip
an answer. Over 360 perturbed boxes (`docs/DETECTOR-EVAL.md` "Box robustness") the
estimator gives 6 wrong High answers, all on the four hard lines above. The
hand-found case: `photo-contrast-small.jpg`, box `x=355 y=86 w=156 h=44`, returns
High `#030305` (the black outline); truth is `#fffdff`. Correct High lines stay
correct or drop to Low when the box moves; they do not turn wrong.

## Experiments tried and rejected (do not re-run them)

Every experiment was pre-registered in `docs/DETECTOR-EVAL.md` before running.
None of these is in the shipped code.

- Classical-edge detection, ocrs (CC-BY-SA model), paddle-small (size), a hybrid
  large-text refinement (broke a small-text image, lost held-out).
- Colour Method B (median of pixels furthest from the background): picks the
  outline on outlined text, nine wrong High answers.
- D1 ring clean-up (excluding other lines' boxes): helps (33 of 37) but gave a
  wrong High. D2 edge crispness: no gain. D3 and D3' enclosure (fill versus
  outline) never fired because thin outlines leave too much background in the
  band. Method E (D1 plus D3') and the combined Method D were rejected.
- Unclip 1.0 (cuts text on `photo-contrast-6.jpg` line 3) and 0.84 (cuts more and
  one wrong High).
- Method H (agree across three boxes): 4 wrong High remain because the outline
  wins consistently.
- Confirming steep gradients (two registered rounds, 4 false passes each). The
  fallback ships: never a pass or a fail.
- Typed gradients at every size (G1 and G1b): no wrong PASS, but too few readable boxes with small
  letters pass (72.5%, then 70% on held-out text; 90% needed). Last in 9433e50 and 6ba2c71.
- Rule S, relaxing the 40% text-share limit: 4 false PASS (`docs/CONFIRM-LIMIT-NOTE.md`).
- 2A (one colour comparison) and 1B (blurred strokes): too few wrong FAILs removed
  (`docs/archive/BACKGROUND-FIX-DESIGN.md`).
- Thin fixes 2b and 2c (2 new wrong High), 4c (1 new wrong FAIL) and 3 (2 right FAILs lost on held-out
  pictures): `docs/archive/THIN-FIX-2-RESULT.md`, `docs/archive/THIN-FIX-4C-RESULT.md`, `docs/archive/THIN-FIX-3-RESULT.md`.
  Fixes 3 and 4 have stopped.
- Method J (raise the High bar) and K (outward walk to detect outlines): see
  below.

**Open decision, evidence in `docs/DETECTOR-EVAL.md` "Wrong High fixes":** J with
score floor 0.05 and margin 3x cuts wrong High from 6 to 1 over the stress set
and fixes the named hand-found box. The one that remains is `photo-text-cyan.jpg`
line 1 with the box grown 12%. It costs four model-box High answers
(`flat-contrast-outline-1` 1, `photo-contrast-outline` 2,
`photo-contrast-people-outline` 2, `photo-contrast-people` 1), and in all four the
truth is already the top candidate, so each becomes one click as "Best guess". It
missed its own pre-registered "at least 28 correct High" rule by one (27), so
adopting it is a product decision made outside that rule, to be recorded as such.
Method K did not fix the outline cases. Recommended, not yet done: adopt the 3x
margin in `contrasty-core` once Adam has tested real images.

## Next candidates (in the order Adam and the planner discussed)

1. Adam tests 10 to 15 of his own real thumbnails and overlays and records, per
   image: lines found, lines missed, colour right first try, right after one
   click, wrong confident colour, and the text style (outline, script, slanted,
   shadow, game art). Issues found this way are the work queue. Start from a
   reproduced real failure, not from a new method idea.
2. Adopt the 3x margin (above).
3. Done 2026-12-26: the "other possibility" after a High estimate (`docs/DECISIONS.md` "The other possible
   colour after a High estimate").
4. Done 2026-12-26: an area that is "Not run" says why (`docs/DECISIONS.md` "Why an area is "Not run"").
5. Detection gaps: very low-contrast text the model does not see
   (`photo-contrast-1.jpg`: recoloured red, the same large letters are found in full, so size is
   not the cause; `docs/RUN-LOG.md` "2026-12-12: text missed on `photo-contrast-1.jpg`"), script text
   between large headline lines (the neighbouring line's letters sit inside the
   box). A contrast-enhanced second detection pass was proposed but never run.
6. Outline and shadow, reopened in `ROADMAP.md`: such text never gets a FAIL and
   rarely a PASS (none of the 12 real areas checked), and most real thumbnails have these effects.
7. Mixed-colour test image: `colours.toml` supports an optional per-line
   `line_fills` array and the eval tool reads it, but the web manifest unit test
   and the CLI truth test do not yet. Finish that before adding a multi-colour
   corpus image.
8. Possible later: a "show where this colour matches" highlight for suggestions
   (needs a text alternative); estimating on several slightly inset boxes was
   tried (Method H) and is not enough alone.
9. Still open from earlier: fix the flat-versus-photo gate (5c.2-2d); a cache
   update path for the model; the site builds for Netlify (`netlify.toml`, README
   "Publishing"), and compression of the `.wasm` still needs a check once deployed;
   report export; fix suggestions; APCA toggle; an optional PWA; the manual
   NVDA/Orca audit (including the rotate keys `[` and `]`); rotated areas slice 4
   (detector oriented boxes) failed two registered rounds and is stopped; tighten the
   `.cargo/mutants.toml` exclusion so it names the function or mutation.
   Public launch and SEO, blocked on a domain: `ROADMAP.md` "Public launch and search (later)".
