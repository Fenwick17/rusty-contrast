# The 40% text-share limit (H2 line 1)

Read-only note, 2026-12-17. Nothing in the code was changed.

## Where it is

- `crates/contrasty-core/src/flat.rs`: `DEFAULT_MAX_TEXT_SHARE = 0.40` (line 68),
  `reliability()` (line 989), `area_status()` (line 1009).
- `docs/DECISIONS.md`, "Reliability signals" (slice 4, commit `cc358fb`,
  2026-12-03): `text_share` = text pixels / box pixels; above 0.40 the
  separation is "unreliable", reliability is `low`, and a pass becomes
  `unverified` (CAN'T CONFIRM). A fail always stands.

## What it protects against

Every pixel within the tolerance of the given colour counts as text and is not
measured. If most of the box matches that colour, the colour may really be the
background (or a large patch of it), so a pass could rest on the wrong pixels.
The rule dates from before the text finder; the later "Letters hidden by their
own colour" check covers part of the same risk.

## Which paths use it

Only `measure_one_colour()` (line 856), the plain one-colour measurement.

- **Typed colour:** `check_area()` (line 636) first asks the finder for more
  text than the colour alone (`adds_text`, at least 8 pixels). For solid text
  the finder adds nothing, so it falls back to `measure_one_colour()` and the
  limit applies. This is what happened on H2 line 1.
- **Estimated colour:** `check_estimated()` (line 742) uses `measure_found()`
  and `trust()`, which never look at text share. The plain measurement (with the
  limit) is only the fallback when the text is not found, and a pass is
  unverified there anyway.

## Numbers

- H2 line 1 (Anton, `#000000`): 14,036 of 32,816 box pixels = 42.8% text.
  Typed: CAN'T CONFIRM, no reason code, typical 15.54, 0.00% failing.
  Estimated: PASS on the same box and colour.
- H1/H2, 12 lines with the truth typed: 5 are over 40% (all H2: lines 1 to 5,
  42.8% to 52.7%). Lines 2 to 5 fail anyway, so only line 1 is affected.
  H1 lines are 24.8% to 38.3%.
- Corpus, 42 lines with labelled boxes (`cargo eval-detect --ratio-audit`):
  highest share 25.85% (`cursive-overlap.jpg` line 2); the closest line needs
  1,543 more text pixels to cross 40%. 0 lines affected (31 fail, 11 pass).

## If typed colours skipped the limit

- H2 line 1: CAN'T CONFIRM becomes PASS (15.54, 0% failing). Its other
  reliability test (background within 32 of the text colour) would not fire:
  0% failing means no background pixel is that close to black.
- H2 lines 2 to 5, all H1 lines, all 42 corpus lines: no change.
- Net over 54 lines: 1 verdict changes, unverified to pass; 0 new fails.

## Experiment: rule S (pre-registered 2026-12-17, before any run)

Branch `confirm-limit-test`. One round. Evaluation tool only
(`cargo eval-detect --confirm-limit <folder>`); `contrasty-core` is not changed.

**Lines.** The 42 labelled corpus lines (labelled boxes, default settings) and
the 12 H1/H2 lines (the model's boxes from the areas files, matched to
`truth.md` lines as in the solid baseline, the files' own settings).

**Colours typed** (`estimated: false`, a fresh memory per check):
- truth: the line's truth colour;
- background: the per-channel median of the estimator's ring round the box
  (pad `max(4, round(0.3 x box height))`, clipped to the image; an even count
  takes the upper of the two middle values' rounded mean, as in core).

**Verdicts** (PASS, FAIL, CAN'T CONFIRM, from the core status):
- current: default settings;
- no limit: the same with `max_text_share = 1.0`;
- rule S: the no-limit verdict, except that a PASS which the current rule does
  not give (only the 40% limit differs) stays PASS only if the typed colour
  passes the stroke test; otherwise the current verdict. FAIL always stands.

**Stroke test.** The estimator's own `region_has_accepted_line` (8-neighbour
components, same constants), reached through the public `estimate_text_colour`
on a two-colour copy of the frame: every box pixel within the text tolerance of
the typed colour becomes exactly that colour, every other pixel a far colour
(each channel 255 if below 128, else 0). The mask, box and image height are then
the same as on the photo, the ring is all the far colour, so the typed colour is
among the returned candidates exactly when the test accepts it. The run stops if
the typed tolerance differs from `TEXT_COLOUR_TOLERANCE`. Self-check: every
candidate the estimator returns on the real photo must also pass on its copy.

**Step 1 report:** for the 54 background-typed cases, the verdict under the
current rule and with no limit; the count of false PASS (PASS with the
background typed) with no limit.

**Success, all required:** (1) H2 line 1 with the truth typed is PASS under S;
(2) all 54 background-typed cases are FAIL or CAN'T CONFIRM under S;
(3) no other verdict differs between current and S over the 108 checks.
If any fails, S is rejected and nothing else is tried in this round.

## Result: rule S rejected (2026-12-17)

`cargo eval-detect --confirm-limit <folder>`, 54 lines, 108 checks, 54 s on
about two cores. The self-check passed on every line. JSON:
`target/detector-eval/confirm-limit.json`.

**Step 1, background typed (54 cases).**

| Verdict | Current | No limit | Rule S |
|---|---|---|---|
| FAIL | 48 | 48 | 48 |
| CAN'T CONFIRM | 6 | 0 | 2 |
| PASS | 0 | **6** | **4** |

With the limit off, 6 cases become a false PASS: `flat-contrast-1.jpg` line 1
(77.5% of the box), `photo-contrast-7.jpg` lines 1 to 3 (53.7% to 55.6%),
`photo-text-black.jpg` line 2 (71.3%) and H2 line 1 (52.1%). In each, the
40% limit is the only thing that stops the pass.

**Step 2, rule S.** The stroke test rejects 2 of the 6 (`flat-contrast-1.jpg`
line 1, `photo-text-black.jpg` line 2) and accepts 4: the background between
the letters of `photo-contrast-7.jpg` lines 1 to 3 and of H2 line 1 forms
accepted lines of components.

- (1) H2 line 1, truth typed: CAN'T CONFIRM to PASS. Met.
- (2) No background-typed PASS: 4 false PASS. **Not met.**
- (3) No other change: the 4 above change; none of the other 53 truth-typed
  lines changes (41 FAIL, 12 PASS). **Not met.**

Rule S is rejected and was not tuned. The 40% limit stays as it is. Typing the
background colour on a tight box is exactly the case the limit catches, and the
stroke test cannot tell the gaps between large letters from letters.

## Checking the advice (2026-12-18)

Before the page asked for a larger box, the advice was checked with the CLI (default settings).
Each box was grown about its centre: width and height times 1.1, 1.2 and 1.3, rounded, clipped
to the image.

| Line, colour typed | +0% | +10% | +20% | +30% |
|---|---|---|---|---|
| H2 line 1, truth | 42.8% unverified | 35.4% pass | 29.8% pass | 25.2% pass |
| `flat-contrast-1.jpg` line 1, background | 77.5% unverified | 81.5% unverified | 82.8% unverified | 81.5% unverified |
| `photo-contrast-7.jpg` line 1, background | 55.6% unverified | 58.1% unverified | 60.2% unverified | 61.5% unverified |
| `photo-contrast-7.jpg` line 2, background | 55.2% unverified | 58.0% unverified | 59.7% unverified | 59.9% unverified |
| `photo-contrast-7.jpg` line 3, background | 53.7% unverified | 56.1% unverified | 58.2% unverified | 60.1% unverified |

A larger box lowers a real text colour's share and raises a background colour's, so following
the advice gave no false PASS here. The background colours are the ring medians from the
rule S run.
