# Turned boxes from Find text: design

Written 2026-12-25. **Tried and not adopted (2026-12-25): both rounds of the experiment failed**, because the model's shape leans on some words. The code was taken out and the app draws upright boxes. There is no round 3. Approved by Adam and registered on 2026-12-25 in [DETECTOR-EVAL.md](../DETECTOR-EVAL.md), "Turned boxes from Find text". Where that text differs from section 8, it wins. This is slice 4 of [ROTATION-DESIGN.md](../ROTATION-DESIGN.md), and replaces the outline in its section 4.

**Why now.** Adam reported from real use that Find text finds slanted text but draws an upright box, which has to be turned by hand. How common slanted text is has not been counted. No example picture was supplied for this document.

## Summary

- **Yes, Find text can draw turned boxes.** The model's output already contains the slant. Our code drops it when it takes the upright bounds of each shape.
- The method is the one PaddleOCR uses: the smallest rotated rectangle round each shape. It needs no new model, download or dependency.
- **Level text must keep exactly today's boxes.** A shape is turned only when it passes four tests. All others go through today's code unchanged.
- The page can already show, estimate and check a turned area. From reading the code, it needs almost no change.
- **Main limit:** an area's box must fit inside the image *before* it is turned. Some slanted lines near an edge cannot meet that, and keep today's upright box (section 4).

## 1. How boxes are made today

`boxes_from_map` in `text_model.rs`:

1. Mark every map pixel with a probability above 0.3.
2. Join marked pixels that touch, diagonals included, into shapes (components). Drop a shape whose mean probability is under 0.6 or that is one pixel wide or high.
3. Take the shape's **upright bounds**. This is where the slant is lost.
4. Grow the box on every side by `w x h x 1.2 / (2 x (w + h))` map pixels (unclip), and scale it to the image.
5. Drop boxes under 3 px, over 90% of the image, or more than 50 times longer than wide.
6. `merge_lines`: join boxes whose vertical centres are within half the taller height and whose gap is at most 1.5 times the shorter height.
7. `clamp_box`: cut at the image edge.
8. `resolve_overlaps`: split a small overlap at its middle. Leave the pair alone if the overlap is over 50% of the smaller box, or if a box would become too small.
9. Sort by `y`, then `x`.

**What this does to slanted text** (worked out, not measured). For a line 600 px long and 60 px high:

| Slant | Upright box | Share of it that is the line |
|---|---|---|
| 5 degrees | 603 x 112 | 53% |
| 30 degrees | 550 x 352 | 19% |

- The rest of the box is picture away from the text. This can hide a failure: on one drawn line at 45 degrees, 5.9% of the background near the letters fails but only 1.64% of the whole box, so it passed ("Big boxes hide failures on tilted text" in [DETECTOR-EVAL.md](../DETECTOR-EVAL.md)).
- Two such lines 80 px apart get overlapping boxes from about 3 degrees. At 5 degrees step 8 splits them, which can cut letters. At 10 degrees the overlap is over 50%, so it stays, and the page skips one of the lines.

## 2. The smallest rotated rectangle

PaddleOCR's `db_postprocess.py` (read 2026-12-25) calls OpenCV's `minAreaRect` on each shape, grows the result by `area x ratio / perimeter`, and fits a rectangle again. The growth is the same formula as ours.

The same in plain Rust, in `contrasty-core`:

1. Take the corners of the shape's pixels and convert them to **image pixels**. The map is scaled slightly differently across and down (1280x720 becomes 960x544), so an angle measured in the map would be a little wrong.
2. Find their convex hull. The first and last pixel of each row are enough.
3. The smallest rectangle always has a side along a hull edge. Try each edge and keep the smallest area; on a tie, the smallest turn.
4. The angle is that of the **long side**, clockwise on screen, over -90 and up to 90 degrees. Round it to whole degrees, as the page's Angle field uses.
5. Work out the width and height again **at the rounded angle**. Rounding alone would move the end of a 900 px line by up to 4 px.

**Upside-down text** gives the same rectangle as upright text, so it gets the same angle. The rectangle covers the same pixels either way.

## 3. When a shape is turned

A shape gets an angle only when all four hold. The constants are fixed before any run.

| Test | Constant | Why |
|---|---|---|
| Slant is at least | 5 degrees from level **and** from vertical | Smaller slants are close to the noise of a short shape |
| Long side is at least | 24 map pixels | A 2 px bump at one end of a 24 px shape tilts it by 4.8 degrees, still under 5 |
| Long side is at least | 3 times the short side | A nearly square shape has no clear direction |
| Turned rectangle is at most | 0.85 of the area of the upright one | A real slant saves much more: at 5 degrees a 3:1 bar gives 0.78. A letter that sticks out saves little |

- **Level:** long enough, but under 5 degrees. It goes through today's code.
- **Undecided:** too short or too square to tell, such as "a" or "to". It goes through today's code, unless it joins a turned line (below).
- **If no shape in the image is turned, only today's code runs.** That is what keeps results for level text identical.

### Steps for turned shapes

- **Unclip.** The same formula and ratio (1.2), using the turned rectangle's own width and height. It grows all four sides in the box's own frame. The box is much tighter than today's, so a cut letter is more likely; the experiment checks this.
- **Size limits.** Step 5 above, using the turned box's own sides.
- **Line merge.** Two turned boxes join when their angles differ by at most 5 degrees and, in the frame of the longer one, today's two distance rules hold. The angle is fitted again to the points of both shapes, which makes it more exact.
- **Short words.** An undecided shape joins a turned line when the same distance rules hold in the line's frame. Turned lines collect these first; everything left goes to today's `merge_lines` in its old order.
- **Overlap.** Test with `rotated::boxes_overlap` (separating axes).
  - Two turned boxes within 5 degrees of each other: each gives up half of the overlap on the side that faces the other, with today's 50% limits and at most 10 passes.
  - All other pairs with a turned box: left alone. The page then skips one line and says so, as today.
- **Whole pixels.** The page rounds boxes to whole pixels, which could make two touching turned boxes overlap by a fraction. The core therefore rounds turned boxes itself, before the overlap step, and checks the rounded boxes.
- **Order.** Turned boxes sort by the top, then the left, of their bounds in the image.

## 4. A limit: the unturned box must fit in the image

`validate_areas` in `flat.rs` needs `x`, `y`, `width` and `height` to fit inside the image before the turn. The page's `clampArea` enforces it by **moving** the box. So the box of a line near an edge could be pushed off its own text without a word. Turning a box by hand has the same limit today.

How close to the left or right edge a line can sit before this happens, for a box 60 px high:

| Box length and slant | Its centre must be this far from the edge | The turned box itself reaches | Lines affected |
|---|---|---|---|
| 600 px, 5 degrees | 300 px | 301 px | None |
| 900 px, 15 degrees | 450 px | 442 px | Within 8 px of the edge |
| 900 px, 30 degrees | 450 px | 405 px | Within 45 px |
| 900 px, 45 degrees | 450 px | 339 px | Within 111 px |
| 600 px, 60 degrees | 300 px | 176 px | Within 124 px |

**Proposal:** if a turned box does not fit, that line keeps today's upright box: its shapes go back to today's code before `merge_lines` runs. The core decides this, so the page never moves a found box. The experiment counts how often it happens. Lifting the limit is a separate change to the core, the page and the areas file (decision 3).

## 5. What slices 1 to 3 already give us

| Part | Today | Still needed |
|---|---|---|
| Core measuring | Turned areas are masked, measured on original pixels, and read by the finder from an upright copy | Nothing |
| Core overlap | `boxes_overlap` for turned boxes | Use it in `text_model.rs` |
| `ModelBox` | No angle | An optional `angle`, left out of the JSON at 0 |
| WASM `detector_boxes` | Passes on what the core returns | Its description, and a test |
| WASM `estimate_area_colour` | Takes an angle | Nothing |
| Page, after a search | `runModelDetection`, `estimateForBox`, `splitFound` and `addArea` all keep or use an `angle` | A browser test. This is from reading the code, not from a run |
| Page, box | Handle, Angle field, keys, and "rotated 30 degrees" in the area's name | Nothing |
| Areas file, CLI | Both carry `angle` | Nothing |
| Evaluation tool | Scores upright boxes only | Scoring for turned boxes |

"Search without the model" (the classical search) keeps upright boxes.

## 6. Cases

| Case | What happens | Note |
|---|---|---|
| Level text | Today's box, bit for bit | The first rule of the experiment |
| Small slant, under 5 degrees | Today's upright box | A 900 px line rises up to 78 px, so the user may still want to turn it by hand |
| Slant of 5 to 45 degrees | Turned box | The main case |
| Steep slant, 45 to 85 degrees | Turned box if it fits | Section 4 affects these most |
| Vertical text (a line turned by 90 degrees, or stacked letters) | Today's tall upright box | It already covers the right pixels. The two kinds cannot be told apart by shape |
| Curved text | A shallow arch stays level. Half an arch may be turned to its average slant | Never exact. Before it is grown, a turned box is still at least 15% smaller than the upright one |
| Two lines at different angles | Each gets its own angle | If the boxes overlap, one line is skipped, as today |
| Two lines that the model joins into one shape | One box round both | The same weakness as today |
| Short words only, such as "I am" | Today's upright boxes | No shape is long enough to show a direction |
| Italic letters on a level line | Expected to stay level | The line's long edges are level |

## 7. Risks

| Risk | Effect | Guard |
|---|---|---|
| A level line is turned by mistake | Letters cut; possible wrong FAIL | Four tests; rules 1 and 2 |
| The tighter box cuts letters | Cut letters count as background; possible wrong FAIL | Rule 4 |
| A slightly wrong angle on a long line | The ends leave the box: 2 degrees over 900 px is 16 px at each end | Rule 3 is in degrees, rule 4 in letter pixels |
| Two lines merged, or one line split | Wrong area; a second colour is measured | Rule 5 |
| Verdicts change on slanted text | Some of today's PASSes become FAILs, because the empty corners no longer dilute the result | Expected. Judged against the drawn truth, not against today |
| Thin slanted strokes break in the upright copy | No colour, or CAN'T CONFIRM | Known from slice 1; reported |
| The model finds steep text badly | No box to turn | Reported apart; this design cannot fix it |

## 8. Experiment plan (pre-registered, NOT run)

Nothing here has been run. When Adam approves it, this section is copied into `docs/DETECTOR-EVAL.md`, which is where experiments are registered, before any code is written.

**Method:** sections 2 to 4, with these constants: 5 degrees (turn, merge and overlap), 24 map pixels, 3 to 1, 0.85, unclip 1.2, whole degrees. All existing thresholds stay.

### Sets

| Set | Contents |
|---|---|
| Corpus | The 17 real and 6 synthetic images, unchanged. No line in them is known to be slanted |
| `variety` | The 300 drawn files of `text-variety-cases.py`. Already seen, so only a check: 220 files with level text, 80 turned, stacked or tilted |
| `slant-dev` | New, 192 pictures |
| `slant-held-out` | New, 192 pictures with other fonts, words, angles and colours. Drawn after the method is frozen and scored **once** |
| Adam's pictures | Only if he supplies them. Described by label and numbers, never copied or committed. He writes down each line's angle and verdict before the run |

Each new set, at 1280x720, saved as JPEG quality 85:

| Group | Pictures | Made of |
|---|---|---|
| One line | 144 | 3 fonts (bold sans, regular serif, script) x 2 capital heights (32 and 72 px) x 12 angles x strong or weak contrast |
| Two parallel lines | 24 | 2 fonts x 2 heights x 6 angles, pitch 1.3 times the font size |
| Two lines at different angles | 12 | One level and one slanted, with no letters or tight boxes touching |
| Reported only | 12 | 4 arches, 4 of short words only, 4 lines close to an edge |

- **Angles, `slant-dev`:** 0, 3, -3, 7, -7, 15, -15, 30, -30, 45, -60, 90. **Held-out:** 0, 4, -4, 8, -8, 20, -20, 35, -35, 50, -70, -90. The two-line groups use the six angles from 7 to 30 degrees (held-out: 8 to 35), both directions.
- **Backgrounds:** two generated ones, a dark water and a pale cloud, shared evenly over fonts, heights, angles and contrast.
- **Contrast:** strong means every background pixel within one capital height of the text is at least 6:1; weak means every one is at most 3.5:1. So at 4.5:1 the true verdict is PASS or FAIL whichever box is used. Pictures near the limit are not covered.
- **Truth** comes from the drawing script: the angle, the letter pixels (at least half covered) and the verdict. It is committed before anything is scored. Fonts must have a free licence and are not committed.

### Success rules, all required

A box *belongs to* a line when it holds at least half of the line's letter pixels. A line is *found* when a box belongs to it. "Slanted" means a true angle of 7 to 70 degrees either way.

| Rule | Limit |
|---|---|
| 1. Corpus | The `detector_boxes` JSON is identical, byte for byte, on all 23 images, and so is every colour and verdict |
| 2. Drawn level and vertical text | Boxes identical for all 220 level `variety` files, and for the one-line pictures at 0, 90 and -90 degrees |
| 3a. Angle, slanted lines that got a turned box | Within **2 degrees** on at least 95%, and never more than 5 off |
| 3b. Slanted lines that are found | At least 90% get a turned box. Lines that do not fit (section 4) are left out and counted |
| 3c. True slant of 3 or 4 degrees | Either today's box, or an angle within 2 degrees |
| 4. The box covers the line | At least 98% of the letter pixels in at least 95% of turned boxes, and never under 90% |
| 5. Lines found | No line that today's code finds is lost, no box belongs to two lines that today's code keeps apart, and the page's overlap rule skips no more lines than today |
| 6. Wrong verdicts | **0 new wrong PASS and 0 new wrong FAIL** against today's box on the same line, with the true colour typed and with the estimated colour |
| 7. Right verdicts | No fewer right PASSes, and no fewer right FAILs, than today, typed and estimated apart |

Rules 3 to 7 are judged on `slant-dev` and `slant-held-out` separately, leaving out the "reported only" group. Fonts, heights and angles are also reported one by one.

If Adam supplies pictures: the angle is within 3 degrees of his, and no verdict becomes wrong by his answers.

**Reported, no limit:** lines the model misses, by angle; turned boxes that do not fit; box area against today's; Low, None and wrong High colours; arches; short words; time per image.

**Not needed:** the sets measured on hand-placed boxes (gradient, sky, patch, outline). They never call `boxes_from_map`, and the measuring code does not change.

### Order

1. Register the text. Draw `slant-dev` and commit its truth.
2. **Look before building.** Run today's code on `slant-dev` and record what the model gives: lines missed by angle, shapes per line, and letter coverage on the level pictures.
3. Write the tests, with rectangles worked out by hand (such as a bar with a 3-4-5 slope), then the code.
4. Rules 1 and 2 first, then `variety`, then `slant-dev`.
5. If every rule holds: freeze and commit, draw `slant-held-out`, commit its truth, score it once.
6. Then Adam's pictures, and the browser test.

### Stop conditions

- **The model misses more than a quarter of the slanted lines in step 2.** Turned boxes would not solve the problem. Stop and report.
- **Today's boxes miss rule 4's coverage on the level pictures.** The cause is then not the turning. Stop and ask Adam.
- **Rule 1 or 2 fails and it is not a plain bug.** The round is over.
- **A new wrong PASS** that needs a new constant to remove. The round is over.
- **A drawn truth proves wrong.** Record it, keep the old result and register a correction.
- No constant, rule, picture or truth changes after a result.
- **At most two rounds.** Round 2 needs its own registered text, and a new held-out set if the first was scored. If round 2 fails, the code is reverted, upright boxes stay, and there is no round 3.
- One long run at a time, under `nice -n 19`.

## 9. Decisions for Adam

| # | Question | Recommendation |
|---|---|---|
| 1 | From which slant is a box turned? | **5 degrees.** 3 would help more long lines, but risks turning level text |
| 2 | What should vertical text get? | **Today's tall upright box.** It covers the right pixels, and shape alone cannot tell turned from stacked letters |
| 3 | What if a turned box does not fit in the image before the turn? | **Keep today's upright box and count the cases.** Consider lifting the limit later if the count or real use shows a need |
| 4 | Whole degrees, or decimals? | **Whole degrees**, as in the Angle field. The box is sized after rounding, so nothing is cut |
| 5 | Should the page say that boxes were turned? | **No new sentence.** The area's name already says "rotated 30 degrees". Check this in the NVDA and Orca audit |
| 6 | Turned boxes in "Search without the model" too? | **No.** It is for flat graphics, and would need its own experiment |
| 7 | Are two new sets of 192 pictures acceptable? | **Yes.** Fewer would leave under 10 pictures per angle |
| 8 | Can you supply slanted examples? | **Yes, 3 to 5 pictures** with their areas files and your own angle for each line. Generated pictures alone cannot show that it works on real thumbnails |
| 9 | Is the plan approved? | **Approve section 8 as written**, then register it and start with step 2, which changes no code in the app |

The expected change is `text_model.rs`, the WASM description and tests, a browser test, and the evaluation tool's scoring.

### Adam's answers (2026-12-25)

| # | Answer |
|---|---|
| 1 | **Changed.** The turning threshold is chosen from the fixed set {3, 5} degrees, on `slant-dev` only: the smaller that meets every rule. Merging and overlap stay at 5 degrees |
| 2 to 9 | As recommended |
