# Why the estimated colour gives more wrong FAILs and wrong High

Run on 2026-12-19, branch `estimated-colour-diagnosis`, core of `main` at fad6f70 (with thin text fix 1). Diagnosis only: no product code, threshold or rule changed, and no fix was built or run.
Words (right, wrong, High) are those of `docs/DETECTOR-EVAL.md`, "Fixes for thin text". Local images are given by label.

## Answer

**The wrong FAILs and the wrong High colours are two separate problems. They share only 10 of their cases.**

| | Cases | Main cause |
|---|---|---|
| Wrong FAIL, estimated colour | 91 | **81 have the right colour.** 76 come from how the check treats letters on a patch of their own colour, 5 from other measuring errors. Only 10 have a wrong colour |
| Wrong High | 60 | **40 are a piece of the background** (39 of them from Method C). 18 are JPEG smear on small text. 2 are blurred thin strokes |

1. **Replacing the estimate with the true colour leaves 82 of the 91 wrong FAILs.** A better estimator cannot close the gap.
2. **The gap is in the check.** With a typed colour, a patch counts as text and the result is CAN'T CONFIRM. With an estimated colour, the patch *and the visible letters joined to it* count as
   background, which is a FAIL.
3. **53 of the 75 patch cases are arguably not wrong.** Letters really are hidden there, and the test's true background leaves out hidden letters. The other 22 are FAIL only because visible letters were counted.
4. **Sweep C at 60 px:** no pixel of the word reaches black. The strokes agree with each other on a colour that is about 70% ink, and fix 1 can only see strokes that disagree.

## Method

- A scratch copy of the core (not committed) printed the route and the steps, and checked every box four ways. It gives all 1,200 stored drawn results, and 126 corpus results, exactly as before.
- Sets: the 1,200 drawn checks, sweeps A, B and C as they are (28 boxes), and the photo lines whose estimate was wrong. A wrong FAIL or wrong High always has High confidence, because a Low colour is not measured.
- Sweeps B and C are no longer held-out (recorded in `docs/DETECTOR-EVAL.md`). Sweeps D, Db, E and F were not opened.

## 1. Colour error

Cases by the difference from the true colour, in levels per channel.

| | | 0-4 | 5-8 | 9-16 | 17-32 | over 32 |
|---|---|---|---|---|---|---|
| **Wrong FAIL** (91) | Red | 67 | 11 | 3 | 0 | 10 |
| | Green | 77 | 4 | 0 | 0 | 10 |
| | Blue | 77 | 3 | 1 | 0 | 10 |
| | Largest channel | 67 | 11 | 3 | 0 | 10 |
| **Wrong High** (60) | Red | 3 | 0 | 1 | 11 | 45 |
| | Green | 14 | 6 | 1 | 1 | 38 |
| | Blue | 11 | 0 | 1 | 8 | 40 |
| | Largest channel | 0 | 0 | 0 | 15 | 45 |
| All High on one-colour text (788) | Largest channel | 608 | 83 | 37 | 15 | 45 |

- There is no middle ground: the colour is close or it is something else. The 10 wrong FAILs with a wrong colour are 113 to 229 levels off.
- The small errors (17 to 32) are in red and blue, with green nearly right. That is what JPEG colour smear does.

## 2. Counterfactual

The same 91 boxes, with the colour and the kind of check changed one at a time.

| Colour | Check used for | Wrong FAIL | Right PASS | CAN'T CONFIRM |
|---|---|---|---|---|
| Estimated | an estimate (today) | **91** | 0 | 0 |
| **True** | an estimate | **82** | 5 | 4 |
| Estimated | a typed colour | 19 | 1 | 71 |
| True | a typed colour | 13 | 10 | 68 |

- The colour accounts for 9. The check accounts for most of the rest.
- Of the 10 with a wrong colour, 8 are no longer a wrong FAIL with the true colour (5 PASS, 3 CAN'T CONFIRM).
- **The whole gap, 91 against 34:** 13 cases are in both. Of the 78 only with an estimate, 68 are patch cases that a typed colour makes CAN'T CONFIRM, and 10 pass when typed (9 wrong
  colours, 1 stripe). The 21 only with a typed colour mostly have no High estimate (18).

## 3. Route and confidence

| Route to the colour | All High (1,035) | Wrong FAIL (91) | Wrong High (60) |
|---|---|---|---|
| Method C, because the finder had no answer | 489 | 86 | 42 |
| Finder, everything that stands out | 377 | 5 | 12 |
| Finder, one clean line of letters | 169 | 0 | 6 |
| Drop shadow | 0 | 0 | 0 |

- **Every colour from Method C here follows "not separated" in the finder.** The finder had already said that text and picture cannot be told apart, and Method C's High ignores that.
- Method C's wrong High often just pass its 2x margin: 22 of 42 are under 3x. Another 11 have no real runner-up, so a margin cannot catch them.
- Sweeps: all 28 boxes are the finder (22) or no colour at all (6).

## 4. Causes

### Wrong FAIL (91)

| Cause | Cases | Evidence |
|---|---|---|
| **Letters on a patch of their own colour** | **76** (75 patch set, 1 gradient set) | Colour at most 15 off in all. Method C gave the colour |
| **A piece of background taken as the text colour** | **10** (sky set) | 78 to 92% "fails", truth 0%. 9 pass with the colour typed |
| Blurred stroke colour used for comparison | 2 | Thin text. Against the true colour the same pixels fail 0.0% and 0.5% |
| Sky followed as the end of a gradient | 2 | The box cuts the word. "Gradient" runs from the text colour to `#c3d0dd`, which is sky |
| Blurred letter edges measured | 1 | 5.5% against the 5% limit. Tight box, JPEG |

The last five are wrong FAILs with the true colour typed as well, so the estimate is not their cause.

**The patch in detail.** The patch and the letters that touch it join into one shape. The finder drops that shape as "not a letter", and dropped shapes are measured as background. The safeguard for
unclear text stops only a PASS; a FAIL over the limit counts as clear (`trust` in `flat.rs`). Failing pixels of the 75 cases:

| Failing pixels | Share | |
|---|---|---|
| The patch itself | 45% | Really the text's colour |
| Letters hidden by the patch, with their edges | 31% | Really unreadable, but not in the true background |
| **Visible letters** | **25%** | **A real error.** In 59 cases. 97% of them are joined to the patch |

Left out by turns: without the visible letters 53 of 75 are still over 5%. Without the hidden ones 28 are. The drawing script itself labels all 75 boxes "fail", because letters are hidden. The audit of
18 December counts only background more than 2 px from any letter, so there they are true PASS.

### Wrong High (60)

| Cause | Cases | Wrong FAIL | Other verdicts | Evidence |
|---|---|---|---|---|
| **Background patch** | **40** | 10 | 29 right FAIL, 1 CAN'T CONFIRM | Most pixels of that colour are background. 31 are the drawn clouds, 3 the real sky, 6 streaks and glow. From 23 pictures |
| **JPEG smear** | **18** | 0 | 10 right PASS, 7 right FAIL, 1 CAN'T CONFIRM | Read from real letter pixels. All 18 are right in the PNG of the same picture. 17 to 63 off, small text |
| Blurred edge colour | 2 | 0 | 2 right FAIL | Every pixel of that colour is partly covered. 81 and 83% of the way to the true colour, 10 px text |
| Ring contamination by text | 0 | | | In none of the 39 from Method C is the ring within 48 of the text's colour |
| A second colour in the text | 0 | | | All 60 are text of one colour |

- **What the ring does do wrong:** it keeps one background colour. Where the sky is blue *and* cloud, the ring says blue and the cloud inside the box passes as "not background", or the other way round. The
  estimate is 25 to 164 from the ring, but often close to the commonest background inside the box.
- **In 26 of these 39 the true colour is Method C's second candidate.** The page does not show it when the answer is High.
- Three of the 40 are right in the PNG: JPEG made the finder give up, and Method C took the sky.

**Photos.** The box sizes have 11 wrong High. Eight were traced, all from Method C: 4 are the black outline of `photo-contrast-small.jpg` line 1, 2 are on line 2 of the same picture and 2 are sky
(`photo-text-cyan.jpg` line 2). The 6 on `photo-contrast-small.jpg` are CAN'T CONFIRM, so they do no harm to the verdict. The other 3 (H1 lines 4 and 6) and the 5 of the corpus run were not traced.

## 5. Sweep C at 60 px

Both boxes give the same steps. The finder answers (everything that stands out, stroke depth 1); Method C has no candidate.

| At 60 px | Sweep A | Sweep B | **Sweep C** | C at 100 px |
|---|---|---|---|---|
| Pixels within 12 of the true colour | 4 | 3 | **0** (closest is 28 off) | 132 |
| Commonest stroke colour | `#384454` | `#c2c2c4` | **`#444548`** | `#060606` |
| Strongest stroke colour | `#1b2129` | `#c2c2c4` | **`#3f4044`** | `#070707` |
| Fix 1, test 1: distance between them, at most 12 | 43 | 0 | **5** | 1 |
| Fix 1, test 2: share at the strongest, at least 20% | 15.5% | 16.3% | **30.3%** | 25.5% |
| Answer | Low | Low | **High, wrong** | High, right |

- The stroke is 0.72 px, so no pixel can be full. `#444548` is **69% ink** and `#3f4044` is 71%. In A the commonest colour was 49% ink, because its upright stems are shared between two pixel columns.
- The word of C has sloping strokes. They cross the pixel columns, so many pixels are near the 72% maximum: 171 of 603 ink pixels are 60 to 80% ink, against 73 of 482 in A. The commonest
  and the strongest colour therefore agree.
- **Fix 1 asks whether the strokes agree with each other, not whether they reach their real colour.** Its design named this limit. A higher share cannot help: C at 100 px is right at 25.5% and C at 60 px wrong
  at 30.3%.
- **The harm is small.** The verdict is CAN'T CONFIRM at 4.5:1 and a right PASS at 3:1. With black typed, nothing is measured, because no pixel is near black.

## 6. What a fix would change, and break

**Forecasts from stored results. Nothing was built.** The drawn sets suggested these ideas, so they cannot also prove them: each would need its own registered rules and new held-out pictures.
Today's limits allow 18 lost right verdicts and 10% of right High as downgrades.

| Cause | Possible fix | Would gain | Could break |
|---|---|---|---|
| Patch | **P1. Keep visible letters joined to a dropped patch out of the background** | 22 of 75 wrong FAILs, to CAN'T CONFIRM | 0 of 191 right FAILs on the patch set. Telling a letter from the patch it touches is the hard part, and a mistake hides failing background. Other sets not counted |
| Patch | P2. CAN'T CONFIRM when a patch is found, as for a typed colour | 66 wrong FAILs | **146 right FAILs**, 8 times the limit. Only up to 15% failing: gains 58, loses 50 |
| Patch | P3. No code: decide whether hidden letters make a FAIL right | 53 would no longer count as wrong | Changes the meaning of the baseline. Typed results would need the same reading |
| Background patch | **B1. Method C needs 3x the runner-up for High** (method J) | 22 of 40 wrong High, 8 of 10 wrong FAILs. Photos, 3 box sizes: all 4 wrong High | 7 right High become Low, 5 right verdicts go with them. Photos: 7 of 104 right High become Low, 2 of them at the normal size |
| Background patch | B2. Never High from Method C when the finder is not sure | 42 wrong High | 446 right High. Not usable |
| Background patch | B3. Show the second candidate after a High too (slice 7c) | 26 of 39 become one click to correct | No verdict changes by itself. More on the page to read and announce |
| JPEG smear | S1. Report the strongest colour, not the commonest | 10 wrong High, 9 of them smear | 3 right High become wrong, which the rules do not allow |
| JPEG smear, blur, sweep C | S2. Never High for hairlines (depth 1) | 10 wrong High, and sweep C at 60 px | 56 right High, 55 right verdicts; also all 12 right hairline results of sweeps A to C |
| The last 5 wrong FAILs | Not an estimate problem | | Belongs to fixes 3 and 4 and to the edge rules |

**If something is done, the order I would suggest:**

1. **P3 first.** It decides whether 53 of the 91 are defects at all.
2. **B1.** It has the best ratio of gain to loss, and it was already recommended from the box sizes. It missed its own rule there by one, so adopting it is still Adam's decision.
3. **P1**, which is the only real error in the patch cases.

Leave JPEG smear, the blurred edges and sweep C alone: they cause no wrong FAIL in the drawn sets, and every forecast for them costs more than it gains.

## Limits

- The patch and sky sets are drawn to be hard. 31 of the 40 background cases share one drawn sky, so these shares are not how often it happens in real pictures.
- The 146 and 66 in P2 come from typed results with "letters may be hidden" as the reason. Nine more wrong FAILs have no such reason.
- For cloud-shaped patches the split between hidden and visible letters uses the widest the cloud can be, so visible letters may be undercounted there.
- The copies of sweep A (6 wrong High left after fix 1) were not traced again. Two of them, at 100 px and quality 75, are the only wrong FAILs there.
