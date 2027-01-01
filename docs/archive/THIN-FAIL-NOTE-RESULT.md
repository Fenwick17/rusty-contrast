# Result: a note on small fails of thin typed text

2026-12-20, branch `thin-fail-note`. `main` is b76fe2d. Design and rules: `docs/DETECTOR-EVAL.md`, "A note on small fails of thin typed text".

**No verdict and no number changes. Both rules hold.** The FAIL stays, and this line appears under its reason:

> This text is very thin. Blurred strokes can make the failing share look higher than it is, so check it by eye.

## When and how

- Typed colour, not ticked as outlined, text followed by the finder and thin, FAIL with a failing share over the limit and up to 3 times the limit (5 to 15% at the default).
- The report has a new optional field, `"note": "thin_text_fail"`. It is left out when there is no note, and the schema version stays 1.
- On the page it is ordinary text, part of the description of the area's row button after the fail reason. It is never announced.

## Evaluation

Every stored result was compared with `main`. All ten files are byte for byte the same, so nothing differs at any precision: zero changed cells, zero changed numbers.

| Set | Result |
|---|---|
| Sweep A, and its JPEG copies | identical |
| Sweeps B, C, D, Db and E | identical |
| Drawn sets | identical |
| Box sizes | identical |
| Corpus (`--gradient --real --each`) | identical |

The `main` side is the run made for fix 3. The code and pictures have not changed since. Sweep F was not opened.

## Where it shows

| Picture, typed black | Limit | Failing | True share | Verdict | Note |
|---|---|---|---|---|---|
| Sweep A, 100 px, model box | 4.5:1 | 13.68% | 0% | wrong FAIL | yes |
| Sweep A, 100 px, hand-style box | 4.5:1 | 11.79% | 0% | wrong FAIL | yes |
| Sweep E, 100 px | 4.5:1 | 12.96% | 12.72% | right FAIL | yes |
| Sweep E, 100 px | 3:1 | 10.63% | 9.65% | right FAIL | yes |

The note also shows on right FAILs, because the failing share cannot tell blur from a real fail (`docs/archive/THIN-FIX-3-RESULT.md`). That is why it asks for a look and does not call the result wrong.

## Tests

- Core: both ends of the range, a limit of 2%, thick text, and no note for outlined, estimated, steep or not-followed text. The report and the WASM JSON carry the code only when there is a note.
- Page (`web/tests/thin-fail-note.spec.js`): words, place, description, no announcement, the note going when the result changes, outlined text, axe in light, dark and at 320 px, and no
  sideways scroll at 320 px in wide fonts.
- The full definition of done passes locally. The mutation tests run on GitHub with the pull request.
- Not tested: NVDA and Orca, which are part of Adam's manual audit.
