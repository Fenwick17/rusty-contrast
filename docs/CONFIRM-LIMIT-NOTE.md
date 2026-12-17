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
