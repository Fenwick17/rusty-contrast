import { test, expect } from '@playwright/test';
import path from 'node:path';

import {
  canvasBox,
  constrainStage,
  loadImage,
  openArea,
  readReport,
  repoRoot,
  saveScreenshot,
} from './helpers.js';

const photoContrast4 = path.join(
  repoRoot,
  'tests/corpus/real/photo-contrast-4.jpg',
);

// The image is 1280x720. A 400 px stage keeps the page free of a horizontal
// scrollbar, which would move the canvas between measuring it and dragging.
const STAGE_WIDTH = 400;

// The big text on photo-contrast-4 is red (#fe0003) and sits around image
// x 770-1200, y 75-400. At scale 400/1280 = 0.3125 that is CSS x 240-375,
// y 23-125. The second box is over a blank part of the photo.
const RED_TEXT_BOXES = [
  [{ x: 245, y: 30 }, { x: 345, y: 60 }],
  [{ x: 50, y: 150 }, { x: 150, y: 180 }],
];

const NO_TEXT_MESSAGE =
  'No pixels in this area match the text colour #ffffff within tolerance 12. ' +
  'Check the colour, or raise the text tolerance.';

async function drawBox(page, from, to) {
  const box = await canvasBox(page);
  await page.mouse.move(box.x + from.x, box.y + from.y);
  await page.mouse.down();
  await page.mouse.move(box.x + to.x, box.y + to.y, { steps: 8 });
  await page.mouse.up();
}

/**
 * Draw two separated boxes and give both an explicit white text colour.
 *
 * A hand-drawn area now starts with no colour, so the colour is typed here to
 * keep this test about the no-text-pixels result rather than the estimator.
 */
async function drawTwoSeparatedAreas(page) {
  await page.locator('#interactive').scrollIntoViewIfNeeded();
  for (const [from, to] of RED_TEXT_BOXES) {
    await drawBox(page, from, to);
  }
  await expect(page.locator('#area-list > li')).toHaveCount(2);
  const items = page.locator('#area-list > li');
  for (let index = 0; index < 2; index += 1) {
    await openArea(items.nth(index));
    await items.nth(index).locator('[data-field="colour"]').fill('#ffffff');
  }
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('two hand-drawn areas on photo-contrast-4 cannot be confirmed, not blank', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoContrast4, '1280x720');
  await constrainStage(page, STAGE_WIDTH);
  await drawTwoSeparatedAreas(page);

  const items = page.locator('#area-list > li');
  for (let index = 0; index < 2; index += 1) {
    const result = items.nth(index).locator('[data-role="result"]');
    await expect(items.nth(index).locator('.badge')).toContainText('CAN’T CONFIRM');
    await expect(result).toContainText(NO_TEXT_MESSAGE);
  }

  // The per-area result carries the message. The page-level alert is reserved
  // for genuine errors, so it stays empty and the canvas does not shift.
  await expect(page.locator('#error')).toBeEmpty();

  const report = await readReport(page);
  expect(report.status).toBe('unverified');
  expect(report.areas).toHaveLength(2);
  for (const area of report.areas) {
    expect(area.status).toBe('unverified');
    expect(area.reason).toBe('no_text_pixels');
    expect(area.message).toBe(NO_TEXT_MESSAGE);
    expect(area.text_pixel_count).toBe(0);
    expect(area.background_pixel_count).toBe(0);
  }
});

test('typing the red text colour measures that area and leaves the other unconfirmed', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoContrast4, '1280x720');
  await constrainStage(page, STAGE_WIDTH);
  await drawTwoSeparatedAreas(page);

  const items = page.locator('#area-list > li');
  await openArea(items.first());
  await items.first().locator('[data-field="colour"]').fill('#fe0003');

  await expect(
    items.first().locator('.badge'),
  ).toContainText('FAIL');
  await expect(
    items.nth(1).locator('.badge'),
  ).toContainText('CAN’T CONFIRM');
  await expect(items.nth(1).locator('[data-role="result"]')).toContainText(
    NO_TEXT_MESSAGE,
  );

  const report = await readReport(page);
  expect(report.status).toBe('fail');
  expect(report.areas).toHaveLength(2);
  expect(report.areas[0].status).toBe('fail');
  expect(report.areas[0].reason).toBeUndefined();
  expect(report.areas[0].text_pixel_count).toBeGreaterThan(0);
  expect(report.areas[1].status).toBe('unverified');
  expect(report.areas[1].reason).toBe('no_text_pixels');
});
