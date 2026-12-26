import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import {
  addArea,
  areaItem,
  blindSpotFixturePath,
  findStatus,
  findTextClassical,
  gradientFixturePath,
  loadFixture,
  loadImage,
  mixedFixturePath,
  openMore,
  openMoreMenu,
  saveScreenshot,
  setAreaFields,
  textRowsFixturePath,
  waitForPalette,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

async function expectNoHorizontalOverflow(page) {
  const overflow = await page.evaluate(() => {
    const root = document.documentElement;
    return root.scrollWidth - root.clientWidth;
  });
  if (overflow > 0) {
    const offenders = await page.evaluate(() => {
      const limit = document.documentElement.clientWidth;
      return Array.from(document.querySelectorAll('*'))
        .filter((element) => element.getBoundingClientRect().right > limit + 0.5)
        .map((element) => {
          const rect = element.getBoundingClientRect();
          return `${element.tagName.toLowerCase()} ${element.id || element.className} right=${rect.right.toFixed(1)} width=${rect.width.toFixed(1)}`;
        });
    });
    console.log(`overflow offenders:\n${offenders.join('\n')}`);
  }
  expect(overflow, 'the page must not scroll horizontally').toBeLessThanOrEqual(0);
}

/** Load the fixture and create a passing left area plus a failing right area. */
async function loadTwoAreaState(page, colorScheme = 'light') {
  await page.emulateMedia({ colorScheme });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const left = await addArea(page);
  await setAreaFields(left, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  const right = await addArea(page);
  await setAreaFields(right, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });

  await expect
    .poll(async () => (await page.locator('#area-list > li').count()))
    .toBe(2);
  await expect(areaItem(page, 0).locator('.badge')).toContainText('Pass');
  await expect(areaItem(page, 1).locator('.badge')).toContainText('Fail');
}

test('empty page has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/');
  await expectNoViolations(page, 'empty');
  await saveScreenshot(page, 'axe-empty');
});

test('two areas have no accessibility violations', async ({ page }) => {
  await loadTwoAreaState(page);
  await expectNoViolations(page, 'two areas');
  await saveScreenshot(page, 'axe-two-areas');
});

test('a focused area box has no accessibility violations', async ({ page }) => {
  await loadTwoAreaState(page);
  const box = page.locator('#area-boxes .area-box').first();
  await box.focus();
  await expect(box).toBeFocused();
  await expectNoViolations(page, 'area box focused');
  await saveScreenshot(page, 'axe-area-box-focused');
});

test('disabled swatches have no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await waitForPalette(page);
  await expect(page.locator('#palette-hint')).toBeVisible();
  await expectNoViolations(page, 'swatches disabled');
  await saveScreenshot(page, 'axe-swatches-disabled');
});

test('enabled swatches have no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await waitForPalette(page);
  await addArea(page);
  await expect(page.locator('#palette-swatches .swatch').first()).toBeEnabled();
  await expectNoViolations(page, 'swatches enabled');
  await saveScreenshot(page, 'axe-swatches-enabled');
});

test('the photographic note has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');
  await page.setInputFiles('#file', gradientFixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await openMore(page, 'more-colours');
  await expect(page.locator('#palette-photo-note')).toBeVisible();
  await expectNoViolations(page, 'photographic note');
  await saveScreenshot(page, 'axe-photographic-note');
});

test('suggestions with High and Low confidence have no accessibility violations', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, mixedFixturePath, '400x200');
  await findTextClassical(page);
  await expect(page.locator('#area-list > li')).toHaveCount(2);
  await expect(page.locator('.colour-suggestion')).toHaveCount(1);
  await expectNoViolations(page, 'suggestions high and low');
  await saveScreenshot(page, 'axe-suggestions-high-low');
});

test('no suggestions has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, blindSpotFixturePath, '400x200');
  await findTextClassical(page);
  await expect(findStatus(page)).toContainText(
    'No text found',
  );
  await expectNoViolations(page, 'no suggestions');
  await saveScreenshot(page, 'axe-suggestions-none');
});

test('the suggestion photographic warning has no accessibility violations', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, gradientFixturePath, '400x200');
  await findTextClassical(page);
  await expect(findStatus(page)).toContainText(
    'looks photographic',
  );
  await expectNoViolations(page, 'suggestion photographic warning');
  await saveScreenshot(page, 'axe-suggestions-photographic');
});

test('the areas file controls have no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await addArea(page);
  await openMoreMenu(page);
  await expect(page.getByRole('button', { name: 'Save areas' })).toBeEnabled();
  await expect(page.locator('#load-areas')).toBeEnabled();
  await expectNoViolations(page, 'areas file controls');
  await saveScreenshot(page, 'axe-areas-file-controls');
});

test('the load confirmation dialog has no accessibility violations', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await addArea(page);
  await page.setInputFiles('#load-areas', {
    name: 'valid.areas.json',
    mimeType: 'application/json',
    buffer: Buffer.from(
      JSON.stringify({
        schema_version: 1,
        image: { name: 'text_rows_400x200.png', width: 400, height: 200 },
        areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' }],
        settings: { threshold: 4.5 },
      }),
    ),
  });
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.locator('#load-confirm-heading')).toBeFocused();
  await expectNoViolations(page, 'load confirmation dialog');
  await saveScreenshot(page, 'axe-load-confirm');
});

test('an error state has no accessibility violations', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const first = await addArea(page);
  await setAreaFields(first, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await expect(first.locator('.badge')).toContainText('Pass');

  // Add area avoids the first area, so enlarge the second to the full image.
  // It needs a colour to join the analysis request,
  // where the overlap is detected.
  const second = await addArea(page);
  await setAreaFields(second, {
    x: 0,
    y: 0,
    width: 400,
    height: 200,
    colour: '#ffffff',
  });
  await expect(page.getByRole('alert')).toContainText(/overlap/i);
  await expect(first.locator('.badge')).toHaveText('Not run');
  await expect(page.locator('#status-badge')).toHaveText('Not run');

  await expectNoViolations(page, 'error');
  await saveScreenshot(page, 'axe-error');
});

test('the dark theme has no accessibility violations', async ({ page }) => {
  await loadTwoAreaState(page, 'dark');
  await expectNoViolations(page, 'dark theme');
  await saveScreenshot(page, 'axe-dark');
});

test('forced-colors mode has no accessibility violations', async ({ page }) => {
  await loadTwoAreaState(page);
  await page.emulateMedia({ forcedColors: 'active' });
  await expectNoViolations(page, 'forced colors');
  await saveScreenshot(page, 'axe-forced-colors');
});

test('a 320 CSS px viewport has no violations and no horizontal overflow', async ({
  page,
}) => {
  await loadTwoAreaState(page);
  await page.setViewportSize({ width: 320, height: 800 });
  await expectNoVerticalOrHorizontalReflow(page);
  await expectNoViolations(page, '320px viewport');
  await saveScreenshot(page, 'axe-320px');
});

test('200% zoom has no violations and no horizontal overflow', async ({ page }) => {
  await loadTwoAreaState(page);
  await page.evaluate(() => {
    document.documentElement.style.zoom = '2';
  });
  await expectNoVerticalOrHorizontalReflow(page);
  await expectNoViolations(page, '200% zoom');
  await saveScreenshot(page, 'axe-zoom-200');
});

async function expectNoVerticalOrHorizontalReflow(page) {
  await expectNoHorizontalOverflow(page);
  const contentVisible = await page.evaluate(() => {
    const body = document.body;
    return body.scrollWidth > 0 && body.scrollHeight > 0;
  });
  expect(contentVisible, 'content must still be rendered').toBe(true);
}
