import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

import {
  addArea,
  hiddenLetterPath,
  loadImage,
  readReport,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

// White letters on #183540. In the second line a nearly white block hides the T.
const READABLE = { x: 90, y: 10, width: 180, height: 80, colour: '#ffffff' };
const HIDDEN = { x: 90, y: 110, width: 180, height: 80, colour: '#ffffff' };

test.beforeEach(async ({ page }) => {
  await loadImage(page, hiddenLetterPath, '400x200');
});

test('letters hidden by their own colour cannot be confirmed', async ({
  page,
}) => {
  const item = await addArea(page);
  await setAreaFields(item, HIDDEN);

  await expect(item.locator('.badge')).toHaveText(/CAN.T CONFIRM/);
  await expect(item).toContainText('could hide some letters');
  const [area] = (await readReport(page)).areas;
  expect(area.reason).toBe('letters_may_be_hidden');
  expect(area.failed).toBe(false);
  await saveScreenshot(page, 'hidden-letter');

  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);
});

test('the same letters pass when all of them can be read', async ({ page }) => {
  const item = await addArea(page);
  await setAreaFields(item, READABLE);
  await expect(item.locator('.badge')).toHaveText(/PASS/);
});
