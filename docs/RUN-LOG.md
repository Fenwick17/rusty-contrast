# Run log

Investigations, stops and results that do not belong in `docs/DECISIONS.md`.

## 2026-12-12: same colour across lines (STOPPED)

The rule was written and committed in `docs/DECISIONS.md` ("Same colour across
lines") before it was run: High estimates within 12 per channel on one image
share one colour. It was written as a web helper with hand-worked unit tests,
measured once on all 16 corpus images, then removed. The threshold was not
changed.

Seven lines changed colour. "From truth" is the largest channel difference.

| Image and line colour | Shared colour | From truth | Median ratio | Failing % |
| --- | --- | --- | --- | --- |
| `flat-contrast-1` `#0208fd` | `#0107fd` | 2 to 2 | 8.552 to 8.571 | 0.00 to 0.00 |
| `flat-contrast-2` `#0208fd` | `#0107fd` | 2 to 2 | 1.767 to 1.771 | 100.00 to 100.00 |
| `photo-contrast-2` `#1b1c1b` | `#1b1b1b` | 1 to 1 | 6.005 to 6.049 | 46.31 to 46.28 |
| `photo-contrast-4` `#fb0102` | `#fc0202` | 3 to 2 | 3.292 to 3.319 | 90.40 to **88.17** |
| `photo-contrast-5` `#f6f7f8` | `#fafafa` | 9 to 5 | 1.381 to 1.420 | 100.00 to 100.00 |
| `photo-contrast-5` `#fefefd` | `#fafafa` | 2 to 5 | 7.287 to **7.024** | 33.84 to **35.24** |
| `photo-text-cyan` `#02d5fd` | `#02d6fd` | 2 to 2 | 2.067 to 2.085 | 100.00 to 100.00 |

| Condition | Result |
| --- | --- |
| 1. `flat-contrast-1.jpg` lines match | Passed |
| 2. No correct High moves outside 16 of the truth | Passed |
| 3. No status changes | Passed |
| 4. No median moves by more than 0.10 | **Failed**: 0.26 on `photo-contrast-5.jpg` |
| 5. No failing percentage moves by more than 1 point | **Failed**: 2.2 on `photo-contrast-4.jpg`, 1.4 on `photo-contrast-5.jpg` |

**Answers before and after are the same:** 31 correct High, 1 wrong High, 11 Low
and 0 None over 43 detected boxes. The wrong High is an 18x8 box on scenery in
`photo-text-cyan.jpg`, not a labelled line. These boxes come from the shipped
model run in Chromium by a test script; its image resize is not identical to
the page's, so a few boxes differ from the page and from the 40-box fixture.

**Why it failed.** Sharing a colour can move a line away from its true colour.
On `photo-contrast-5.jpg` the best white estimate was replaced by a greyer one.

**What this says about the original issue.** On `flat-contrast-1.jpg` the
difference is cosmetic: 0.02 on a ratio of 8.55, with the same result. If it
still looks wrong to users, a display note is safer than changing the colour
that is measured.
