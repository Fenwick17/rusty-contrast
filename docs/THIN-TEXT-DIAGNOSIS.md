# Thin text diagnosis

Run on 2026-12-18, branch `thin-text-diagnosis` from `main` (db9aaf2). Measurements only: no change to the
core, the model, the shipped settings or any threshold. Nothing is chosen here. T1, T2 and T3 are local
images of 1080 x 1920 px with three lines each, lettered at 250 px; only numbers about them are recorded.

## Answer

There are two separate problems.

1. **Finding the text: thin strokes alone are not the cause.** T1 has the thickest strokes of the three
   (5.0 px) and loses two lines. T2 (4.0 px) loses none. T3 (2.4 px) loses part of one. The lines lost
   lie on the most uneven backgrounds. The same letters on a smoothed background are all found, in T1 and T3.
   So the misses come from **thin letters on an uneven background, together**.
2. **Reading the colour: here very thin strokes are the cause.** T3's letters fill 2.8% to 3.2% of their line.
   The solid-colour estimate (Method C) rejects any line under 5% (`MIN_FILL_RATIO`), so it can never answer
   black there. Only the text finder can, and it did so on one line of three.

The model misses the lines itself: its map holds almost nothing there. Lower box thresholds would not bring them back.

## How to run it

    cargo web                                   # builds web/pkg; stop it again
    python3 tools/detector-eval/thin-text.py --jobs <folder>
    J=target/detector-eval/thin-text
    node tools/detector-eval/node/thin_text.mjs $J/job-shipped.json $J/shipped       # 4 s
    node tools/detector-eval/node/thin_text.mjs $J/job-sizes.json $J/sizes           # 80 s
    node tools/detector-eval/node/thin_text.mjs $J/job-corpus.json $J/corpus         # 165 s
    python3 tools/detector-eval/thin-text-variants.py
    node tools/detector-eval/node/thin_text.mjs $J/job-variants.json $J/variants
    python3 tools/detector-eval/thin-text.py ; python3 tools/detector-eval/thin-text.py --corpus

The model runs in Chromium with the app's own WASM, canvas resize and one-thread runtime, not with the
evaluation tool, which shrinks pictures in another way. At the shipped size the boxes round to the same pixels as the
model's boxes in all three areas files, so this is what the page does. Times are from one
desktop computer; a phone will be slower.

**Definitions.** *Stroke width*: ink added up across straight upright strokes, median, so blur does not
widen it. *True area*: the box round the text-coloured pixels inside the hand-drawn box (T1 lines 2 and 3, T3).
T1 line 1 and T2 have no hand-drawn box, so a region picked round the line is used instead. *Unevenness*: standard
deviation of the background's relative luminance in that region, times 255. *Covered*: share of the true area inside boxes.

## 1. Sizes and strokes

The model sees every image at 544 x 960 (scale 0.50), from the cap of 960 on the longer side.

| Image | Text | Stroke, original | Stroke, as the model sees it | Strongest ink left after shrinking (line 1 / 2 / 3) |
|---|---|---|---|---|
| T1 | white | 5.0 px | 2.5 px | 100% / 100% / 100% |
| T2 | black | 4.0 px | 2.0 px | 100% / 100% / 100% |
| T3 | black | 2.4 px (level strokes 2.0 to 2.2) | 1.2 px | 91% / 78% / 83% |

Shrinking does not wash out T1's lost lines: their strokes still reach full white.

## 2. What the model answers at the shipped size

Thresholds in use: 0.3 for a map cell, then a mean of 0.6 for a joined part.

| Line | Map max | Map mean | Cells over 0.3 | Parts (cells, mean) | Result |
|---|---|---|---|---|---|
| T1 1 | 1.00 | 0.492 | 50% | 10,194, 0.98 | Found |
| T1 2 | **0.02** | 0.000 | 0% | none | **Missed: dropped at the cell threshold** |
| T1 3 | 0.87 | 0.029 | under 1% | 113, 0.47 and smaller | **Missed: specks, dropped by the 0.6 score** |
| T2 1 | 1.00 | 0.536 | 54% | 8,874, 0.98 | Found |
| T2 2 | 1.00 | 0.547 | 55% | 8,327, 0.98 | Found |
| T2 3 | 1.00 | 0.525 | 53% | 7,161, 0.98 | Found |
| T3 1 | 1.00 | 0.504 | 51% | 10,211, 0.98 | Found |
| T3 2 | 1.00 | 0.543 | 55% | 6,599, 0.98 | Found |
| T3 3 | 0.99 | 0.086 | 10% | 2,610, 0.84 | **Partly: 32% covered**; the rest is under 0.3 |

Accepting T1 line 3's specks (a score of 0.47) would give a box round a fragment, not the line. (Half of the cells is
normal for a found line: the model marks a shrunken core, which the app then grows.)

## 3. Found lines against missed lines

In order of unevenness:

| Line | Result | Unevenness | Contrast, median (lowest 5%) | Stroke seen by the model | Text | Letter box |
|---|---|---|---|---|---|---|
| T2 1 | Found | 2.5 | 5.91 (5.63) | 2.0 | black | 466 x 140 |
| T2 3 | Found | 2.5 | 7.52 (7.20) | 2.0 | black | 381 x 140 |
| T2 2 | Found | 3.0 | 6.77 (6.34) | 2.0 | black | 403 x 148 |
| T3 1 | Found | 6.3 | 7.56 (7.31) | 1.2 | black | 541 x 145 |
| T1 1 | Found | 9.5 | 5.46 (3.97) | 2.5 | white | 498 x 161 |
| T3 2 | Found | 11.5 | 6.74 (5.90) | 1.2 | black | 333 x 141 |
| T3 3 | Partly | 16.2 | 3.76 (1.71) | 1.2 | black | 630 x 172 |
| T1 2 | Missed | 17.7 | 9.98 (4.24) | 2.5 | white | 438 x 159 |
| T1 3 | Missed | 20.3 | 11.35 (4.00) | 2.5 | white | 436 x 159 |

- **Goes with the misses:** an uneven background. The three problem lines are the three highest.
- **Does not:** stroke width (the thickest are missed), median contrast (the two missed lines have the highest), and
  size (all nearly the same).
- **Cannot be told apart:** white text. Both fully missed lines are white, but so is T1 line 1, which is found, and
  only T1 has white text. Each image also has its own font.
- Fine texture does not give the same order: brightness changes over 4 px by 1.8 (of 255, mean) behind T1 line 2, which is missed,
  and by 2.0 behind T3 line 2, which is found. (A one-off count; it is not in the committed script.)

**Changing one thing at a time** (a small check added to this task; copies made by `thin-text-variants.py`):

| Copy | T1 line 1 | T1 line 2 | T1 line 3 | T3 line 3 |
|---|---|---|---|---|
| As it is | Found | Missed | Missed | Partly |
| Same letters, background smoothed | Found | **Found, 0.98** | **Found, 0.98** | **Found, 0.98** |
| T1 lines 1 and 2 change places | line 2's letters: **found, 0.97** | line 1's letters: one box of 864 x 793 px over lines 2 and 3 | same box | - |
| Strokes 2 px thicker (T1 7.0, T3 4.4) | Found | Missed | Missed | Found, 0.89 |
| Strokes 4 px thicker (T1 9.0, T3 6.4) | Found | Found, 0.80 | Missed | Found, 0.96 |
| Strokes 6 px thicker (T1 11.0, T3 8.4) | Found | Found, 0.88 | Missed | Found, 0.97 |

Letters that are missed in one place are found in another, and thicker letters are found on a background that hides thin ones.
T3 lines 1 and 2 are found in every copy. These are two pictures, so this shows the cause for them, not a limit in pixels.

## 4. Larger inputs and tiles

Covered share of each line, with the number of boxes that touch no text. Tiles are cut from the full-size picture with
320 px of overlap and joined by the maximum. Time is the model only, median of three runs.

| Input | Time | Runtime memory | T1 1 / 2 / 3 | T2 1 / 2 / 3 | T3 1 / 2 / 3 | Stray boxes (T1 / T2 / T3) |
|---|---|---|---|---|---|---|
| 960 (shipped) | 0.20 s | 64 MiB | 100 / **0** / **0** | 100 / 100 / 100 | 100 / 100 / **32** | 0 / 0 / 0 |
| 1280 | 0.36 s | 104 MiB | 100 / 0 / 3 | all 100 | 100 / 100 / 63 | 0 / 0 / 0 |
| 1600 | 0.54 s | 151 MiB | 100 / 0 / 7 | all 100 | 97 / 92 / 20 | 0 / 1 / 1 |
| 1920 (full size) | 0.80 s | 214 MiB | 97 / 0 / 3 | all 100 | 94 / 90 / 3 | 0 / 1 / 1 |
| 2560 (enlarged) | 1.39 s | 366 MiB | 92 / 43 / 22 | all 100 | 100 / 100 / 99 | 5 / 1 / 1 |
| 6 tiles of 960 | 2.07 s | 102 MiB | 100 / 100 / 100 | all 100 | 100 / 97 / 82 | 0 / 2 / 1 |
| 15 tiles of 640 | 2.28 s | 53 MiB | 100 / 100 / 100 | all 100 | 100 / 100 / 100 | 2 / 1 / 1 |

- **A larger single input does not fix it.** T1 line 2 stays at nothing up to full size, and T3 line 3 gets worse from 1600.
- **Tiles find all nine lines (640 px), at the same scale at which one full-size picture misses them.** So it is not only
  the number of pixels: the model answers differently when it sees a smaller part of the picture. Why is not known.
- **Tile boxes are loose.** T1 line 2 is 438 x 159 px and gets a box of 820 x 276 (960 tiles) or 678 x 237 (640 tiles). Loose boxes take
  in more background, and neighbouring boxes meet. Their effect on colour and verdicts was not measured.

**On the corpus** (17 images, 42 lines, all 1280 x 720; 1280 is full size and larger inputs are enlarged). *Covered* here means at least 80% of the
labelled box. Boxes not on a label can be real signs in five of the photos, so compare them with the first row:

| Input | Lines covered | Boxes not on a label | Time, corpus median | Time, H1 and H2 |
|---|---|---|---|---|
| 960 (shipped) | 39 | 3 on 3 images | 0.19 s | 0.26 s |
| 1280 | 37 | 4 on 3 | 0.35 s | 0.45 s |
| 1600 | 37 | 11 on 6 | 0.53 s | 0.72 s |
| 1920 | 39 | 13 on 9 | 0.77 s | 1.05 s |
| 2560 | 38 | 20 on 9 | 1.35 s | 1.83 s |
| Tiles of 960 | 41 | 30 on 11 | 2.05 s | 2.07 s |
| Tiles of 640 | 42 | 24 on 11 | 2.27 s | 2.98 s |

H1 and H2 give 6 boxes for 6 lines everywhere, except 8 on H2 with 640 tiles.

## 5. Colour from the true boxes

T1 and T3 use the hand-drawn boxes. T1 line 1 (marked *) has only the model's box.

| Line | Truth | Answer | Right? | Place of the truth among the box's colours | Fill of the line |
|---|---|---|---|---|---|
| T1 1* | `#ffffff` | `#ffffff`, High | Yes | 5 | 7.9% |
| T1 2 | `#ffffff` | `#ffffff`, High | Yes | 5 | 7.4% |
| T1 3 | `#ffffff` | `#ffffff`, High | Yes | 4 | 6.7% |
| T3 1 | `#000000` | `#b3aeb3`, Low | **No** (a background colour) | 3 | **2.9%** |
| T3 2 | `#000000` | `#000000`, High | Yes | **12** | **3.2%** |
| T3 3 | `#000000` | `#2b4a67`, Low | **No** (a background colour) | **11** | **2.8%** |

- Both wrong answers are Low, so the page leaves the colour unset and offers a suggestion. On both lines **black is not among
  the suggestions**, so the user must type it. No wrong High answer was seen on the real images.
- Method C only looks at the 8 commonest colours and then needs a fill of 5%. T3 lines 2 and 3 fail both; line 1 is in
  third place and fails on fill alone.
- T3 line 2 and T1 lines 2 and 3 are right only because the text finder answers first: Method C's own top answers for them
  are background colours.
- Why the finder reads T3 line 2 but not lines 1 and 3 is not known. With black given as an estimate, line 1 is
  "CAN'T CONFIRM" (`text_not_separated`). A smoothed background does not help lines 1 and 3 of T3, but strokes 2 px thicker do: the answer
  is then black on all three (High, High, Low). So for colour it is the strokes.
- **A wrong High answer is possible:** the copy of T3 with a smoothed background gives `#344e6b`, High, on line 3. The smoothed copy of
  T1 gives a wrong Low answer on line 3 (`#8e4431`), which was right before.

## 6. T2 against T3

| | T2 | T3 |
|---|---|---|
| Stroke, original | 4.0 px (level strokes 3.8) | 2.4 px (level strokes 2.0 to 2.2) |
| Stroke, seen by the model | 2.0 px | 1.2 px |
| Strongest ink after shrinking | 100% | 78% to 91% |
| Map score of found lines | 0.98, 0.98, 0.98 | 0.98, 0.98, 0.84 (partial) |
| Fill of the line | 5.5% to 6.5% | 2.8% to 3.2% |
| Colour | Right on all three (High) | Right on one of three |

- **Detector:** 1.2 px strokes are still found with full score on an even background. It fails only on T3's most uneven
  line. Strokes 2 px thicker (2.2 px seen) find that line too.
- **Colour:** it breaks somewhere between 4.0 and 2.4 px at this letter size. T2's line 2, at 5.5%, is just above the 5% fill
  limit. The limit follows stroke width *against letter size*, not pixels, so larger text in the same font has the same problem.

## 7. Options

Not chosen, not built. Times and memory are from section 4.

| Option | Would help | Speed | False boxes | Memory | What it could break |
|---|---|---|---|---|---|
| Leave it: the page asks "Is any text missing?" | Any missed line, by hand. T1's colours are then right | None | None | None | T3's colour must still be typed |
| Raise the cap to 1280 | T3 line 3 in part (32 to 63%); not T1 | 1.8 times | 3 to 4 on the corpus | 104 MiB | 2 fewer corpus lines covered |
| Raise the cap to 1920 or enlarge to 2560 | 2560 only: T3 line 3, parts of T1 | 4 to 7 times | 13 and 20 | 214 and 366 MiB | Phones; small false boxes |
| Always use tiles | All nine lines (640 px); corpus 42 of 42 | 10 to 11 times | 24 to 30 | 53 to 102 MiB | Loose boxes change colours and verdicts. Not measured |
| Tiles only as a second, asked-for search ("search harder") | The same | Only when asked | The same, but the user is checking | 53 to 102 MiB | Needs wording and cancel; overlaps with areas already there |
| Lower the map or score thresholds | Little: T1 line 2 peaks at 0.02 | None | Not measured | None | Fragments as boxes |
| Let Method C accept thinner lines (fill under 5%, more than 8 colours) | T3's colours, perhaps | Small | - | None | New wrong answers from thin background detail. Needs a registered experiment, the truth test and the box-robustness sweep |
| Say so when the colour is Low and the strokes may be hairlines | Honest wording; the user types the colour | None | None | None | Needs a way to know that the strokes are thin |

**What is not known.** Two images lose lines, so no limit for stroke width or unevenness can be given. White against black text, and the
font, were not tested apart. Firefox and Safari shrink pictures in their own way and were not tried.
