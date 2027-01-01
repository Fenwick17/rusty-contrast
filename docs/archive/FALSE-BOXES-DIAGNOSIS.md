# Test image 7: why Find text boxes parts of the photo

2026-12-24, branch `false-boxes-diagnosis`, `main` at 68d349e. Investigation only: no code, test or threshold changed.

Test image 7: small caption on a photo of a building. 1280x720. Local only.

## Answer

**The model is confident about the false boxes, so the 0.6 threshold does not stop them.** They score 0.880 and 0.950. The
caption scores 0.979. Nothing on the page or in the core uses the score after the threshold, or says that a box may not be text.

**Of the "2 fail" in the headline, one is right.** The caption really fails (1.96:1 typical, 100% failing). The other is a false box.

**Recommended:** option (a), a prompt to delete boxes that are not text. It cannot lose real text.

## 1. The boxes

Run in the real page (headless Chromium, shipped model and settings). The boxes match the saved areas file exactly.

| Area | Box (x, y, w x h) | Score | What it is | Colour estimate | Result on the page |
|---|---|---|---|---|---|
| 1 | 739, 185, 192 x 28 | **0.979** | the caption | `#f1f1f1`, High | FAIL, 100% (right) |
| 2 | 243, 343, 838 x 73 | **0.880** | false | Low, two suggestions | UNVERIFIED |
| 3 | 228, 416, 1048 x 124 | **0.950** | false | `#ed9b61`, High | FAIL, 91.07% (false) |

The headline reads "3 areas: 0 pass, 2 fail, 0 can't confirm, 1 unverified."

The threshold is applied to each patch the model marks. Patches on one line are then joined, and the box keeps the highest score.
Each false box is three patches:

| Area | Patch scores | Share of the patch's rectangle that is marked |
|---|---|---|
| 1 | 0.979 | 0.98 |
| 2 | 0.880, 0.833, 0.681 | 0.46, 0.52, 0.88 (the last is only 13 x 5 px) |
| 3 | 0.950, 0.910, 0.744 | 0.76, 0.70, 0.45 |

Another 16 patches were already dropped by the threshold; the highest scored 0.571.

## 2. Distance from the threshold

- The false boxes are **0.280 and 0.350 above** 0.6. The caption is 0.379 above. All six false patches pass, the weakest by 0.081.
- The caption is ahead of the stronger false box by only **0.029**.

The same run on the 17 corpus images, for comparison:

| Boxes | Count | Scores |
|---|---|---|
| On a labelled line | 41 | 0.972 to 0.985 |
| Off every label, `photo-contrast-7.jpg` (the known tall false box) | 1 | 0.916 |
| Off every label, `photo-contrast-people.jpg` and `-outline.jpg` | 2 | 0.866 and 0.865 |

The people photos are tagged as containing real scene text, so those two may not be false.

On these images a line exists between real and false, but it is narrow (0.950 to 0.972) and was found by looking at the answers.
It is not evidence for a new threshold.

## 3. Does anything already tell them apart?

| Signal | Available now? | Does it separate the boxes here? |
|---|---|---|
| Model score | The core returns it with each box. The page never shows or uses it. | Yes, narrowly (section 2). |
| Share of the rectangle marked | No. It would have to be added. | Partly. Real corpus patches go down to 0.68, and false ones here reach 0.76 and 0.88. Slanted and script text also fills less. |
| Size and shape | Only boxes over 90% of the image or longer than 50:1 are dropped. | No. The false boxes are 8.5:1 and 11.5:1; the caption is 6.9:1. Large headlines are as big. |
| Number of patches joined | Not kept. | No. A real line can also be in several patches. |
| Repeated pattern | Nothing looks for one. | Not tested. Letters are a repeated pattern too. |
| Colour estimate | Yes. | No. Area 3 is High. Area 2 is Low, but so are some real lines. |
| Contrast result | Yes. | No. Area 3 has `reliability` "ok", no reason code and a text share of 37.3%, much like the caption (39.5%). |

So area 3 looks like an ordinary failing line to every later step.

## 4. Earlier notes and experiments

- **Known false box:** `photo-contrast-7.jpg` (`docs/DETECTOR-EVAL.md`, "What is still unknown", and the "Line-merge finding" in
  `docs/DECISIONS.md`). The merge rule was fixed; the box itself "remains". Its score was not recorded there.
- **Threshold comparison** (`docs/DETECTOR-EVAL.md`): 0.4 against 0.6, together with two other settings. Same recall and
  precision. **Nothing above 0.6 was ever tried.**
- **Other detectors:** `paddle-small` had the same or slightly better precision and is 5.5 times larger. The classical searches and
  ocrs gave more false boxes. Neither result is about photos like this one.
- **Second detection pass** (`docs/RUN-LOG.md`, "text missed on `photo-contrast-1.jpg`"): tiles added a false box on a building.
- No experiment has tested a filter for false boxes.

## 5. Options

| Option | Cost | Risk of missing real text |
|---|---|---|
| **(a) Prompt after each search**, beside "Is any text missing?": for example "Is any box not text? Delete it, or its result will count." Each area already has a Delete button and key. | Small: wording, browser and axe tests, a listen in NVDA and Orca. No core change. | **None from the tool.** The user could delete a real line. The false FAIL stays in the headline until they act. |
| **(b1) Show the score** | Small. | None, but 0.95 looks like near certainty on a false box, so it would mislead. |
| **(b2) Sort by score** | Small to medium: area numbers now follow the image from top to bottom. | None, but it breaks the reading order, and the false boxes would only move down the list. |
| **(b3) Keep a lower-scoring box but do not measure it until the user confirms it is text** | Medium: a new area state, wording, areas file, tests. Needs a cut-off, so a **new pre-registered experiment** and approval. | None are removed, but a real line below the cut-off would wait for a click instead of showing FAIL. |
| **(c1) Raise the threshold** | One number to change, but a **new pre-registered experiment** and approval first, on new images with false boxes. | **Highest.** To remove area 3 it must be above 0.950, and real corpus lines start at 0.972. It also drops weak patches of real lines: one on `cursive-overlap.jpg` scores 0.614. The model already loses a real patch on `photo-contrast-1.jpg` (0.578). A lost line is lost silently. |
| **(c2) Filter by share marked or by pattern** | Medium: core code, tests, and a **new pre-registered experiment** and approval. | High for script, slanted and outlined text. A limit that removes all of area 3 (over 0.76) also removes real corpus patches (0.68). |

**Why (a):** a false box is visible on the image and one click removes it. A missed line is not visible at all, and low-contrast
text is both the most likely to be missed and the most likely to fail. If more test images show false boxes, (b3) is the next one
to consider, because it also corrects the headline without hiding anything.

## Limits

- One image with two false boxes, plus the corpus, which has few of them. The scores show what happened here, not how often it happens.
- The patch figures come from a scratch copy of the core's patch step, not the core itself. Its patch scores match the scores the core
  returned for these boxes.
- The caption was confirmed as text from its pixels. The other two boxes are called false from the task description.
