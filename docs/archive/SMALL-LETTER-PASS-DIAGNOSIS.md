# PASS on small letters: what a smallest height would cost

2026-12-25, branch `small-letter-pass-diagnosis`. Investigation only: no code, constant or test changed, and no picture was drawn. It follows section 5 of [TEXT-SHARE-LIMIT-DIAGNOSIS.md](TEXT-SHARE-LIMIT-DIAGNOSIS.md).

## Answers

1. **The PASS on `photo-contrast-small.jpg` looks right at 4.5:1.** The white text is 6.88:1 against the plain blue and higher against the outline. The hand answer FAIL does not fit these numbers and needs another look before any rule is built on it.
2. **A smallest height of 24 px costs far more than it saves:** 2,678 right PASSes lost and 525 wrong ones stopped, of which 507 are in one artificial group (letters hidden by a patch of their own colour).
3. **18 px does not touch the two lines.** Their letters are 21 and 22 px high.
4. **A narrower rule is nearly free, but nothing shows that it helps.** "Under 24 px and the finder sees an outline" loses 16 right PASSes and stops 1 wrong one. The recorded sets have no outlined text that small.
5. **Recommended:** leave the verdicts alone, and check the hand answer first.

**Note, 2026-12-25: correction of a hand answer, made after the run.** Adam's hand answer for `photo-contrast-small.jpg` lines 1 and 2 was FAIL. He gave it before the run, from the impression that white on blue fails. The measured contrast is 6.88:1 against the plain blue (about `#3056a7`), and Adam agrees that the correct hand answer under the 4.5:1 rule is PASS. He has not yet taken an eyedropper reading. Option C gave CAN'T CONFIRM on both lines, so this is a missed PASS, not a wrong PASS. The result of rule 5 is unchanged, and nothing else in rule 5 changed. The earlier answers stay as they were recorded.

## How this was counted

- The recorded boxes and pictures were checked again with today's core, by a small program outside the repo. Its verdicts match the record of 2026-12-22 on every check except those that two later fixes changed on purpose (two lines in one box, hidden letters). All 5,184 outline checks match the earlier run.
- **Letter height** is the tallest letter the core finds in the given colour, the same measure as in option C. Where no letter is accepted (390 of the 17,258 typed PASSes in the drawn sets), it is the tallest shape of the text it did find.
- **Right and wrong** are against each set's own truth. In the outline sets the box is not ticked, as in the question, and a PASS on text that should be CAN'T CONFIRM counts as wrong.
- These are checks, not independent pictures: each picture is repeated in several boxes and as PNG and JPEG. The sizes in the sets were chosen by us, so they do not say how common small text is.

## 1. PASS by letter height

Each cell is right / wrong.

### Colour typed

| Set | Under 18 px | 18 to 23 px | 24 to 31 px | 32 px and over |
|---|---|---|---|---|
| Outline, development | 0 / 0 | 0 / 0 | 332 / 44 | 664 / 55 |
| Outline, held-out | 0 / 0 | 0 / 0 | 327 / 56 | 551 / 47 |
| `gradient-dev` | 56 / 1 | 449 / 1 | 0 / 0 | 659 / 2 |
| `gradient-held-out` | 94 / 0 | 457 / 0 | 0 / 0 | 684 / 8 |
| `gradient-large-held-out` | 11 / 4 | 8 / 4 | 147 / 4 | 4,274 / 26 |
| `steep-dev` | 17 / 0 | 203 / 0 | 0 / 0 | 229 / 12 |
| `steep-held-out` | 30 / 1 | 122 / 4 | 26 / 0 | 213 / 4 |
| `steep-final` | 25 / 0 | 320 / 3 | 0 / 0 | 330 / 3 |
| **Gradient sets, all six** | **233 / 6** | **1,559 / 12** | **173 / 4** | **6,389 / 55** |

### Colour estimated

| Set | Under 18 px | 18 to 23 px | 24 to 31 px | 32 px and over |
|---|---|---|---|---|
| Outline, development | 0 / 0 | 0 / 0 | 168 / 36 | 341 / 64 |
| Outline, held-out | 0 / 0 | 0 / 3 | 196 / 45 | 423 / 105 |
| `gradient-dev` | 50 / 0 | 458 / 0 | 0 / 0 | 703 / 0 |
| `gradient-held-out` | 55 / 0 | 426 / 0 | 0 / 0 | 722 / 0 |
| `gradient-large-held-out` | 0 / 0 | 0 / 0 | 141 / 0 | 4,251 / 5 |
| `steep-dev` | 14 / 0 | 248 / 0 | 0 / 0 | 254 / 0 |
| `steep-held-out` | 47 / 0 | 109 / 0 | 33 / 0 | 233 / 0 |
| `steep-final` | 10 / 0 | 274 / 0 | 0 / 0 | 333 / 0 |
| **Gradient sets, all six** | **176 / 0** | **1,515 / 0** | **174 / 0** | **6,496 / 5** |

### Corpus and real pictures

The corpus has no true verdicts, only the hand answers for the outlined lines. So these are plain counts.

| Checks | Under 18 px | 18 to 23 px | 24 to 31 px | 32 px and over |
|---|---|---|---|---|
| Corpus, 42 lines, typed | 0 | **2** | 0 | 9 |
| Corpus, 42 lines, estimated | 0 | 0 | 0 | 9 |
| Corpus, 378 boxes, typed | 0 | 18 | 0 | 82 |
| Corpus, 378 boxes, estimated | 0 | 0 | 0 | 81 |
| Real test pictures, 9 saved areas, typed | 0 | 0 | 0 | 0 |
| Real test pictures, 9 saved areas, estimated | 0 | 0 | 0 | 2 |

- The 2 lines and all 18 boxes are `photo-contrast-small.jpg`.
- **With an estimated colour neither line is a PASS today:** line 1 is CAN'T CONFIRM (the outline's black is estimated, and the finder sees an outline) and line 2 has no High colour. The PASS appears only when the user types white or picks the near-white option.
- The 2 real PASSes are test 4 (shadow) and test 3b (no outline), both 95 px high. Only the pictures with a saved areas file could be checked.

**What the wrong ones are.** Of the 18 wrong typed PASSes under 24 px in the gradient sets, 17 are close calls (5.0% to 8.3% truly fails, limit 5%). One is not: 47.8%.

### Other drawn sets, for completeness

| Sets | Given | Under 18 px | 18 to 23 px | 24 to 31 px | 32 px and over |
|---|---|---|---|---|---|
| Sky | typed | 16 / 0 | 37 / 0 | 545 / 0 | 1,163 / 0 |
| Sky | estimated | 8 / 0 | 23 / 0 | 499 / 0 | 856 / 0 |
| Shadow | typed | 0 / 0 | 0 / 0 | 282 / 9 | 191 / 28 |
| Shadow | estimated | 0 / 0 | 0 / 0 | 13 / 0 | 4 / 20 |
| Neighbour | typed | 0 / 0 | 258 / 0 | 756 / 0 | 1,383 / 0 |
| Neighbour | estimated | 0 / 34 | 334 / 38 | 755 / 12 | 1,510 / 94 |
| Patch (hidden letters) | typed | 335 / **432** | 186 / **75** | 165 / 33 | 658 / 40 |
| Patch (hidden letters) | estimated | 326 / 37 | 188 / 0 | 158 / 0 | 667 / 2 |
| Text variety | typed | 3 / 0 | 51 / 0 | 4 / 0 | 101 / 0 |
| Text variety | estimated | 0 / 0 | 50 / 0 | 0 / 0 | 104 / 0 |

The patch sets are the one place where small letters are clearly worse. A patch of the text's own colour hides letters, and most of these wrong PASSes are on capitals of 10 to 20 px. These pictures were drawn to be hard. The other wrong group, the neighbour sets with an estimated colour, has wrong PASSes at every height.

## 2. `photo-contrast-small.jpg` in numbers

From the core's own measurements, with the text colour `#fffdff` and the labelled boxes. The picture was not opened.

| | Line 1 | Line 2 |
|---|---|---|
| Tallest letter | 21 px | 22 px |
| Other letters | 15 to 21 px | 16 to 21 px |
| Outline, almost black | about 2.3 px | about 2.2 px |
| Typical ratio in the result | 7.09:1 | 7.03:1 |
| Failing in the result | 0% | 1.37% |

**Going outwards from the letters:**

| Distance | What is there | Line 1: ratio, under 4.5:1 | Line 2: ratio, under 4.5:1 |
|---|---|---|---|
| 1 px | blurred edge, not measured | 11.07, 35.3% | 11.38, 32.4% |
| 2 px | outline, 100% almost black | 20.59, 0% | 20.60, 0% |
| 3 px | outline, about 75% almost black | 19.36, 0% | 19.27, 0% |
| 4 px | outline fades into the blue | 8.65, 0% | 7.70, 0% |
| 6 px | blue | 7.34, 0% | 7.05, 0% |
| 8 px | blue | 6.99, 0% | 6.93, 0% |
| 10 px | blue, about `#3056a7` | 6.87, 0% | 6.83, 0% |
| 16 px | blue | 6.87, 0% | 6.17, 4.7% |

The outline's width is the sum of the almost black shares at 1 to 4 px.

- **The outline does not rescue this text.** Past it, the white is still well over 4.5:1. By hand, `#fffdff` on `#3056a7` is 6.88:1.
- Line 2 has up to 4.7% under 4.5:1 from 11 px outwards. That is probably the letters of line 1 above it, because almost black pixels return there too. This was not checked.
- **Why the hand answer may be FAIL:** the text is small and hard to read, or it was judged at 7:1 (AAA), which 6.88:1 misses. WCAG has no smallest text size at 4.5:1. If FAIL meant "hard to read", that is a real point, but not a wrong contrast result.

## 3. What a smallest height would cost

"Lost" is a right PASS that becomes CAN'T CONFIRM. "Stopped" is a wrong PASS that does.

| Sets | Given | 18 px: lost | 18 px: stopped | 24 px: lost | 24 px: stopped |
|---|---|---|---|---|---|
| Outline | typed | 0 | 0 | 0 | 0 |
| Outline | estimated | 0 | 0 | 0 | 3 |
| Gradient, all six | typed | 233 | 6 | 1,792 | 18 |
| Gradient, all six | estimated | 176 | 0 | 1,691 | 0 |
| Sky | typed | 16 | 0 | 53 | 0 |
| Sky | estimated | 8 | 0 | 31 | 0 |
| Shadow | both | 0 | 0 | 0 | 0 |
| Neighbour | typed | 0 | 0 | 258 | 0 |
| Neighbour | estimated | 0 | 34 | 334 | 72 |
| Patch | typed | 335 | 432 | 521 | 507 |
| Patch | estimated | 326 | 37 | 514 | 37 |
| Text variety | typed | 3 | 0 | 54 | 0 |
| Text variety | estimated | 0 | 0 | 50 | 0 |
| **All drawn sets** | **typed** | **587** | **438** | **2,678** | **525** |
| **All drawn sets** | **estimated** | **510** | **71** | **2,620** | **112** |
| Corpus, 42 lines | typed | 0 | 0 | the 2 lines in question | |

- **Per set, the losses** are the first one or two columns of the tables in section 1, because every PASS under the limit goes.
- **Without the patch sets,** 24 px loses 2,157 right typed PASSes to stop 18 wrong ones, nearly all of them close calls.
- **It would hit ordinary text.** As a rule of thumb, capitals are about 0.7 of the font size. So 18 px means a font of about 25 px, and 24 px a font of about 34 px. In a screenshot at normal size, hardly any body text could ever get a PASS.
- **Height is sometimes measured too low.** In `gradient-large-held-out`, 27 PASSes on 72 to 128 px lettering are measured as under 24 px, because only a small part was accepted as letters. A height rule would give those users a wrong reason.

## 4. Narrower rules

Four signs that the core already has were tried on every typed PASS:

- **Finder:** its own outline test (a strong other colour hugs the letters), applied to letters of the typed colour. Today this test only stops estimated colours.
- **Method C:** its strongest candidate is another colour (more than 16 levels away).
- **Option C's rings,** without its height limit.

| Rule, typed colour | Catches the 2 lines | Right PASSes lost | Wrong PASSes stopped |
|---|---|---|---|
| **Finder, under 24 px** | **yes, and all 18 boxes** | **16** (sky 15, patch 1) | **1** (patch) |
| Finder, under 18 px | no | 5 | 1 |
| Finder, any height | yes | 1,264 (outline 776, shadow 446, sky 41, patch 1) | 202 (outline 164, shadow 37, patch 1) |
| Method C, under 24 px | yes | 1,193 | 258 (patch 256) |
| Rings, under 24 px | **no** | 1,725 | 525 |
| Height only, under 24 px | yes | 2,678 | 525 |

- **The rings cannot be the rule.** They pass on both lines, as they should at 6.88:1.
- **Finder, under 24 px, is the only cheap one.** On the corpus it changes nothing but these two lines. But the only outlined text it was seen to act on is the two lines whose answer is in doubt. In the outline and shadow sets, the smallest letters with a typed PASS are 25 px high.
- **Finder, any height, is about a different question:** outlined text that the user does not tick. It stops 201 of the 239 wrong typed PASSes in the outline and shadow sets, but also 1,222 of their 2,347 right ones, and 67 of the 94 right PASSes there on plain text, which has no effect at all. It also takes away the way out that the page gives today ("If it does not have one, set the text colour yourself").

## 5. Options

A rule that only turns a PASS into CAN'T CONFIRM cannot add a wrong PASS or a wrong FAIL. What it can do is take away right PASSes, and that is what an experiment has to limit.

| Option | Risk | Cost | New registered experiment? |
|---|---|---|---|
| **(a) Leave the verdicts, look at the hand answer again (recommended)** | None added. If FAIL is right for a reason these numbers miss, a wrong PASS stays | None | No |
| **(b) Keep the PASS and add a note** when letters are under 24 px and the finder sees an outline: check by eye. As the note on thin FAILs does | None: no verdict changes. The note would also appear on some plain text | Small: core, page and wording | No, but count where the note shows |
| **(c) CAN'T CONFIRM** in the same case | No new wrong verdict. 16 right PASSes lost in the recorded sets | Medium: also needs small outlined pictures, which no set has | **Yes** |
| **(d) CAN'T CONFIRM under 24 px, always** | No new wrong verdict | 2,678 right typed PASSes, and most ordinary body text | **Yes,** and these numbers say it would not be worth it |
| **(e) CAN'T CONFIRM under 18 px, always** | No new wrong verdict. Does not touch the two lines | 587 right typed PASSes to stop 438, of which 432 are hidden letters | **Yes** |
| **(f) CAN'T CONFIRM for any height where the finder sees an outline** | No new wrong verdict | About half of the right PASSes in the outline and shadow sets, and some plain text | **Yes** |

- **Hidden letters at 10 to 20 px** are the real weakness found here. A height limit is a blunt answer to it. If it matters, it deserves its own look.
- Typed gradients are not affected by any of these: they already need letters of at least 64 px.

### Suggested wording (not built)

For (b), a note under the PASS:

> The letters are small in this image and seem to have an outline, shadow or glow. The contrast passes, but check by eye that the text is easy to read.

For (c):

> These letters are small in this image (22 px high) and seem to have an outline, shadow or glow, so this can't be confirmed. If you have a larger version of the image, check that instead. If not, look at it by eye.

For (d) or (e):

> These letters are too small in this image to confirm a pass: the tallest is 22 px high, and 24 px is needed. If you have a larger version of the image, check that instead. If not, look at it by eye.

The messages should not say "set the text colour yourself", because the colour was already typed. They should say "a larger version", not "make it larger": enlarging the same file adds no detail.

## Limits

- No recorded set has outlined text under 24 px. So nothing here shows how often a PASS on such text is wrong.
- The patch sets use the same boxes as the count of 2026-12-22, which left out most of the largest letters.
- Every run stayed under 20 minutes. The longest was `patch-held-out`, about 11 minutes.
