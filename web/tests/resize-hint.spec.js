// The line that says how to make an area larger, and the label in the room a
// lost result leaves. Texts and shares are written by hand.
//
// The image has black bars on white, 6 px wide and 30 px high. The one at
// (40, 130) is 180 pixels. In a 12 by 30 box it covers 180 / 360 = 50%, over
// the 40% limit. An 8 by 30 box holds only the bar and its edge, 2 px each side.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { loadBars } from './bars.js';
import {
  addArea,
  openArea,
  openAreaSection,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const HINT =
  'Drag a handle on the image, or change the size in Position, size and angle.';
const TOO_MUCH =
  'This colour covers 50.00% of the box (at most 40% may be covered), so it may be the background, not the text. ' +
  'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.';
const NO_BACKGROUND =
  'Not checked: this area has no background left to compare with. Draw it larger.';
const LABEL = 'Checking this area…';
const ROOMY = { x: 20, y: 115, width: 360, height: 60 };
// Turned by 90 degrees about its middle, (43, 145), each covers the same pixels
// as the upright box beside it.
const SHAPES = [
  {
    name: 'an upright box',
    angle: 0,
    tight: { x: 37, y: 130, width: 12, height: 30 },
    full: { x: 39, y: 130, width: 8, height: 30 },
  },
  {
    name: 'a turned box',
    angle: 90,
    tight: { x: 28, y: 139, width: 30, height: 12 },
    full: { x: 28, y: 141, width: 30, height: 8 },
  },
];

const badge = (item) => item.locator('.area-select .badge');
const field = (item, name) => item.locator(`[data-field="${name}"]`);
const hint = (scope) => scope.getByText(HINT, { exact: true }).filter({ visible: true });
const label = (scope) => scope.getByText(LABEL, { exact: true });
const slow = (page, ms) =>
  page.evaluate((delay) => {
    window.__delay = delay;
  }, ms);

/** One checked area over the middle row of bars, then moved to `box`. */
async function areaAt(page, box, angle = 0) {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, { ...ROOMY, colour: '#000000' });
  await expect(badge(item)).toHaveText('Pass');
  if (angle !== 0) {
    await openAreaSection(item, 'position');
    await field(item, 'angle').fill(String(angle));
  }
  await setAreaFields(item, box);
  // Once more: a place can be out of reach until the size has changed.
  await setAreaFields(item, { x: box.x, y: box.y });
  return item;
}

async function expectNoViolations(page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

for (const { name, angle, tight, full } of SHAPES) {
  test(`${name} its colour covers too much of has the hint`, async ({ page }) => {
    const item = await areaAt(page, tight, angle);
    await expect(badge(item)).toHaveText('Can’t confirm');
    await expect(item.locator('.area-reason')).toHaveText(TOO_MUCH);
    await expect(hint(page)).toHaveCount(1);
    // Right under the advice, and a line of its own.
    const advice = await item.locator('.area-reason').boundingBox();
    const line = await hint(item).boundingBox();
    expect(line.y - (advice.y + advice.height)).toBeGreaterThanOrEqual(0);
    expect(line.y - (advice.y + advice.height)).toBeLessThan(12);
    await expect(item.locator('.area-select')).toHaveAccessibleDescription(TOO_MUCH);
    await expectNoViolations(page);

    await setAreaFields(item, { width: 300, height: 60 });
    await expect(badge(item)).toHaveText('Pass');
    await expect(page.getByText(HINT)).toHaveCount(0);
  });

  test(`${name} with no background left has the hint`, async ({ page }) => {
    const item = await areaAt(page, full, angle);
    const advice = item.getByText(NO_BACKGROUND, { exact: true }).filter({ visible: true });
    await expect(advice).toHaveCount(1);
    await expect(hint(page)).toHaveCount(1);
    // Under the row, above "Text colour", also with the field in use in the card.
    await expect(item.locator('> .area-resize-hint')).toBeVisible();
    await expect(label(page)).toHaveCount(0);
    await expectNoViolations(page);
  });
}

test('the hint is under the row when the area is closed', async ({ page }) => {
  const item = await areaAt(page, SHAPES[0].full);
  await expect(item.locator('> .area-resize-hint')).toBeVisible();
  await item.locator('.area-select').click();
  await expect(item.locator('.area-body')).toBeHidden();
  await expect(item.locator('.area-reason')).toHaveText(NO_BACKGROUND);
  await expect(item.locator('.area-reason')).toBeVisible();
  await expect(hint(page)).toHaveCount(1);
  await expect(item.locator('.area-select')).toHaveAccessibleDescription(NO_BACKGROUND);
});

test('the hint is not announced', async ({ page }) => {
  await areaAt(page, SHAPES[0].tight);
  await expect(hint(page)).toHaveCount(1);
  await page.waitForTimeout(2500);
  const said = await page.evaluate(() => [...window.__said, ...window.__alerts]);
  expect(said.filter((text) => text.includes('Drag a handle'))).toEqual([]);
  const live = await hint(page).evaluate(
    (line) => line.closest('[aria-live], [role="status"], [role="alert"]') !== null,
  );
  expect(live).toBe(false);
});

test('no other result or reason has the hint', async ({ page }) => {
  await loadBars(page);
  const first = await addArea(page);
  await setAreaFields(first, ROOMY);
  await expect(badge(first)).toHaveText('Unverified');
  await expect(page.getByText(HINT)).toHaveCount(0);
  await field(first, 'colour').fill('#000000');
  await expect(badge(first)).toHaveText('Pass');
  await expect(page.getByText(HINT)).toHaveCount(0);

  // Below every row of bars, so nothing has the text's colour.
  await setAreaFields(first, { y: 265, height: 30 });
  await setAreaFields(first, { y: 265 });
  await expect(first).toContainText('No pixels in this area match the text colour');
  await expect(page.getByText(HINT)).toHaveCount(0);

  await field(first, 'colour').fill('#12');
  await expect(first.locator('.area-reason')).toHaveText(
    'Not checked: the colour is not valid.',
  );
  await expect(first.locator('.area-reason')).toBeVisible();
  await expect(page.getByText(HINT)).toHaveCount(0);
  await field(first, 'colour').fill('#000000');

  // An area stopped by another one's missing background is not the one to change.
  await setAreaFields(first, { ...ROOMY, y: 15 });
  await setAreaFields(first, { y: 15 });
  await expect(badge(first)).toHaveText('Pass');
  const second = await addArea(page);
  await setAreaFields(second, SHAPES[0].full);
  await setAreaFields(second, { x: 39, y: 130, colour: '#000000' });
  await expect(first.locator('.area-reason')).toHaveText(
    'Not checked while Area 2 has no background to compare.',
  );
  await expect(first.getByText(HINT)).toHaveCount(0);
  await expect(hint(second)).toHaveCount(1);

  await openArea(first);
  await field(first, 'y').fill('120');
  await expect(second.locator('.area-reason')).toHaveText('Not checked: Areas 1 and 2 overlap.');
  await expect(page.getByText(HINT)).toHaveCount(0);
});

/** WCAG 2.x contrast of two "rgb(r, g, b)" colours, from the published formula. */
function contrast(...colours) {
  const [darker, lighter] = colours
    .map((colour) => {
      const [r, g, b] = colour
        .match(/\d+/g)
        .slice(0, 3)
        .map((value) => Number(value) / 255)
        .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    })
    .sort((a, b) => a - b);
  return (lighter + 0.05) / (darker + 0.05);
}

for (const colorScheme of ['light', 'dark']) {
  for (const width of [1280, 320]) {
    test(`the label fills the held gaps, ${colorScheme} ${width}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.setViewportSize({ width, height: 800 });
      const item = await areaAt(page, SHAPES[0].tight);
      // Not the badge: a box it passed on the way reads the same, with no figures.
      await expect(item.locator('.area-reason')).toHaveText(TOO_MUCH);
      await expect(label(page)).toHaveCount(0);

      const tops = () =>
        item.evaluate((card) => {
          const top = card.getBoundingClientRect().top;
          return ['.area-controls', '.area-position', '.area-actions'].map(
            (part) => card.querySelector(part).getBoundingClientRect().top - top,
          );
        });
      const before = await tops();
      await slow(page, 3000);
      await field(item, 'colour').fill('#010101');
      await expect(badge(item)).toHaveText('Not run', { timeout: 2500 });

      // One above "Text colour" and one above "Position, size and angle".
      await expect(item.locator('.area-result').getByText(LABEL)).toBeVisible();
      await expect(item.locator('.area-figures').getByText(LABEL)).toBeVisible();
      await expect(label(page)).toHaveCount(2);
      await expect(item.getByText('No result yet.')).toBeVisible();
      await expect(hint(page)).toHaveCount(0);
      for (const each of await label(page).all()) {
        await expect(each).toHaveAttribute('aria-hidden', 'true');
        const { colour, background, inside } = await each.evaluate((element) => {
          const room = element.parentElement.getBoundingClientRect();
          const own = element.getBoundingClientRect();
          return {
            colour: getComputedStyle(element).color,
            background: getComputedStyle(element.closest('.area-item')).backgroundColor,
            inside:
              own.top >= room.top - 0.5 &&
              own.bottom <= room.bottom + 0.5 &&
              own.right <= room.right + 0.5,
          };
        });
        expect(inside).toBe(true);
        expect(contrast(colour, background)).toBeGreaterThanOrEqual(4.5);
      }
      const during = await tops();
      during.forEach((top, at) => expect(Math.abs(top - before[at])).toBeLessThan(1));
      // The label itself takes no room at all.
      const without = await item.evaluate((card) => {
        const labels = [...card.querySelectorAll('.area-waiting')];
        const height = () => card.getBoundingClientRect().height;
        const shown = height();
        labels.forEach((each) => (each.style.display = 'none'));
        const hidden = height();
        labels.forEach((each) => (each.style.display = ''));
        return { count: labels.length, change: shown - hidden };
      });
      expect(without).toEqual({ count: 2, change: 0 });

      await expect(badge(item)).toHaveText('Can’t confirm');
      await expect(label(page)).toHaveCount(0);
      (await tops()).forEach((top, at) =>
        expect(Math.abs(top - before[at])).toBeLessThan(1),
      );
    });
  }
}

test('axe finds nothing while the label shows', async ({ page }) => {
  const item = await areaAt(page, SHAPES[0].tight);
  await expect(item.locator('.area-reason')).toHaveText(TOO_MUCH);
  await slow(page, 15_000);
  await field(item, 'colour').fill('#010101');
  await expect(label(page)).toHaveCount(2);
  await expectNoViolations(page);
  await expect(label(page)).toHaveCount(2);
});

test('the label shows only while a check runs and room is held', async ({ page }) => {
  const item = await areaAt(page, ROOMY);
  const colour = field(item, 'colour');

  // Nothing is being checked, so no room is held.
  await colour.fill('#12');
  await expect(item.locator('.area-reason')).toHaveText(
    'Not checked: the colour is not valid.',
  );
  await expect(item.locator('.area-reason')).toBeVisible();
  await page.waitForTimeout(1300);
  await expect(label(page)).toHaveCount(0);

  // The room below the colour is gone, so a slow check has none there to label.
  await slow(page, 2000);
  await colour.fill('#010101');
  await expect(item.locator('.area-figures')).toHaveText('No result yet.');
  await expect(item.locator('.area-figures').getByText(LABEL)).toHaveCount(0);
  await expect(badge(item)).toHaveText('Pass');
  await expect(label(page)).toHaveCount(0);

  // The label goes when the check ends without a result.
  await setAreaFields(item, SHAPES[0].full);
  await field(item, 'x').fill('39');
  await expect(label(page).first()).toBeVisible();
  await expect(item.locator('.area-reason')).toHaveText(NO_BACKGROUND);
  await expect(item.locator('.area-reason')).toBeVisible();
  await expect(label(page)).toHaveCount(0);

  // No room is held for an area whose controls are not in use.
  await setAreaFields(item, ROOMY);
  await setAreaFields(item, { x: 20, y: 115 });
  await expect(badge(item)).toHaveText('Pass');
  await page.locator('#area-boxes .area-box').focus();
  await page.keyboard.press('ArrowRight');
  await expect(badge(item)).toHaveText('Not run');
  await expect(label(page)).toHaveCount(0);
  await expect(badge(item)).toHaveText('Pass');
  await expect(label(page)).toHaveCount(0);
});
