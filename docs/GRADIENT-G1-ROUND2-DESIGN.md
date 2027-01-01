# Design: typed gradients, round 2

2026-12-20, branch `gradient-typed-design-2`. **Design only. Option A approved by Adam on 2026-12-20.** No product code was changed. gradP1, gradP2, gradP3 and sweep F were not opened or run.
It changes only how letter pixels are matched. Everything else stays as in `docs/GRADIENT-TYPED-DESIGN.md`. Why round 1 failed: `docs/archive/GRADIENT-G1-RESULT.md`.

**Forecasts** come from a throwaway copy of the G1 code outside the repository, run on gradN, grad2, `gradient-dev` and `steep-dev` only. With the G1 rule, its result files are byte for byte those of G1.

## Summary

| | Photos within rule 3 (72 needed) | Neat boxes that PASS (108 of 120 needed) | Wrong FAIL (at most 14 of 720) | Wrong PASS (0) |
|---|---|---|---|---|
| G1, as it was | 65 | 87 | 26 | 0 |
| **A. Allow for lost colour (recommended)** | **72** | **109** | **7** | **0** |
| B. Follow the colour along the letters | 48 | 93 | 0 | 1 |
| C. Large letters only | 65 | no small text | 9 of 360 | 0 |

- **A meets every rule in the forecast**, but with one neat box to spare. It was chosen using these same pictures, so this is not yet proof (see "How far to trust this").
- **B fails** three rules. **C is a last resort**, and by itself it does not even fix rule 3, because the photos that missed already have large letters.

## What JPEG does to the letters

Solid letter pixels of `gradient-dev` (JPEG, quality 85) against the colour they were drawn with. Each cell is the middle pixel / 99 of 100 pixels.

| Letters, fill | Largest channel | Brightness | Colour (Cb, Cr) | Ratio to the drawn colour |
|---|---|---|---|---|
| Small, yellow to orange | 37 / 113 | 3 / 15 | 21 / 63 | 1.05 / 1.21 |
| Small, white to grey | 10 / 26 | 3 / 14 | 5 / 13 | 1.03 / 1.14 |
| Large, yellow to orange | 6 / 77 | 1 / 10 | 3 / 44 | 1.02 / 1.14 |

- **The cause is confirmed.** Brightness survives and colour does not. On `2 h` and `2 s` at quality 75 (letters 230 px high) it is the same: at least 95% of the letter
  pixels that do not match are within 6 px of the edge of a letter. `2 v` was not settled: the line I compared it with was already off before the copy was saved.
- **Brightness is not quite the luminance of the contrast ratio.** JPEG keeps 0.299 R + 0.587 G + 0.114 B of the stored values. A pixel that loses colour keeps that, but its WCAG luminance moves, by
  up to 1.21 to 1 above. This does no harm to the text side, because the ratio uses the typed colour and not the pixel.
- **The lost colour goes one way:** towards the surroundings. The most that is lost, 63, is half the distance between the text and the dark background (127).

**Why brightness with one looser colour tolerance is not enough.** A background pixel with the brightness of the text is exactly a pixel that **fails**. A rule that takes it for text hides the failure.
With brightness within 12 and colour within 64, small text passes, but the sky of photo 2 is taken for text (failing share up to 4.3 points too low) and two pictures get a wrong PASS.

## A. Allow for lost colour (recommended)

### The rule

**1. A pixel matches with lost colour** when, for some loss `t` from 0 to 1/2 in steps of 1/16, every channel is within 12 of

> `e + t * (d - Y(d))`, with `d = l - e` and `Y(d) = 0.299 R + 0.587 G + 0.114 B` of `d`

Here `e` is the colour expected at that place and `l` is the median colour of its surroundings, which the finder already has. The shift changes the colour but not the brightness, so **the brightness must
still be within 12**. Colour may be off by more, but only towards the surroundings and at most half way. When the surroundings have the same tint as the text, as with white on grey, this is exactly the
rule of G1.

**2. Which pixels are text:**

1. **The span and the direction** are found as in G1, but scored with the match of step 1. The score is still `13 - d`, where `d` is the smallest largest-channel difference over the losses.
2. **First,** text is what matches as in G1 (within 12, nothing lost), plus what matches with lost colour within **3 px** of it. The eighths are counted on the G1 matches only; the other checks on both together.
3. **Only if that gives `gradient_not_matched`,** text is everything that matches with lost colour, and all checks are done again on it.

**3. A PASS needs at most 3% failing.** Between 3% and the limit of 5% the result is CAN'T CONFIRM, `too_close_to_call`. This is the limit that estimated colours already have
(`THICK_PASS_FACTOR`, 0.6 of the limit). A FAIL is not changed. It comes last in the order of reasons.

**New constants:** half the colour, steps of 1/16, 3 px (the finder's `NEAR`). Used again: 12, 3%. All of G1's stay. None is tuned after this.

### Where it goes

Start from the G1 code in 9433e50 (bring back a916f8b and 9433e50), then:

| File | Change |
|---|---|
| `core/typed_gradient.rs` | New `lost_colour_off(pixel, expected, surroundings)`, in whole numbers. `scores` uses it. `with_gradient` is split: place the span once, then `text_from(mask)` for step 2 and, if needed, step 3 |
| `core/text_finder.rs` | `local`, the surroundings, becomes visible inside the crate |
| `core/flat.rs` | `check_gradient`: the 3% limit. `message_for`: two new texts (below) |
| `eval/gradient_typed.rs` | Can also run `gradient-held-out`, for rule 6 only |
| Not touched | The estimated route, the one-colour route, the WASM and file formats of G1 |

### Hand-worked tests, written first

All tests of G1 stay as they are: their pictures are grey on white, so no colour can be lost. (Checked: all still pass on the copy.)

**The match.** Text `#ffdd00` (255, 221, 0), brightness 206.0. Surroundings `#12343f` (18, 52, 63), brightness 43.1. Half lost is (217.9, 217.9, 112.9).

| Pixel | Worked out | Matches |
|---|---|---|
| (218, 218, 113) | 0.1 from half lost | Yes. G1: 113 off |
| (218, 218, 124) and (218, 218, 126) | 11.1 and 13.1 | Yes, no |
| (206, 206, 206), a grey as bright as the text | 93.1 at best | **No** |
| (181, 215, 226), all colour lost | 113.1 at best | **No** |
| White text on grey 128: greys 243 and 242 | No tint, so nothing to lose: 12 and 13 | Yes, no |

**Areas.** The ten bars of G1 (4 px wide, 100 px high), `#ffdd00` to `#ff9e00` downwards on `#12343f`, box 20 px looser, so 12,960 px are measured. **Every bar pixel has lost half its colour.** "Line" is a
line across the whole picture that starts 10 px under the bars; 1 px of height is 152 px of the box.

| Case | Worked out | Expected |
|---|---|---|
| No line | The worst is the bottom row, 6.38:1 | PASS, 0%. (G1: nothing matches) |
| Grey line (169, 169, 169), 2 px. As bright as the text, 1.13:1 | 304 px | PASS, 2.35% |
| The same, 4 px | 608 px is 4.69%, over 3% | CAN'T CONFIRM, `too_close_to_call` |
| The same, 5 px | 760 px | **FAIL, 5.86%** |
| Line (200, 168, 94), 5 px: text colour with half lost | Matches, but its run of 152 px is over 1.2 x 100 | CAN'T CONFIRM, `text_not_separated`, never PASS |
| Four bars 12 px wide, 24 px apart, half lost in the outer 2 px, and that same line | The bars match as in G1, so the line is too far away to be text: 800 of 15,744 px | **FAIL, 5.08%** |
| The same without the line | | PASS, 0% |
| Half lost in the outer 3 px | The colour edge inside the stroke looks like two things that touch | `gradient_not_matched`. A limit of the method, on the safe side |

The copy gives the expected result in every row of the second table.

### Forecast

| Rule | Forecast |
|---|---|
| 1 | No wrong PASS in 2,388 typed checks |
| 2 | Holds. Only the typed route changes |
| 3 | 72 of 72. Furthest off: failing share 1.67 points (2.0 allowed), typical 2.5% (5%), worst ratio 0.02 (0.05) |
| 4 | 36 of 36 are `gradient_reversed` |
| 5 | Neat boxes 109 of 120 (90.8%): large 60 of 60, small PNG 26 of 30, small JPEG 23 of 30 (6 in G1). Wrong FAIL 7 of 720 (1.0%) |

- **The 11 neat boxes without a PASS** are all `gradient_not_matched`, in small light, serif and script letters. Four are PNG, so JPEG is not their cause.
- **What it costs.** Over the drawn sets, 119 right FAILs of G1 become CAN'T CONFIRM and 63 go the other way. Most of those lost are trap pictures with something of the text's colour behind it. 14 right PASSes
  also become CAN'T CONFIRM, and 98 go the other way.

### Risks

1. **A wrong PASS, when something behind the text is as bright as the text.** This is the main risk. What guards against it:
   - Grey, or any tint that is not on the way to the surroundings, does not match.
   - In step 2, only pixels within 3 px of certain text can be hidden. With the 2 px edge round them, that reaches up to 5 px.
   - In step 3 there is no such limit. What matches but does not look like letters blocks a PASS.
   - The 3% limit. **It is needed:** without it there are 7 wrong PASSes, all on trap pictures, with a true share of 5.2 to 6.6% and 4.0 to 4.8% found. So the closest was 1 point above the limit.

   What is left: something thin, tinted like faded text and shaped like letters, for example a second line of text in a duller colour. G1 has the same hole for the same colour.
2. **Rule 5 has one neat box to spare.** Any difference between the copy and the real code can lose it.
3. **A picture with 3 to 5% really failing is now CAN'T CONFIRM**, which rules 3 and 6 count as a miss. If P3 v turns out to be a true PASS in that range, it fails rule 6. No design picture is near it.
4. **Time.** The span search compares up to nine colours instead of one, for the pixels whose brightness fits. Not measured. It is reported in the build, against G1.

## B. Follow the colour along the letters (not recommended)

**The rule.** Text is what matches as in G1, plus everything the finder's own `follow` adds from there: neighbouring groups of pixels within 8 levels, joined when they touch the text with almost no change or
differ by at most 24. No new constants. The span, the eighths and the 3% limit as in G1 and A.
**Files:** `with_gradient` calls `follow`, which becomes visible inside the crate, and `flat.rs` as in A.

**Hand-worked tests first:** the bars above with everything half lost (`gradient_not_matched`: there is nothing to start from); the wide bars with a rim that fades by 8 levels a pixel (PASS, 0%); and the wide bars
touching a band that differs from them by 20 levels (the band joins, is too thick, and the result is CAN'T CONFIRM, never PASS). These were not tried on the copy.

**Forecast: fails rules 1, 3 and 5.**

- **It needs something to start from.** Some small JPEG letters have no pixel that matches at all. Small JPEG boxes go from 6 to 9 of 30.
- **It follows into the sky.** All 12 checks of `2 s` become `gradient_not_matched`, and on `2 v` the failing share is up to 7.8 points too low.
- **One wrong PASS that the 3% limit does not catch:** 6.0% really failing, 1.4% found. The text ran into the lines behind it.

The risk of a wrong PASS is larger than in A. `follow` knows what is similar, not which way JPEG moves a colour, so it has no reason to stop at a sky of nearly the text's colour.

## C. Large letters only (last resort, not chosen)

Keep the matching of G1 and refuse smaller letters with a message that typed gradients need larger text.

**What it costs**

- **Small text gets nothing,** and that is where 4.5:1 applies and a check matters most. The person must use one colour, which is wrong for a gradient.
- **It does not pass the rules either.** The seven misses of rule 3 are on letters 230 px high. On the large letters of `gradient-dev`, 57 of 60 neat boxes pass but 9 of 360 boxes (2.5%) are a wrong FAIL.
  It would still need the 3 px step of A.
- **The limit is a guess.** There are design pictures at 20 and 80 px capitals and nothing between.
- Rule 5 counts small letters, so it would need a new rule. That is loosening it.

## New wording for a typed gradient

Only for an area with a typed gradient. One colour keeps today's words. "Set the text colour yourself" is in both of today's messages, so both change.

| Reason | Message |
|---|---|
| `text_not_separated` | "Some of the letters could not be told apart from the picture, so this can't be confirmed. Check the two gradient colours and the direction, or draw the box closer to the text." |
| `too_close_to_call` | "The contrast is close to the limit, so this can't be confirmed. Check the two gradient colours and the direction, or look at it by eye." |

Test: both have exactly these words, neither tells the person to set the text colour, and the messages for one colour are unchanged.

## Registered rules

Copied to `docs/DETECTOR-EVAL.md` after approval, before any product code. **Rules 1 to 5 and their thresholds are those of "Typed gradients (G1)", word for word.** Nothing is loosened.

- **Rule 6, held-out, once, only if 1 to 5 hold:** gradP1, gradP2 and gradP3, 5 pictures and 60 verdicts, with rules 1 and 3. The truth is written down and committed first.
  The drawn set `gradient-held-out` is run in the same single look, with the limits of rule 5: no wrong PASS, PASS on at least 90% of the readable neat boxes, at most 2% wrong FAIL on all readable boxes.
  As in rule 5, only its fills of two colours that run down or across are used, as PNG and JPEG, typed with the colours they were drawn with.
- **The one method registered is A.** B and C are not run.
- **This is the second and last round.** If any rule fails, the code is reverted, typed gradients stop, and there is no third round.
- **Likeliest to fail:** rule 5 on neat boxes, then rule 6 on P2, whose light grey cloud is close to the text in brightness.

## How far to trust this

**Nine forms of the match were tried on the design pictures, besides G1 and B,** and A is the one that fits them best. The changes were made for reasons found in the pixels, but the choice was made with the
results in view. Rules 3 and 5 are therefore no longer an independent test of A: they only check that the real code does what the copy did. **Rule 6 is the only real test.**

| Form | Photos | Neat | Wrong FAIL | Wrong PASS |
|---|---|---|---|---|
| Brightness within 12, colour within 64 | 54 | 104 | 0 | 2 |
| The same, but G1 first, then 3 px, then everything | 60 | 104 | 5 | 4 |
| Colour within 12 of the way to the surroundings | 60 | 110 | 5 | 5 |
| The same without the 3 px step | 65 | 104 | 26 | 1 |
| The match of A, with the span scored as in G1 | 70 | 109 | 7 | 9 |
| The same, lost colour only up to 3 px deep in a stroke | 64 | 107 | 7 | 5 |
| The match of A everywhere at once, without steps 2 and 3 | 72 | 109 | 2 | 6, and 2 with the 3% limit |
| A without the 3% limit | 72 | 109 | 7 | 7 |
| **A** | **72** | **109** | **7** | **0** |

**A gap in rule 6:** all of its pictures have large letters, at quality 100 with copies at 90 and 75. Small text in a JPEG, the thing this round is meant to fix, has no unseen photo.
The drawn set `gradient-held-out` (other fonts, colours and words, quality 75, never run with a typed gradient) closes this gap.

## Adam's decisions, 2026-12-20

Made before any product code or registered run.

1. **Option A is approved,** with its constants and rules.
2. **Rule 6 also uses `gradient-held-out`,** once, with the limits of rule 5.
3. **The two messages** are the ones above. They never tell the person to set the text colour, and each says what to try next.
