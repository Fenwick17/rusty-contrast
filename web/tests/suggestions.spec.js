import { test, expect } from '@playwright/test';
import {
  areaItem,
  blindSpotFixturePath,
  findAllText,
  gradientFixturePath,
  loadImage,
  openArea,
  openAreaSection,
  photoFixturePath,
  realFixturePath,
  saveScreenshot,
  suggestionItems,
  textRowsFixturePath,
} from './helpers.js';

const PHOTOGRAPHIC_WARNING =
  'This image looks photographic; automatic suggestions only work on flat graphics with solid-colour text.';
const NO_TEXT_MESSAGE =
  'No text found. This is not a pass. You can still add areas yourself.';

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

async function canvasSuggestions(page) {
  const value = await page.locator('#interactive').getAttribute('data-suggestions');
  return JSON.parse(value ?? '[]');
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

test('the text_rows fixture gives three high-confidence suggestions', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findAllText(page);

  await expect(page.locator('#suggestions-status')).toHaveText(
    '3 suggestions found.',
  );
  await expect(suggestionItems(page)).toHaveCount(3);

  const expected = [
    { colour: '#ffffff', y: 23 },
    { colour: '#ffffff', y: 83 },
    { colour: '#f2c400', y: 143 },
  ];
  for (let index = 0; index < expected.length; index += 1) {
    const item = suggestionItems(page).nth(index);
    await expect(item).toContainText(`Suggestion ${index + 1}:`);
    await expect(item).toContainText(`colour ${expected[index].colour}`);
    await expect(item).toContainText(
      `x 33, y ${expected[index].y}, 136 by 38`,
    );
    await expect(item).toContainText('High confidence');
    await expect(item.locator('.suggestion-chip')).toHaveAttribute(
      'aria-hidden',
      'true',
    );
  }

  // The canvas carries the same three suggestions for the eye, not the
  // keyboard; the list is the keyboard path.
  const drawn = await canvasSuggestions(page);
  expect(drawn).toHaveLength(3);
  expect(drawn[0]).toMatchObject({ x: 33, y: 23, width: 136, height: 38 });
});

test('Add as area creates an area that matches the suggestion', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findAllText(page);

  await suggestionItems(page)
    .nth(0)
    .getByRole('button', { name: 'Add Suggestion 1 as an area' })
    .click();

  await expect(suggestionItems(page)).toHaveCount(2);
  await expect(page.locator('#area-list li')).toHaveCount(1);
  const item = page.locator('#area-list li').first();
  await expect(item.locator('[data-field="x"]')).toHaveValue('33');
  await expect(item.locator('[data-field="y"]')).toHaveValue('23');
  await expect(item.locator('[data-field="width"]')).toHaveValue('136');
  await expect(item.locator('[data-field="height"]')).toHaveValue('38');
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#ffffff');

  // The live analysis runs and the report carries the new area.
  await expect
    .poll(async () => (await readReport(page)).areas.length)
    .toBe(1);
  const report = await readReport(page);
  expect(report.areas[0].area).toMatchObject({
    x: 33,
    y: 23,
    width: 136,
    height: 38,
  });
  expect(report.areas[0].colour).toBe('#ffffff');
});

test('Dismiss removes a suggestion without adding an area', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findAllText(page);

  await suggestionItems(page)
    .nth(0)
    .getByRole('button', { name: 'Dismiss Suggestion 1' })
    .click();

  await expect(suggestionItems(page)).toHaveCount(2);
  await expect(page.locator('#area-list li')).toHaveCount(0);
  const drawn = await canvasSuggestions(page);
  expect(drawn).toHaveLength(2);
});

test('Add all creates every area and empties the list', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findAllText(page);

  await page.getByRole('button', { name: 'Add all' }).click();

  await expect(suggestionItems(page)).toHaveCount(0);
  await expect(page.locator('#area-list li')).toHaveCount(3);
  await expect
    .poll(async () => (await readReport(page)).areas.length)
    .toBe(3);
  const report = await readReport(page);
  expect(report.areas.map((area) => area.colour)).toEqual([
    '#ffffff',
    '#ffffff',
    '#f2c400',
  ]);
});

test('the real image gives three failing areas', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, realFixturePath, '1080x1920');
  await findAllText(page);

  await expect(page.locator('#suggestions-status')).toHaveText(
    '3 suggestions found.',
  );
  await expect(suggestionItems(page)).toHaveCount(3);

  await page.getByRole('button', { name: 'Add all' }).click();
  await expect(page.locator('#area-list li')).toHaveCount(3);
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
    await findAllText(page);
    await expect(page.locator('#suggestions-status')).toHaveText(
      PHOTOGRAPHIC_WARNING,
    );
    await expect(suggestionItems(page)).toHaveCount(0);
    await expect(page.locator('#suggestions-warnings')).toContainText(
      PHOTOGRAPHIC_WARNING,
    );
  }
});

test('the blind spot shows the no-text message, not a pass', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, blindSpotFixturePath, '400x200');
  await findAllText(page);

  await expect(page.locator('#suggestions-status')).toHaveText(NO_TEXT_MESSAGE);
  await expect(suggestionItems(page)).toHaveCount(0);
  await expect(page.locator('#suggestions-warnings')).toBeEmpty();
});

test('classical suggestions point to the explicit model button', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findAllText(page);

  await expect(suggestionItems(page)).toHaveCount(3);
  await expect(page.locator('#suggestions-classical-note')).toBeVisible();
  await expect(page.locator('#suggestions-classical-note')).toHaveText(
    'If this image is a photo, try Find text with the text detection model.',
  );
  await expect(page.locator('#suggestions-model-note')).toBeHidden();
});

test('the whole suggestion flow works with the keyboard only', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');

  // Reach the find button with Tab and press it with Enter.
  await tabUntil(page, '#find-text');
  await page.keyboard.press('Enter');
  await expect(page.locator('#suggestions-heading')).toBeFocused();
  await expect(page.locator('#suggestions-status')).toHaveText(
    '3 suggestions found.',
  );

  // Tab to the first suggestion's Add as area and accept it.
  await tabUntil(
    page,
    'li[data-suggestion-index="0"] button[data-action="add"]',
  );
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list li')).toHaveCount(1);
  await expect(suggestionItems(page)).toHaveCount(2);
  // Focus moves to the next item's Add as area button.
  await expect(
    page.locator('li[data-suggestion-index="0"] button[data-action="add"]'),
  ).toBeFocused();

  // Tab to the same item's Dismiss and remove it.
  await page.keyboard.press('Tab');
  await expect(
    page.locator('li[data-suggestion-index="0"] button[data-action="dismiss"]'),
  ).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(suggestionItems(page)).toHaveCount(1);
  await expect(page.locator('#area-list li')).toHaveCount(1);

  // Shift+Tab back to Add all and accept the remaining suggestion.
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(page.locator('#add-all-suggestions')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(suggestionItems(page)).toHaveCount(0);
  await expect(page.locator('#area-list li')).toHaveCount(2);
  await expect(page.locator('#find-text')).toBeFocused();
});
