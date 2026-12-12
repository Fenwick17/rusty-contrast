# Run log

Investigations, stops and results that do not belong in `docs/DECISIONS.md`.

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
