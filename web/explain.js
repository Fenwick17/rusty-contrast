// Plain-language reasons for area results. No DOM, so it is unit tested.

import { turnedBounds } from './state.js';

/**
 * Shown when an estimated colour cannot be confirmed because the text seems to
 * have an outline, shadow or glow. The report's own message asks the user to
 * set the colour, which reads wrongly when a colour is already shown.
 */
export const LOOKS_OUTLINED_MESSAGE =
  'The text seems to have an outline, shadow or glow, so the estimated colour cannot be confirmed. If it has none, confirm the colour to measure it as given.';

/** Shown when a colour the user chose cannot be matched to clear letters. */
const CHOSEN_NOT_SEPARATED_MESSAGE =
  'The text could not be clearly told apart from the picture behind it, so the chosen colour cannot be confirmed. If it matches the letters, confirm the colour to measure it as given.';

/**
 * Shown when text the user marked as outlined has enough contrast next to its
 * letters and not further out. The report marks it with `depends_on_effect` and
 * keeps its own message (docs/DECISIONS.md, "Text that depends on its outline,
 * shadow or glow").
 */
export const DEPENDS_ON_EFFECT_MESSAGE =
  "Can't confirm: without its outline, shadow or glow, this text would not have enough contrast with the picture. Check by eye that the effect goes all the way round every letter.";

/**
 * Shown when text the user marked as outlined passes without the help of its
 * outline, shadow or glow. The report marks it with the note
 * `effect_not_needed`.
 */
export const EFFECT_NOT_NEEDED_MESSAGE =
  'Pass: the text colour has enough contrast with the picture at every distance checked from the letters, so the result does not depend on the outline, shadow or glow. Check by eye that the text is easy to read.';

/** The message that goes with a pass, or null. The core decides when there is one. */
export function passMessage(areaResult) {
  return areaResult?.status === 'pass' && areaResult.note === 'effect_not_needed'
    ? EFFECT_NOT_NEEDED_MESSAGE
    : null;
}

/** What the page says about an effect that it cannot see. */
const CANNOT_SEE_EFFECT =
  'This page cannot see the effect, so it cannot confirm the result. Check by eye that';

/**
 * The message for marked text that is not confirmed: what was measured, then what
 * to do. The report has its own, older words. A gradient has no one colour to name
 * or to confirm. `unconfirmedColour` is true for an estimate or a suggestion.
 */
function markedMessage({ reason, colour, gradient: typed }, { gradient, unconfirmedColour }) {
  const isGradient = gradient || Boolean(typed);
  const fill = isGradient ? 'the gradient' : colour;
  if (reason === 'outlined_fill_fails') {
    return (
      `On its own, ${fill} does not have enough contrast with the picture. ` +
      `${CANNOT_SEE_EFFECT} the effect goes all the way round every letter.`
    );
  }
  const next =
    unconfirmedColour && !isGradient
      ? 'Type or confirm the text colour so it can get a pass.'
      : `${CANNOT_SEE_EFFECT} the text is easy to read.`;
  return `On its own, ${fill} has enough contrast with the picture. ${next}`;
}

/** Shown when the box seems to hold two lines, so neither can be confirmed. */
const OTHER_LINE_MESSAGE =
  'The box may hold part of another line of text. Draw one area for each line.';

/** Why a box that seems to hold two lines cannot be confirmed, or null. */
export function otherLineReason(areaResult) {
  return areaResult?.reason === 'other_text_in_area' ? OTHER_LINE_MESSAGE : null;
}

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
 * A percentage with two decimals. One just over the limit can round to it, such
 * as 5.004 to 5.00, and would then read as within the limit.
 */
function shareOf(percent, limit) {
  const rounded = percent.toFixed(2);
  if (percent > limit && Number(rounded) <= limit) {
    return `just over ${plainNumber(limit)}%`;
  }
  return percent > 0 && rounded === '0.00' ? 'under 0.01%' : `${rounded}%`;
}

/** How much of the background fails, and how much may. */
function failingShare(percent, { threshold, max_failing_pct: limit }) {
  return (
    `${shareOf(percent, limit)} of the background next to the text ` +
    `is below ${plainNumber(threshold)}:1 (at most ${plainNumber(limit)}% may be).`
  );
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
  return `Fail: ${failingShare(areaResult.failing_pct, settings)}`;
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
 *
 * Text marked as outlined has a reason code of its own, which does not say
 * whether the limit is what stopped it. `onlyLimit` is true when it is.
 */
export function textShareReason(areaResult, settings, { onlyLimit = false } = {}) {
  if (
    areaResult?.status !== 'unverified' ||
    areaResult.reliability !== 'low' ||
    (areaResult.reason != null && !onlyLimit) ||
    typeof areaResult.text_share !== 'number' ||
    typeof settings?.max_text_share !== 'number' ||
    !(areaResult.text_share > settings.max_text_share)
  ) {
    return null;
  }
  const limit = settings.max_text_share * 100;
  return (
    `This colour covers ${shareOf(areaResult.text_share * 100, limit)} of the box ` +
    `(at most ${plainNumber(limit)}% may be covered), ` +
    'so it may be the background, not the text. ' +
    'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.'
  );
}

/** Why an area whose every pixel is text or an edge was not checked. */
export const NO_BACKGROUND_REASON =
  'Not checked: this area has no background left to compare with. Draw it larger.';

/** How to follow advice to draw an area larger. A line of its own beside it. */
export const RESIZE_HINT =
  'Drag a handle on the image, or change the size in Position, size and angle.';

/**
 * True when the text-share limit may be all that stops a pass for text marked as
 * outlined. The report cannot tell, so the page then checks that area again
 * without the limit. `requested` is the area as it was sent.
 */
export function mayBeOnlyShareLimited(requested, areaResult, settings) {
  return (
    requested?.outlined === true &&
    !requested.estimated &&
    !requested.suggested &&
    areaResult?.reason === 'outlined_fill_passes' &&
    textShareReason(areaResult, settings, { onlyLimit: true }) !== null
  );
}

/**
 * Why an estimated colour is too close to call, or null. The report's own
 * message says that setting the colour gives a result, which the text-share
 * limit can prevent. A typed gradient keeps the report's message: its colours
 * are not an estimate.
 */
function tooCloseReason(areaResult, settings) {
  if (areaResult?.reason !== 'too_close_to_call' || areaResult.gradient) {
    return null;
  }
  // With no failing pixel, only the core's margin just above the threshold can
  // have stopped the result, and it allows the same share as the failing limit.
  const measured =
    areaResult.failing_pct === 0
      ? `None of the background next to the text is below ${plainNumber(settings.threshold)}:1, ` +
        `but more than ${plainNumber(settings.max_failing_pct)}% of it is only just above.`
      : failingShare(areaResult.failing_pct, settings);
  return (
    `${measured[0].toUpperCase()}${measured.slice(1)} ` +
    'The text colour is estimated from the image, so this is too close to call. ' +
    'Increase the contrast a little, or check the text by eye.'
  );
}

/** The middle ratio in an area. The report calls it `median_ratio`. */
export const TYPICAL_LABEL = 'Typical contrast (middle value)';

/** The lowest ratio in an area. The report calls it `worst_ratio`. */
export const WORST_PIXEL_LABEL = 'Worst single pixel';

/** Shown in the measurement details of an area. */
export const WORST_PIXEL_NOTE =
  'One pixel can be far worse than the rest. The verdict uses the failing share.';

/** In the measurement details of an area whose colour was estimated. */
export const ESTIMATE_NOTE =
  'Colour estimated from the image. Estimated colours can be wrong, especially for outlined or shadowed text.';

/** Beside the checkbox for text with an outline, shadow or glow. */
export const OUTLINE_HINT =
  'The page cannot see these, so a result can be wrong if the text has one. Tick this if it does.';

/** In the measurement details of an area whose checkbox is not ticked. */
export const OUTLINE_NOTE =
  'If the text has an outline, shadow or glow and the box for it is not ticked, a pass or fail can be wrong.';

/** Shown in place of the failing regions when nearly all of the area fails. */
export const FAILS_NEARLY_EVERYWHERE = 'Fails nearly everywhere around the text.';

/**
 * For that sentence one region must cover this part of the area, and this
 * percentage of the background must fail. Both are fixed (docs/RESULTS-WORDING.md).
 */
const NEARLY_EVERYWHERE_COVER = 0.8;
const NEARLY_EVERYWHERE_FAILING_PCT = 80;

/**
 * True for a FAIL with at least 80% of its background failing, when the box of
 * one region covers at least 80% of the area's bounding box in the image. The
 * box alone is not enough: many pixels in it can pass. `report` gives the size
 * of the image.
 */
export function failsNearlyEverywhere(areaResult, report) {
  const { area, regions, status, failing_pct: share } = areaResult;
  if (status !== 'fail' || share < NEARLY_EVERYWHERE_FAILING_PCT) {
    return false;
  }
  const bounds = turnedBounds(area, report.width, report.height);
  const limit = NEARLY_EVERYWHERE_COVER * bounds.width * bounds.height;
  return regions.some(({ width, height }) => width * height >= limit);
}

/** Reasons nothing was measured, so the report's numbers are all zero. */
const NOT_MEASURED = new Set([
  'no_text_pixels',
  'gradient_not_matched',
  'gradient_reversed',
  'gradient_text_too_small',
]);

/** True when the result has numbers to show. */
export function hasNumbers(areaResult) {
  return (
    typeof areaResult?.median_ratio === 'number' && !NOT_MEASURED.has(areaResult.reason)
  );
}

/**
 * The message for a result that cannot be confirmed. `gradient` is true when the
 * page shows the two colours of a gradient that was found, `chosen` when the
 * colour was picked from a suggestion.
 */
export function unconfirmedMessage(
  areaResult,
  { gradient = false, unconfirmedColour = false, chosen = false, settings } = {},
) {
  if (areaResult?.reason === 'looks_outlined') {
    return LOOKS_OUTLINED_MESSAGE;
  }
  if (chosen && areaResult?.reason === 'text_not_separated') {
    return CHOSEN_NOT_SEPARATED_MESSAGE;
  }
  if (areaResult?.depends_on_effect === true) {
    return DEPENDS_ON_EFFECT_MESSAGE;
  }
  if (isMarkedOutlined(areaResult)) {
    return markedMessage(areaResult, { gradient, unconfirmedColour });
  }
  return (
    otherLineReason(areaResult) ??
    tooCloseReason(areaResult, settings) ??
    areaResult?.message
  );
}

/** The message for a result without numbers. The report has its own shorter text. */
export function notMeasuredMessage({ reason, message }) {
  return reason === 'gradient_not_matched'
    ? `${message} A box that covers other text or empty background can also cause this.`
    : message;
}

/** Where the two colours of text that changes colour from end to end are. */
const COLOUR_PLACES = {
  top_to_bottom: ['at the top', 'at the bottom'],
  left_to_right: ['on the left', 'on the right'],
};

/** The thirds of that text, as the report names them. */
const PART_NAMES = {
  top_to_bottom: { start: 'top', middle: 'middle', end: 'bottom' },
  left_to_right: { start: 'left', middle: 'middle', end: 'right' },
};

/** The places of the two colours, or null for one colour or a mix. */
export function colourPlaces(textColours) {
  return COLOUR_PLACES[textColours?.change] ?? null;
}

/** The thirds of a typed gradient. The first is the top or the left either way. */
function partNames({ text_colours: found, gradient }) {
  if (gradient) {
    const down = ['top_to_bottom', 'bottom_to_top'].includes(gradient.direction);
    return PART_NAMES[down ? 'top_to_bottom' : 'left_to_right'];
  }
  return PART_NAMES[found?.change];
}

/** "about #ff3f2d on the left to about #ffc701 on the right", or null. */
export function gradientWords(textColours) {
  const places = colourPlaces(textColours);
  return places
    ? `about ${textColours.from} ${places[0]} to about ${textColours.to} ${places[1]}`
    : null;
}

/** True when the result is about the area as it is now. */
function isAbout(areaResult, area) {
  const box = areaResult?.area;
  return (
    Boolean(box) &&
    !areaResult.gradient &&
    areaResult.colour === area.colour &&
    ['x', 'y', 'width', 'height'].every((key) => box[key] === area[key]) &&
    (box.angle ?? 0) === (area.angle ?? 0)
  );
}

/**
 * The two colours to show for an area in place of its one estimated colour, or
 * null. The report decides. Until there is one for the area as it is now, the
 * estimate's own colours are used, so one colour never shows up in between.
 */
export function foundGradient(area, areaResult) {
  if (area?.colourEstimated !== true || !area.colour || area.oneColour === true) {
    return null;
  }
  const colours = isAbout(areaResult, area)
    ? areaResult.text_colours
    : (area.textColours ?? areaResult?.text_colours);
  return colourPlaces(colours) ? colours : null;
}

/** Shown when the person chose one colour for text that has a gradient. */
export const ONE_COLOUR_NOTE =
  'You chose one colour, but the picture shows a gradient, so each part is compared with its own colour.';

/**
 * How the contrast runs along a gradient and which third is the weakest: the
 * one with the largest failing share, then the lowest typical ratio, then the
 * first. Null when the report has no thirds.
 */
export function gradientRange(areaResult, settings) {
  const names = partNames(areaResult ?? {});
  const parts = areaResult?.gradient_parts;
  if (!names || !parts?.length || typeof settings?.threshold !== 'number') {
    return null;
  }
  const typical = parts.map((part) => part.median_ratio);
  const weakest = parts.reduce((worst, part) =>
    part.failing_pct > worst.failing_pct ||
    (part.failing_pct === worst.failing_pct && part.median_ratio < worst.median_ratio)
      ? part
      : worst,
  );
  const range =
    `Typical contrast runs from ${formatRatio(Math.min(...typical))} ` +
    `to ${formatRatio(Math.max(...typical))} along the text. ` +
    `The weakest part is the ${names[weakest.part]}`;
  if (weakest.failing_pct === 0) {
    return `${range}.`;
  }
  const share = weakest.failing_pct.toFixed(2);
  return (
    `${range}: ${share === '0.00' ? 'under 0.01' : share}% of the background next to it ` +
    `is below ${plainNumber(settings.threshold)}:1.`
  );
}

/** Beside the "Confirm this colour" button when no message says what it does. */
export const CONFIRM_HINT =
  'Confirm the estimated colour if it matches the letters. It is then checked as if you typed it.';

/** True for a result of text that the user marked as outlined. */
export function isMarkedOutlined(areaResult) {
  return ['outlined_fill_passes', 'outlined_fill_fails'].includes(areaResult?.reason);
}

/** True when the message of the result says what confirming the colour does. */
export function saysToConfirm(areaResult, area) {
  return (
    areaResult?.reason === 'looks_outlined' ||
    (area?.colourSuggested === true && areaResult?.reason === 'text_not_separated')
  );
}

/**
 * True when the page should offer "Confirm this colour" for the area: always for
 * a chosen suggestion with a result, and for an estimate where it can help.
 */
export function canConfirmColour(area, areaResult) {
  if (area?.colourSuggested === true) {
    return areaResult !== undefined;
  }
  return (
    area?.colourEstimated === true &&
    (areaResult?.reason === 'looks_outlined' || isMarkedOutlined(areaResult))
  );
}
