# Test image 2: why a readable line gets CAN'T CONFIRM

2026-12-24, branch `image2-too-close-diagnosis`, `main` at 860932c. Investigation only: no code, test or threshold changed.

Test image 2: dark text on a bright photo. 1280x720, one area `x=409 y=218 w=446 h=119`, true colour `#2c2400`. Local only.

## Answer

**The estimated colour is exact. A deliberate safety margin stops the PASS.** An estimated colour gets a PASS only when at most
5% of the background is below **4.95:1** (1.1 x 4.5). Here 10.72% is, although nothing is below 4.5:1.

**Typing the true colour does not give a PASS either.** A different rule stops it: the text covers 47.48% of the box, over the
40% limit for a typed colour. So the page's advice for this result, "set the text colour yourself to get a result", does not
work on this box.

## What the core says

| | Estimated colour (as the page works) | True colour typed |
|---|---|---|
| Colour | `#2c2400` | `#2c2400` |
| Status | unverified (CAN'T CONFIRM) | unverified (CAN'T CONFIRM) |
| Reason code | `too_close_to_call` | none; reliability `low` (text share) |
| Typical | 5.53:1 | 5.53:1 |
| Worst single pixel | 4.62:1 | 4.62:1 |
| Failing share (below 4.5:1) | 0% | 0% |
| Below 4.95:1 | 2,266 of 21,144 = **10.72%** | 2,280 of 21,265 = 10.72% (not used) |
| Text share of the box | 47.73% (not used) | **47.48%** (limit 40%) |

- **Estimate:** High, score 0.474, runner-up 0. `#2c2400` is the only candidate. The finder with its fallback and Method C alone agree.
- **The finder read the text as clearly found:** separated, no shape rejected, no outline seen, one colour. Its tallest shape is 95 px.
- **Distance from the truth:** 0 in red, green and blue. The typical ratio is 5.5301 estimated and 5.5292 typed. The small
  difference comes from which edge pixels each way leaves out, not from the colour.
- The estimated numbers are the ones seen on the page.

## The rule

`crates/contrasty-core/src/flat.rs`, function `trust()` (line 1000), called by `check_estimated()`:

```rust
if checked.close_pct > limit || (!found.thin && failing > THICK_PASS_FACTOR * limit) {
    return Trust::TooClose;
}
```

| Part | Value | Here |
|---|---|---|
| `limit` | `max_failing_pct`, 5% | |
| `close_pct` | share of the background below `CLOSE_FACTOR` (1.1) x the threshold: 4.95:1 | 10.72%, **over 5%** |
| `THICK_PASS_FACTOR` | 0.6 x the limit: at most 3% failing for thick text | 0%, does not apply |
| `THIN_FAIL_FACTOR` | 3 x the limit, only for thin text that fails | does not apply |

**What it is for.** It came with gradient text on 2026-12-12 (commit cba171a) and applies only to an estimated colour.

- `docs/DETECTOR-EVAL.md`, "The frozen method (Method G)", step 7: "Near the limit the answer is Unverified: thin text failing
  5% to 15%, thicker text failing 3% to 5%, or more than 5% of pixels under 4.95:1."
- `docs/DECISIONS.md`, "Gradient text": "An estimated colour must be backed by the image."
- The comment in the code: "A clear pass also holds with this much more contrast than the threshold."

So it guards against a wrong PASS when the estimate is slightly off. The notes do not say why the factor is 1.1 and not another number.
The test `a_close_pass_is_only_confirmed_for_a_given_colour` fixes the behaviour on purpose.

The typed result comes from `reliability()` and `DEFAULT_MAX_TEXT_SHARE` (0.40) in the same file. See `docs/CONFIRM-LIMIT-NOTE.md`.

## Cause

The estimate is not off, and the worst pixel (4.62 against 4.5) does not decide it. The darkest tenth of the photo behind the text gives
between 4.62 and 4.95:1, inside the 10% margin that every estimated colour must clear. The rule works as designed; it cannot know that this
estimate is exact.

## Options

Nothing here is decided.

| Option | Gain | Cost |
|---|---|---|
| **(a) Leave it** | Fails safe. No work, no risk | A readable line with an exact estimate stays CAN'T CONFIRM, and the page's advice does not help on this box |
| **(b) Clearer wording** | Says what happened: nothing fails, but too much is within 10% of the limit. Can drop or correct "set the text colour yourself" | Small. No verdict changes. The message is in the core (`AreaReason::message`), so its tests and the browser tests need a look. Showing the 10.72% needs a new optional report field. The result is still not a PASS |
| **(c) Tune the margin** | This image could become a PASS | A new pre-registered experiment and Adam's approval. It can add wrong PASSes, the worst kind of mistake. The typed colour would still be CAN'T CONFIRM, because the 40% limit is a separate rule |

### How many cases (c) would affect

Counted from the stored results of `docs/SURE-VERDICT-COUNT.md` (2026-12-22, before the two-lines and hidden-bars changes). Nothing was run again.
At 3% failing or less, only the 4.95:1 rule can give `too_close_to_call`, so those rows are certain. Between 3% and 5% the stored results do not
say which part of the rule applied.

| Estimated colour, `too_close_to_call` | Checks | PASS today | 0% failing: readable / not | Up to 3% failing: readable / not | 3% to 5%, rule not known: readable / not / hidden letters |
|---|---|---|---|---|---|
| Corpus | 42 | 9 | 0 / 0 | 0 / 0 | 0 / 0 / 0 |
| Background audit | 1,200 | 348 | 3 / 0 | 5 / 0 | 4 / 0 / 0 |
| 14 drawn sets | 51,356 | 13,455 | 61 / 0 | 222 / 7 | 57 / 19 / 2 |

- "Up to 3%" includes the 0% column. PNG and JPEG copies count separately.
- Without the 4.95:1 rule, up to 227 readable checks could become a PASS and up to **7 wrong PASSes** could appear. Another rule may still stop some of them.
- Of the 7, 4 are gradient text (true failing share 5.4% to 9.7%) and 3 are outlined text, which has no true verdict.
- None of the 64 checks like this image (0% failing) is unreadable. These sets are already open, so this is a count, not proof that a change is safe.
- `neighbour-held-out` was left out, and the thin sweeps are not in this count.

## Recommendation

(b), because the present advice is wrong for this box. (c) only if Adam's own images show this often.

## How it was run

`cargo eval-detect --local-image` ran but reports only the colour, not the verdict. The verdicts came from a throwaway program outside the
repository, which calls `estimate_area_colour` and `analyse_flat` with the default settings, and `core-probe` for the pixel counts. No step came near the 20-minute limit.
