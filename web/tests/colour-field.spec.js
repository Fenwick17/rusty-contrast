// Typing in the colour field: a colour on its way to being valid is no error,
// and nothing in the card moves.
//
// The image is black bars on white, so a typed black is 21:1, a pass.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { loadBars } from './bars.js';
import { setStubEstimate } from './estimate-stub.js';
import {
  addArea,
  openArea,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const BOX = { x: 20, y: 15, width: 360, height: 60 };
const NOT_VALID = 'Not checked: the colour is not valid.';
const SAID = 'Area 1: the colour is not valid.';
const BLACK = {
  colour: '#000000',
  confidence: 'high',
  score: 1,
  runner_up: 0,
  candidates: [{ colour: '#000000', score: 1 }],
};

const field = (item, name = 'colour') => item.locator(`[data-field="${name}"]`);
const badge = (item) => item.locator('.area-select .badge');
const slot = (item) => item.locator('.colour-error');
const error = (item) => item.locator('[data-role="colour-error"]');
/** What was announced. Emptying a region says nothing. */
const said = (page) =>
  page.evaluate(() => [...window.__said, ...window.__alerts].filter((text) => text !== ''));
const forget = (page) =>
  page.evaluate(() => {
    window.__said = [];
    window.__alerts = [];
  });

/** One black area that passes, with its colour field focused and selected. */
async function start(page) {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, { ...BOX, colour: '#000000' });
  await expect(badge(item)).toHaveText('Pass');
  await field(item).press('Enter');
  await page.waitForTimeout(1300);
  await field(item).selectText();
  await forget(page);
  return item;
}

const boxes = async (item) => ({
  card: await item.boundingBox(),
  field: await field(item).boundingBox(),
  slot: await slot(item).boundingBox(),
  position: await item.locator('.area-position').boundingBox(),
});

async function expectNoError(item) {
  await expect(error(item)).toHaveText('');
  await expect(field(item)).not.toHaveAttribute('aria-invalid');
  await expect(field(item)).not.toHaveAccessibleDescription(/not valid/);
  expect(await item.ariaSnapshot()).not.toContain('not valid');
}

async function expectError(item) {
  await expect(error(item)).toHaveText(NOT_VALID);
  await expect(error(item)).toBeVisible();
  await expect(item.getByText(NOT_VALID).filter({ visible: true })).toHaveCount(1);
  await expect(field(item)).toHaveAttribute('aria-invalid', 'true');
  await expect(field(item)).toHaveAccessibleDescription(
    /Not checked: the colour is not valid\.$/,
  );
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

for (const width of [1280, 320]) {
  test(`typing a colour shows no error and moves nothing at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const item = await start(page);
    const before = await boxes(item);
    for (const text of ['0', '00', '000', '0000', '00000', '000000']) {
      await page.keyboard.type('0');
      await expect(field(item)).toHaveValue(text);
      // The old result is never left beside another text.
      await expect(badge(item)).toHaveText('Not run');
      await expectNoError(item);
      expect(await boxes(item)).toEqual(before);
      if (text.length === 3 || text.length === 6) {
        await expect(badge(item)).toHaveText('Pass');
        await expect(field(item)).toHaveValue(text);
        await expectNoError(item);
      } else {
        await page.waitForTimeout(800);
        await expect(badge(item)).toHaveText('Not run');
      }
      expect(await boxes(item)).toEqual(before);
      await expect(field(item)).toBeFocused();
    }
    expect(await said(page)).toEqual([]);
  });

  test(`the error moves nothing at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const item = await start(page);
    const before = await boxes(item);
    await page.keyboard.type('12');
    await page.keyboard.press('Enter');
    await expectError(item);
    expect(await boxes(item)).toEqual(before);
    expect(
      await error(item).evaluate(
        (each) => each.getBoundingClientRect().height - each.parentElement.getBoundingClientRect().height,
      ),
    ).toBe(0);
    const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(violations).toEqual([]);
    await page.keyboard.type('3');
    await expectNoError(item);
    expect(await boxes(item)).toEqual(before);
  });
}

for (const { typed, ends } of [
  { typed: 'xyz', ends: [true, true, true] },
  { typed: '#12g', ends: [false, false, false, true] },
  { typed: '#', ends: [false] },
  { typed: '1#', ends: [false, true] },
  { typed: '##', ends: [false, true] },
  { typed: '1234567', ends: [false, false, false, false, false, false, true] },
  { typed: '#1234567', ends: [false, false, false, false, false, false, false, true] },
]) {
  test(`typing "${typed}" shows an error only when it can never be a colour`, async ({
    page,
  }) => {
    const item = await start(page);
    for (const [at, invalid] of ends.entries()) {
      await page.keyboard.type(typed[at]);
      await (invalid ? expectError(item) : expectNoError(item));
      await expect(badge(item)).toHaveText('Not run');
      await expect(field(item)).toBeFocused();
    }
    // Shown, not said, until the field is left.
    await page.waitForTimeout(1300);
    expect(await said(page)).toEqual([]);
    await page.keyboard.press('Tab');
    await expectError(item);
    await page.waitForTimeout(2500);
    expect(await said(page)).toEqual([SAID]);
  });
}

for (const key of ['Enter', 'Tab']) {
  test(`${key} on an unfinished colour says the error once, and fixing it says nothing`, async ({
    page,
  }) => {
    const item = await start(page);
    await page.keyboard.type('12');
    await expectNoError(item);
    await page.keyboard.press(key);
    await expectError(item);
    await expect(badge(item)).toHaveText('Not run');
    await expect(field(item)).toHaveValue('12');
    if (key === 'Enter') {
      await expect(field(item)).toBeFocused();
      // Again, and then leaving, adds nothing.
      await page.keyboard.press('Enter');
      await page.keyboard.press('Tab');
    } else {
      await expect(field(item, 'colour-picker')).toBeFocused();
    }
    await page.waitForTimeout(2500);
    expect(await said(page)).toEqual([SAID]);

    await forget(page);
    await field(item).focus();
    await page.keyboard.press('End');
    await page.keyboard.type('3');
    await expectNoError(item);
    await expect(page.locator('#report-json')).toContainText('#112233');
    await page.waitForTimeout(1300);
    expect(await said(page)).toEqual([]);

    // The same mistake again is said again, also when the text is the same.
    await page.keyboard.press('Backspace');
    await page.keyboard.press(key);
    await expectError(item);
    await page.waitForTimeout(1300);
    expect(await said(page)).toEqual([SAID]);
  });
}

test('Enter and leaving the field apply a valid colour at once', async ({ page }) => {
  const item = await start(page);
  const colour = () => page.locator('#report-json');
  for (const [text, key, applied] of [
    ['FFF', 'Enter', '#ffffff'],
    ['#abc', 'Tab', '#aabbcc'],
    ['#A1B2C3', 'Enter', '#a1b2c3'],
    ['000000', 'Tab', '#000000'],
  ]) {
    await field(item).focus();
    await field(item).selectText();
    await page.keyboard.type(text);
    // Within the pause: without the key it would not be applied yet.
    await page.keyboard.press(key);
    await expect(field(item, 'colour-picker')).toHaveValue(applied, { timeout: 400 });
    await expect(colour()).toContainText(applied);
    await expectNoError(item);
  }
});

test('an error stays while another area is added, and goes with a picked colour', async ({
  page,
}) => {
  const item = await start(page);
  await page.keyboard.type('12');
  await page.keyboard.press('Tab');
  await addArea(page);
  await expect(badge(item)).toHaveText('Not run');
  await expect(item.getByText(NOT_VALID).filter({ visible: true })).toHaveCount(1);
  await openArea(item);
  await expect(field(item)).toHaveValue('12');
  await expectError(item);
  await field(item, 'colour-picker').fill('#000000');
  await expectNoError(item);
  await expect(field(item)).toHaveValue('#000000');
  await expect(badge(item)).toHaveText('Pass');
});

test('an estimate never replaces an unfinished colour, but its button does', async ({ page }) => {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, BOX);
  await page.waitForTimeout(1300);
  await setStubEstimate(page, BLACK);
  await field(item).fill('12');
  await field(item).press('Tab');
  await expectError(item);
  await field(item, 'height').fill('61');
  await page.waitForTimeout(1500);
  await expect(field(item)).toHaveValue('12');
  await expect(badge(item)).toHaveText('Unverified');
  await item.locator('[data-action="estimate"]').click();
  await expect(field(item)).toHaveValue('#000000');
  await expectNoError(item);
});

test('typing over an estimated colour moves nothing', async ({ page }) => {
  await loadBars(page);
  await setStubEstimate(page, BLACK);
  const item = await addArea(page);
  await setAreaFields(item, BOX);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expect(badge(item)).not.toHaveText(/Not run|Unverified/);
  await page.waitForTimeout(3000);
  await field(item).focus();
  await field(item).selectText();
  const before = await boxes(item);
  for (const digit of '12') {
    await page.keyboard.type(digit);
    await expect(badge(item)).toHaveText('Not run');
    expect(await boxes(item)).toEqual(before);
  }
  await page.keyboard.press('Enter');
  await expectError(item);
  expect(await boxes(item)).toEqual(before);
});

test('a slow click that leaves the field is not lost, and uses what was typed', async ({
  page,
}) => {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, BOX);
  await expect(badge(item)).toHaveText('Unverified');
  // The result that comes with the colour moves everything below it.
  const outlined = field(item, 'outlined');
  await field(item).focus();
  await page.keyboard.type('000');
  await outlined.click({ delay: 1000 });
  await expect(outlined).toBeChecked();
  await expect(page.locator('#report-json')).toContainText('#000000');

  await setStubEstimate(page, BLACK);
  await field(item).fill('');
  await item.locator('[data-action="estimate"]').click({ delay: 1000 });
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expect(field(item)).toHaveValue('#000000');
});
