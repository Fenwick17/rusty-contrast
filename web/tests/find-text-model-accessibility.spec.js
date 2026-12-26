import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { useStubDetector } from './detector-stub.js';
import {
  findButton,
  findStatus,
  findText,
  loadImage,
  photoFixturePath,
  saveScreenshot,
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

test('the download question has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'not-downloaded', mode: 'boxes' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await findButton(page).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.locator('#detector-confirm-text')).toContainText(
    'Finding text needs this model.',
  );
  await expectNoViolations(page, 'download question');
});

test('the download question says finding text needs the model from both routes', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'not-downloaded', mode: 'boxes' });
  await loadImage(page, photoFixturePath, '400x200');

  const footerButton = page
    .getByRole('contentinfo')
    .getByRole('button', { name: 'Download text detection model' });
  for (const opener of [findButton(page), footerButton]) {
    await opener.click();
    const dialog = page.getByRole('dialog', {
      name: 'Download the text detection model?',
    });
    await expect(dialog).toBeVisible();
    await expect(page.locator('#detector-confirm-text')).toHaveText(
      /^Finding text needs this model\. This is a one-time download from this site\. /,
    );
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog).toBeHidden();
  }
});

test('the running model state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'slow' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await findButton(page).click();
  await expect(page.locator('#find-text-model-status')).toContainText(
    'Preparing image',
  );
  await expectNoViolations(page, 'find text model running');
  await page.getByRole('button', { name: 'Cancel detection' }).click();
});

test('found lines have no accessibility violations', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'boxes' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');
  await findText(page);

  await expect(page.locator('#missing-text')).toBeVisible();
  await expectNoViolations(page, 'find text model suggestions');

  // The box under the image, on a narrow screen and in a wider font.
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.addStyleTag({
    content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
  });
  await page.setViewportSize({ width: 320, height: 800 });
  await expectNoViolations(page, 'find text model suggestions, dark at 320 px');
  const overflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth -
      document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);

  // With every found box deleted, the box still asks for missed text.
  for (const left of [1, 0]) {
    await page.locator('#area-boxes [tabindex="0"]').focus();
    await page.keyboard.press('Delete');
    await expect(page.locator('#area-list > li')).toHaveCount(left);
  }
  await expect(page.locator('#missing-text')).toBeVisible();
  await expectNoViolations(page, 'every found box deleted');
});

test('the no-text model state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'no-text' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');
  await findText(page);

  await expect(findStatus(page)).toContainText(
    'No text found',
  );
  await expect(page.locator('#missing-text')).toBeVisible();
  await expectNoViolations(page, 'find text model no text');
});

test('the missing-files state has no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', mode: 'missing' });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await findButton(page).click();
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

  await findButton(page).click();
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
    record(document.getElementById('find-text-model-status'));
  });

  await findButton(page).click();
  const finalMessage =
    'Found 2 lines of text. 2 need a text colour.';
  await expect(findStatus(page)).toHaveText(finalMessage);

  const announcements = await page.evaluate(() => window.__announcements);
  expect(
    announcements.filter((text) => text === finalMessage),
  ).toHaveLength(1);
});

test('focus is not lost to the page body after cancel', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'slow' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoFixturePath, '400x200');

  await findButton(page).click();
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
