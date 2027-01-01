import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

import {
  addStyles,
  addArea,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const NOTE =
  'This text is very thin. Blurred strokes can make the failing share look higher than it is, so check it by eye.';
const FAIL_REASON =
  /^Fail: \d+\.\d\d% of the background next to the text is below 4\.5:1 \(at most 5% may be\)\.$/;
const BOX = { x: 2, y: 2, width: 66, height: 26, colour: '#d5d5d5' };

/**
 * The letters LIFT with strokes 4 thick and 20 high on grey 60 (luminance
 * 0.045), three levels darker on each row from grey 213. Text needs a luminance
 * of 4.5 x 0.095 - 0.05 = 0.378, which is grey 165, so only the last rows fail.
 */
async function thinGradient(page) {
  const url = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 140;
    canvas.height = 60;
    const context = canvas.getContext('2d');
    context.fillStyle = 'rgb(60, 60, 60)';
    context.fillRect(0, 0, 140, 60);
    const strokes = [
      [5, 5, 4, 20],
      [5, 21, 13, 4],
      [23, 5, 4, 20],
      [32, 5, 4, 20],
      [32, 5, 13, 4],
      [32, 13, 13, 4],
      [50, 5, 15, 4],
      [55, 5, 4, 20],
    ];
    for (const [left, top, width, height] of strokes) {
      for (let y = top; y < top + height; y += 1) {
        const v = 213 - 3 * (y - 5);
        context.fillStyle = `rgb(${v}, ${v}, ${v})`;
        context.fillRect(left, y, width, 1);
      }
    }
    return canvas.toDataURL('image/png');
  });
  return {
    name: 'thin-gradient.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  };
}

async function thinFail(page) {
  await page.goto('/');
  await page.setInputFiles('#file', await thinGradient(page));
  await expect(page.locator('#image-status')).toContainText('Loaded 140x60');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
  const item = await addArea(page);
  await setAreaFields(item, BOX);
  await expect(item.locator('.area-select .badge')).toContainText('Fail');
  await expect(item.locator('.area-fail-note')).toBeVisible();
  return item;
}

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('a small fail of thin text has a note under its reason', async ({ page }) => {
  const item = await thinFail(page);
  const reason = item.locator('.area-reason');
  const note = item.locator('.area-fail-note');
  await expect(reason).toHaveText(FAIL_REASON);
  await expect(note).toHaveText(NOTE);
  // The note is the next thing read after the reason.
  await expect(item.locator('.area-reason + .area-fail-note')).toHaveCount(1);

  const row = item.locator('.area-select');
  const reasonText = await reason.textContent();
  await expect(row).toHaveAccessibleDescription(`${reasonText} ${NOTE}`);
  await expect(row).toHaveAccessibleName(/^Area 1 typical \d+\.\d\d:1 Fail$/);

  // The verdict is still a plain fail, here and overall.
  await expect(page.locator('#status-badge')).toContainText('Fail');
  const [area] = (await readReport(page)).areas;
  expect(area.status).toBe('fail');
  expect(area.note).toBe('thin_text_fail');
  expect(area).not.toHaveProperty('reason');
  expect(area.failing_pct).toBeGreaterThan(5);
  expect(area.failing_pct).toBeLessThanOrEqual(15);

  // Shown while the row is closed.
  await row.click();
  await expect(row).toHaveAttribute('aria-expanded', 'false');
  await expect(note).toBeVisible();
});

test('the note is ordinary text and is not announced', async ({ page }) => {
  const item = await thinFail(page);
  const note = item.locator('.area-fail-note');
  expect(
    await note.evaluate(
      (element) =>
        element.closest('[aria-live], [role="status"], [role="alert"]') === null,
    ),
  ).toBe(true);

  // Take the note away and bring it back, and listen to every live region.
  const field = item.locator('[data-field="colour"]');
  await page.evaluate(() => {
    window.__said = [];
    for (const region of document.querySelectorAll(
      '[aria-live], [role="status"], [role="alert"]',
    )) {
      new MutationObserver(() => window.__said.push(region.textContent)).observe(
        region,
        { childList: true, characterData: true, subtree: true },
      );
    }
  });
  await field.fill('#ffffff');
  await expect(note).toBeHidden();
  await field.fill(BOX.colour);
  await expect(note).toBeVisible();
  await waitForChecks(page);
  await expect(field).toBeFocused();
  const said = await page.evaluate(() => window.__said);
  // The results region did speak, so the listening worked.
  expect(said.length).toBeGreaterThan(0);
  expect(said.join(' ')).not.toContain('very thin');
});

test('the note goes when the text becomes a clear fail or a pass', async ({ page }) => {
  const item = await thinFail(page);
  const row = item.locator('.area-select');
  const note = item.locator('.area-fail-note');

  // Only the lower half of the letters, from y 15 (grey 183). The rows from y 22
  // (grey 162) are below 4.5:1, a far larger part: a clear fail, with its reason alone.
  await setAreaFields(item, { height: 13, y: 15, colour: '#b7b7b7' });
  await expect(note).toBeHidden();
  await expect(row.locator('.badge')).toContainText('Fail');
  const reason = await item.locator('.area-reason').textContent();
  await expect(row).toHaveAccessibleDescription(reason);

  await setAreaFields(item, { y: BOX.y, height: BOX.height, colour: BOX.colour });
  await expect(note).toBeVisible();

  // At 3:1 text needs a luminance of 3 x 0.095 - 0.05 = 0.235, which is grey 133.
  // The darkest row is grey 156.
  await page.getByRole('checkbox', { name: 'Large text (3:1)' }).check();
  await expect(row.locator('.badge')).toContainText('Pass');
  await expect(note).toBeHidden();
  await expect(row).toHaveAccessibleDescription('');
});

test('outlined thin text has no note', async ({ page }) => {
  const item = await thinFail(page);
  await page
    .getByRole('checkbox', {
      name: 'This text has an outline, shadow or glow (Area 1)',
    })
    .check();
  await expect(item.locator('.area-select .badge')).toContainText('Can’t confirm');
  await expect(item.locator('.area-fail-note')).toBeHidden();
});

for (const colorScheme of ['light', 'dark']) {
  test(`the note has no accessibility violations in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width: 1280, height: 800 });
    await thinFail(page);
    await expectNoViolations(page, `thin fail note, ${colorScheme}`);
  });
}

test('at 320 px the note wraps without sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await thinFail(page);
  await expectNoViolations(page, 'thin fail note at 320 px');
  // The fonts on GitHub are wider than here.
  await addStyles(page, '* { font-family: "DejaVu Sans", sans-serif !important; }');
  const area = await item.boundingBox();
  const box = await item.locator('.area-fail-note').boundingBox();
  expect(box.x).toBeGreaterThanOrEqual(area.x - 0.5);
  expect(box.x + box.width).toBeLessThanOrEqual(area.x + area.width + 0.5);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});
