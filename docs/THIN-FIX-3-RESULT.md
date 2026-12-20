# Result: fix 3 (C1), thin typed text needs more to fail

2026-12-20, branch `thin-fix-3`. One round, nothing tuned. Rules and sets: `docs/DETECTOR-EVAL.md`, "Fix 3", with the hidden-letters reading in force. The rule:
`docs/THIN-FIX-DESIGN.md`, "Fix 3".

## Rule 6: sweep E

### The truth, written down before scoring

Worked out from the clean photo and black text (`#000000`) only, with a script of its own that does not use the app. The text is "Thin", Lato Hairline, 100 px. The box is the one
drawn by hand, 205 x 110. The end of the word crosses a dark part of the photo. True background is every pixel more than 2 px from a letter that can be seen in the difference between
the two pictures.

| True background (pixels) | Typical ratio | Worst | Below 4.5:1 | Below 3:1 | True verdict, both thresholds |
|---|---|---|---|---|---|
| 19,609 | 20.82 | 1.48 | **12.74%** | **9.65%** | **FAIL** |

- Counting a letter from 10, 15 or 25 levels of change gives 12.74 to 12.78% and 9.65 to 9.69%. The whole box, letters included, gives 12.67% and 9.53%.
- What fix 3 must do, typed: **FAIL at both thresholds.** A FAIL of `main` that becomes CAN'T CONFIRM is a lost verdict, and none is allowed.
