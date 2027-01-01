# Why 11 wrong FAILs stayed: the gradient beside the next word

2026-12-26, branch `gradient-word-diagnosis`. Observation only: no code, threshold or test changed, and no method is proposed. It explains the 11 cases left by round 1 of the typed gradient fix (PR 130, "A typed gradient compared with the next word" in `docs/DETECTOR-EVAL.md`).

## Answers

1. **The letters are found. They are lost when they are matched to the typed gradient.** Without the typed colours, the finder accepts all four letters of "Deep" in all 11.
2. **One cause is behind all 11: the app ends the gradient too early.** The box holds one word, but the gradient runs across the whole line. The app looks for its end no further than half a box width past the box. The real end is further away in all 11, and the app stops exactly at that limit in all 11.
3. **So the last letters are expected darker than they are.** The "p" is 14 to 27 levels off, and at most 12 is allowed. It is measured as background, in all 11. In 8 of the 11 the second "e" is lost too.
4. **Round 1 did not catch them for two reasons:** the lost letters were in pieces that do not look like letters (6), the background itself fails against the wrong colours (3), or both (2).
5. **A second round could reach all 11 only through the first cause.** More work on part B could reach at most 6, and part B is what lost 10 right FAILs on a real photo.

## The 11 cases

All are from `gradient-large-held-out`: a `word` box round "Deep" in "Deep dive", with a gradient from left to right that fades into the background. The truth is 0% failing in all of them.

- **Letters** are D, e, e, p: the share of each letter that was accepted as text, in %.
- **End** is where the gradient ends, in px from the left of the box: as the app placed it (always its limit), and the real one.
- **p off** is how far the expected colour is from the real one in the middle of the "p", in levels. **Next word** is the contrast between the end of "p" and the start of the "d" after it.
- **Without** is the failing share with what part B leaves out, and then with all four letters left out. Over 5% is a FAIL.

| # | Case | Failing % | Letters | End: app, real | p off | Next word | Without: part B, all letters | Group |
|---|---|---|---|---|---|---|---|---|
| 1 | bold serif 72, photo, JPEG | 5.83 | 91, 93, 87, 7 | 400, 491 | 14 | 1.16:1 | 5.83, 2.22 | A |
| 2 | bold serif 96, dark, JPEG | 7.26 | 95, 94, 0, 7 | 522, 649 | 17 | 1.16:1 | 6.69, 0.06 | A |
| 3 | heavy 96, dark, JPEG | 14.47 | 96, 96, 2, 4 | 498, 632 | 19 | 1.18:1 | 14.47, 0.07 | A |
| 4 | mono 96, photo, JPEG | 15.42 | 95, 95, 6, 0 | 486, 689 | 26 | 1.30:1 | 7.13, 3.57 | A |
| 5 | bold serif 128, photo, PNG | 15.77 | 100, 100, 97, 0 | 699, 876 | 17 | 1.16:1 | 7.10, 7.09 | B |
| 6 | heavy 72, photo, JPEG | 16.36 | 94, 96, 0, 5 | 381, 477 | 18 | 1.19:1 | 16.33, 4.29 | A |
| 7 | heavy 128, dark, JPEG | 16.59 | 97, 97, 1, 2 | 660, 844 | 19 | 1.18:1 | 16.59, 0.07 | A |
| 8 | heavy 96, photo, PNG | 19.48 | 100, 100, 90, 0 | 498, 632 | 18 | 1.18:1 | 6.12, 5.56 | B |
| 9 | mono 128, photo, PNG | 20.46 | 100, 100, 0, 0 | 649, 927 | 27 | 1.30:1 | 6.91, 6.66 | B |
| 10 | heavy 96, photo, JPEG | 20.74 | 97, 96, 3, 4 | 498, 632 | 19 | 1.18:1 | 20.67, 7.82 | A and B |
| 11 | heavy 128, photo, JPEG | 25.10 | 97, 98, 2, 2 | 660, 844 | 19 | 1.18:1 | 25.10, 10.59 | A and B |

"Photo" is the uneven drawn background of the set, not a real photograph.

- **How many letters:** three in cases 1, 5 and 8, and two in the other eight. They are always the first ones, and the finder always stops at "e" or "p".
- **The next word plays no part.** Part A already compares with text inside the box only. The step in colour to the "d" is small and ordinary.

## Causes and counts

| Cause | Cases | Could a second round fix it? |
|---|---|---|
| **1. The gradient ends too early.** The real end lies outside the range that is searched | **11 of 11** | **Yes, in principle.** The picture holds the information: the real place scores 2.0 to 2.7 times as high as the chosen one, by the app's own score |
| **2A. Lost letters are in pieces.** All are JPEG. A few pixels of the lost letter still match by chance, and the shape left over is cut along them. Its cut edge is not a sharp change of colour, so it fails the letter test | 6 alone, 2 with 2B | Partly. It would mean letting part B accept more shapes, and with today's letter test it already cost the photo its 10 FAILs |
| **2B. The background fails by itself.** On the uneven background, more than 5% is under 4.5:1 against the colour that is wrongly too dark. Leaving out letters does not help | 3 alone, 2 with 2A | Not by part B. Only by cause 1 |

Cause 1 makes the FAIL. 2A and 2B only say why part B did not stop it. In the three cases of 2B alone, part B did accept the "p" as a letter, and the result still failed.

**The reason for the cut edge in 2A is a reading, not proven.** It rests on how the shapes are made, and on the PNG of case 10, where the same "p" is whole and accepted.

## Compared with the rest of the set

The same prints were read for the other `word` boxes on fading lines in this set (32 pictures, PNG and JPEG, 64 checks with the 11).

- **The limit is reached in all 64.** So the 11 are not special in cause 1, only in how much it costs.
- **The wide fonts suffer.** In the sans and script fonts, "Deep" is a larger part of the line, the real end is 9 to 18% past the limit, and the last letter of the word is at most 12 levels off. In the 11 it is 23 to 43% past.
- **The others in the wide fonts** are all CAN'T CONFIRM: part B stopped them, the gradient was not matched at all, or (one) the letters found were too small.

## What a second round should know

- Cause 1 changes which colours are compared, so it can change numbers, and could create a PASS. Part B cannot.
- These pictures have been opened. They cannot serve as held-out data.
- All 11 are one text, one gradient and one direction. Nothing here says how a real picture behaves.
- That the 11 would pass with the gradient in its real place is expected from the truth (0% failing). It was not run.

Whether there is a second and last round is Adam's decision.

## How this was read

- **The list** is from the saved run in `target/detector-eval/two-lines/gradient-word`, the only saved run opened. It is the round 1 run: written on 2026-12-24 between 18:25 and 18:33, after the code commit and before the revert at 18:34, with the same sets, 11 wrong FAILs (6 heavy, 3 bold serif, 2 mono) and 5.83 to 25.10%.
- **The scratch copy** was a git worktree outside the repo. The last commit of PR 130 no longer holds the gradient code, because it was reverted there, so d673306 was used: the last commit of that PR with the code.
- **What it printed:** the place of the gradient that the app chose and the score of that place and of the real one; every shape tested, with its size, place, depth and the test it failed; and, for each pixel, the expected colour and whether it was matched, accepted, left over or measured.
- **Check:** all 64 verdicts, reasons and numbers were the same as in the saved run. The shares in the "Without" column were worked out again from the prints, and agree with every verdict of part B.
- **Letters** are the pixels of the PNG that have the drawn gradient's real colour, also for the JPEG.
- The worktree and everything it printed are deleted, and nothing from it is committed. No step took longer than 20 seconds.
