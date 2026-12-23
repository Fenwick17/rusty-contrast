# Sure verdicts, stage 1: the count

2026-12-22, branch `sure-verdict-count`, `main` at 536463c. This is stage 1 of `docs/SURE-VERDICT-DESIGN.md`: **count only**. Nothing in the product changed, no rule was registered and no
limit was chosen.

## Result: stop, back to the design

**Two conditions cannot do their job, so by the design's own rule nothing is registered yet.**

1. **Close lines (row 8, condition 7): 28 wrong FAILs would still be sure,** the same number for estimated and typed colours.
2. **A new source of wrong PASS: 14 would still be sure,** again for both. Bars of nearly the text's colour behind large script letters are read as part of the text.
3. **Also new: 15 wrong FAILs** on soft hairline text whose colour the finder estimates wrongly.
4. **The cost is about twice what rule B allows** on the drawn sets: 49 to 60% of the right verdicts are lost, where 25% (typed) and 35% (estimated) are allowed. The largest single cause for a
   typed FAIL is condition 2: faint text does not "stand out", so it can never be "clearly found".
5. **Time:** 2 seconds holds for the median corpus area (about 1.4 s in WASM), but not for about a third of the areas. The slowest takes about 9 s.
6. **Letter height in the exact case:** there is too little data for a smaller limit. By the design it then stays 18 px.

What does work: no wrong typed-gradient verdict is left (0 of 50), none on the background audit (0 of 34), and none on hidden letters (0 of 619).

## How it was counted

- **The code is today's core.** `tools/detector-eval/crates/core-probe` compiles the same source files with a read-only probe added. For every PASS and FAIL the probe must give the same failing share and
  the same pixel counts as the real check, or the run stops. It never stopped. The December figures for close lines also came out exactly (178, 303 and 14; after the check 8, 228 and 6).
- **All boxes** of the 14 opened drawn sets were checked, as PNG and JPEG, except patch letters of 130 px and over: one picture in seven.
- **The box and JPEG changes** ran on every wrong verdict, on the whole background audit and on the corpus. For right verdicts in the other sets they ran on a fixed one in six. So the losses there are
  estimates; the wrong verdicts are all counted. Right FAILs on hidden letters did not get them, because rule B has no limit for those.
- **JPEG** is a stand-in for the planned core code. 99.5% of its values are within 2 levels of Pillow's.
- **Condition 2** is read as: the finder finds the text from the image alone, drops no shape, and that text has the area's colour. For an estimate this also means that the colour is not the fallback's.
- **Not opened:** `neighbour-held-out`, sweep F, and every local picture of Adam's. So the thin sweeps, H1, H2 and the gradient photos are not in this count, and rows 15, 16 and 19 are untested. The
  corpus in the repository was used.

## 1. What stays sure

### The background audit (1,200 checks, all changes run on all of them)

"Stopped by" counts each condition alone, so the columns overlap.

| Verdict | Today | Stopped by 1 | 2 | 3 | 4 | 5 | 6 | 7 | **Sure** | Demoted | Rule B allows |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Typed, right PASS | 372 | - | 66 | 12 | 0 | 113 | 22 | 48 | **188** | 184 | 93 |
| Typed, right FAIL | 364 | - | 168 | 7 | 5 | 49 | 17 | 53 | **157** | 207 | 91 |
| Estimated, right PASS | 348 | 132 | 27 | 4 | 0 | 120 | 20 | 51 | **143** | 205 | 121 |
| Estimated, right FAIL | 315 | 105 | 117 | 9 | 2 | 95 | 14 | 34 | **126** | 189 | 110 |
| Typed, wrong PASS (4 hidden, 2 other) | 6 | - | 5 | 4 | 0 | 5 | 5 | 0 | **0** | 6 | |
| Typed, wrong FAIL | 12 | - | 4 | 5 | 4 | 9 | 0 | 0 | **0** | 12 | |
| Estimated, wrong FAIL | 16 | 13 | 11 | 3 | 3 | 16 | 1 | 0 | **0** | 16 | |

Right FAILs on boxes with hidden letters (47 typed, 268 estimated) are apart, as in the design. Conditions 2, 3, 4, 6 and 7 already stop all of them.

### Against the forecast (section 3 of the design)

| | Forecast: right PASS / FAIL, wrong FAIL left | Counted, same conditions | Counted, all conditions |
|---|---|---|---|
| Typed (3, 4, 6, edges) | 346 / about 320, 4 | 334 / 341, 4 | 188 / 157, 0 |
| Estimated (3 and 6) | 334 / about 300, 15 | 324 / 293, 12 | 143 / 126, 0 |

- The forecast was close for what it covered. The rest was "not known", and that is where the cost is: conditions 1, 2, 5 and 7.
- Of the 4 typed wrong FAILs that should fall to condition 2, 2 do. The changes (condition 5) stop the other 2. All the estimated ones fall to conditions 2 to 4, as forecast.

### All opened drawn sets

"Sure" is out of the checks that got every change. Hidden letters and outlined text are apart.

| Verdict | Today | Left by 2, 3, 4, 6 and 7 | **Sure** |
|---|---|---|---|
| Typed, right PASS | 13,565 | 11,729 | 1,737 of 2,410 (72%) |
| Typed, right FAIL | 13,294 | 5,464 | 874 of 2,354 (37%) |
| Estimated, right PASS | 13,184 | 11,926 | 1,404 of 2,344 (60%) |
| Estimated, right FAIL | 10,715 | 5,734 | 627 of 1,907 (33%) |
| Typed gradient, right PASS | 1,949 | 1,875 | 251 of 350 (72%; rule B asks 85%) |
| Typed gradient, right FAIL | 1,909 | 914 | 129 of 335 (39%; rule B asks 50%) |
| **Typed, wrong PASS** | 105 | 20 | **14** |
| **Typed, wrong FAIL** | 1,041 | 56 | **28** |
| **Estimated, wrong PASS** | 209 | 16 | **14** |
| **Estimated, wrong FAIL** | 716 | 72 | **43** (28 close lines, 15 hairline) |
| Typed gradient, wrong FAIL | 50 | 0 | 0 |
| Hidden letters, wrong PASS, typed / estimated | 580 / 39 | 2 / 1 | 0 / 0 |

Outlined, shadowed or glowing text has no true verdict and does not count in rule A. Measured on its fill, 2 estimated PASSes there would be sure and wrong.

Per set, the wrong verdicts today and those still sure:

| Set | Typed: wrong PASS, FAIL | Sure | Estimated: wrong PASS, FAIL | Sure |
|---|---|---|---|---|
| `gradient-dev` / `-held-out` | 4, 41 / 8, 50 | 0 | 0, 14 / 0, 24 | 0 |
| **`gradient-large-held-out`** | 64, 58 | **14 PASS** | 31, 69 | **14 PASS** |
| **`neighbour-dev`** | 0, 459 | **28 FAIL** | 178, 317 | **28 FAIL** |
| `patch-dev`, no hidden letters | 0, 60 | 0 | 0, 40 | 0 |
| **`patch-held-out`**, no hidden letters | 0, 60 | 0 | 0, 74 | **15 FAIL** |
| `shadow-dev` / `-held-out`, plain text | 0, 43 / 2, 28 | 0 | 0, 14 / 0, 4 | 0 |
| `sky-dev` / `-held-out` | 0, 65 / 0, 21 | 0 | 0, 87 / 0, 11 | 0 |
| `steep-dev` / `-final` / `-held-out` | 12, 39 / 6, 22 / 9, 86 | 0 | 0, 10 / 0, 14 / 0, 31 | 0 |
| `text-variety` | 0, 9 | 0 | 0, 7 | 0 |

### Corpus (42 labelled boxes, no true verdict)

| | PASS today, sure | FAIL today, sure | Demoted, and allowed by rule B |
|---|---|---|---|
| Typed | 11, **8** | 31, **11** | 3 and 20; allowed 3 and 7 |
| Estimated | 9, **5** | 22, **9** | 4 and 13; allowed 3 and 9 |

### What costs the most

- **Condition 2 on faint text.** It stops 7,107 of the 13,294 right typed FAILs on the drawn sets and 19 of the 31 on the corpus. In 92% of the drawn cases and all 19 corpus cases, the finder found no text
  in the image alone. It needs text to differ from its surroundings by more than 48 levels, and the text that fails is often fainter than that.
- **JPEG on estimates.** Saving at quality 75 changes the result or the estimated colour of 606 of 2,344 right PASSes (26%), and quality 90 of 463 (20%). The colour is the main reason: condition 1 alone stops 428.
- **The smaller box, 12%,** is the change that turns the most right typed FAILs (218 of 2,354).

### Why the 14 wrong PASSes get through

They are 3 pictures: solid script letters of 72, 96 and 128 px, saved as JPEG, with bars behind them of nearly the text's colour. In truth 10.8 to 37.8% of the background fails. Measured: 0%.

- The finder joins the bars to the letters, so the bars are never measured. The mistake is the same after every change, and all other conditions hold.
- A typed colour has a check for this ("letters may be hidden"), but it runs only when every pixel of one colour is counted, not when the finder found the text.
- Nothing in the design looks for this. It belongs next to rows 2 and 4, which list only small letters.

The 15 hairline wrong FAILs (`patch-held-out`, blurred pictures, letters of 20 and 36 px) have an estimate that blur has mixed with the background. It comes from the finder, not from the fallback, so condition 2 trusts it.

## 2. The traces

### Row 8: a strong line next to a faint one

303 of 800 estimated checks are wrong FAILs, and 228 are left after the December check, as before. In those 228:

| | |
|---|---|
| The estimated colour is that of the other line | 0 of 228 |
| Failing pixels that were compared with the faint line's colour | 98.4 to 100% |
| The faint line's share of the text pixels | 10 to 59%, median 37% |
| Failing share | 8 to 41%, median 21% |
| The faint line has at least one part that the box does not cut | 228 of 228 |
| The two lines are read as one gradient | 213 of 228 |
| Read as "several colours without a steady direction" | **0 of 228** |

**Cause: both lines are found and both are measured.** The background beside the faint line is compared with the faint line, and it does fail. The estimate and the measurement are right; the box holds two lines.

**Why nothing stops it:**

- The December check asks for a cut part whose colour differs from *every* whole part. One small whole piece of the faint line is enough to switch it off.
- The "several colours" test cannot fire. One line above another in another colour looks exactly like a steady change from top to bottom.
- Conditions 3 to 5 (mostly the 30% limit for gradients, and the changes) stop 200 of the 228. The other **28** fail by 30 to 41%, have empty strips of at most 25%, and survive every change. 21 are boxes moved towards the other line and 7 are grown by 50%.

**Typed colours too.** The design lists row 8 for estimates only. With the strong line's true colour typed, 341 of 800 are wrong FAILs, 266 after the December check, and the same 28 stay sure.
Next to another strong line it is 58, with none left.

### Row 17: a typed gradient, box on the first word

All 42 have two causes, and together they explain all of it:

| Failing pixels | Least | Median | Most |
|---|---|---|---|
| Compared with the **next word**, outside the box | 32% | 72% | 100% |
| Letters of the word itself, **measured as background** | 0% | 27% | 68% |
| Neither | 0% | 0.5% | 14% |

- **The next word.** The finder looks a little outside the box. Beside the last letter, the next word is sometimes the nearest text, and it is darker. Without these pixels, 16 of the 42 would still fail.
- **Letters not matched.** The place of the gradient is slightly off, so some letters do not have the colour expected there.
- Without both, the failing share is 0.06% in the median and 0.94% at most, so none of the 42 fails.

The 30% limit stops all 42 (they reach 25.1%), but it also costs many right FAILs. The first cause is a fault in what is compared, not in the margin.

## 3. Time

All figures are from Adam's machine: one thread, 42 labelled corpus lines, release build. The median area is 427 x 91 px on a 1280 x 720 picture.

| | One full check | The 14 changes | Areas over 2 s |
|---|---|---|---|
| Native, the median area | 59 ms | **0.74 s** | |
| Native, middle of all 42 | 74 ms | 0.91 s | 11 of 42 |
| WASM (what the page runs), the median area | 178 ms | **about 1.4 s** | |
| WASM, middle of all 42 | 179 ms | about 1.7 s | **at least 14 of 42** |

- **2 s is plausible for the median area, which is what the design asks. It is not plausible for every area.**
- Time depends on the picture more than on the size. The areas just below and above the median take 4.2 s and 2.9 s natively, and about 6 s in WASM. The slowest is about 9 s.
- In WASM only the 8 box changes were timed (0.93 s for the median area). The other 6 are worked out from that and from the native times.
- These are for one area. A page with five areas takes five times as long on one worker.
- Stopping at the first change that fails helps only for results that are not sure.

## 4. Letter height in the exact case

Typed colour, at least 95% of the measured background within 2 levels of its median. Heights are of the tallest letter **found**, inside the box. The stored results hold no letter heights, so they come from this run's
result files. PNG only; no JPEG below 18 px met the test.

| Tallest letter | Right PASS | Right FAIL | Wrong PASS | Wrong FAIL | CAN'T CONFIRM |
|---|---|---|---|---|---|
| Under 10 px | 0 | 46 | 0 | 0 | 0 |
| 10 to 13 px | 0 | 4 | 0 | 0 | 0 (3 with hidden letters) |
| 14 to 17 px | 9 | 16 | 0 | 0 | 0 |
| 18 px and over | 904 | 321 | 0 | 24 | 67 |
| *Under 20% of the text pixels near the typed colour:* | | | | | |
| 14 to 17 px | 23 | 2 | 0 | 2 | 0 |
| 18 px and over | 1,778 | 297 | 0 | 19 | 31 |

**This looks good for small letters, but it is not evidence:**

- **Most of the small ones are not small letters.** 66 of the 68 right FAILs under 18 px are faint lines of 32 and 80 px type of which only pieces were found.
- **There is no right PASS under 14 px at all.** The sets with real small letters (`patch`) have a noisy background and miss the "clean and flat" test.
- **No case is near 4.5:1.** Every true failing share here is 0% or 100%.
- **The 20% test** is missed by 27 of the 52 checks at 14 to 17 px, and by 2,125 of the 3,441 at 18 px and over. On gradient text one typed colour covers little, so this says little about plain text.

**The nearest thing to it:** sharp PNG letters with nothing hidden, on a slightly noisy background (`patch-dev` and `patch-held-out`). The true verdict is always PASS.

| Tallest letter | Right PASS | Wrong FAIL | CAN'T CONFIRM |
|---|---|---|---|
| Under 10 px | 3 | 3 | 0 |
| 10 to 13 px | 71 | 4 | 0 |
| 14 to 17 px | 24 | 0 | 0 |
| 18 px and over (type up to 36 px) | 160 | 4 | 4 |
| No text pixels of the typed colour | | | 15 |

Blurred the same way, 10 to 13 px gives 35 right and 16 wrong, and 14 to 17 px gives 30 right and 6 wrong.

A real answer needs a small new set: small sharp text on one flat colour, in several fonts, with ratios on both sides of 4.5:1.

## For Adam to decide

1. **Two lines in one box.** Neither check of condition 7 sees them. The trace suggests a direct test: two groups of rows, each of one flat colour. It needs its own design.
2. **Things of nearly the text's colour behind large letters.** Running today's "letters may be hidden" check also when the finder found the text is the obvious thing to test. Its cost is not known.
3. **Condition 2 and faint text.** As written, most real FAILs become "likely fail". Either accept that, with new limits in rule B, or design another way to be sure about a FAIL of faint text.
4. **Time.** Keep "the median area" as the limit, or set one for every area.
5. **Small letters.** Draw the set above, or keep 18 px everywhere.

Tables: `tools/detector-eval/sure-verdict-count.py` (see the README there for the commands).
