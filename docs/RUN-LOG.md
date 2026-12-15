# Run log

Investigations, stops and results that do not belong in `docs/DECISIONS.md`.

## 2026-12-15: rotated areas, slice 1 (stopped at step 2, then answered; finished)

Branch `rotation-core`. Done: step 1, the angle-0 parity tests
(`crates/contrasty-cli/tests/rotation_parity.rs`: 35 flat cases, 17 corpus
images, 40 model boxes; they pass on unchanged code, and every output was
saved to compare with the finished slice). Written but not committed:
`AreaMask` with the 45-degree 12-pixel test and tests for quarter turns,
half turns and clipping.

Before: Method C on the 42 corpus lines gives 33 High (32 correct; the wrong
one is `cursive-overlap.jpg` line 1, known), 8 Low (5 correct), 1 None. The
brief's "31 High, 8 Low, 1 None" is the count from before `cursive-overlap.jpg`.
`cargo eval-detect --gradient --real` gives High right 319, High wrong 5, not
High 54.

Stopped because two rules need a choice that the design does not make.

1. **Copy pixels from outside the image.** Section 2 says they "are marked
   outside", but the finder and the estimator have no outside pixel inside
   their rectangle: today they only clip rectangles to the frame. Near an image
   edge the copy's margin (the finder's window plus the reach of its
   surroundings, about 1.25 times the shorter side plus 8 px, and the
   estimator's ring) reaches outside the image, so this cannot be avoided.
   - A. Treat them as pixels beyond the frame are treated today: never text,
     never standing out, skipped by the surroundings, ring, box and candidate
     masks, and outside for neighbours and stroke depth. This follows the
     design, but it adds an outside check to about a dozen grid and finder
     functions, each needing its own test for the mutation run.
   - B. Give them the colour of the nearest image pixel. No new colours and
     almost no finder changes, but they are not marked outside: border pixels
     are repeated outwards and can change what stands out near the edge.
2. **The 30-degree bar fixture.** Boxes have whole-pixel positions, so a 20 x 4
   box always has its centre on a whole pixel and its pixel centres at the same
   offsets wherever it is placed. At 30 degrees the closest centre is 0.013 px
   from an edge, so "no pixel centre within 0.05 px of an edge" cannot be met.
   Of the nearby choices only 20 x 4 at 31 degrees meets it (0.054 px).
   Rounding error is about 1e-15 px, so 0.013 px is still unambiguous.

Also open, not blocking step 3:

3. **A turned box that leaves the image.** The core checks only the unturned
   box today. Section 2 clips the mask to the image; section 3 has the page
   keep a turned box inside the image. Should the core reject a turned box
   whose corners leave the image, as it rejects an unturned one?
4. **The mutation run.** `cargo mutate --full` runs every mutant in all of
   core, not only the changed files, and the standing rules keep mutants on
   GitHub. `cargo mutate` with no flag runs the changed files on a quarter of
   the cores.

**Answered by Adam, 2026-12-15:** 1 A (as beyond the frame); 2 keep 30 degrees
and record that the 0.05 px rule is not met; 3 clip the mask, so the core
checks only the unturned box as today; 4 mutants on GitHub only. Work went on.

5. **Step 4, a pixel centre on the far edge.** Section 2 maps an image pixel
   inside the mask to copy pixel `(floor(u + w/2), floor(v + h/2))`. Edges count
   as inside, so a centre at `u = w/2` maps to column `w`, one past the box's
   last copy column, where the finder has no class (likewise `v = h/2`). This
   happens for every quarter turn of a box with one odd and one even side.
   Asked Adam whether to use the box's last copy column (`w - 1`), which is
   the nearest copy pixel of the box, or leave such pixels unmeasured.
   **Answered by Adam, 2026-12-15:** the last copy column (and row).

Recorded, not asked: section 5's overlap fixture says a pair 0.5 px apart does
not overlap and "the same pair 0.5 px closer does", but 0.5 px closer is
touching, which section 2's rule says is no overlap. The tests follow the rule:
0.5 px apart and touching along an edge or at a corner do not overlap, 0.5 px
into each other does.

Not a question, recorded: the core rejects an angle that is not a finite number
from -180 to 180, by the rule section 1 gives for the areas file.

Also recorded, choices the design leaves open:

- The upright copy is not stored. Each copy pixel is read from the image on
  demand (nearest pixel), so a turned area allocates nothing extra.
- The WASM `estimate_text_colour` keeps its seven arguments and angle 0. A
  turned area is estimated with a new export, `estimate_area_colour(rgba, width,
  height, area_json)`, whose JSON takes an optional `angle`, so the page needs
  no change in this slice.
- The text share of a turned area still divides by `w x h`, the box's own area.

### Result

All seven steps are done, one commit each.

- **Parity:** at angle 0 the report JSON, heatmap, maps, warnings, regions and
  estimates are byte for byte the same as before, for the 35 flat cases, 17
  corpus images and 40 model boxes, after steps 3 to 6.
- **Thin strokes:** `#1a4bd6` exactly at 10, 20 and 30 degrees on the first
  run, from both Method C (High) and the finder. The doubled copy was not
  needed.
- **144-pixel 45-degree fixture:** 4 text, 108 background, 21:1, on the
  one-colour path, as worked out in the design.
- **Corpus after:** unchanged. Method C 33 High (32 correct), 8 Low (5 correct),
  1 None, and its JSON is byte for byte the same; `--gradient --real` High right
  319, High wrong 5, not High 54.

## 2026-12-12: same colour across lines (STOPPED)

The rule was written and committed in `docs/DECISIONS.md` ("Same colour across
lines") before it was run: High estimates within 12 per channel on one image
share one colour. It was written as a web helper with hand-worked unit tests,
measured once on all 16 corpus images, then removed. The threshold was not
changed.

Seven lines changed colour. "From truth" is the largest channel difference.

| Image and line colour | Shared colour | From truth | Median ratio | Failing % |
| --- | --- | --- | --- | --- |
| `flat-contrast-1` `#0208fd` | `#0107fd` | 2 to 2 | 8.552 to 8.571 | 0.00 to 0.00 |
| `flat-contrast-2` `#0208fd` | `#0107fd` | 2 to 2 | 1.767 to 1.771 | 100.00 to 100.00 |
| `photo-contrast-2` `#1b1c1b` | `#1b1b1b` | 1 to 1 | 6.005 to 6.049 | 46.31 to 46.28 |
| `photo-contrast-4` `#fb0102` | `#fc0202` | 3 to 2 | 3.292 to 3.319 | 90.40 to **88.17** |
| `photo-contrast-5` `#f6f7f8` | `#fafafa` | 9 to 5 | 1.381 to 1.420 | 100.00 to 100.00 |
| `photo-contrast-5` `#fefefd` | `#fafafa` | 2 to 5 | 7.287 to **7.024** | 33.84 to **35.24** |
| `photo-text-cyan` `#02d5fd` | `#02d6fd` | 2 to 2 | 2.067 to 2.085 | 100.00 to 100.00 |

| Condition | Result |
| --- | --- |
| 1. `flat-contrast-1.jpg` lines match | Passed |
| 2. No correct High moves outside 16 of the truth | Passed |
| 3. No status changes | Passed |
| 4. No median moves by more than 0.10 | **Failed**: 0.26 on `photo-contrast-5.jpg` |
| 5. No failing percentage moves by more than 1 point | **Failed**: 2.2 on `photo-contrast-4.jpg`, 1.4 on `photo-contrast-5.jpg` |

**Answers before and after are the same:** 31 correct High, 1 wrong High, 11 Low
and 0 None over 43 detected boxes. The wrong High is an 18x8 box on scenery in
`photo-text-cyan.jpg`, not a labelled line. These boxes come from the shipped
model run in Chromium by a test script; its image resize is not identical to
the page's, so a few boxes differ from the page and from the 40-box fixture.

**Why it failed.** Sharing a colour can move a line away from its true colour.
On `photo-contrast-5.jpg` the best white estimate was replaced by a greyer one.

**What this says about the original issue.** On `flat-contrast-1.jpg` the
difference is cosmetic: 0.02 on a ratio of 8.55, with the same result. If it
still looks wrong to users, a display note is safer than changing the colour
that is measured.
## 2026-12-12: weak second suggestion rule (STOPPED)

The rule was written and committed in `docs/DECISIONS.md` ("Weak second
suggestion") before it was run: drop the second candidate when its ring share is
at least half its inside share. It was implemented with hand-calculated unit
tests, measured once, then removed. The threshold was not changed.

| Condition | Result |
| --- | --- |
| 1. Cloud colour dropped on `photo-text-black.jpg` line 1 | **Failed**: `#c8d1da` is still suggested |
| 2. No model box loses the truth colour | Passed: 39 of 40 before and after |
| 3. No stress box loses the truth colour | **Failed**: 336 of 360 before, 334 after |
| 4. Answers and counts unchanged | Passed |

| Set | Correct High | Wrong High | Low | None |
| --- | --- | --- | --- | --- |
| 40 model boxes, before | 31 | 0 | 8 | 1 |
| 40 model boxes, with the rule | 31 | 0 | 8 | 1 |
| 360 stress boxes, before | 270 | 6 | 74 | 10 |
| 360 stress boxes, with the rule | 270 | 6 | 74 | 10 |

The two stress boxes that lost the truth colour are `photo-contrast-5.jpg` line 1
(grown 12%) and `photo-text-cyan.jpg` line 1 (shifted right). In both, the true
text colour was the second suggestion and is also common just outside the box.

**Why it failed.** The cloud sits mostly inside the box on
`photo-text-black.jpg`, so the ring does not show it as background. When a box is
slightly off, real text spills into the ring and looks like background. The ring
is weak evidence in both directions, so another ring threshold is unlikely to
work, and choosing one now would mean choosing it from these results.
## 2026-12-12: text missed on `photo-contrast-1.jpg` (investigation only)

**Finding: the model cannot see very low-contrast text. Size is not the main
cause.** No code was changed.

### What the detector returns

The page returns one box, `253,186,216,97` (score 0.98), around "Text". The
table shows the model's raw output inside each word at the shipped 960x544
input. Contrast is the median WCAG ratio of `#f1f0f5` against the pixels around
the word.

| Word | Highest probability | Pixels over 0.3 | Median contrast | Found |
| --- | --- | --- | --- | --- |
| Text | 1.00 | 48% | 5.02 | yes |
| Over | 0.00 | 0% | 1.69 | no |
| A | 0.95 | 2% | 4.55 (43% of pixels fail) | no, only a fragment |
| Photo | 0.02 | 0% | 1.47 | no |

### Why the boxes are missing

- **Not the post-process.** The probability over "Over" and "Photo" is close to
  zero, so no threshold, merge or unclip change can recover them.
- **Low contrast is the cause.** The letters were recoloured in memory, with
  the same shapes, size, position and photo:

| Letter colour | Result |
| --- | --- |
| Original `#f1f0f5` | "Text" only |
| Red | both lines, full width (433 and 391 px) |
| Blue | all of line 1; "Photo" on line 2 |
| Black | all of line 1; three fragments of line 2 |

- `docs/DETECTOR-EVAL.md` ("Diagnosis: `photo-contrast-1.jpg`") and `CLAUDE.md`
  blame very large text. The red result shows the model can read this size, so
  that explanation should be corrected.
- **Why it matters:** the words the model misses are the ones that fail WCAG
  worst. A user who trusts the list would not see the most serious failures.

### Option A: a second detection pass

| Second pass tried | "Over" | "A" | "Photo" |
| --- | --- | --- | --- |
| 640 px input | joined by a box that covers part of it | found | no |
| 480 px input | no | no | no |
| 1280 px input | no | found | part |
| Contrast filter 1.5x or 2x | no | no | no |
| Four overlapping 768x432 tiles | no | found | part |

- **For:** automatic. Larger inputs or tiles find "A" and a piece of "Photo".
- **Against:** nothing tried finds all three words. Four tiles add about 0.6 s
  to a 0.27 s run on this machine. Tiles also gave a false box on the building,
  and more boxes means more merging rules. A partial box is risky because it
  looks as if the word was checked.
- These are single probes on one image, not a pre-registered experiment. They
  must not be used to choose a setting.

### Option B: prompt the user to draw the box

After every model run, show a short prompt beside the results with an "Add
area" button. Suggested wording: "Is any text missing? Text that blends into
the photo is the most likely to be missed, and the most likely to fail. Add an
area for it."

- **For:** covers every kind of miss, adds no false boxes and no run time, is
  honest, and works by keyboard. Boxes drawn here already get the right colour.
- **Against:** not automatic, so it relies on the user looking. The page cannot
  know that text was missed, so the prompt must always show and may be ignored.

### Recommendation

Do option B first. Consider option A only as a pre-registered experiment on
more low-contrast images, with false boxes counted as well as finds.

### Corpus

No code changed, so before and after are the same: 31 correct High, 0 wrong
High, 8 Low, 1 None on the 40 model boxes; 6 wrong High over the 360 stress
boxes.
