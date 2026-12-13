import { test, expect } from '@playwright/test';

import {
  addArea,
  loadFixture,
  readReport,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

// The area inputs commit on `change`, which the browser fires on blur when the
// value differs. The handler runs the analysis immediately instead of waiting
// for the 150 ms debounce. This test proves that an unchanged blur does no
// work: a setting is changed without dispatching an event, so any analysis
// would pick it up and change the report's threshold.

/** Wait until the report text has not changed for longer than the debounce. */
async function waitForStableReport(page) {
  let previous = null;
  for (let attempt = 0; attempt < 20; attempt += 1) {
    const text = await page.locator('#report-json').textContent();
    if (text && text === previous) {
      return JSON.parse(text);
    }
    previous = text;
    await page.waitForTimeout(250);
  }
  throw new Error('the report did not settle');
}

test('blurring an unchanged field does not start a new analysis', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });

  // Move focus to x and let every analysis scheduled by the fills settle.
  const xInput = item.locator('[data-field="x"]');
  await xInput.focus();
  const before = await waitForStableReport(page);
  expect(before.areas[0].colour).toBe('#ffffff');
  expect(before.settings.threshold).toBe(4.5);

  // Change a setting that would alter the next request, without dispatching an
  // event, so no analysis is scheduled by the change itself.
  await page.evaluate(() => {
    document.getElementById('large-text').checked = true;
  });

  // x is focused and unchanged. Blur it: a `change` event only fires when the
  // value differs, so this must not schedule an analysis.
  await expect(xInput).toBeFocused();
  await page.keyboard.press('Tab');
  // Longer than the 150 ms debounce, so a scheduled analysis would have run.
  await waitForChecks(page);

  const after = await readReport(page);
  expect(after.settings.threshold).toBe(4.5);
  expect(after).toEqual(before);
});
