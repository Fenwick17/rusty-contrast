# Background audit

Run on 2026-12-18, branch `background-audit` from `main` (265a452). Read and test
only: no change to `contrasty-core`, the 5% rule or any threshold.

## Method (fixed before the runs)

**Box sizes** (`cargo eval-detect --background-audit <folder>`). Lines: every
labelled corpus line on its labelled box, and the H1/H2 lines on the model boxes
of their areas files (matched as in `docs/CONFIRM-LIMIT-NOTE.md`). The truth
colour is typed (`estimated: false`), with the settings the earlier audits used.
Width and height are both multiplied by 0.7, 0.8, 0.9, 1.0, 1.1, 1.2 and 1.3
about the centre of the box, rounded, and clipped to the image. Recorded:
typical, worst point, failing %, verdict. A change is always against size 1.0.

**Why a verdict changed.** The measured background pixels of the two sizes are
compared: *came in* (outside the old box), *went out* (outside the new box) and
*reclassified* (in both boxes, but counted at only one size). Failing pixels that
came in or went out get the first group that fits: inside the labelled box of
another line; within 2 px of a text-coloured pixel outside the box (a cut letter);
3 or 4 px from a text pixel; within 32 per channel of the text colour; other picture.

**Cut letters.** At every size, the measured pixels within 2 px of a text-coloured
pixel just outside the box are counted, and the verdict is worked out without them.

**Drawn sets** (`--background-audit-sets`). 200 cases of each of `gradient-dev`,
`sky-dev` and `patch-dev` (sharp pictures only), as PNG and JPEG, with one of the
text's true colours typed. Truth comes from Python, not from the app: pixels more than 2 px
from the drawn letters, against the true text colour. For `gradient-dev` it is the
stored truth (letters are mask over 0.5). The other two do not store a mask, so
`tools/detector-eval/background-truth.py` draws it again (letters are mask over 0) and
stops if the mask does not fit the stored picture exactly.
