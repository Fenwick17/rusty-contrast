// Plain-language reasons for area results. No DOM, so it is unit tested.

/**
 * Shown when an estimated colour cannot be confirmed because the text seems to
 * have an outline, shadow or glow. The report's own message asks the user to
 * set the colour, which reads wrongly when a colour is already shown.
 */
export const LOOKS_OUTLINED_MESSAGE =
  'The text seems to have an outline, shadow or glow, so the estimated colour cannot be confirmed. If it has none, confirm the colour to measure it as given.';

/** A setting as the user entered it: up to two decimals, no trailing zeros. */
function plainNumber(value) {
  return String(Number(value.toFixed(2)));
}

/**
 * Why an area failed, or null when it did not fail on its failing share.
 *
 * The core fails an area when its failing share is more than the limit, so the
 * reason uses the report's own share, threshold and limit. The share is rounded
 * as the "Failing" figure is, unless that would not be above the limit: then it
 * says "just over" the limit.
 */
export function failReason(areaResult, settings) {
  if (
    areaResult?.status !== 'fail' ||
    typeof areaResult.failing_pct !== 'number' ||
    typeof settings?.threshold !== 'number' ||
    typeof settings.max_failing_pct !== 'number' ||
    !(areaResult.failing_pct > settings.max_failing_pct)
  ) {
    return null;
  }
  // A share just over the limit can round to it, such as 5.004 to 5.00, and
  // would then read as within the limit.
  const rounded = areaResult.failing_pct.toFixed(2);
  const share =
    Number(rounded) > settings.max_failing_pct
      ? `${rounded}%`
      : `just over ${plainNumber(settings.max_failing_pct)}%`;
  return (
    `FAIL: ${share} of the background next to the text ` +
    `is below ${plainNumber(settings.threshold)}:1 ` +
    `(at most ${plainNumber(settings.max_failing_pct)}% may be).`
  );
}

/** The message for a result that cannot be confirmed. */
export function unconfirmedMessage(areaResult) {
  return areaResult?.reason === 'looks_outlined'
    ? LOOKS_OUTLINED_MESSAGE
    : areaResult?.message;
}

/** True when the page should offer "Confirm this colour" for the area. */
export function canConfirmColour(area, areaResult) {
  return area?.colourEstimated === true && areaResult?.reason === 'looks_outlined';
}
