import test from 'node:test';
import assert from 'node:assert/strict';

import {
  LOOKS_OUTLINED_MESSAGE,
  canConfirmColour,
  failReason,
  formatRatio,
  unconfirmedMessage,
} from '../../explain.js';

const SETTINGS = { threshold: 4.5, max_failing_pct: 5 };

test('failReason names the share, the threshold and the limit', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 45.76 }, SETTINGS),
    'FAIL: 45.76% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason uses the large-text threshold of 3:1', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 18.22 }, { threshold: 3, max_failing_pct: 5 }),
    'FAIL: 18.22% of the background next to the text is below 3:1 (at most 5% may be).',
  );
});

test('failReason shows all of the background failing as 100.00%', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 100 }, SETTINGS),
    'FAIL: 100.00% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason rounds the share to two decimals, as the Failing figure does', () => {
  // 45.756 rounds up and 45.754 rounds down at the second decimal.
  assert.match(failReason({ status: 'fail', failing_pct: 45.756 }, SETTINGS), /^FAIL: 45\.76% /);
  assert.match(failReason({ status: 'fail', failing_pct: 45.754 }, SETTINGS), /^FAIL: 45\.75% /);
});

test('failReason shows the limit as the user set it', () => {
  assert.equal(
    failReason({ status: 'fail', failing_pct: 12.5 }, { threshold: 4.5, max_failing_pct: 10 }),
    'FAIL: 12.50% of the background next to the text is below 4.5:1 (at most 10% may be).',
  );
  assert.equal(
    failReason({ status: 'fail', failing_pct: 2.25 }, { threshold: 4.5, max_failing_pct: 0.5 }),
    'FAIL: 2.25% of the background next to the text is below 4.5:1 (at most 0.5% may be).',
  );
});

test('failReason says "just over" when the share rounds to the limit', () => {
  // 5.004 rounds to 5.00, which is not more than 5, so the number would read
  // as within the limit.
  assert.equal(
    failReason({ status: 'fail', failing_pct: 5.004 }, SETTINGS),
    'FAIL: just over 5% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason keeps the number when it rounds above the limit', () => {
  // 5.006 rounds to 5.01, which is more than 5.
  assert.equal(
    failReason({ status: 'fail', failing_pct: 5.006 }, SETTINGS),
    'FAIL: 5.01% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
});

test('failReason follows the same rule for a limit other than 5', () => {
  const settings = { threshold: 4.5, max_failing_pct: 2.5 };
  // 2.504 rounds to 2.50, not more than 2.5.
  assert.equal(
    failReason({ status: 'fail', failing_pct: 2.504 }, settings),
    'FAIL: just over 2.5% of the background next to the text is below 4.5:1 (at most 2.5% may be).',
  );
  // 2.506 rounds to 2.51.
  assert.match(failReason({ status: 'fail', failing_pct: 2.506 }, settings), /^FAIL: 2\.51% /);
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

test('other reasons keep the message from the report', () => {
  assert.equal(
    unconfirmedMessage({ reason: 'outlined_fill_passes', message: 'core text' }),
    'core text',
  );
});

test('the confirm button shows only for an estimated colour that looks outlined', () => {
  const result = { reason: 'looks_outlined' };
  assert.equal(canConfirmColour({ colourEstimated: true }, result), true);
  assert.equal(canConfirmColour({ colourEstimated: false }, result), false);
  assert.equal(
    canConfirmColour({ colourEstimated: true }, { reason: 'outlined_fill_fails' }),
    false,
  );
  assert.equal(canConfirmColour({ colourEstimated: true }, undefined), false);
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
