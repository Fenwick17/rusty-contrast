import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

import { useStubEstimate } from './estimate-stub.js';
import {
  addArea,
  openAreaSection,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

// The wording of a result (docs/RESULTS-WORDING.md). No number changes.

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const NONE = { colour: null, confidence: 'none', score: 0, runner_up: 0, candidates: [] };
const PIXEL_NOTE =
  'One pixel can be far worse than the rest. The verdict uses the failing share.';
const EVERYWHERE = 'Fails nearly everywhere around the text.';

/** The area: 200 x 100 px round ten white bars. */
const AREA = { x: 100, y: 50, width: 200, height: 100, colour: '#ffffff' };

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations, `${state}: ${JSON.stringify(results.violations)}`).toEqual([]);
}

/**
 * White bars, 4 px wide and 60 px high, on a 400 x 200 picture. The background is
 * #bbbbbb (1.92:1 with white, so it fails) from the left up to `failUntil` and
 * black (21:1) after it. With `striped` every other 4 rows are black too.
 */
async function checkArea(page, failUntil, area = AREA, { striped = false } = {}) {
  await page.goto('/');
  const url = await page.evaluate(({ limit, stripes }) => {
    const canvas = document.createElement('canvas');
    canvas.width = 400;
    canvas.height = 200;
    const context = canvas.getContext('2d');
    context.fillStyle = '#000000';
    context.fillRect(0, 0, 400, 200);
    context.fillStyle = '#bbbbbb';
    context.fillRect(0, 0, limit, 200);
    context.fillStyle = '#000000';
    for (let y = 0; stripes && y < 200; y += 8) {
      context.fillRect(0, y, 400, 4);
    }
    context.fillStyle = '#ffffff';
    for (let x = 120; x < 280; x += 16) {
      context.fillRect(x, 70, 4, 60);
    }
    return canvas.toDataURL('image/png');
  }, { limit: failUntil, stripes: striped });
  await page.setInputFiles('#file', {
    name: 'bars.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  const item = await addArea(page);
  await setAreaFields(item, area);
  await expect(item.locator('.badge')).toContainText('Fail');
  await openAreaSection(item, 'measurements');
  return item;
}

test.beforeEach(async ({ page }) => {
  await useStubEstimate(page, NONE);
});

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('the figures name one pixel, say it does not decide, and keep the report', async ({
  page,
}) => {
  const item = await checkArea(page, 200);
  // Short on screen, in full for a screen reader and in the details.
  const labels = item.locator('.area-stats dt');
  await expect(labels.locator('[aria-hidden="true"]')).toHaveText(['Typical', 'Worst pixel']);
  await expect(labels.locator('.visually-hidden')).toHaveText([
    'Typical contrast (middle value)',
    'Worst single pixel',
  ]);
  await expect(labels.nth(2)).toHaveText('Failing');
  await expect(item.locator('.area-stats')).toMatchAriaSnapshot(`
    - term: Typical contrast (middle value)
    - definition: /\\d+\\.\\d\\d:1/
    - term: Worst single pixel
    - definition: /\\d+\\.\\d\\d:1/
    - term: Failing
    - definition: /\\d+\\.\\d\\d%/
  `);
  const details = item.locator('.area-measurements');
  await expect(details.locator('dt')).toHaveText([
    'Typical contrast (middle value)',
    'Worst single pixel',
    'Text share',
    'Reliability',
  ]);
  const values = await item.locator('.area-stats dd').allTextContents();
  expect((await details.locator('dd').allTextContents()).slice(0, 2)).toEqual(values.slice(0, 2));
  await expect(details.locator('.area-pixel-note')).toHaveText(PIXEL_NOTE);
  await expect(item.locator('.area-pixel-note')).toHaveCount(1);
  await expect(item).not.toContainText('Worst point');
  expect((await readReport(page)).areas[0]).toHaveProperty('worst_ratio');
  await expectNoViolations(page, 'three figures and their note');
});

test('a region over half of the area keeps its table', async ({ page }) => {
  // The failing part is x 100 to 200 of 100 to 300.
  const item = await checkArea(page, 200);
  await expect(item.locator('.regions tbody tr').first()).toBeVisible();
  await expect(item.locator('.regions-scroll')).toHaveAccessibleName(
    'Failing regions in Area 1',
  );
  await expect(item).not.toContainText(EVERYWHERE);
});

test('a region over all of the area keeps its table when half of it passes', async ({
  page,
}) => {
  const item = await checkArea(page, 400, AREA, { striped: true });
  // The report has one region of nearly the whole 200 x 100 area.
  const [{ regions, failing_pct: share }] = (await readReport(page)).areas;
  expect(regions[0].width * regions[0].height).toBeGreaterThanOrEqual(16_000);
  expect(share).toBeGreaterThan(30);
  expect(share).toBeLessThan(70);
  await expect(item.locator('.regions tbody tr')).toHaveCount(regions.length);
  await expect(item).not.toContainText(EVERYWHERE);
  await expectNoViolations(page, 'table for a region over all of the area');
});

for (const [name, area] of [
  ['an upright area', AREA],
  ['a turned area', { ...AREA, angle: 30 }],
]) {
  test(`one region over all of ${name} reads as a sentence`, async ({ page }) => {
    const { angle, ...box } = area;
    const item = await checkArea(page, 400, box);
    if (angle) {
      await item.getByLabel('Angle (degrees)').fill(String(angle));
      await expect
        .poll(async () => (await readReport(page)).areas[0].area.angle)
        .toBe(angle);
      await expect(item.locator('.badge')).toContainText('Fail');
    }
    const details = item.locator('.area-measurements');
    await expect(details.locator('.regions-everywhere')).toHaveText(EVERYWHERE);
    await expect(details.locator('.regions-everywhere')).toBeVisible();
    // Nothing of the table is left for a screen reader either.
    await expect(details.getByRole('table')).toHaveCount(0);
    await expect(details.getByRole('region')).toHaveCount(0);
    await expect(details.locator('.regions-omitted')).toHaveCount(0);
    expect((await readReport(page)).areas[0].regions.length).toBeGreaterThan(0);
    await expectNoViolations(page, `sentence for ${name}`);
  });
}

test('focus on the table moves to its section when the sentence takes its place', async ({
  page,
}) => {
  const item = await checkArea(page, 200);
  await item.locator('.regions-scroll').focus();
  await expect(item.locator('.regions-scroll')).toBeFocused();
  // The area becomes its failing half while the focus stays on the table.
  await page.evaluate(() => {
    const input = document.querySelector('#area-list [data-field="width"]');
    input.value = '100';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await expect(item.locator('.regions-everywhere')).toHaveText(EVERYWHERE);
  await expect(item.locator('.area-measurements > summary')).toBeFocused();
});

test('at 320 px the sentence and the note wrap without sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await checkArea(page, 400);
  // The fonts on GitHub are wider than here.
  await page.addStyleTag({
    content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
  });
  await expect(item.locator('.area-pixel-note')).toBeVisible();
  await expect(item.locator('.regions-everywhere')).toBeVisible();
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
  await expectNoViolations(page, 'result wording at 320 px');
});
