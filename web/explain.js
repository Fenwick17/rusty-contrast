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
 * A contrast ratio as "N.NN:1", cut down (floored) to two decimals, never
 * rounded up: WCAG 2.x ratios are not rounded, so 4.4985 must read 4.49:1 and
 * not 4.50:1. The floor is checked against the value itself, because a product
 * such as 4.29 x 100 is 428.99999999999994 in floating point.
 */
export function formatRatio(value) {
  let hundredths = Math.floor(value * 100);
  if ((hundredths + 1) / 100 <= value) {
    hundredths += 1;
  } else if (hundredths / 100 > value) {
    hundredths -= 1;
  }
  const whole = Math.floor(hundredths / 100);
  const part = String(hundredths - whole * 100).padStart(2, '0');
  return `${whole}.${part}:1`;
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

/** Shown under the reason when very thin text fails by a little. */
export const THIN_FAIL_NOTE =
  'This text is very thin. Blurred strokes can make the failing share look higher than it is, so check it by eye.';

/** The note that goes with a fail, or null. The core decides when there is one. */
export function failNote(areaResult) {
  return areaResult?.status === 'fail' && areaResult.note === 'thin_text_fail'
    ? THIN_FAIL_NOTE
    : null;
}

/**
 * Why a typed colour could not be confirmed because it covers more of the box
 * than the text-share limit, or null. The core marks such a pass unverified
 * with low reliability and no reason code; its warning gives the numbers. The
 * limit is the one the report used, as a percentage.
 */
export function textShareReason(areaResult, settings) {
  if (
    areaResult?.status !== 'unverified' ||
    areaResult.reliability !== 'low' ||
    areaResult.reason != null ||
    typeof areaResult.text_share !== 'number' ||
    typeof settings?.max_text_share !== 'number' ||
    !(areaResult.text_share > settings.max_text_share)
  ) {
    return null;
  }
  return (
    `This colour covers more than ${plainNumber(settings.max_text_share * 100)}% of the box, ` +
    'so it may be the background, not the text. ' +
    'Draw the box a little larger, or check the colour.'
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
