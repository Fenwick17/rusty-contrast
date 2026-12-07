import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { useStubDetector } from './detector-stub.js';
import {
  findAllText,
  loadImage,
  photoFixturePath,
  saveScreenshot,
  suggestionItems,
  textRowsFixturePath,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('the inline model prompt has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'not-downloaded', mode: 'boxes' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await page.getByRole('button', { name: 'Find text automatically' }).click();
  await expect(page.locator('#find-text-model')).toBeVisible();
  await expect(page.locator('#find-text-model-download')).toBeVisible();
  await expectNoViolations(page, 'find text model prompt');
});

test('the explicit model prompt has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'not-downloaded', mode: 'boxes' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');

  await page
    .getByRole('button', {
      name: 'Find text with the text detection model',
    })
    .click();
  await expect(page.locator('#find-text-model')).toBeVisible();
  await expect(page.locator('#find-text-model-download')).toBeVisible();
  await expectNoViolations(page, 'explicit find text model prompt');
});

test('the running model state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'slow' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await page.getByRole('button', { name: 'Find text automatically' }).click();
  await expect(page.locator('#find-text-model-status')).toContainText(
    'Preparing image',
  );
  await expectNoViolations(page, 'find text model running');
  await page.getByRole('button', { name: 'Cancel detection' }).click();
});

test('model suggestions have no accessibility violations', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'boxes' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');
  await findAllText(page);

  await expect(page.locator('#suggestions-model-note')).toBeVisible();
  await expectNoViolations(page, 'find text model suggestions');
});

test('the no-text model state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'no-text' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');
  await findAllText(page);

  await expect(page.locator('#suggestions-status')).toContainText(
    'No text found',
  );
  await expectNoViolations(page, 'find text model no text');
});

test('the missing-files state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'missing' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await page.getByRole('button', { name: 'Find text automatically' }).click();
  await expect(page.locator('#find-text-model-status')).toContainText(
    'missing from browser storage',
  );
  await expectNoViolations(page, 'find text model missing');
});

test('the unsupported state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, {
    support: 'unsupported',
    status: 'not-downloaded',
  });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await page.getByRole('button', { name: 'Find text automatically' }).click();
  await expect(page.locator('#find-text-model-status')).toContainText(
    'not available',
  );
  await expectNoViolations(page, 'find text model unsupported');
});

test('the final model message is announced once', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'boxes' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await page.evaluate(() => {
    window.__announcements = [];
    const record = (element) => {
      const observer = new MutationObserver(() => {
        window.__announcements.push(element.textContent);
      });
      observer.observe(element, {
        childList: true,
        characterData: true,
        subtree: true,
      });
    };
    record(document.getElementById('suggestions-status'));
    record(document.getElementById('find-text-model-status'));
  });

  await page.getByRole('button', { name: 'Find text automatically' }).click();
  const finalMessage =
    'Found 2 possible text lines. They are listed under Suggestions.';
  await expect(page.locator('#suggestions-status')).toHaveText(finalMessage);

  const announcements = await page.evaluate(() => window.__announcements);
  expect(
    announcements.filter((text) => text === finalMessage),
  ).toHaveLength(1);
});

test('focus is not lost to the page body after Add or Dismiss', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'boxes' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');
  await findAllText(page);

  await suggestionItems(page)
    .nth(0)
    .getByRole('button', { name: 'Add Suggestion 1 as an area' })
    .click();
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);

  await suggestionItems(page)
    .nth(0)
    .getByRole('button', { name: 'Dismiss Suggestion 1' })
    .click();
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);
});

test('focus is not lost to the page body after cancel', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'slow' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await page.getByRole('button', { name: 'Find text automatically' }).click();
  await expect(page.locator('#find-text-model-status')).toContainText(
    'Preparing image',
  );
  await page.getByRole('button', { name: 'Cancel detection' }).click();
  await expect(page.locator('#find-text-model-status')).toHaveText(
    'Detection cancelled. Nothing changed.',
  );
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);
});
