# Result: showing a found gradient (G2)

2026-12-20, branch `gradient-g2`. `main` is 9e0ad0a. Design: "G2" in `docs/GRADIENT-TYPED-DESIGN.md`. Rule: "Showing a found gradient (G2)" in `docs/DETECTOR-EVAL.md`, committed before the code and the run.

**The rule holds.** One run, nothing tuned. No verdict, number or status changed.

| Result file | Against `main` |
|---|---|
| Corpus | byte for byte the same |
| Drawn sets | byte for byte the same |
| Box sizes | byte for byte the same |
| Sweep A, its copies, B, C, D, Db, E (7 files) | byte for byte the same |
| Estimated route on gradN and grad2 | byte for byte the same once `gradient_parts` and `text_colours` are cut out |

The `main` files are those of G1 (ca46f53): no code has changed on `main` since. gradP1, gradP2, gradP3 and sweep F were not opened.

## The new fields on gradN and grad2

36 checks of a picture, copy and box. 18 have a High colour and so a result, at two limits: 36 results. All 36 are gradients and have three parts. On the pictures as they are, at 4.5:1:

| Picture | Box | Typical, by third | Failing, by third | Weakest part |
|---|---|---|---|---|
| N h | model | 1.47, 1.19, 1.28 | 100%, 100%, 100% | middle |
| N h | hand | 1.49, 1.19, 1.29 | 100%, 100%, 100% | middle |
| 2 h | model | 2.50, 2.77, 4.81 | 89.4%, 92.3%, 38.6% | middle |
| 2 h | hand | 2.42, 2.82, 4.78 | 88.6%, 93.0%, 37.8% | middle |
| 2 s | model | 4.43, 2.40, 9.48 | 50.6%, 59.3%, 25.2% | middle |
| 2 s | hand | 3.34, 1.56, 7.59 | 59.4%, 65.4%, 36.7% | middle |

These were not compared with a truth per third, because there is none. The failing share of 2 s is still about double the true one, and its blue-grey end is still wrong (`docs/GRADIENT-BASELINE.md`).

## What was found on the way

**The estimate does not always know that it is a gradient.** In 6 of the 18 High checks (all of 2 s) the estimate has no `text_colours`, but the check then finds a gradient. Announcing from the estimate, as
the design says, would name one colour beside a gradient. The page now announces an estimated colour after its check and says what the check found. "Estimate text colour" is answered a moment later for
the same reason.

## Choices the design left open

- **"Not a gradient: use one colour"** keeps the colour an estimate, with its marker, so no result changes. The choice stays when the box moves. "Estimate text colour" takes it back. It is not saved in the areas
  file, so a loaded area shows the gradient again.
- **The sentence about the weakest part** is also shown for a typed single colour when the picture has a gradient.
- **A failing share under 0.005%** reads "under 0.01%", not "0.00%".
- **An outlined gradient:** the message says "the gradient" in place of the single colour. Only the page changes it; the report is as before.
- **A colour being typed** is left alone when a gradient is found. If the colour field only has focus, focus moves to the button that takes its place.
