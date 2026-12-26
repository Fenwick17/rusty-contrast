# Why 11 wrong FAILs stayed: the gradient beside the next word

2026-12-26, branch `gradient-word-diagnosis`. **Stopped before any measurement.** The list of the 11 cases is not in the docs, and the task was to stop in that case. No code changed and nothing was run on a picture.

**The question is still open:** why were the letters in these 11 cases of round 1 (PR 130) not recognised as text? No cause is named here, and nothing here says whether a second round could work.

## What was looked for

| Needed | Where it was looked for | Found |
|---|---|---|
| Round 1 result | `docs/DETECTOR-EVAL.md`, "A typed gradient compared with the next word", "Round 1" | Yes |
| List of the 11 cases | The same section, and "Fix 3" in `docs/SURE-VERDICT-DESIGN-2.md` | **No, only totals** |
| Pictures | `target/detector-eval/gradient-large-held-out` (drawn, not committed) | The set is there, but which pictures are the 11 is not known |
| A flag that shows which letters were found | `cargo eval-detect`, by reading its source | **No** (see "Second gap") |

## What the docs say about the 11

- All are typed gradients on `gradient-large-held-out`, with a box round the first word of a line that fades into the background (`word` boxes on `vanish` pictures).
- By font: 6 heavy, 3 bold serif, 2 mono.
- The app measures 5.83 to 25.10% failing. The truth is 0%.
- Part A (compare only with text inside the box) did not change their failing share. Part B (letters that were not matched) did not fire.

## What is missing

For each of the 11: the picture name, PNG or JPEG, and its own failing share. The font totals do not give the names, because each font has several sizes, directions and backgrounds.

## Second gap: the letters

Even with the list, the existing flags cannot answer most of the questions asked:

| Asked for each case | Existing flags |
|---|---|
| How many letters were found | Not reported for a typed gradient. `--gradient-typed-sets` gives only the height of the tallest letter |
| Which part of the text | Not reported |
| Contrast against the next word | Not reported |
| Where the finder stopped | Not reported |
| Verdict, reason and failing share | Yes, `--two-lines` and `--gradient-typed-sets` |

`--sure-count` has a trace of whole and cut letters, but only for pictures that hold a second line in another colour.

## Decisions for Adam

1. **Where may the list come from?** `tools/detector-eval/first-word.py` picks out the 42 from two saved runs, and the 11 are those that are still FAIL in the run with the change. The folder `target/detector-eval/two-lines/gradient-word` looks like that run, by its name.
   It was not opened, because the task said not to search elsewhere. If it is not that run, the reverted code (last in d673306) has to be run again on this one set.
   **Recommended:** allow the saved run, and copy the 11 names into this file.
2. **How may the letters be read?** Either a new read-only flag in `tools/detector-eval`, or a scratch copy of the core that prints the finder's steps and is not committed, as for `docs/THIN-SWEEP-DIAGNOSIS.md`. Neither touches `crates/` or `web/`.
   **Recommended:** the scratch copy, because it can also show where the finder stopped.

With both answered, the diagnosis can be done as asked. Until then a second round has no cause to build on, which `docs/DETECTOR-EVAL.md` requires first.
