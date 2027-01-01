# Why thin text fails in the sweep

Run on 2026-12-19, branch `thin-sweep-diagnosis`. Diagnosis only: nothing in the core, the model or any threshold changed.
It explains the failures in `docs/THIN-SWEEP.md`. The correct verdict is PASS at every size. The images are local; only numbers are recorded.

## Answer

There are four causes, not one, and JPEG is none of them.

| Size (stroke) | Failure | Cause | Where |
|---|---|---|---|
| 250, 200 (3.00, 2.40 px) | CAN'T CONFIRM with the colour typed | The dot of one letter is so much thicker than the hairline strokes that it counts as a solid patch | `flat.rs:684`, `text_finder.rs:360` |
| 250, 200 | No colour estimated | The same dot is rejected as "not a letter", so the finder gives no answer. Method C then needs 5% fill and has 3.0 to 3.4% | `text_finder.rs:1037` and `327`; `detect.rs:549` |
| 100 (1.20 px) | Wrong FAIL with the colour typed | The typed black is replaced by the colour of a blurred stroke, 70% ink. **No stroke pixel is counted as background** | `text_finder.rs:861` to `907`, `flat.rs:906` |
| 60 (0.72 px) | Wrong FAIL with the colour typed | Strokes are counted as background. All 463 failing pixels are ink | `flat.rs:1137` |
| 60 | Wrong High colour `#384454` | The finder reports the commonest stroke colour as the text colour, and at this size that is half ink, half sky | `text_finder.rs:661`, `161` |

Files are in `crates/contrasty-core/src/`. "Ink" is the coverage of `docs/THIN-TRUTH-CHECK.md`: 0 is clean photo, 1 is full black.

## Method

- A scratch copy of the core (not committed) printed the finder's steps. It gives every verdict, reason, colour and failing share of the sweep again.
- Figures are for the model box. The hand-style box gives the same causes; its numbers are given where they differ.
- The 1B rule was taken from commit `58b74fc` and only its pixel test was run, next to the shipped result.

## 1. Wrong High colour at 60 px

**The finder answered, not Method C.** `estimate_area_colour` sets High whenever the finder has an answer (`text_finder.rs:154` to `161`).

| Step | Result |
|---|---|
| Pixels that stand out (more than 48 levels from the surroundings) | 314 |
| Of these, stroke centres used to choose the colour | 142 |
| Largest colour group among them | **69, median `#384454`** (next: 18, 16, 16, 11) |
| Explained by the two colours followed | 314 of 314 (needs 80%) |
| Shapes | 5, all accepted; depth 1 px; marked thin; nothing rejected; no outline |
| Method C | No answer. No candidate passes the line test; the fills of the darker groups are 3.4 to 3.9% (needs 5%) |

The finder has no score to compare with a limit. Its checks ask whether the shapes look like letters, and these do. None asks whether the
strokes ever reach their real colour. The finder does mark the text as thin, but the estimate does not use that mark.

**What the colour is.** The local sky is `#6d84a4`. A mix of 48.7% black and 51.3% sky is (56.0, 67.8, 84.2); `#384454` is (56, 68, 84).
172 pixels are within 12 of it. Their ink is 0.42 / 0.48 / 0.49 (10th, 50th, 90th percentile). Its contrast with the sky is 2.58:1; black has 5.49:1.

**Ink of each stroke pixel.** A 0.72 px stroke cannot fill a pixel, so its ink is shared between two columns:

| Stroke | Ink across the stroke | Sum |
|---|---|---|
| Two upright stems | 0.48, 0.24 | 0.72 |
| One upright stem | 0.23, 0.49 | 0.72 |
| One upright stem | 0.12, 0.60 | 0.72 |
| The level stroke | 0.76 | 0.76 |

Of 482 ink pixels, 180 have 0.1 to 0.3 ink, 221 have 0.3 to 0.6 and 81 more than 0.6. Only 4 reach black, in the dot of one letter.
So black is in the image, but in 4 pixels. Even the darkest stroke gives `#1b1f28`, which is 76% ink.

**Why the wrong FAIL stands.** With this colour 99.72% of the background fails. The allowance for thin text stops at 15% (`flat.rs:797`, `809`), so it is a "clear" fail.

## 2. Wrong FAIL with the true colour typed

### The two sizes fail for different reasons

Failing pixels by ink. The distance is to the nearest pixel the app counted as text.

| Size | Ink under 0.1 | 0.1 to 0.3 | 0.3 to 0.6 | Over 0.6 | Failing, total | Distance 3 to 5 / 6 to 10 / over 10 px |
|---|---|---|---|---|---|---|
| 100 model | 2,670 | 0 | 0 | 0 | 2,670 (13.68%) | 493 / 914 / 1,263 |
| 100 hand | 1,751 | 0 | 0 | 0 | 1,751 (11.79%) | 492 / 809 / 450 |
| 60 model | 0 | 171 | 218 | 74 | 463 (5.11%) | 0 / 1 / 462 |
| 60 hand | 0 | 171 | 218 | 74 | 463 (7.79%) | 0 / 1 / 462 |

**Stroke pixels counted as background: 0 at 100 px, 470 at 60 px** (463 of them fail). At 150 px it is 4, which gives the worst point of 1.21 in the sweep.

### 100 px: the background is compared with the wrong text colour

- The finder is asked first. It finds 544 text pixels that hold the typed black and add more than 8 others, so its result is used (`flat.rs:661` to `669`, `728`).
- Each background pixel is then compared with the colour read in a 9 x 9 px patch round the nearest text pixel (`text_finder.rs:870`, `878`).
- A 1.20 px stroke reaches full ink only when it lines up with the pixels. One stem has ink 0.2 and 1.0, another 0.5 and 0.7. Beside the second one, the patch holds no black.
- Most failing pixels (1,506 of 2,670) are compared with `#212832`, which is 70% ink. The sky there is 5.62:1 against black and 3.97:1 against that colour.
- Every failing pixel is clean sky, with 5.27:1 or more against black.
- **The edge rules are not involved.** All 328 ink pixels that are not text are inside the 2 px band, and 1B changes nothing.
- **The plain route would be right here.** With typed black alone, 1.87% fails (388 ink pixels) and the verdict is PASS. With 1B it would be 0.00%.
- The estimated colour gives CAN'T CONFIRM on the same numbers, because `trust` (`flat.rs:802`) allows thin text up to 15%. The typed route never calls `trust`.

### 60 px: the strokes are counted as background

The finder's text does not hold the typed black (`flat.rs:723`), so the plain route is used. Only 4 pixels are within 12 of black, all in one dot.

- **The 2 px band** (`flat.rs:1137`) is drawn round pixels of the text colour. It has 4 to start from and covers 8 ink pixels. The other 470 are farther away.
- **1B removes 0 of the 463.** They all pass its colour test: none is more than 12 off the line from black to sky, and none is over 0.9 of the way to the sky. They
  fail its last test: a stroke must be **joined** to a pixel of the text colour. Only the 8 pixels round the dot are.
- 1B therefore stays at 5.11%. It would work at 100 and 150 px, where black pixels are spread along the strokes.

### JPEG

| Picture | Ink pixels off the black-to-sky line: median / 90% / most | More than 12 off | Pixels within 12 of black |
|---|---|---|---|
| 60 px, as it is (quality 100, full colour) | 0.9 / 1.6 / 3.7 | 0% | 4 |
| 60 px, saved again at quality 90, 4:2:0 | 9.5 / 20.7 / 27.3 | 33% | 0 |
| 60 px, saved again at quality 75, 4:2:0 | 11.6 / 21.0 / 28.1 | 49% | 0 |
| 100 px, as it is | 0.7 / 1.5 / 3.4 | 0% | 209 |
| 100 px, saved again at quality 90, 4:2:0 | 10.5 / 20.2 / 28.2 | 44% | 4 |
| 100 px, saved again at quality 75, 4:2:0 | 14.8 / 23.4 / 27.7 | 62% | 0 |

- **In these files JPEG does nothing.** The light stroke colours come from drawing thin shapes on whole pixels.
- **In ordinary JPEGs it would matter**, as 1B's round 1 also found. Saved again, up to 62% of the ink is outside 1B's limit, and at quality 75 no pixel is
  black enough to count as text, even at 100 px. These copies were made in memory and the app was not run on them.

## 3. CAN'T CONFIRM and no colour at 250 and 200 px

The reason is `letters_may_be_hidden`. It is not `text_not_separated` and not a share limit: the text share is 2% (limit 40%) and reliability is OK. It comes from the **plain route**:

1. The finder drops the dot and marks its answer as partly rejected, so `check_area` does not use it (`flat.rs:661`).
2. The plain route measures 0.00% failing, a PASS.
3. `has_solid_patch` then finds something of the text colour much deeper than the strokes, and the PASS becomes CAN'T CONFIRM (`flat.rs:684`).

Both tests trip on the **same small shape**: the dot of one letter, about four strokes wide. Depth is the distance in whole pixels from the shape's edge.

| | 250 | 200 | 150 | 100 | Montserrat 250 |
|---|---|---|---|---|---|
| Shapes found | 5 | 5 | 8 | 6 | 5 |
| Tallest shape | 180 px | 144 px | 108 px | 72 px | 185 px |
| Full-ink stroke depth (typical) | 2 | 1 | 1 | 1 | 3.5 |
| Marked thin (2 or less) | Yes | Yes | Yes | Yes | No |
| Dot, size of its full-ink part | 13 x 13 | 10 x 11 | 7 x 8 | 5 x 5 | 12 x 13 |
| **Dot depth** | **5** | **4** | 3 | 2 | 5 |
| Limit, letter test (`text_finder.rs:1037`) | 4.00 | 3.00 | 3.00 | 3.00 | 6.12 |
| Rejected as a letter | **The dot** | **The dot** | None | None | None |
| Usual stroke depth, patch test | 1 | 1 | 1 | 1 | 2 |
| Limit, patch test (`text_finder.rs:369`) | 3.25 | 3.25 | 3.25 | 3.25 | 5.50 |
| Counts as a patch | **Yes** | **Yes** | No | No | No |

Every other shape passes every test: sharp edges 100%, no long straight runs, no colour change inside.

**Why 150 and 100 px pass: rounding, not better reading.** The dot is about four strokes wide at every size. But depths are whole pixels, and
strokes of 1.8 to 3.0 px all measure 1 (in the patch test), while the dot grows from 3 to 5. At 150 px the dot is exactly on the letter limit (3 against 3.00).

**Why no colour.** When a shape is rejected, the finder looks for one colour that makes a clean line of letters by itself (`text_finder.rs:322`). There is only one
colour here and it has the same dot, so there is none, and the answer is "not separated" (`text_finder.rs:327`). Method C then offers `#010202` at 250 px and `#010101` at
200 px, the right colour, but their line fill is 3.35% and 3.01%. The minimum is 5% (`detect.rs:104`, `549`). At 150 px it is 2.33%, so Method C could not answer there either.

## 4. Options

Not chosen and not built. "Reaches" is worked out from the numbers above, not from a run. Any of these needs a registered experiment first.

### A. A dot counts as a patch (250 and 200 px, typed)

| Option | Cost | What it could break |
|---|---|---|
| A1. Leave it, and change only the wording | Wording | Nothing in the results. Right text stays unconfirmed |
| A2. Ignore a patch that is small against the letter height (the dot is 7% of it) | One condition | A small patch over a thin letter could become a wrong PASS. The held-out patch set already lets 361 through |
| A3. Ignore a patch that is a shape by itself, clear of every stroke | One check per shape | A patch that hides a whole letter also stands alone, so this is the riskiest for wrong PASSes |
| A4. Measure stroke depth in parts of a pixel | New measure of depth | Dots are still four strokes wide, so the limit would also have to change. Could move every result that uses depth |

### B. A dot stops the finder (250 and 200 px, no colour)

| Option | Cost | What it could break |
|---|---|---|
| B1. Leave it: no colour, and the person picks one | None | Nothing. The page stays at "no colour" |
| B2. Do not compare small round shapes with the stroke depth | One condition in `is_too_thick` | Round blobs in the picture could join the text, and that can give a wrong High colour |
| B3. If only a small part was rejected, give the colour as Low, as a suggestion | Finder must report the share; one branch | Little: a suggestion is never filled in. Corpus lines with no colour could get a wrong suggestion |
| B4. Lower Method C's 5% fill for thin text | One constant or condition | Thin lines in the picture would pass as text. A risk of new wrong High answers on the corpus |

B alone does not fix A with a typed colour: the patch test is separate. With an estimated colour the patch test is not used.

### C. A blurred stroke replaces the typed colour (100 px)

| Option | Cost | What it could break |
|---|---|---|
| C1. Use the thin-text allowance for typed colours too: a FAIL of 5 to 15% becomes CAN'T CONFIRM | One use of the fail part of `trust` | Correct FAILs of thin typed text in that range are lost. Never a new PASS |
| C2. Measure both ways when the text is thin, and say CAN'T CONFIRM if they disagree (2B in `docs/archive/BACKGROUND-FIX-DESIGN.md`) | A second measurement | Up to 18 correct FAILs on small fading text |
| C3. Always compare with the typed colour | One condition | Already ruled out: 23 wrong PASSes on fading text |

2A, which failed its round 1, would not have helped: the finder sees two colours here (`#000000` to `#13161b`), so 2A keeps today's rule.

### D. Strokes counted as background (60 px)

| Option | Cost | What it could break |
|---|---|---|
| D1. 1B without the "joined" test | One condition; on the rejected 1B | Reaches all 463 pixels here. Picture pixels on the same line of colours would be excused too, so more correct FAILs become CAN'T CONFIRM. Never a new PASS |
| D2. If hardly any pixel has the typed colour but a clear line of letters stands out on the way to it, say CAN'T CONFIRM | A new check and reason | Someone who types the wrong colour could get CAN'T CONFIRM in place of a correct FAIL |
| D3. Leave those strokes out and measure the rest | As D1 | Gives PASS here, but can give wrong PASSes (as 1A) |
| D4. Leave it | None | Wrong FAILs on text under about 1 px stroke |

D1 and D3 depend on the limit of 12, which ordinary JPEGs exceed. They would work on these files and much less on files from the web.

### E. Wrong High colour (60 px)

| Option | Cost | What it could break |
|---|---|---|
| E1. For thin text, High only if enough pixels have the same, darkest colour; otherwise Low | One check in `estimate_area_colour` | Thin corpus lines that are now right and High could drop to Low, one more click each |
| E2. For thin text, report the colour that stands out most, not the commonest | Small | `#1b1f28` here, closer but still wrong (4.25:1, FAIL). One dark speck could set the colour |
| E3. Extend the line from sky through stroke to the full colour | A new method | It cannot tell thin black from thicker dark grey: both give the same pixels. A wrong High stays possible |
| E4. Leave it, and tell the person that thin text reads too light | Wording, using the thin mark | The wrong FAIL stays until the colour is corrected |

With E1 the person gets no colour filled in, and typing the right one still gives the wrong FAIL of section 2 unless D also changes.

## Limits

- One word, one photo, one text colour, and a sky that passes everywhere. It can show a wrong FAIL but not a wrong PASS, so **it cannot measure the risk of any option**.
- The dot explains 250 and 200 px for this font. A word without a dot was not tested. Montserrat's dot passes both tests because its strokes are thicker: the dot is about 2.5 strokes wide.
- **Correction to `docs/THIN-SWEEP.md` section 4.** Its "place" of black uses steps of 8 levels. Method C's are 32 levels (it shifts by 5 bits, `text_colour.rs:38`), so its places are
  not Method C's. In Method C's own list black is second at 250, 200, 150 and 100 px and is not in the first 8 at 60 px. Its conclusion stands: the fill stops Method C.
