import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

import {
  addArea,
  openAreaSection,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const REASON =
  'The box may hold part of another line of text. Draw one area for each line.';
const BOTH_LINES = { x: 4, y: 4, width: 142, height: 102, colour: '#ffffff' };
const TOP_LINE = { height: 50 };

/**
 * Two lines of five bars, 8 wide and 40 high, on black: white (21:1) at y 10
 * and #5a5a5a at y 60.
 */
async function twoLines(page) {
  const url = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 150;
    canvas.height = 110;
    const context = canvas.getContext('2d');
    context.fillStyle = '#000000';
    context.fillRect(0, 0, 150, 110);
    for (const [colour, top] of [
      ['#ffffff', 10],
      ['#5a5a5a', 60],
    ]) {
      context.fillStyle = colour;
      for (let x = 10; x < 140; x += 30) {
        context.fillRect(x, top, 8, 40);
      }
    }
    return canvas.toDataURL('image/png');
  });
  return {
    name: 'two-lines.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  };
}

async function bothLinesInOneArea(page) {
  await page.goto('/');
  await page.setInputFiles('#file', await twoLines(page));
  await expect(page.locator('#image-status')).toContainText('Loaded 150x110');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
  const item = await addArea(page);
  await setAreaFields(item, BOTH_LINES);
  await expect(item.locator('.area-select .badge')).toHaveText(/Can.t confirm/);
  return item;
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('a box with two lines says to draw one area for each line', async ({ page }) => {
  const item = await bothLinesInOneArea(page);
  expect((await readReport(page)).areas[0].reason).toBe('other_text_in_area');

  await expect(item.locator('.area-unconfirmed')).toHaveText(REASON);
  await expect(item.locator('.area-unconfirmed')).toBeVisible();
  await openAreaSection(item, 'measurements');
  await expect(item.locator('.area-measurements .area-other-line')).toHaveText(REASON);
  await expect(item.locator('.area-measurements .area-other-line')).toBeVisible();

  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
});

test('the reason describes the row for a screen reader, open or closed', async ({
  page,
}) => {
  const item = await bothLinesInOneArea(page);
  const row = item.locator('.area-select');
  await expect(row).toHaveAccessibleDescription(REASON);
  // The open result shows it, so the row does not show it a second time.
  await expect(item.locator(':scope > .area-reason')).toBeHidden();

  await row.press('Enter');
  await expect(row).toHaveAttribute('aria-expanded', 'false');
  await expect(row).toBeFocused();
  await expect(row).toHaveAccessibleDescription(REASON);
});

test('the reason goes when the box holds one line', async ({ page }) => {
  const item = await bothLinesInOneArea(page);
  await expect(item.locator('.area-unconfirmed')).toHaveText(REASON);

  await setAreaFields(item, TOP_LINE);
  await expect(item.locator('.area-select .badge')).toHaveText(/Pass/);
  await expect(item.locator('.area-select')).toHaveAccessibleDescription('');
  await expect(item).not.toContainText('another line of text');
});
