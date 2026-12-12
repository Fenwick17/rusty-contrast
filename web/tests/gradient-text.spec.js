import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

import {
  addArea,
  gradientLinesPath,
  loadImage,
  readReport,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

// Two lines on #12343f: #ffdd00 down to #ff9e00, which passes everywhere
// (9.82:1 to 6.38:1 by hand), and #e0e8ec down to #406070 (1.97:1), which fails.
const READABLE = { x: 90, y: 10, width: 180, height: 80 };
const FADING = { x: 90, y: 110, width: 180, height: 80 };

test.beforeEach(async ({ page }) => {
  await loadImage(page, gradientLinesPath, '400x200');
});

test('gradient text is read from the image and passes', async ({ page }) => {
  const item = await addArea(page);
  await setAreaFields(item, READABLE);

  await expect(item.locator('.badge')).toHaveText(/PASS/);
  await expect(
    item.locator('[data-role="colour-estimated"]'),
  ).toHaveText('Estimated from the image. Check it.');
  const note = item.locator('.area-text-colours');
  await expect(note).toHaveText(
    /^The text colour changes from about #[0-9a-f]{6} at the top to about #[0-9a-f]{6} at the bottom\. Each part is compared with the background next to it\.$/,
  );

  const [area] = (await readReport(page)).areas;
  expect(area.worst_ratio).toBeGreaterThanOrEqual(6.38);
  expect(area.worst_ratio).toBeLessThanOrEqual(9.82);
  expect(area.failing_pct).toBe(0);
  await saveScreenshot(page, 'gradient-text-pass');

  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);
});

test('a gradient that fades into the background fails', async ({ page }) => {
  const item = await addArea(page);
  await setAreaFields(item, FADING);

  await expect(item.locator('.badge')).toHaveText(/FAIL/);
  const [area] = (await readReport(page)).areas;
  // Never the text against itself: no part of it is closer than its dark end.
  expect(area.worst_ratio).toBeGreaterThanOrEqual(1.97);
  expect(area.worst_ratio).toBeLessThan(4.5);
});

test('one colour of the gradient, set by hand, finds all of it', async ({
  page,
}) => {
  const item = await addArea(page);
  await setAreaFields(item, { ...READABLE, colour: '#ffdd00' });

  await expect(item.locator('.badge')).toHaveText(/PASS/);
  await expect(item.locator('.area-text-colours')).toBeVisible();
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
});
