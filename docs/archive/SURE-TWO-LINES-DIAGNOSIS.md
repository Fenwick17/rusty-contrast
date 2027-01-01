# Why the check for two lines missed two of its rules

2026-12-23, branch `sure-two-lines-diagnosis`. **Diagnosis only.** Nothing was changed, tuned or tried. It explains `docs/archive/SURE-TWO-LINES-RESULT.md`; the old result stands.
`neighbour-held-out` was not scored and sweep F was not opened. All pictures here are drawn ones.

## Answer

1. **Rule 4: the test was right and the rule was wrong.** The shadow sets are not sets of one line. Every picture has a headline above and below the text. In 96 of the 98 lost checks the box really holds the top 4 to 9 rows of the lower headline.
2. **Rule 2: the font's own thin strokes get in the way.** Blur gives them a colour of their own. They push the faint line out of second place, or mix with it.
3. **11 of the 29 typed cases have nothing to do with a second line.** They FAIL with the same share when the line stands alone. That is the known fault with thin strokes.
4. **A second round looks worth using,** with one small change to the test and a corrected rule 4. No other approach looks better for the 28, because the test already stops all of them.

## Method, and how far to trust it

- Verdicts come from the stored files of round 1 and of the count (`two-lines/`, `sure-count/`).
- Those files do not store colours or rows. A scratch script (not committed) repeated the finder's steps and the test of commit 626c5f7 on the drawn pictures. The masks of the committed drawing scripts then showed what each pixel is.
- **On PNG it agrees with every stored verdict compared,** and with the stored number of text pixels in 130 of 130 cases.
- **On JPEG it is close, not exact,** because Python decodes JPEG a little differently. One of the 50 lost boxes and one of the 29 boxes that stay come out differently; both are marked below.
- A "check" is one box, one file type, and a typed or estimated colour. Rows are counted from the top of the box, from 0.

## 1. The 98 lost right FAILs

98 checks are 50 boxes: 81 checks on PNG and 17 on JPEG. All are on the water background with close lines.

### What the two "lines" are

| The two groups | Checks | Right to fire? |
|---|---|---|
| The text, and the top of the headline below | 94 | Yes, there are two lines |
| The headline below, and dark water between script letters | 2 | Yes, but by luck |
| The text, and dark water between script letters | 2 | **No.** This is the "neat" box, one JPEG picture |

- **None is a shadow** (these pictures have none), and none is a box edge.
- In the 2 "neat" checks the script finds the same two groups (`#a7fcef` text, `#28867b` water), but their rows overlap, so it would not fire. The stored result did fire.

### Their rows

PNG, except where only JPEG was lost. The rows are the same for every text colour, within 1 to 3 rows, except in the held-out script font, where the text's top row is 0 or 9. "Middle" is the middle half of the pixels, which the test compares.

| Set, size, font | Checks | Text, rows | Text, middle | Headline, rows | Headline, middle |
|---|---|---|---|---|---|
| dev, large, bold | 8 | 0 to 51 | 10 to 30 | 59 to 64 | 61 to 63 |
| dev, large, script | 4 | 0 to 68 | 21 to 37 | 76 to 84 | 79 to 82 |
| dev, large, light | 4 | 0 to 51 | 10 to 32 | 60 to 65 | 62 to 64 |
| dev, large, serif | 2 | 0 to 52 | 12 to 28 | 60 to 65 | 62 to 64 |
| dev, large, comic | 4 | 0 to 45 | 9 to 33 | 54 to 58 | 56 to 58 |
| dev, small, bold | 6 | 0 to 33 | 8 to 21 | 38 to 42 | 39 to 41 |
| dev, small, script | 10 | 0 to 42 | 14 to 23 | 47 to 53 | 48 to 51 |
| dev, small, light | 8 | 0 to 34 | 8 to 22 | 39 to 43 | 40 to 42 |
| dev, small, serif | 6 | 1 to 34 | 8 to 19 | 39 to 44 | 40 to 42 |
| dev, small, comic | 6 | 1 to 28 | 7 to 21 | 34 to 37 | 35 to 37 |
| held-out, large, bold-serif | 2 | 0 to 56 | 16 to 35 | 64 to 69 | 66 to 68 |
| held-out, small, bold-serif | 8 | 0 to 34 | 10 to 21 | 39 to 44 | 40 to 42 |
| held-out, small, italic | 8 | 0 to 34 | 9 to 22 | 40 to 45 | 41 to 43 |
| held-out, small, light | 6 | 0 to 36 | 10 to 24 | 41 to 46 | 42 to 44 |
| held-out, small, heavy | 6 | 0 to 33 | 11 to 22 | 38 to 42 | 39 to 41 |
| held-out, small, script | 8 | 0 to 33 | 16 to 22 | 38 to 42 | 39 to 41 |

The headline is a real line of its own colour: 90 to 100% of the width of all the text in the box, flat, and well clear of the text's rows.

### Why "moved" and not the others

| Box | What it holds (close lines) | Lost |
|---|---|---|
| Neat | A margin of 4 px. The headline starts 4 px (small) or 7 px (large) away, so **no headline row** | 2 |
| Moved | Shifted down by 15% of the text's height: **4 to 9 rows** of the lower headline | 96 |
| Grown | Both headlines. They share one colour, so they are one group that spans the text, and **the rows overlap** | 0 |

- **So the test has a blind spot:** lines of the same colour above *and* below the text. It cost no rule in round 1.
- **On the photo background none is lost.** The finder either keeps one line only or finds no clear text there.
- With lines further apart, "moved" does not reach the headline and nothing is lost.

### Rule 4, split by what the box holds

| Set | A headline is in the box: lost | The text is alone in the box: lost |
|---|---|---|
| `shadow-dev`, typed | 29 of 199 | **0 of 465** |
| `shadow-dev`, estimated | 29 of 163 | **0 of 349** |
| `shadow-held-out`, typed | 20 of 208 | **1 of 456 (0.22%)** |
| `shadow-held-out`, estimated | 18 of 165 | **1 of 362 (0.28%)** |

On boxes with one line the test is well within 1%. The design says that CAN'T CONFIRM is the wanted answer for a box with part of a second line, and that those losses are only reported. Counting the shadow sets as "one line" was a mistake in the registered reading.

## 2. The 29 typed and 9 estimated that stay

38 checks on 29 boxes, all in the thin and thick serif font, 36 of them small (32 px).

**The cause: this font has strokes about 1 px wide.** Blur turns the white into a mix with the dark background. Three examples on PNG, flat background:

| Colour | What it is |
|---|---|
| `#ffffff` | The thick strokes, about 700 pixels: always the largest group |
| `#9aa2a9` | The thin strokes: 117 pixels in 7 parts, 56% of the width |
| `#50606e` | The faint line. **The thinnest strokes come within a few levels of it** (`#515d6a`, 22 pixels), so they join its group |

### What the test takes for the second line

| Second largest group | Typed | Estimated |
|---|---|---|
| **A. Only the line's own thin strokes.** The faint line is smaller, or the finder did not see it | 17 | 2 |
| **B. The faint line mixed with own thin strokes** (16 to 57% of the group) | 12 | 7 |

### Which condition stops it

| | Typed | Estimated |
|---|---|---|
| Rows overlap | 17 | 7 |
| Rows overlap, and narrower than half | 8 | 0 |
| Narrower than half only (43%) | 3 | 1 |
| None in the script: a JPEG borderline case, the one large box | 1 | 1 |

- **Colour too close: never. Not flat: never.** The lines do not merge either.
- **Rows overlap** because thin strokes run through the whole height of the letters. They pull the middle half of the second group into the rows of the text.
- **Too few rows** matters less directly. With 4 to 9 visible rows the faint line has few pixels, so thin strokes can outnumber it. 27 of the 38 have at most 9 rows of it in the box.

### How much of the faint line the finder has

| | Typed | Estimated |
|---|---|---|
| None of it | 11 | 0 |
| Pieces, less than half the width | 11 | 2 |
| At least half the width | 7 | 7 |

### Many of the typed cases are a different fault

The same box on the same line without a neighbour, from the stored results:

| The 29 typed | Alone | Failing share |
|---|---|---|
| 11 (exactly those where the finder has none of the faint line) | FAIL too | The same, within 0.2 points (6.5 to 12.2%) |
| 8 | FAIL too | The neighbour adds to it |
| 10 | PASS | The neighbour causes the FAIL |

- In the 11, thin strokes are too pale and fail by themselves. The count's trace blames the other line only because their colour is nearer to it.
- **No test for two lines should catch those 11.** Rule 2 counted them because its group was chosen by picture, not by cause.
- The 9 estimated are all PASS (3) or CAN'T CONFIRM (6) alone, so there the neighbour does cause the FAIL.
- All 38 are already stopped by other conditions of the count (margin, both measurements agree, stable). **None would be a "sure" FAIL.** They are wrong on the page today.

## 3. Possible changes

Nothing here was built or run. "Expected" is worked out from the groups above.

| Cause | Simple, general change | Would it fix it? | Rules in danger |
|---|---|---|---|
| Headline in the box (96 of 98) | **None to the test.** Correct rule 4: count only boxes with no pixel of another line, as the drawing script says | Yes | None. But it changes a rule after its result was seen, so Adam must decide it and new data must test it |
| The same | Ignore a second line with few visible rows | It would spare the 96 | **Rule 2.** 7 more checks (4 typed, 3 estimated) would stay, and it blocks the next change: all 7 typed cases that one could win have at most 9 rows |
| Water between letters (2 of 98) | None. 1 check in 456 and 1 in 362 | Not needed | |
| **A and B: own thin strokes** | **Leave out blurred edges before the groups are made:** a part that lies wholly within 2 px of a part that stands out more is not a line. 2 px is the finder's own `EDGE` | Partly. In all 38, every own pixel in the second group is that close. Expected to stay: about **22 of 266** typed (limit 26) and **2 of 228** estimated (limit 22) | **Rule 4** first, see below. Rules 3 and 5 a little: a third group could move up to second place. Rule 1 a little: small pieces of the faint line that touch the text would go too |
| The same | Leave out colours that are a mix of text and background | **No.** `#50606e` is itself within 5 levels of a mix of white and the dark background, so the faint line would go too | **Rules 1 and 2** |
| Only pieces of the faint line (11 typed, 2 estimated) | Accept less than half the width | For some. The pieces are 2 to 37% of the box wide | **Rules 3, 4 and 5.** The width keeps single words, dots and patches out |
| The finder has none of it (11 typed) | None. It is the thin stroke fault, where fixes 3 and 4 have stopped | No | |

- **Rule 1 looks safe with the 2 px change.** In the 28, at most 21% of the second group is that close to the first.
- **Rule 4 has no room on `sky-dev`:** 17 of 1,712 estimated are lost (0.99%), and an 18th breaks it. In the cases that could be read there, the second group is a strip of sky or cloud below or above the letters.
- **Rule 6 is not in danger.** Every change here only decides whether a verdict becomes CAN'T CONFIRM.

## 4. Is a second round worth it?

**Yes, with modest hopes.**

**For it**

- The test does its main job: **none of the 28 stays**, typed or estimated. It also stops 237 of 266 typed and 219 of 228 estimated wrong FAILs that the page shows today.
- Rule 4's miss was not a fault of the test. Rule 2 was missed by 3 checks, and 11 of the 29 are not about two lines.
- One small change, with a limit the finder already uses, has a clear reason and may be enough.

**Against it**

- It is the last round, and the margins are thin: about 4 checks on rule 2 and none on `sky-dev`.
- Running the same test again with only rule 4 corrected would **miss rule 2 again**.
- The estimate of 22 comes from opened pictures.

**What to register, if Adam agrees**

1. The test of round 1 with the 2 px change, and nothing else.
2. Rule 4 on boxes with no pixel of another line. Boxes with one are reported without a limit.
3. Rule 2 with the same groups and the same 10%. The 11 stay in the count, so the limit is not made easier.
4. `neighbour-held-out`, which is still blind, and a new held-out set of single lines on uneven backgrounds.

**Other approaches for the 28**

- **Use the test only inside the "sure" gate.** This is the best fallback if round 2 fails. The test of round 1 stops all 28, and other conditions already stop the 38. The cost would then count under the gate's rule B. But the page would keep showing today's wrong FAILs until the gate exists.
- **An empty band between the lines** cannot work: none of the 28 has one (`docs/archive/SURE-VERDICT-DESIGN-2.md`, "Fix 1").
- **Fixing thin strokes first** would not remove the 28. Alone, 16 of the 28 typed lines already PASS, so there the neighbour is the whole cause. The other 12 FAIL alone too, and would still FAIL wrongly if the user drew one box for each line.
