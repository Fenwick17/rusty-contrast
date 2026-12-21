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
