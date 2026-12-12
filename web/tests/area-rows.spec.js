import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { useStubDetector } from './detector-stub.js';
import {
  addArea,
  areaItem,
  loadFixture,
  loadImage,
  openArea,
  openAreaSection,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  textRowsFixturePath,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

// The fixture is #1e3a5f on the left and #b0b7c7 on the right. Against white
// the published medians are 11.50:1 and 2.01:1.
const LEFT = { x: 0, y: 0, width: 200, height: 200, colour: '#ffffff' };
const RIGHT = { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' };

function row(item) {
  return item.locator('.area-select');
}

async function addLeftAndRight(page) {
  await page.setViewportSize({ width: 1280, height: 800 });
  await loadFixture(page);
  const left = await addArea(page);
  await setAreaFields(left, LEFT);
  const right = await addArea(page);
  await setAreaFields(right, RIGHT);
  await expect(left.locator('.badge')).toContainText('PASS');
  await expect(right.locator('.badge')).toContainText('FAIL');
  return { left, right };
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('a closed row shows the area, its contrast and its status', async ({
  page,
}) => {
  const { left, right } = await addLeftAndRight(page);
  await expect(left.locator('.area-ratio')).toHaveText('11.50:1');
  await expect(right.locator('.area-ratio')).toHaveText('2.01:1');
  await expect(row(left)).toHaveAccessibleName(/^Area 1 11\.50:1 PASS$/);
  const box = await left.boundingBox();
  expect(box.height).toBeLessThanOrEqual(64);
});

test('one row is open at a time, and an open row can be closed', async ({
  page,
}) => {
  const { left, right } = await addLeftAndRight(page);
  await expect(row(right)).toHaveAttribute('aria-expanded', 'true');
  await expect(row(left)).toHaveAttribute('aria-expanded', 'false');
  await expect(left.locator('.area-body')).toBeHidden();

  await row(left).focus();
  await page.keyboard.press('Enter');
  await expect(row(left)).toHaveAttribute('aria-expanded', 'true');
  await expect(row(left)).toBeFocused();
  await expect(left.locator('.area-body')).toBeVisible();
  await expect(right.locator('.area-body')).toBeHidden();

  await page.keyboard.press('Enter');
  await expect(row(left)).toHaveAttribute('aria-expanded', 'false');
  await expect(left.locator('.area-body')).toBeHidden();
  await expect(row(left)).toBeFocused();
  // Closed, but still the selected area: its handles stay on the image.
  await expect(row(left)).toHaveAttribute('aria-current', 'true');
  await expect(row(right)).toHaveAttribute('aria-current', 'false');
});

test('clicking an area on the image opens its row', async ({ page }) => {
  const { left, right } = await addLeftAndRight(page);
  const canvas = page.locator('#interactive');
  const box = await canvas.boundingBox();
  await page.mouse.click(box.x + box.width * 0.25, box.y + box.height * 0.2);
  await expect(left.locator('.area-body')).toBeVisible();
  await expect(right.locator('.area-body')).toBeHidden();
  // A row the user closed opens again from the image.
  await row(left).click();
  await expect(left.locator('.area-body')).toBeHidden();
  await page.mouse.click(box.x + box.width * 0.25, box.y + box.height * 0.2);
  await expect(left.locator('.area-body')).toBeVisible();
});

test('a section stays open while its fields are edited, and in the next area', async ({
  page,
}) => {
  await loadFixture(page);
  await page.getByRole('button', { name: 'Add area' }).click();
  const position = areaItem(page).locator('details[data-group="position"]');
  // Open and edit in one task: the browser reports the opening only later.
  await position.evaluate((section) => {
    section.querySelector('summary').click();
    const input = section.querySelector('[data-field="width"]');
    input.value = '200';
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await expect(position).toHaveAttribute('open');
  await page.getByRole('button', { name: 'Add area' }).click();
  await expect(
    areaItem(page, 1).locator('details[data-group="position"]'),
  ).toHaveAttribute('open');
});

test('adding every found line opens only the one that needs a colour', async ({
  page,
}) => {
  // Row two is moved onto plain background, so no colour can be estimated.
  await useStubDetector(page, {
    status: 'ready',
    boxes: [
      { x: 36, y: 26, width: 130, height: 32 },
      { x: 250, y: 150, width: 100, height: 30 },
    ],
  });
  await loadImage(page, textRowsFixturePath, '400x200');
  await page
    .getByRole('button', { name: 'Find text with the text detection model' })
    .click();
  await page.getByRole('button', { name: 'Add all' }).click();
  await expect(row(areaItem(page, 0))).toHaveAttribute('aria-expanded', 'false');
  await expect(row(areaItem(page, 1))).toHaveAttribute('aria-expanded', 'true');
});

test('an error stays in view and does not move the field being edited', async ({
  page,
}) => {
  const { right } = await addLeftAndRight(page);
  const field = right.locator('[data-field="x"]');
  await field.focus();
  const before = await field.boundingBox();
  await field.fill('100');
  await expect(page.getByRole('alert')).toContainText(/overlap/i);
  await expect(page.getByRole('alert')).toBeInViewport();
  const after = await field.boundingBox();
  // The stale note in the result above may appear; the message must not add to it.
  expect(Math.abs(after.y - before.y)).toBeLessThan(1);
});

for (const mode of [
  { name: 'light', media: { colorScheme: 'light' } },
  { name: 'dark', media: { colorScheme: 'dark' } },
  { name: 'forced colours', media: { forcedColors: 'active' } },
]) {
  test(`an open row with every section open has no violations: ${mode.name}`, async ({
    page,
  }) => {
    await page.emulateMedia(mode.media);
    const { right } = await addLeftAndRight(page);
    await openArea(right);
    await openAreaSection(right, 'measurements');
    const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(results.violations).toEqual([]);
  });
}
