# Run log

Investigations, stops and results that do not belong in `docs/DECISIONS.md`.

## 2026-12-12: weak second suggestion rule (STOPPED)

The rule was written and committed in `docs/DECISIONS.md` ("Weak second
suggestion") before it was run: drop the second candidate when its ring share is
at least half its inside share. It was implemented with hand-calculated unit
tests, measured once, then removed. The threshold was not changed.

| Condition | Result |
| --- | --- |
| 1. Cloud colour dropped on `photo-text-black.jpg` line 1 | **Failed**: `#c8d1da` is still suggested |
| 2. No model box loses the truth colour | Passed: 39 of 40 before and after |
| 3. No stress box loses the truth colour | **Failed**: 336 of 360 before, 334 after |
| 4. Answers and counts unchanged | Passed |

| Set | Correct High | Wrong High | Low | None |
| --- | --- | --- | --- | --- |
| 40 model boxes, before | 31 | 0 | 8 | 1 |
| 40 model boxes, with the rule | 31 | 0 | 8 | 1 |
| 360 stress boxes, before | 270 | 6 | 74 | 10 |
| 360 stress boxes, with the rule | 270 | 6 | 74 | 10 |

The two stress boxes that lost the truth colour are `photo-contrast-5.jpg` line 1
(grown 12%) and `photo-text-cyan.jpg` line 1 (shifted right). In both, the true
text colour was the second suggestion and is also common just outside the box.

**Why it failed.** The cloud sits mostly inside the box on
`photo-text-black.jpg`, so the ring does not show it as background. When a box is
slightly off, real text spills into the ring and looks like background. The ring
is weak evidence in both directions, so another ring threshold is unlikely to
work, and choosing one now would mean choosing it from these results.
