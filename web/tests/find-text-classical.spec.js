import { test, expect } from '@playwright/test';
import {
  areaItem,
  blindSpotFixturePath,
  findButton,
  findStatus,
  findTextClassical,
  gradientFixturePath,
  loadImage,
  mixedFixturePath,
  openArea,
  openAreaSection,
  photoFixturePath,
  realFixturePath,
  saveScreenshot,
  textRowsFixturePath,
} from './helpers.js';

const PHOTOGRAPHIC_WARNING =
  'This image looks photographic; automatic suggestions only work on flat graphics with solid-colour text.';
const NO_TEXT_MESSAGE =
  'No text found. That does not mean the image passes: add areas yourself where there is text.';

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

async function readReport(page) {
  const text = await page.locator('#report-json').textContent();
  return text ? JSON.parse(text) : { areas: [] };
}

async function tabUntil(page, selector, limit = 60) {
  for (let press = 0; press < limit; press += 1) {
    if (
      await page.evaluate(
        (target) => document.activeElement?.matches(target),
        selector,
      )
    ) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  throw new Error(`Tab order did not reach ${selector}`);
}

test('the text_rows fixture adds three measured areas', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findTextClassical(page);

  await expect(findStatus(page)).toHaveText(
    'Found 3 lines of text. 3 have an estimated colour.',
  );
  await expect(page.locator('#area-list > li')).toHaveCount(3);
  await expect
    .poll(async () => (await readReport(page)).areas.length)
    .toBe(3);
  const report = await readReport(page);
  expect(report.areas.map(({ area, colour }) => ({ ...area, colour }))).toEqual([
    { x: 33, y: 23, width: 136, height: 38, colour: '#ffffff' },
    { x: 33, y: 83, width: 136, height: 38, colour: '#ffffff' },
    { x: 33, y: 143, width: 136, height: 38, colour: '#f2c400' },
  ]);
  // Nobody chose these colours, so each one says where it came from.
  await openArea(areaItem(page, 0));
  await expect(
    areaItem(page, 0).locator('[data-role="colour-estimated"]'),
  ).toHaveText('Estimated from the image. Check it.');
});

test('a low-confidence colour is offered, not measured', async ({ page }) => {
  await loadImage(page, mixedFixturePath, '400x200');
  await findTextClassical(page);
  await expect(findStatus(page)).toHaveText(
    'Found 2 lines of text. 1 has an estimated colour. 1 needs a text colour.',
  );
  await expect
    .poll(async () => (await readReport(page)).areas.length)
    .toBe(1);
  // The other line cannot be confirmed, which needs attention first, so it opens.
  await expect(page.locator('#area-list > li.selected .badge')).toContainText('CONFIRM');
  const unset = page.locator('#area-list > li:not(.selected)');
  await expect(unset.locator('.badge')).toContainText('UNVERIFIED');
  await expect(unset.locator('[data-field="colour"]')).toHaveValue('');
  await expect(unset.locator('.colour-suggestion')).toHaveCount(1);
});

test('the real image gives three failing areas', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, realFixturePath, '1080x1920');
  await findTextClassical(page);

  await expect(page.locator('#area-list > li')).toHaveCount(3);
  await expect
    .poll(async () => (await readReport(page)).areas.length)
    .toBe(3);

  const report = await readReport(page);
  expect(report.status).toBe('fail');
  for (const area of report.areas) {
    expect(area.status).toBe('fail');
  }
  await expect(page.locator('#status-badge')).toContainText('FAIL');
  // The failing regions table lists at least one region.
  await openArea(areaItem(page, 0));
  await openAreaSection(areaItem(page, 0), 'measurements');
  await expect(page.locator('.regions tbody tr').first()).toBeVisible();
});

test('a gradient and a photo show the photographic warning', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  for (const fixture of [gradientFixturePath, photoFixturePath]) {
    await loadImage(page, fixture, '400x200');
    await findTextClassical(page);
    await expect(findStatus(page)).toHaveText(PHOTOGRAPHIC_WARNING);
    await expect(page.locator('#area-list > li')).toHaveCount(0);
    await expect(findButton(page)).toBeFocused();
  }
});

test('the blind spot shows the no-text message, not a pass', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, blindSpotFixturePath, '400x200');
  await findTextClassical(page);

  await expect(findStatus(page)).toHaveText(NO_TEXT_MESSAGE);
  await expect(page.locator('#area-list > li')).toHaveCount(0);
  await expect(page.locator('#status-badge')).toContainText('NOT RUN');
});

test('the flat graphics search works with the keyboard only', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await tabUntil(page, '#more-button');
  await page.keyboard.press('Enter');
  await tabUntil(page, '#find-text-classical');
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list > li')).toHaveCount(3);
  // Focus moves up to the result, next to the new areas.
  await expect(page.locator('#result-heading')).toBeFocused();
});
