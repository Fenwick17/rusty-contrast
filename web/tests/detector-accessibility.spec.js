import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { openMore } from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

async function openDownloadDialog(page) {
  await expect(page.locator('#detector-status')).toContainText('not downloaded');
  await openMore(page, 'more-model');
  await page
    .getByRole('button', { name: 'Download text detection model' })
    .click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.locator('#detector-confirm-heading')).toBeFocused();
}

test('the idle detector panel has no accessibility violations', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');
  await expect(page.locator('#detector-status')).toContainText(
    'not downloaded',
  );
  await expectNoViolations(page, 'detector idle');
});

test('the download dialog has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');
  await openDownloadDialog(page);
  await expectNoViolations(page, 'detector dialog');
});

test('the downloading state has no accessibility violations', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.route('**/vendor/ort-wasm-simd-threaded.wasm', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 3000));
    try {
      await route.continue();
    } catch {
      // The page aborted the request when the download was cancelled.
    }
  });

  await page.goto('/');
  await openDownloadDialog(page);
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  await expect(page.locator('#detector-progress')).toBeVisible();
  await expect(page.locator('#detector-status')).toContainText('Downloading');
  await expectNoViolations(page, 'detector downloading');
  await page.getByRole('button', { name: 'Cancel download' }).click();
});

test('the ready state has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');
  await openDownloadDialog(page);
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  await expect(page.locator('#detector-status')).toContainText('ready', {
    timeout: 60_000,
  });
  await expectNoViolations(page, 'detector ready');
});

test('the error state has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.route('**/models/PP-OCRv6_tiny_det.onnx', async (route) => {
    const response = await route.fetch();
    const body = Buffer.from(await response.body());
    body[0] ^= 0xff;
    await route.fulfill({ response, body });
  });

  await page.goto('/');
  await openDownloadDialog(page);
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  await expect(page.locator('#detector-status')).toContainText(
    'did not match the expected checksum',
    { timeout: 60_000 },
  );
  await expectNoViolations(page, 'detector error');
});
