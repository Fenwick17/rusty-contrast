// Pure helper for the crop rectangle around a box for the text-colour
// estimate.
//
// The estimator's ring is the box expanded by
// `max(4, round(0.3 * box height))` on every side, clipped to the image. A crop
// that is exactly that expanded box lets the estimator run on a small buffer
// instead of the whole image, with the area offset moved into the crop.
//
// The page does **not** use this crop. The estimator's component-height cap is
// relative to the frame height (`MAX_COMPONENT_HEIGHT_PERCENT` of
// `frame.height()`), so a crop with a smaller height can reject components the
// full frame keeps. That changes the runner-up and, on one labelled box, the
// confidence. The page therefore passes the full frame. This helper is kept,
// unit-tested and used by the equivalence test in
// `web/tests/estimate-crop.spec.js`, which records the difference. See
// `docs/DECISIONS.md`.

/** Minimum ring padding in pixels, matching the estimator. */
export const ESTIMATE_RING_MIN = 4;

/** Ring padding as a fraction of the box height, matching the estimator. */
export const ESTIMATE_RING_FRACTION = 0.3;

/** The ring padding for a box of `height` pixels. */
export function estimateRingWidth(height) {
  return Math.max(
    ESTIMATE_RING_MIN,
    Math.round(ESTIMATE_RING_FRACTION * height),
  );
}

/**
 * The crop rectangle for `area` and the area's offset inside it.
 *
 * Returns `{ x, y, width, height, areaX, areaY }`. The rectangle is the area
 * expanded by the ring width on every side and clipped to the image. `areaX`
 * and `areaY` are the area's position relative to the crop, so the estimator
 * can be called with the crop and `{ x: areaX, y: areaY, width, height }`.
 */
export function estimateCropRect(area, imageWidth, imageHeight) {
  const pad = estimateRingWidth(area.height);
  const left = Math.max(0, area.x - pad);
  const top = Math.max(0, area.y - pad);
  const right = Math.min(imageWidth, area.x + area.width + pad);
  const bottom = Math.min(imageHeight, area.y + area.height + pad);
  return {
    x: left,
    y: top,
    width: right - left,
    height: bottom - top,
    areaX: area.x - left,
    areaY: area.y - top,
  };
}
