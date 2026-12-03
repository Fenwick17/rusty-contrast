import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import {
  addArea,
  areaItem,
  loadFixture,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

test('empty page has no accessibility violations', async ({ page }) => {
  await page.goto('/');
  await expectNoViolations(page, 'empty');
  await saveScreenshot(page, 'axe-empty');
});

test('two areas have no accessibility violations', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const left = await addArea(page);
  await setAreaFields(left, { x: 0, y: 0, width: 200, height: 200 });
  const right = await addArea(page);
  await setAreaFields(right, { x: 200, y: 0, width: 200, height: 200 });

  await expect
    .poll(async () => (await page.locator('#area-list li').count()))
    .toBe(2);
  await expect(areaItem(page, 0).locator('.badge')).toContainText('PASS');
  await expect(areaItem(page, 1).locator('.badge')).toContainText('FAIL');

  await expectNoViolations(page, 'two areas');
  await saveScreenshot(page, 'axe-two-areas');
});

test('an error state has no accessibility violations', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const first = await addArea(page);
  await setAreaFields(first, { x: 0, y: 0, width: 200, height: 200 });
  await expect(first.locator('.badge')).toContainText('PASS');

  await addArea(page);
  await expect(page.getByRole('alert')).toContainText(/overlap/i);
  await expect(page.locator('#stale-note')).toBeVisible();

  await expectNoViolations(page, 'error');
  await saveScreenshot(page, 'axe-error');
});