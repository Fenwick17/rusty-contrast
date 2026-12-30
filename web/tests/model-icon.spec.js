// The icon of the model card. The text beside it says the state; the icon only
// repeats it, and is never a circle, which looks like a radio button.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { useStubDetector } from './detector-stub.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const MODEL = '**/models/PP-OCRv6_tiny_det.onnx';

const status = (page) => page.locator('#detector-status');

/** The one icon that shows is `name`, is hidden from assistive technology and is no circle. */
async function expectIcon(page, name) {
  const icon = page.locator('.page-footer svg:visible');
  await expect(icon).toHaveCount(1);
  await expect(icon).toHaveAttribute('data-icon', name);
  await expect(icon).toHaveAttribute('aria-hidden', 'true');
  const shape = await icon.evaluate((svg) => ({
    // Only paths, so no <circle>, <ellipse> or rounded <rect>.
    elements: [...new Set([...svg.children].map((child) => child.tagName))],
    // Only straight lines: no arcs or curves to draw a ring with.
    curves: [...svg.querySelectorAll('path')].some((path) =>
      /[acqst]/i.test(path.getAttribute('d')),
    ),
    radius: getComputedStyle(svg).borderRadius,
    stroke: getComputedStyle(svg).stroke === getComputedStyle(svg).color,
    drawnByCss: ['::before', '::after'].map(
      (part) => getComputedStyle(svg.parentElement, part).content,
    ),
  }));
  expect(shape).toEqual({
    elements: ['path'],
    curves: false,
    radius: '0px',
    stroke: true,
    drawnByCss: ['none', 'none'],
  });
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
}

for (const colorScheme of ['light', 'dark']) {
  test(`the model card has an icon for each state, never a circle: ${colorScheme}`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme });
    await useStubDetector(page, { status: 'ready' });
    await page.goto('/');
    await expect(status(page)).toContainText('ready');
    await expectIcon(page, 'ready');

    await page.locator('#detector-remove').click();
    await expect(status(page)).toContainText('The downloaded model was removed.');
    await expectIcon(page, 'download');
  });

  test(`the model card icon before, during and after a failed download: ${colorScheme}`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme });
    let fail;
    const held = new Promise((resolve) => {
      fail = resolve;
    });
    await page.route(MODEL, async (route) => {
      await held;
      await route.abort();
    });
    await page.goto('/');
    await expect(status(page)).toContainText('not downloaded');
    await expectIcon(page, 'download');

    await page.locator('#detector-download').click();
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.locator('#detector-progress')).toBeVisible();
    await expectIcon(page, 'download');

    fail();
    await expect(status(page)).toContainText('Could not download');
    await expectIcon(page, 'warning');
  });

  test(`the model card icon when the model cannot run here: ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await useStubDetector(page, { support: 'unsupported' });
    await page.goto('/');
    await expect(status(page)).toContainText('not available');
    await expectIcon(page, 'warning');
  });
}
