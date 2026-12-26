import test from 'node:test';
import assert from 'node:assert/strict';

import {
  DEPENDS_ON_EFFECT_MESSAGE,
  FAILS_NEARLY_EVERYWHERE,
  LOOKS_OUTLINED_MESSAGE,
  ONE_COLOUR_NOTE,
  WORST_PIXEL_LABEL,
  WORST_PIXEL_NOTE,
  canConfirmColour,
  failNote,
  failReason,
  failsNearlyEverywhere,
  formatRatio,
  foundGradient,
  gradientRange,
  gradientWords,
  hasNumbers,
  mayBeOnlyShareLimited,
  notMeasuredMessage,
  otherLineReason,
  passMessage,
  textShareReason,
  unconfirmedMessage,
} from '../../explain.js';

const SETTINGS = { threshold: 4.5, max_failing_pct: 5 };

test('failReason names the share, the threshold and the limit', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 45.76 }, SETTINGS),
    'Fail: 45.76% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason uses the large-text threshold of 3:1', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 18.22 }, { threshold: 3, max_failing_pct: 5 }),
    'Fail: 18.22% of the background next to the text is below 3:1 (at most 5% may be).',
  );
});

test('failReason shows all of the background failing as 100.00%', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 100 }, SETTINGS),
    'Fail: 100.00% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason rounds the share to two decimals, as the Failing figure does', () => {
  // 45.756 rounds up and 45.754 rounds down at the second decimal.
  assert.match(failReason({ status: 'fail', failing_pct: 45.756 }, SETTINGS), /^Fail: 45\.76% /);
  assert.match(failReason({ status: 'fail', failing_pct: 45.754 }, SETTINGS), /^Fail: 45\.75% /);
});

test('failReason shows the limit as the user set it', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 12.5 }, { threshold: 4.5, max_failing_pct: 10 }),
    'Fail: 12.50% of the background next to the text is below 4.5:1 (at most 10% may be).',
  );
  assert.equal(
    failReason({ status: 'fail', failing_pct: 2.25 }, { threshold: 4.5, max_failing_pct: 0.5 }),
    'Fail: 2.25% of the background next to the text is below 4.5:1 (at most 0.5% may be).',
  );
});

test('failReason says "just over" when the share rounds to the limit', () => {
  assert.match(
    failReason({ status: 'fail', failing_pct: 0.004 }, { threshold: 4.5, max_failing_pct: 0 }),
    /^Fail: just over 0% /,
  );
  // 5.004 rounds to 5.00, which is not more than 5, so the number would read
  // as within the limit.
  assert.equal(
    failReason({ status: 'fail', failing_pct: 5.004 }, SETTINGS),
    'Fail: just over 5% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason keeps the number when it rounds above the limit', () => {
  // 5.006 rounds to 5.01, which is more than 5.
  assert.equal(
    failReason({ status: 'fail', failing_pct: 5.006 }, SETTINGS),
    'Fail: 5.01% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason follows the same rule for a limit other than 5', () => {
  const settings = { threshold: 4.5, max_failing_pct: 2.5 };
  // 2.504 rounds to 2.50, not more than 2.5.
  assert.equal(
    failReason({ status: 'fail', failing_pct: 2.504 }, settings),
    'Fail: just over 2.5% of the background next to the text is below 4.5:1 (at most 2.5% may be).',
  );
  // 2.506 rounds to 2.51.
  assert.match(failReason({ status: 'fail', failing_pct: 2.506 }, settings), /^Fail: 2\.51% /);
});

test('failReason gives nothing when the share is within the limit', () => {
  assert.equal(failReason({ status: 'pass', failing_pct: 0 }, SETTINGS), null);
  assert.equal(failReason({ status: 'fail', failing_pct: 0 }, SETTINGS), null);
  // Exactly at the limit is allowed: the rule is "more than".
  assert.equal(failReason({ status: 'fail', failing_pct: 5 }, SETTINGS), null);
});

test('failReason gives nothing for a result that is not a fail', () => {
  assert.equal(failReason({ status: 'pass', failing_pct: 100 }, SETTINGS), null);
  assert.equal(failReason({ status: 'unverified', failing_pct: 100 }, SETTINGS), null);
  assert.equal(failReason(undefined, SETTINGS), null);
  assert.equal(failReason({ status: 'fail', failing_pct: 50 }, undefined), null);
});

test('an estimated colour that looks outlined gets the confirm wording', () => {
  assert.equal(
    LOOKS_OUTLINED_MESSAGE,
    'The text seems to have an outline, shadow or glow, so the estimated colour cannot be confirmed. If it has none, confirm the colour to measure it as given.',
  );
  assert.equal(
    unconfirmedMessage({ reason: 'looks_outlined', message: 'core text' }),
    LOOKS_OUTLINED_MESSAGE,
  );
});

test('text that depends on its effect gets its own message', () => {
  const message =
    "Can't confirm: without its outline, shadow or glow, this text would not have enough contrast with the picture. Check by eye that the effect goes all the way round every letter.";
  assert.equal(DEPENDS_ON_EFFECT_MESSAGE, message);
  for (const reason of ['outlined_fill_passes', 'outlined_fill_fails']) {
    const result = { status: 'unverified', reason, message: 'core text' };
    assert.equal(unconfirmedMessage({ ...result, depends_on_effect: true }), message);
    assert.notEqual(unconfirmedMessage(result), message);
  }
});

test('a pass of text with an effect says that it does not depend on it', () => {
  const message =
    'Pass: the text colour has enough contrast with the picture at every distance checked from the letters, so the result does not depend on the outline, shadow or glow. Check by eye that the text is easy to read.';
  assert.equal(passMessage({ status: 'pass', note: 'effect_not_needed' }), message);
  // Any other pass has no message, and the note means nothing without a pass.
  assert.equal(passMessage({ status: 'pass' }), null);
  assert.equal(passMessage({ status: 'pass', note: 'thin_text_fail' }), null);
  assert.equal(passMessage({ status: 'unverified', note: 'effect_not_needed' }), null);
  assert.equal(passMessage(undefined), null);
});

test('marked text says what was measured and what to do next', () => {
  const passes = {
    status: 'unverified',
    reason: 'outlined_fill_passes',
    colour: '#ff9000',
    message: 'core text',
  };
  const fails = { ...passes, reason: 'outlined_fill_fails' };
  const cannot =
    'This page cannot see the effect, so it cannot confirm the result. Check by eye that';
  const failing = `does not have enough contrast with the picture. ${cannot} the effect goes all the way round every letter.`;
  const passing = `has enough contrast with the picture. ${cannot} the text is easy to read.`;
  const guess = { unconfirmedColour: true };
  for (const options of [{}, guess]) {
    assert.equal(unconfirmedMessage(fails, options), `On its own, #ff9000 ${failing}`);
  }
  assert.equal(
    unconfirmedMessage(passes, guess),
    'On its own, #ff9000 has enough contrast with the picture. Type or confirm the text colour so it can get a pass.',
  );
  // The user has already typed or confirmed this one.
  assert.equal(unconfirmedMessage(passes), `On its own, #ff9000 ${passing}`);
  // A gradient has no one colour to name or to confirm: one found, then one typed.
  const found = { ...guess, gradient: true };
  assert.equal(unconfirmedMessage(passes, found), `On its own, the gradient ${passing}`);
  assert.equal(unconfirmedMessage(fails, found), `On its own, the gradient ${failing}`);
  const typed = { gradient: { direction: 'top_to_bottom' } };
  assert.equal(unconfirmedMessage({ ...passes, ...typed }), `On its own, the gradient ${passing}`);
  assert.equal(unconfirmedMessage({ ...fails, ...typed }), `On its own, the gradient ${failing}`);
});

test('other reasons keep the message from the report', () => {
  assert.equal(
    unconfirmedMessage({ reason: 'letters_may_be_hidden', message: 'core text' }),
    'core text',
  );
});

const TOO_CLOSE = { status: 'unverified', reason: 'too_close_to_call', message: 'core text' };
const TOO_CLOSE_ADVICE =
  ' The text colour is estimated from the image, so this is too close to call. ' +
  'Increase the contrast a little, or check the text by eye.';

test('too close to call with nothing failing says so', () => {
  // Only the margin for estimated colours can stop a result with no failing pixel.
  assert.equal(
    unconfirmedMessage({ ...TOO_CLOSE, failing_pct: 0 }, { settings: SETTINGS }),
    'None of the background next to the text is below 4.5:1, but more than 5% of it is only just above.' +
      TOO_CLOSE_ADVICE,
  );
});

test('too close to call with some failing gives the share and the limit', () => {
  const start = (failing_pct, settings = SETTINGS) => {
    const message = unconfirmedMessage({ ...TOO_CLOSE, failing_pct }, { settings });
    assert.ok(message.endsWith(TOO_CLOSE_ADVICE));
    return message.slice(0, -TOO_CLOSE_ADVICE.length);
  };
  const rest = 'of the background next to the text is below 4.5:1 (at most 5% may be).';
  assert.equal(start(4.2), `4.20% ${rest}`);
  assert.equal(start(12.346), `12.35% ${rest}`);
  assert.equal(start(5.004), `Just over 5% ${rest}`);
  assert.equal(start(0.004), `Under 0.01% ${rest}`);
  assert.equal(
    start(4.2, { threshold: 3, max_failing_pct: 10 }),
    '4.20% of the background next to the text is below 3:1 (at most 10% may be).',
  );
});

test('too close to call never promises a result from setting the colour', () => {
  for (const failing_pct of [0, 0.004, 4.2, 12.3]) {
    for (const gradient of [false, true]) {
      const message = unconfirmedMessage(
        { ...TOO_CLOSE, failing_pct },
        { gradient, settings: SETTINGS },
      );
      assert.doesNotMatch(message, /core text|set the|type|get a result/);
    }
  }
});

test('a typed gradient that is too close keeps its own message', () => {
  // Its colours are not an estimate, and the report asks to check them.
  const typed = { ...TOO_CLOSE, failing_pct: 4.2, gradient: { direction: 'top_to_bottom' } };
  assert.equal(unconfirmedMessage(typed, { settings: SETTINGS }), 'core text');
});

test('the confirm button shows for an estimated colour that looks outlined or is marked so', () => {
  const estimated = { colourEstimated: true };
  for (const reason of ['looks_outlined', 'outlined_fill_passes', 'outlined_fill_fails']) {
    assert.equal(canConfirmColour(estimated, { reason }), true);
    assert.equal(canConfirmColour({ colourEstimated: false }, { reason }), false);
  }
  assert.equal(canConfirmColour(estimated, { reason: 'too_close_to_call' }), false);
  assert.equal(canConfirmColour(estimated, undefined), false);
});

test('a chosen suggestion can be confirmed whatever its result is', () => {
  const chosen = { colourSuggested: true };
  for (const reason of ['looks_outlined', 'outlined_fill_passes', 'text_not_separated', undefined]) {
    assert.equal(canConfirmColour(chosen, { reason }), true);
  }
  assert.equal(canConfirmColour(chosen, undefined), false);
});

test('text not told apart from the picture asks to confirm a chosen colour', () => {
  const result = { reason: 'text_not_separated', message: 'core text' };
  assert.equal(unconfirmedMessage(result), 'core text');
  assert.equal(unconfirmedMessage(result, { unconfirmedColour: true }), 'core text');
  assert.equal(
    unconfirmedMessage(result, { unconfirmedColour: true, chosen: true }),
    'The text could not be clearly told apart from the picture behind it, so the chosen colour cannot be confirmed. If it matches the letters, confirm the colour to measure it as given.',
  );
});

test('only marked text in a typed colour over the limit is looked at again', () => {
  const area = { outlined: true };
  const result = { ...OVER_LIMIT, reason: 'outlined_fill_passes' };
  assert.equal(mayBeOnlyShareLimited(area, result, SHARE_SETTINGS), true);
  for (const marker of ['estimated', 'suggested']) {
    assert.equal(mayBeOnlyShareLimited({ ...area, [marker]: true }, result, SHARE_SETTINGS), false);
  }
  assert.equal(mayBeOnlyShareLimited({}, result, SHARE_SETTINGS), false);
  for (const change of [{ text_share: 0.4 }, { reason: 'outlined_fill_fails' }, { reason: null }]) {
    assert.equal(mayBeOnlyShareLimited(area, { ...result, ...change }, SHARE_SETTINGS), false);
  }
});

test('marked text gets the share reason only when the limit alone stops it', () => {
  const result = { ...OVER_LIMIT, reason: 'outlined_fill_passes' };
  assert.equal(textShareReason(result, SHARE_SETTINGS), null);
  assert.equal(textShareReason(result, SHARE_SETTINGS, { onlyLimit: true }), SHARE_REASON);
  const under = { ...result, text_share: 0.4 };
  assert.equal(textShareReason(under, SHARE_SETTINGS, { onlyLimit: true }), null);
});

// A ratio is cut down to two decimals, never rounded up, so a failing ratio
// never reads as the threshold it misses.
test('formatRatio cuts ratios down to two decimals', () => {
  assert.equal(formatRatio(4.4985), '4.49:1');
  assert.equal(formatRatio(4.4999), '4.49:1');
  assert.equal(formatRatio(4.542), '4.54:1');
  assert.equal(formatRatio(4.5), '4.50:1');
  assert.equal(formatRatio(3.0), '3.00:1');
  assert.equal(formatRatio(2.9999), '2.99:1');
  assert.equal(formatRatio(21), '21.00:1');
  assert.equal(formatRatio(1), '1.00:1');
});

// 4.29 x 100 is 428.99999999999994 in floating point; a plain floor would
// show 4.28. 1.005 is stored just below 1.005, so 1.00 is right for it.
test('formatRatio is not thrown off by floating-point products', () => {
  assert.equal(formatRatio(4.29), '4.29:1');
  assert.equal(formatRatio(1.005), '1.00:1');
  assert.equal(formatRatio(4.5 - Number.EPSILON * 4), '4.49:1');
});

const SHARE_SETTINGS = { max_text_share: 0.4 };
const OVER_LIMIT = {
  status: 'unverified',
  reliability: 'low',
  reason: null,
  text_share: 0.428,
};
const SHARE_REASON =
  'This colour covers 42.80% of the box (at most 40% may be covered), so it may be the background, not the text. ' +
  'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.';

test('textShareReason explains a typed colour over the text-share limit', () => {
  assert.equal(textShareReason(OVER_LIMIT, SHARE_SETTINGS), SHARE_REASON);
});

test('textShareReason works when the report omits the reason', () => {
  const { reason, ...withoutReason } = OVER_LIMIT;
  assert.equal(reason, null);
  assert.equal(textShareReason(withoutReason, SHARE_SETTINGS), SHARE_REASON);
});

test('textShareReason shows the limit as the user set it', () => {
  assert.equal(
    textShareReason({ ...OVER_LIMIT, text_share: 0.6 }, { max_text_share: 0.55 }),
    'This colour covers 60.00% of the box (at most 55% may be covered), so it may be the background, not the text. ' +
      'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.',
  );
});

test('textShareReason says "just over" when the share rounds to the limit', () => {
  assert.match(
    textShareReason({ ...OVER_LIMIT, text_share: 0.40004 }, SHARE_SETTINGS),
    /^This colour covers just over 40% of the box \(at most 40% may be covered\)/,
  );
});

test('textShareReason gives nothing at or under the limit', () => {
  // Low reliability here comes from the background being close to the colour.
  assert.equal(textShareReason({ ...OVER_LIMIT, text_share: 0.4 }, SHARE_SETTINGS), null);
  assert.equal(textShareReason({ ...OVER_LIMIT, text_share: 0.25 }, SHARE_SETTINGS), null);
});

test('textShareReason gives nothing for a pass or a fail', () => {
  assert.equal(textShareReason({ ...OVER_LIMIT, status: 'pass' }, SHARE_SETTINGS), null);
  assert.equal(textShareReason({ ...OVER_LIMIT, status: 'fail' }, SHARE_SETTINGS), null);
});

test('textShareReason gives nothing when reliability is ok', () => {
  assert.equal(textShareReason({ ...OVER_LIMIT, reliability: 'ok' }, SHARE_SETTINGS), null);
});

test('textShareReason leaves results with their own reason alone', () => {
  for (const reason of ['letters_may_be_hidden', 'text_not_separated', 'outlined_fill_passes']) {
    assert.equal(textShareReason({ ...OVER_LIMIT, reason }, SHARE_SETTINGS), null);
  }
});

test('textShareReason gives nothing without the settings', () => {
  assert.equal(textShareReason(OVER_LIMIT, undefined), null);
  assert.equal(textShareReason(OVER_LIMIT, {}), null);
  assert.equal(textShareReason(undefined, SHARE_SETTINGS), null);
});

test('failNote is only for a fail with the thin text code', () => {
  assert.equal(
    failNote({ status: 'fail', note: 'thin_text_fail' }),
    'This text is very thin. Blurred strokes can make the failing share look higher than it is, so check it by eye.',
  );
  assert.equal(failNote({ status: 'fail' }), null);
  assert.equal(failNote({ status: 'fail', note: 'something_else' }), null);
  assert.equal(failNote({ status: 'unverified', note: 'thin_text_fail' }), null);
  assert.equal(failNote(undefined), null);
});

// Gradients. The numbers are the tight bars worked out by hand in
// docs/GRADIENT-TYPED-DESIGN.md: 0 of 34, 8 of 33 and 33 of 33 rows fail.

const DOWN = { from: '#010101', to: '#c7c7c7', change: 'top_to_bottom' };
const ACROSS = { from: '#ff3f2d', to: '#ffc701', change: 'left_to_right' };

function part(name, median_ratio, failing_pct) {
  return { part: name, median_ratio, failing_pct, background_pixel_count: 100 };
}

test('gradientRange gives the typical range and the weakest part', () => {
  const gradient_parts = [
    part('start', 15.906, 0),
    part('middle', 5.828, 800 / 33),
    part('end', 2.409, 100),
  ];
  assert.equal(
    gradientRange({ text_colours: DOWN, gradient_parts }, SETTINGS),
    'Typical contrast runs from 2.40:1 to 15.90:1 along the text. The weakest part is the bottom: 100.00% of the background next to it is below 4.5:1.',
  );
});

test('gradientRange leaves the share out when nothing fails', () => {
  const gradient_parts = [
    part('start', 18.8099, 0),
    part('middle', 12, 0),
    part('end', 7.5799, 0),
  ];
  assert.equal(
    gradientRange({ text_colours: DOWN, gradient_parts }, SETTINGS),
    'Typical contrast runs from 7.57:1 to 18.80:1 along the text. The weakest part is the bottom.',
  );
});

test('the weakest part has the largest share, then the lowest typical ratio, then comes first', () => {
  const weakest = (text_colours, ...gradient_parts) =>
    gradientRange({ text_colours, gradient_parts }, SETTINGS).match(
      /The weakest part is the (\w+)/,
    )[1];
  // The largest share wins over a lower typical ratio.
  assert.equal(weakest(DOWN, part('start', 6, 30), part('middle', 5, 20)), 'top');
  assert.equal(weakest(DOWN, part('start', 6, 20), part('middle', 5, 20)), 'middle');
  assert.equal(weakest(ACROSS, part('start', 5, 20), part('end', 5, 20)), 'left');
  assert.equal(weakest(ACROSS, part('middle', 5, 20), part('end', 4, 20)), 'right');
});

test('a share too small for two decimals is not shown as none', () => {
  assert.match(
    gradientRange(
      { text_colours: DOWN, gradient_parts: [part('start', 6, 0.004)] },
      { threshold: 3 },
    ),
    /the top: under 0\.01% of the background next to it is below 3:1\.$/,
  );
});

test('gradientRange says nothing without thirds', () => {
  assert.equal(gradientRange({}, SETTINGS), null);
  assert.equal(gradientRange(undefined, SETTINGS), null);
  assert.equal(gradientRange({ text_colours: DOWN, gradient_parts: [] }, SETTINGS), null);
  const mixed = { ...DOWN, change: 'mixed' };
  assert.equal(gradientRange({ text_colours: mixed }, SETTINGS), null);
});

test('gradientWords names both places', () => {
  assert.equal(
    gradientWords(ACROSS),
    'about #ff3f2d on the left to about #ffc701 on the right',
  );
  assert.equal(
    gradientWords(DOWN),
    'about #010101 at the top to about #c7c7c7 at the bottom',
  );
  assert.equal(gradientWords({ ...DOWN, change: 'mixed' }), null);
  assert.equal(gradientWords(undefined), null);
});

test('a found gradient replaces an estimated colour only', () => {
  const box = { x: 1, y: 2, width: 30, height: 10 };
  const area = { ...box, colour: '#ff9000', colourEstimated: true };
  const result = { area: box, colour: '#ff9000', text_colours: ACROSS };
  assert.equal(foundGradient(area, result), ACROSS);
  assert.equal(foundGradient({ ...area, colourEstimated: false }, result), null);
  assert.equal(foundGradient({ ...area, oneColour: true }, result), null);
  assert.equal(
    foundGradient(area, { ...result, text_colours: { ...ACROSS, change: 'mixed' } }),
    null,
  );
  // Before the area is measured, the estimate's own colours are used.
  const estimated = { ...area, textColours: DOWN };
  assert.equal(foundGradient(estimated, undefined), DOWN);
  assert.equal(foundGradient(area, undefined), null);
  // The report decides, but only when it is about this box and colour.
  const plain = { area: box, colour: '#ff9000' };
  assert.equal(foundGradient(estimated, plain), null);
  for (const change of [{ x: 2 }, { colour: '#ff9001' }, { angle: 5 }]) {
    assert.equal(foundGradient({ ...estimated, ...change }, plain), DOWN);
  }
  // A moved area keeps the last colours until it has new ones.
  assert.equal(foundGradient({ ...area, x: 2 }, result), ACROSS);
});

test('the one-colour note says what the app does', () => {
  assert.match(ONE_COLOUR_NOTE, /each part is compared with its own colour\.$/);
});

test('a typed gradient names its thirds from the top or the left', () => {
  const gradient_parts = [part('start', 15.91, 0), part('end', 2.41, 100)];
  const weakest = (direction) =>
    gradientRange({ gradient: { direction }, gradient_parts }, SETTINGS);
  assert.equal(
    weakest('top_to_bottom'),
    'Typical contrast runs from 2.41:1 to 15.91:1 along the text. The weakest part is the bottom: 100.00% of the background next to it is below 4.5:1.',
  );
  assert.match(weakest('bottom_to_top'), /the bottom: /);
  assert.match(weakest('left_to_right'), /the right: /);
  assert.match(weakest('right_to_left'), /the right: /);
});

test('an old result about a typed gradient says nothing about one colour', () => {
  const box = { x: 1, y: 2, width: 30, height: 10 };
  const area = { ...box, colour: '#ff9000', colourEstimated: true, textColours: DOWN };
  const typed = { area: box, colour: '#ff9000', gradient: { from: '#ff9000' } };
  assert.equal(foundGradient(area, typed), DOWN);
});

test('an area whose gradient was not measured has no numbers', () => {
  for (const reason of [
    'no_text_pixels',
    'gradient_not_matched',
    'gradient_reversed',
    'gradient_text_too_small',
  ]) {
    assert.equal(hasNumbers({ reason, median_ratio: 0 }), false);
  }
  assert.equal(hasNumbers({ median_ratio: 5 }), true);
  assert.equal(hasNumbers({ reason: 'steep_gradient', median_ratio: 5 }), true);
  assert.equal(hasNumbers(undefined), false);
});

test('the lowest ratio is named as one pixel that does not decide', () => {
  assert.equal(WORST_PIXEL_LABEL, 'Worst single pixel');
  assert.equal(
    WORST_PIXEL_NOTE,
    'One pixel can be far worse than the rest. The verdict uses the failing share.',
  );
  assert.equal(FAILS_NEARLY_EVERYWHERE, 'Fails nearly everywhere around the text.');
});

const IMAGE = { width: 400, height: 200 };
const box = (x, y, width, height) => ({ x, y, width, height });

/** A FAIL with all of its background failing, unless `result` says otherwise. */
const failing = (result) => ({ status: 'fail', failing_pct: 100, ...result });

test('one region over at least 80% of the box fails nearly everywhere', () => {
  // The box is 100 x 50 = 5,000 px, so the limit is 4,000 px.
  const area = box(10, 20, 100, 50);
  const covers = (...regions) => failsNearlyEverywhere(failing({ area, regions }), IMAGE);
  assert.equal(covers(box(10, 20, 100, 50)), true);
  assert.equal(covers(box(10, 20, 80, 50)), true); // 4,000 px
  assert.equal(covers(box(10, 20, 79, 50)), false); // 3,950 px
  assert.equal(covers(box(10, 20, 5, 5), box(15, 20, 95, 50)), true); // not only the first
  // Two regions that cover the box together are not one region.
  assert.equal(covers(box(10, 20, 50, 50), box(60, 20, 50, 50)), false);
  assert.equal(covers(), false);
});

test('a region over the whole box is not enough: 80% of the background must fail', () => {
  const area = box(10, 20, 100, 50);
  const says = (result) =>
    failsNearlyEverywhere(failing({ area, regions: [area], ...result }), IMAGE);
  assert.equal(says({ failing_pct: 80 }), true);
  assert.equal(says({ failing_pct: 79.99 }), false);
  // Would round to 80.00, but is under the limit.
  assert.equal(says({ failing_pct: 79.996 }), false);
  // The shares of three real lines that must keep the table.
  for (const share of [35.3, 36.8, 54.7]) {
    assert.equal(says({ failing_pct: share }), false);
  }
});

test('only a FAIL fails nearly everywhere', () => {
  const area = box(10, 20, 100, 50);
  for (const status of ['pass', 'unconfirmed', 'unverified']) {
    assert.equal(
      failsNearlyEverywhere(failing({ status, area, regions: [area] }), IMAGE),
      false,
    );
  }
});

test('a turned area is compared with its bounding box in the image', () => {
  // 100 x 50 about (100, 100), turned by 90 degrees, stands at (75, 50), 50 x 100.
  const quarter = { ...box(50, 75, 100, 50), angle: 90 };
  const covers = (area, region) =>
    failsNearlyEverywhere(failing({ area, regions: [region] }), IMAGE);
  assert.equal(covers(quarter, box(75, 50, 50, 80)), true);
  assert.equal(covers(quarter, box(75, 50, 50, 79)), false);
  // 100 x 100 turned by 45 degrees is 141.4 px across: whole pixels 29 to 171, so
  // 142 x 142 = 20,164 px and the limit is 16,131.2. 142 x 114 is 16,188 and
  // 142 x 113 is 16,046, though both are more than the 10,000 px of the box.
  const diamond = { ...box(50, 50, 100, 100), angle: 45 };
  assert.equal(covers(diamond, box(29, 29, 142, 114)), true);
  assert.equal(covers(diamond, box(29, 29, 142, 113)), false);
});

test('a gradient that is not matched also says what the box may cover', () => {
  assert.equal(
    notMeasuredMessage({ reason: 'gradient_not_matched', message: 'Not measured.' }),
    'Not measured. A box that covers other text or empty background can also cause this.',
  );
  for (const reason of ['gradient_reversed', 'gradient_text_too_small']) {
    assert.equal(notMeasuredMessage({ reason, message: 'Not measured.' }), 'Not measured.');
  }
});

const OTHER_LINE =
  'The box may hold part of another line of text. Draw one area for each line.';

test('a box that may hold another line says to draw one area for each line', () => {
  const result = { status: 'unverified', reason: 'other_text_in_area', message: 'Core text.' };
  assert.equal(otherLineReason(result), OTHER_LINE);
  assert.equal(unconfirmedMessage(result), OTHER_LINE);
  assert.equal(unconfirmedMessage(result, { gradient: true }), OTHER_LINE);
  assert.equal(hasNumbers({ ...result, median_ratio: 21 }), true);
  assert.equal(textShareReason({ ...OVER_LIMIT, ...result }, SHARE_SETTINGS), null);
});

test('no other result says that the box may hold another line', () => {
  for (const reason of ['letters_may_be_hidden', 'text_not_separated', 'looks_outlined']) {
    assert.equal(otherLineReason({ status: 'unverified', reason }), null);
  }
  assert.equal(otherLineReason({ status: 'pass' }), null);
  assert.equal(otherLineReason(undefined), null);
});
