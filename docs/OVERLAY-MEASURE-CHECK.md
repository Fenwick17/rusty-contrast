# Overlay measure check

Date: 2026-12-21. Investigation only: no product code changed.

**Question.** Does the page ever measure pixels that include its own drawings
(the red FAIL tint, the area outline and handles, badges, the heatmap)?

**Answer: no, it is already safe.** Every measurement reads the decoded file.
The visible canvas is only drawn on and is never read back. A browser test now
guards this (`web/tests/overlay-measure.spec.js`).

## Which buffer is measured

1. `web/main.js` `decodeImage` turns the chosen file into an `ImageBitmap`
   (`createImageBitmap(file, { colorSpaceConversion: 'none' })`) and keeps it as
   `state.image.bitmap`.
2. `sendImage` posts that bitmap to the core worker (`callCore('setImage',
   image.bitmap)`). It is cloned, not moved; the page keeps its own copy for
   display.
3. `web/core-worker.js` `setImage` draws the bitmap onto a new, private
   `OffscreenCanvas`, reads it once with `getImageData`, and keeps the bytes as
   `image.rgba`. Nothing else is ever drawn on that canvas.
4. Every core call uses `image.rgba`: `analyse_flat` (which runs
   `classify_area` for a typed colour and `measure_found` for an estimated
   one), `estimate_text_colour`, `estimate_area_colour`, `propose_areas` and
   `dominant_colours`.
5. The model detector (`web/detector.js` `resizeToDetectorInput`) draws the same
   `image.bitmap` onto its own small canvas, not the visible one.

The overlays go only to the visible canvas `#interactive` (`web/canvas.js`
`renderCanvas`: the bitmap first, then the heatmap, the tint, outlines, handles
and labels). The heatmap is an output of the core, drawn on top. The area crop
previews in `main.js` also draw from `image.bitmap`. No code calls
`getImageData` on `#interactive`.

So the measured buffer is the decoded original: not a canvas with drawings on
it.

## The test

`web/tests/overlay-measure.spec.js` loads the generated fixture
`flat_parity_split_400x200.png` and adds a failing area (white text on
`#b0b7c7`) so the tint, outline and handles are on screen. It then checks:

- the visible canvas differs from the file inside the box (the overlay is
  really there);
- after moving the box away and back, so the page checks again while the
  overlay is shown, the numbers (status, worst, 5th percentile, median, failing
  share, pixel counts) are equal to the first check;
- the same request run in the core directly gives the page's numbers on the
  file's pixels, and different numbers on the visible canvas. On the file:
  2.01:1, 100% failing. On the visible canvas: 3.91:1, 99.28% failing. So the
  test would catch the overlay leaking in.

## What "Worst point" is made from

`Worst point` on an area is `worst_ratio`, the lowest ratio of any single
**background** pixel in the area (`flat.rs` `measure`). Text pixels and **edge**
pixels are never measured.

- Typed colour (`classify_area`): a pixel within the text tolerance of the
  colour is text. Every other pixel within `edge_radius` (default 2 px, the
  "Edge radius" setting) of a text pixel is an edge and is skipped. The rest is
  background, compared with the typed colour.
- Estimated colour (`measure_found`): the finder marks the text. A pixel within
  `edge_radius` (2 px) of the nearest text pixel is skipped. Every other pixel
  is compared with the unblurred text colour of the text nearest to it, so on a
  gradient each pixel is compared with its own part of the text.

So the blended pixels right at the letter boundary (up to 2 px out) are not in
the figure. Pixels 3 px out and further are.

**How it can be exactly 1.00:1 next to "typical" 2.02:1 to 5.09:1.** "Typical"
is a median (of the whole area, or of each third of a gradient). Worst is the
single lowest pixel, so one pixel decides it. The page rounds down to two
places, so 1.00:1 means a ratio from 1.00 up to below 1.01: a background pixel
whose colour is almost the same brightness as the text it is compared with. The
code allows these causes:

1. A piece of text that was not marked as text, for example a letter part the
   finder dropped as "does not look like a letter", a dot, or a stroke that
   drifted outside the colour tolerance. It is compared with the text next to
   it, which is its own colour.
2. Blur or JPEG ringing that reaches further than 2 px. The finder's own
   constant `NEAR = 3` says a blurred edge can reach 3 px, but only 2 px are
   skipped.
3. Something in the picture with the text's brightness (a cloud, a highlight)
   more than 2 px from the letters.

Which one applies needs the image in question; this check did not use one.
Worst point does not decide the result. The failing share does (at most 5% of
background pixels may fail), so a single 1.00:1 pixel cannot fail an area on
its own. It does make the figure look alarming and hard to trust. If that is
worth changing, the options are interface ones (label it as one pixel, or show
the 5th percentile instead). Any change needs Adam's decision.

## Follow-up: one real picture (2026-12-21)

Adam's own local picture "LWS2-Finale" (1920x1080, not in the repo). One area:
x 1050, y 524, 771 x 283, angle -5, colour `#f98700` (estimated), threshold 4.5,
text tolerance 12, edge radius 2, max failing 5%. Gradient text, orange at the
top and red at the bottom, with a soft dark shadow, on a dark road. These are
the values in Adam's areas file for the picture (rerun against the file: identical results).

The core was run on the file's pixels from a scratch copy outside the repo with
a probe that records, for each measured pixel, the text colour it is compared
with. It gives the page's numbers: typical 3.78:1, failing 65.36%, text share
46.32%, worst 1.00:1 (1.0007), the same four regions. The finder found a
top-to-bottom gradient from `#f98600` to `#df1c00`.

### The 1.00:1 pixel

- Where: image (1578, 536). Colour `#bfab6c` (a light, greyish yellow).
  Compared with the text colour `#fc9200`. Luminance 0.4128 against 0.4125.
- Distance from the nearest text pixel: 9 px (Chebyshev), 10.3 px (straight
  line). Nothing in the 9 x 9 pixels around it is text or a skipped edge.
- What it is: **the photo.** It is not a letter pixel (it is far outside the
  text colour: blue 108 against 0) and not shadow or blend (it is light, and the
  shadow is dark). It belongs to a light patch at the top edge of the area,
  about 51 x 32 px from x 1565, y 510. Adam can check what it is at that point.
- Within 3 px of the text: **no.** Nine background pixels are below 1.01:1;
  none is within 4 px of the text, one is at 5 to 8 px, the rest are further.
  So blur past 2 px (the finder's 3) does not explain this worst point.

### Would leaving out 3 px change the failing share?

No, and it would go slightly up, not down. The pixels close to the letters
pass more often than those further out, because the shadow darkens them:

| Distance from text | Pixels | Failing | Median |
|---|---|---|---|
| 3 px | 5,065 | 23.0% | 6.17:1 |
| 4 to 5 px | 10,819 | 23.4% | 6.13:1 |
| 6 to 10 px | 22,864 | 59.9% | 4.05:1 |
| 11 to 20 px | 33,782 | 72.4% | 3.37:1 |
| 21 to 40 px | 22,290 | 80.6% | 2.82:1 |
| over 40 px | 10,326 | 87.4% | 2.49:1 |

Leaving out every background pixel within 3 px gives 67.60% failing. Running the
core with edge radius 3 gives 67.83% failing, typical 3.62:1, worst still
1.00:1. The failure is real: it comes from the road further from the letters,
not from blended edges.

One more fact explains most of it. The bottom red, `#df1c00`, has luminance
0.165, so its best possible contrast, against pure black, is
(0.165 + 0.05) / 0.05 = 4.31:1. It cannot reach 4.5:1 on any background. The
bottom third fails on 94.07% of its background; the top third on 36.78%.

### At the large-text limit (3:1)

Typical 3.78:1 and worst 1.00:1 stay the same (they do not depend on the
limit). Failing drops to **36.59%**, still a FAIL. By third: top 2.95%
(would pass on its own), middle 36.73%, bottom 71.16%. There are 14 regions;
the largest is x 1044, y 564, 788 x 276 (35,743 pixels).

### Should region 1 be the whole bounding box?

It is the rotated area's bounding box because the failing pixels really are all
round the text. Region 1 holds 67,693 of the 68,883 failing pixels. Even joined
only where pixels touch (no grid), the largest group is 792 x 298 px with 77.5%
of the failing pixels, and failing pixels cover 31.6% of the area. A smaller
grid (4 px) splits it into 15 regions, the largest still 576 x 103.

So the box is not wrong, and a tighter list would not be more useful: it would
show many boxes that together cover the same area. The problem is the
wording. A region that fills the area tells the user nothing beyond "the
background fails nearly everywhere". An option, for Adam to decide: when one
region covers most of the area, say that in words (for example "Fails all
round the text") instead of giving its box, and keep the heatmap as the
visual answer. No change was made.
