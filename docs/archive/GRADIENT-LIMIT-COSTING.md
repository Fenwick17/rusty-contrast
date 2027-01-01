# What it would cost to stop at the gradient limit

2026-12-26, branch `gradient-limit-costing`. Counting only: no code, threshold or test changed, and nothing is adopted. It follows `docs/archive/GRADIENT-WORD-DIAGNOSIS.md`.

**The idea.** For a typed gradient, the app looks for the gradient's start and end up to half a box width past the box. If the place it chooses lies exactly on that limit, the result becomes CAN'T CONFIRM, with a reason. It is never PASS or FAIL.

## Answers

1. **It removes every wrong FAIL it was meant for:** 42 of the 42 in the shipped app, and 11 of the 11 that round 1 left.
2. **It costs few right FAILs:** 13 of 1,909 (0.7%), and none on the photos.
3. **It costs many right PASSes: 163 of 1,949 (8.4%). This is not 0.** What is 0 by construction is new PASSes, because the rule can only take a verdict away. There are 0 wrong PASSes before and after.
4. **So about four right verdicts are lost for each wrong one removed** (176 for 43).
5. **The cost is all on one kind of box:** one word of a longer line, with a gradient from left to right. There, 163 of the 193 right PASSes (84%) are lost. On boxes round the whole line, no verdict changes.
6. **The corpus cannot answer its question.** None of its 17 images has a typed gradient, so there are 0 checks to take a share of.

## The counts

Each cell is "at the limit, of all": how many verdicts of that kind would become CAN'T CONFIRM.

| Set | Checks at the limit | Wrong FAIL removed | Right FAIL lost | Right PASS lost |
|---|---|---|---|---|
| **Shipped app** | | | | |
| `gradient-large-held-out` | 301 of 4,140 | 42 of 45 | 0 of 937 | 101 of 1,131 |
| `gradient-dev` | 27 of 1,380 | 0 of 0 | 4 of 305 | 23 of 371 |
| `gradient-held-out` | 60 of 1,380 | 1 of 1 | 9 of 317 | 39 of 349 |
| `steep-dev` | 1 of 900 | 0 of 4 | 0 of 350 | 0 of 98 |
| **All drawn sets** | **389 of 7,800 (5.0%)** | **43 of 50** | **13 of 1,909** | **163 of 1,949** |
| Gradient photos, as drawn | 0 of 132 | 0 of 0 | 0 of 120 | 0 of 12 |
| Corpus | no typed gradients | - | - | - |
| **With round 1 (d673306)** | | | | |
| `gradient-large-held-out` | 301 of 4,140 | 11 of 14 | 0 of 932 | 118 of 1,148 |
| All drawn sets | 389 of 7,800 (5.0%) | 12 of 19 | 13 of 1,899 | 180 of 1,966 |
| Gradient photos, as drawn | 0 of 132 | 0 of 0 | 0 of 110 | 0 of 12 |

- **"The 42" and "the 11"** are the wrong FAILs on `word` boxes with the fading gradient in `gradient-large-held-out`. They are 42 of the 45 and 11 of the 14 in that set.
- **Wrong FAILs that stay:** 7 of the 50. Six are `shifted` boxes and one is a `loose` box on a trap picture. None is at the limit, so this rule cannot reach them.
- **Wrong PASSes:** 0 in every row.
- **The rest of the 389** (170 in the shipped app, 184 with round 1) are CAN'T CONFIRM already.
- **The photos** were also checked with their two colours swapped: 100 of those 132 are at the limit, and all 132 are already CAN'T CONFIRM.

## Where the cost falls

- **Box:** 388 of the 389 are `word` boxes. The other is a `loose` box that is CAN'T CONFIRM already.
- **Which PASSes:** 151 of the 163 are on gradients that stay readable from end to end, and 12 are on the fading one. There the app can also end the gradient too early, but the drawn colours all pass, so the verdict is likely to come out right anyway.
- **Which FAILs:** all 13 are on the fading gradient, in the two older sets. That is 13 of the 19 right FAILs on left-to-right `word` boxes.
- **Top-to-bottom gradients** lose no verdict. A box round one word still holds the full height of the letters.
- **The limit says that the place is unsure, not that the verdict is wrong.** Of the 219 verdicts at the limit in the shipped app, 176 are right (80%).

## Against the project's own scale

- A wrong FAIL with typed colours is the second worst mistake, and CAN'T CONFIRM is the mildest. By that order the trade can be worth it.
- Round 1's rule 3 allowed at most 1% of right PASSes and 3% of right FAILs to be lost. This idea keeps the second (0.7%) and misses the first (8.4%).
- Unlike round 1's part B, it loses none of the photo FAILs.

## What the existing sets cannot say

- **How often real use reaches the limit.** The corpus has no typed gradients. The photo boxes all hold the whole of the text that has the gradient, so no real picture has a box round part of one. The 5.0% depends on how the sets were drawn: one box in six is a `word` box.
- **Other one-word boxes.** Every `word` box is on the first word. A box on a middle or last word was never drawn.
- **Right-to-left and bottom-to-top gradients.** The drawn sets have none.
- **Whether the reason would help.** If a box round the whole line is possible, asking for it should give a verdict. That was not tested with people.

Adopting it, or not, is Adam's decision. All these sets have been opened, so it would need its own registration and new held-out data.

## How this was counted

- **At the limit** means that the search chose the place, and its start or end lies exactly half a box from the box. A place taken from the text the finder saw is never at the limit. On every PASS or FAIL counted here, it was the end.
- **The scratch copy** was a git worktree outside the repo at d673306, with one addition: it printed the chosen place. For the rows "Shipped app" the same worktree held the code of `main` (edcdcd5), because the 42 exist only without round 1.
- **The rule was not built.** A PASS or FAIL at the limit was counted as CAN'T CONFIRM, which is all the rule does.
- **Check:** all 7,800 verdicts, reasons and failing shares equal the saved runs of 2026-12-24, for each code. The photos give round 1's recorded 122 of 132, and 132 of 132 for `main`.
- **Flags:** `--two-lines` on the four sets with a typed gradient (PNG and JPEG, 4.5:1), typed gradients only, and `--gradient-typed` on the 11 photos (4.5:1 and 3:1).
- The worktree and everything it printed are deleted.
