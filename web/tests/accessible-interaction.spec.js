import { test, expect } from '@playwright/test';
import {
  addArea,
  areaItem,
  fixturePath,
  loadFixture,
  openAreaSection,
  readReport,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

async function expectNoHorizontalOverflow(page) {
  const overflow = await page.evaluate(() => {
    const root = document.documentElement;
    return root.scrollWidth - root.clientWidth;
  });
  expect(overflow, 'the page must not scroll horizontally').toBeLessThanOrEqual(0);
}

/**
 * Fail if any visible word in a failing-regions header or cell is split across
 * lines. Each word is measured with a Range: a word broken mid-word returns
 * more than one client rect, and a word that does not fit its cell is wider
 * than the cell's content box.
 */
async function expectNoMidWordBreaks(page) {
  const problems = await page.evaluate(() => {
    const found = [];
    const cells = Array.from(document.querySelectorAll('.regions th, .regions td'));
    for (const cell of cells) {
      const style = getComputedStyle(cell);
      const contentWidth =
        cell.clientWidth -
        Number.parseFloat(style.paddingLeft) -
        Number.parseFloat(style.paddingRight);
      const walker = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
      let node = walker.nextNode();
      while (node) {
        const hidden = node.parentElement?.closest('.visually-hidden') !== null;
        if (!hidden) {
          const text = node.nodeValue ?? '';
          for (const match of text.matchAll(/\S+/g)) {
            const range = document.createRange();
            range.setStart(node, match.index);
            range.setEnd(node, match.index + match[0].length);
            const rects = Array.from(range.getClientRects()).filter(
              (rect) => rect.width > 0.5 && rect.height > 0.5,
            );
            if (rects.length > 1) {
              found.push(
                `word "${match[0]}" in "${cell.textContent.trim()}" spans ${rects.length} lines`,
              );
            }
            const oneLineWidth = Math.max(...rects.map((rect) => rect.width), 0);
            if (oneLineWidth > contentWidth + 0.5) {
              found.push(
                `word "${match[0]}" in "${cell.textContent.trim()}" is ${oneLineWidth.toFixed(1)}px but its cell has ${contentWidth.toFixed(1)}px`,
              );
            }
          }
        }
        node = walker.nextNode();
      }
    }
    return found;
  });
  expect(problems, problems.join('\n')).toEqual([]);
}

/** Press Tab until the active element matches `selector`, then assert it did. */
async function tabUntil(page, selector, limit = 50, key = 'Tab') {
  for (let press = 0; press < limit; press += 1) {
    if (await page.evaluate((target) => document.activeElement?.matches(target), selector)) {
      return;
    }
    await page.keyboard.press(key);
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
  // Before the page opens: a listener added just before the key press can be too
  // late, because the browser is told about it in the background.
  const chooser = page.waitForEvent('filechooser');
  await page.goto('/');

  // Open the file picker by keyboard, then supply the file programmatically
  // because the OS dialog cannot be driven from a test.
  await page.keyboard.press('Tab');
  await expect(page.locator('#choose-image')).toBeFocused();
  await page.keyboard.press('Enter');
  await (await chooser).setFiles(fixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  // The big button has gone, so the focus is on the control that replaces it.
  await expect(page.locator('#file')).toBeFocused();

  // Tab to Add area and activate it with Enter: no pointer involved.
  await tabUntil(page, '#add-area');
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list > li')).toHaveCount(1);

  // Walk the tab order to the width field, then edit with the keyboard. This
  // also proves there is no keyboard trap between the image controls and the
  // area controls.
  await tabUntil(page, 'details[data-group="position"] > summary');
  await page.keyboard.press('Enter');
  await tabUntil(page, '[data-field="width"]');
  await page.keyboard.press('Control+a');
  await page.keyboard.type('200');
  await page.keyboard.press('Tab');
  await expect(page.locator('[data-field="height"]')).toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('200');
  // The text colour comes before the position fields.
  await tabUntil(page, '[data-field="colour"]', 12, 'Shift+Tab');
  await page.keyboard.press('Control+a');
  await page.keyboard.type('#ffffff');

  // The debounced analysis runs without a Run button. Wait for the report to
  // carry the new colour, not just any earlier report.
  await expect
    .poll(async () => {
      const text = (await page.locator('#report-json').textContent()) ?? '';
      if (!text) {
        return null;
      }
      try {
        return JSON.parse(text).areas?.[0]?.colour ?? null;
      } catch {
        return null;
      }
    })
    .toBe('#ffffff');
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
  await setAreaFields(item, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await expect(item.locator('.badge')).toContainText('Pass');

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
  await setAreaFields(item, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await expect(item.locator('.badge')).toContainText('Pass');

  const focusStyles = await page.evaluate(() => {
    const nodes = Array.from(
      document.querySelectorAll(
        'a[href], button, input, select, textarea, summary, [tabindex="0"]',
      ),
    ).filter(
      (element) =>
        element.getClientRects().length > 0 &&
        element.checkVisibility?.() !== false &&
        // Disabled controls cannot take focus, so they cannot show a focus
        // indicator. This test is about interactive elements.
        !element.disabled &&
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

test('the failing-regions table keeps words whole at 320px and the default width', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1280, height: 900 });
  await loadFixture(page);

  const left = await addArea(page);
  await setAreaFields(left, {
    x: 0,
    y: 0,
    width: 200,
    height: 100,
    colour: '#ffffff',
  });
  // A third of this area passes, so its failing region keeps the table.
  const right = await addArea(page);
  await setAreaFields(right, {
    x: 100,
    y: 100,
    width: 300,
    height: 100,
    colour: '#ffffff',
  });

  // Focusing the scroll wrapper blurs the last field, which fires a change
  // event and re-renders the area result. The result is updated in place, so
  // the wrapper keeps focus.
  await expect(areaItem(page, 0).locator('.badge')).toContainText('Pass');
  await expect(areaItem(page, 1).locator('.badge')).toContainText('Fail');
  await openAreaSection(right, 'measurements');
  await expect(page.locator('.regions tbody tr').first()).toBeVisible();

  // The short first header keeps its full accessible name; the last is
  // "Severity" and gets enough width for the whole word.
  const headers = page.locator('.regions thead th');
  await expect(headers.first()).toHaveAccessibleName('Region');
  await expect(headers.last()).toHaveText('Severity');

  // The scroll wrapper is keyboard reachable, named, and shows a focus ring.
  const scroll = page.locator('.regions-scroll').first();
  await expect(scroll).toHaveAttribute('tabindex', '0');
  await expect(scroll).toHaveAccessibleName('Failing regions in Area 2');
  await scroll.focus();
  const ring = await scroll.evaluate((element) => {
    const style = getComputedStyle(element);
    return {
      outlineStyle: style.outlineStyle,
      outlineWidth: Number.parseFloat(style.outlineWidth),
      boxShadow: style.boxShadow,
    };
  });
  const hasOutline =
    ring.outlineStyle !== 'none' &&
    Number.isFinite(ring.outlineWidth) &&
    ring.outlineWidth > 0;
  expect(hasOutline || ring.boxShadow !== 'none').toBe(true);

  for (const width of [1280, 320]) {
    await page.setViewportSize({ width, height: 900 });
    await expectNoHorizontalOverflow(page);
    await expectNoMidWordBreaks(page);
  }
  await saveScreenshot(page, 'regions-no-midword-320');
});

test('a 320 CSS px viewport does not scroll horizontally', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 320, height: 800 });
  await loadFixture(page);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await expect(item.locator('.badge')).toContainText('Pass');

  const overflow = await page.evaluate(() => {
    const root = document.documentElement;
    return root.scrollWidth - root.clientWidth;
  });
  expect(overflow, 'the page must not scroll horizontally').toBeLessThanOrEqual(0);
  await saveScreenshot(page, 'reflow-320px');
});
