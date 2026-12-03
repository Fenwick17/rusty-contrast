import { test, expect } from '@playwright/test';
import {
  addArea,
  fixturePath,
  loadFixture,
  readReport,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

/** Press Tab until the active element matches `selector`, then assert it did. */
async function tabUntil(page, selector, limit = 50) {
  for (let press = 0; press < limit; press += 1) {
    if (await page.evaluate((target) => document.activeElement?.matches(target), selector)) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  const active = await page.evaluate(() => {
    const element = document.activeElement;
    return element
      ? `${element.tagName.toLowerCase()} ${element.id || element.getAttribute('data-field') || ''}`.trim()
      : 'none';
  });
  throw new Error(`Tab order did not reach ${selector}; stopped on ${active}`);
}

test('the whole flow works with the keyboard only', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');

  // The file picker is a native control. Focus it by keyboard, then supply the
  // file programmatically because the OS dialog cannot be driven from a test.
  await page.keyboard.press('Tab');
  await expect(page.locator('#file')).toBeFocused();
  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');

  // Tab to Add area and activate it with Enter: no pointer involved.
  await tabUntil(page, '#add-area');
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list li')).toHaveCount(1);

  // Walk the tab order to the width field, then edit with the keyboard. This
  // also proves there is no keyboard trap between the image controls and the
  // area controls.
  await tabUntil(page, '[data-field="width"]');
  await page.keyboard.press('Control+a');
  await page.keyboard.type('200');
  await page.keyboard.press('Tab');
  await expect(page.locator('[data-field="height"]')).toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('200');
  await page.keyboard.press('Tab');
  await expect(page.locator('[data-field="colour"]')).toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('#ffffff');

  // The debounced analysis runs without a Run button.
  await expect
    .poll(async () => (await page.locator('#report-json').textContent()) ?? '')
    .toContain('"schema_version"');
  const report = await readReport(page);
  expect(report.areas).toHaveLength(1);
  expect(report.areas[0].status).toBe('pass');
  await expect(page.locator('#status-summary')).toContainText('1 area: 1 pass');

  await saveScreenshot(page, 'keyboard-flow');
});

test('handles and controls are at least 24x24 CSS px', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const item = await addArea(page);
  await setAreaFields(item, { x: 0, y: 0, width: 200, height: 200 });
  await expect(item.locator('.badge')).toContainText('PASS');

  const targets = await page.evaluate(() =>
    Array.from(
      document.querySelectorAll('button, input, select, summary, .resize-handle'),
    )
      .filter((element) => element.getClientRects().length > 0)
      .map((element) => {
        const rect = element.getBoundingClientRect();
        return {
          label:
            element.getAttribute('aria-label') ||
            element.textContent?.trim() ||
            element.getAttribute('data-field') ||
            element.tagName.toLowerCase(),
          width: rect.width,
          height: rect.height,
        };
      }),
  );

  expect(targets.length).toBeGreaterThan(0);
  expect(targets.some((target) => target.label.startsWith('Resize Area'))).toBe(true);
  for (const target of targets) {
    expect(target.width, `${target.label} width`).toBeGreaterThanOrEqual(23.5);
    expect(target.height, `${target.label} height`).toBeGreaterThanOrEqual(23.5);
  }
});

test('every interactive element shows a focus indicator', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const item = await addArea(page);
  await setAreaFields(item, { x: 0, y: 0, width: 200, height: 200 });
  await expect(item.locator('.badge')).toContainText('PASS');

  const focusStyles = await page.evaluate(() => {
    const nodes = Array.from(
      document.querySelectorAll(
        'a[href], button, input, select, textarea, summary, [tabindex="0"]',
      ),
    ).filter(
      (element) =>
        element.getClientRects().length > 0 &&
        element.checkVisibility?.() !== false &&
        // Children of a closed <details> are not rendered and cannot take focus.
        element.closest('details:not([open])') === null,
    );

    return nodes.map((element) => {
      element.focus();
      const style = getComputedStyle(element);
      return {
        label:
          element.getAttribute('aria-label') ||
          element.id ||
          element.tagName.toLowerCase(),
        outlineStyle: style.outlineStyle,
        outlineWidth: Number.parseFloat(style.outlineWidth),
        boxShadow: style.boxShadow,
      };
    });
  });

  expect(focusStyles.length).toBeGreaterThan(0);
  for (const style of focusStyles) {
    const hasOutline =
      style.outlineStyle !== 'none' && Number.isFinite(style.outlineWidth) && style.outlineWidth > 0;
    const hasShadow = style.boxShadow !== 'none';
    expect(
      hasOutline || hasShadow,
      `${style.label} has no visible focus indicator`,
    ).toBe(true);
  }
});

test('a 320 CSS px viewport does not scroll horizontally', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 320, height: 800 });
  await loadFixture(page);

  const item = await addArea(page);
  await setAreaFields(item, { x: 0, y: 0, width: 200, height: 200 });
  await expect(item.locator('.badge')).toContainText('PASS');

  const overflow = await page.evaluate(() => {
    const root = document.documentElement;
    return root.scrollWidth - root.clientWidth;
  });
  expect(overflow, 'the page must not scroll horizontally').toBeLessThanOrEqual(0);
  await saveScreenshot(page, 'reflow-320px');
});
