import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import fs from 'node:fs';

import { setStubEstimate, useStubEstimate } from './estimate-stub.js';
import {
  addArea,
  openAreaSection,
  gradientLinesPath,
  loadImage,
  openMoreMenu,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

// docs/GRADIENT-TYPED-DESIGN.md, "G2: showing a gradient that was found".

// Three lines on #12343f (see gradient-text.spec.js): one that passes, one that
// fades into the background and one that changes too quickly to be confirmed.
const READABLE = { x: 90, y: 10, width: 180, height: 80 };
const FADING = { x: 90, y: 110, width: 180, height: 80 };
const STEEP = { x: 90, y: 210, width: 180, height: 80 };

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const HEX = /#[0-9a-f]{6}/g;
const COLOURS_DOWN =
  /^Gradient: about (#[0-9a-f]{6}) at the top to (#[0-9a-f]{6}) at the bottom$/;
const ONE_COLOUR =
  'You chose one colour, but the picture shows a gradient, so each part is compared with its own colour.';

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

/** Record every live-region text, and every moment a colour field shows a hex. */
async function listen(page) {
  await page.evaluate(() => {
    window.__said = [];
    window.__single = [];
    for (const region of document.querySelectorAll(
      '[aria-live], [role="status"], [role="alert"]',
    )) {
      new MutationObserver(() => window.__said.push(region.textContent)).observe(
        region,
        { childList: true, characterData: true, subtree: true },
      );
    }
    const look = () => {
      for (const field of document.querySelectorAll('[data-field="colour"]')) {
        if (field.checkVisibility() && field.value !== '') {
          window.__single.push(field.value);
        }
      }
      requestAnimationFrame(look);
    };
    look();
  });
}

const group = (item) => item.getByRole('group', { name: /text colours, estimated/ });
const field = (item) => item.locator('[data-field="colour"]');
const oneColourButton = (item) =>
  item.getByRole('button', { name: 'Not a gradient: use one colour (Area 1)' });
const setGradientButton = (item) =>
  item.getByRole('button', { name: 'Set gradient colours (Area 1)' });

/** Open "Gradient colours", which holds the button for one colour. */
async function openGradientSection(item) {
  await item.locator('.area-gradient > summary').click();
  await expect(oneColourButton(item)).toBeVisible();
}

async function found(page, box = READABLE) {
  const item = await addArea(page);
  await setAreaFields(item, box);
  await expect(group(item)).toBeVisible();
  await openAreaSection(item, 'measurements');
  await expect(item.locator('.area-gradient-range')).toBeVisible();
  return item;
}

/** LIFT in strokes 8 thick on black, with `ink(x, y)` as the grey of the text. */
async function letters(page, ink) {
  const url = await page.evaluate((source) => {
    const ink = new Function('x', 'y', `return ${source}`);
    const canvas = document.createElement('canvas');
    canvas.width = 140;
    canvas.height = 60;
    const context = canvas.getContext('2d');
    context.fillRect(0, 0, 140, 60);
    const strokes = [
      [10, 10, 8, 40],
      [10, 42, 26, 8],
      [46, 10, 8, 40],
      [64, 10, 8, 40],
      [64, 10, 26, 8],
      [64, 26, 26, 8],
      [98, 10, 30, 8],
      [109, 10, 8, 40],
    ];
    for (const [left, top, width, height] of strokes) {
      for (let y = top; y < top + height; y += 1) {
        for (let x = left; x < left + width; x += 1) {
          const v = ink(x, y);
          context.fillStyle = `rgb(${v}, ${v}, ${v})`;
          context.fillRect(x, y, 1, 1);
        }
      }
    }
    return canvas.toDataURL('image/png');
  }, ink);
  await page.setInputFiles('#file', {
    name: 'letters.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 140x60');
  const item = await addArea(page);
  await setAreaFields(item, { x: 4, y: 4, width: 132, height: 52 });
  return item;
}

test.beforeEach(async ({ page }) => {
  await loadImage(page, gradientLinesPath, '400x300');
});

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('a found gradient shows two colours and no single one', async ({ page }) => {
  await listen(page);
  const item = await found(page);

  await expect(group(item)).toHaveAccessibleName(
    'Area 1 text colours, estimated from the image',
  );
  await expect(group(item)).toContainText('Estimated from the image. Check them.');
  const colours = item.locator('[data-role="gradient-colours"]');
  await expect(colours).toHaveText(COLOURS_DOWN);
  await expect(colours.locator('.text-colour-chip')).toHaveCount(2);
  await expect(setGradientButton(item)).toBeVisible();
  // One step further away, in the closed section.
  await expect(oneColourButton(item)).toBeHidden();
  await openGradientSection(item);
  await expect(setGradientButton(item)).toHaveCount(1);

  // The one colour field, its picker and its marker are gone.
  await expect(field(item)).toBeHidden();
  await expect(item.locator('[data-field="colour-picker"]')).toBeHidden();
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
  await expect(item.getByText('The text colour changes from')).toHaveCount(0);

  // 9.82:1 down to 6.38:1 by hand, so no part fails.
  await expect(item.locator('.area-gradient-range')).toHaveText(
    /^Typical contrast runs from [678]\.\d\d:1 to [89]\.\d\d:1 along the text\. The weakest part is the bottom\.$/,
  );

  // Nothing in the area names any colour but those two.
  const [area] = (await readReport(page)).areas;
  const { from, to } = area.text_colours;
  expect((await item.innerText()).match(HEX)).toEqual([from, to]);

  // The same two colours are announced, and one colour was never shown or said.
  const words = `Area 1: gradient text found, about ${from} at the top to about ${to} at the bottom.`;
  await expect(page.locator('#area-announcements')).toHaveText(words, { timeout: 10_000 });
  const { said, single } = await page.evaluate(() => ({
    said: window.__said,
    single: window.__single,
  }));
  expect(single).toEqual([]);
  expect(said.filter((text) => /#[0-9a-f]{6}/.test(text) && text !== words)).toEqual([]);
  await expectNoViolations(page, 'found gradient');
});

test('the weakest part of a fading gradient is named with its share', async ({ page }) => {
  const item = await found(page, FADING);
  await expect(item.locator('.badge')).toContainText('Fail');
  const range = item.locator('.area-gradient-range');
  await expect(range).toHaveText(
    /^Typical contrast runs from \d+\.\d\d:1 to \d+\.\d\d:1 along the text\. The weakest part is the bottom: \d+\.\d\d% of the background next to it is below 4\.5:1\.$/,
  );
  // Ordinary text under the numbers, not a live region.
  await expect(
    item.locator('.area-measurements > .area-pixel-note + .area-gradient-range'),
  ).toHaveCount(1);
  expect(
    await range.evaluate(
      (element) =>
        element.closest('[aria-live], [role="status"], [role="alert"]') === null,
    ),
  ).toBe(true);

  // The numbers are those of the report.
  const parts = (await readReport(page)).areas[0].gradient_parts;
  expect(parts.map(({ part }) => part)).toEqual(['start', 'middle', 'end']);
  await expect(range).toContainText(`${parts[2].failing_pct.toFixed(2)}%`);

  await page.locator('#large-text').check();
  await expect(range).toContainText('is below 3:1.');
  await expectNoViolations(page, 'fading gradient');
});

test('a result that cannot be confirmed keeps its words above the sentence', async ({
  page,
}) => {
  const item = await found(page, STEEP);
  await expect(item.locator('.badge')).toContainText('Can’t confirm');
  await expect(
    item.locator('[data-role="result"]:has(.area-unconfirmed) ~ .area-figures .area-gradient-range'),
  ).toHaveCount(1);
  await expectNoViolations(page, 'steep gradient');
});

test('a gradient from left to right has its own places', async ({ page }) => {
  // Grey 250 on the left, one level darker on each column, on black.
  const item = await letters(page, '250 - (x - 10)');
  await expect(item.locator('[data-role="gradient-colours"]')).toHaveText(
    /^Gradient: about #[0-9a-f]{6} on the left to #[0-9a-f]{6} on the right$/,
  );
  await expect(item.locator('.area-gradient-range')).toContainText(
    'The weakest part is the right.',
  );
  await expect(page.locator('#area-announcements')).toHaveText(
    /^Area 1: gradient text found, about #[0-9a-f]{6} on the left to about #[0-9a-f]{6} on the right\.$/,
    { timeout: 10_000 },
  );
});

test('text with colours in no order keeps the one colour field', async ({ page }) => {
  // Light at the top and the bottom, darker half way.
  const item = await letters(page, '120 + 4 * Math.abs(y - 30)');
  await expect(item.locator('.area-text-colours')).toContainText(
    'The text is more than one colour, such as about',
  );
  await expect(field(item)).toBeVisible();
  await expect(group(item)).toBeHidden();
  await expect(item.locator('.area-gradient-range')).toHaveCount(0);
});

test('an outlined gradient is not described by one of its colours', async ({ page }) => {
  const item = await found(page);
  await item.getByRole('checkbox', { name: /outline, shadow or glow/ }).check();
  await expect(item.locator('.area-unconfirmed')).toHaveText(
    'On its own, the gradient has enough contrast with the picture. This page cannot see the effect, so it cannot confirm the result. Check by eye that the text is easy to read.',
  );
  await expect(group(item)).toBeVisible();
  expect((await item.innerText()).match(HEX)).toHaveLength(2);
  await expectNoViolations(page, 'outlined gradient');
});

test('"use one colour" shows the colour and changes no result', async ({ page }) => {
  const item = await found(page);
  await waitForChecks(page);
  const before = await readReport(page);
  await openGradientSection(item);
  await oneColourButton(item).focus();
  await page.keyboard.press('Enter');

  await expect(field(item)).toBeFocused();
  await expect(field(item)).toHaveValue(before.areas[0].colour);
  await expect(item.locator('[data-role="colour-estimated"]')).toHaveText(
    'Estimated from the image. Check it.',
  );
  await expect(group(item)).toBeHidden();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 now uses one text colour.',
  );
  await expect(item.locator('.area-one-colour')).toHaveText(ONE_COLOUR);
  await expect(item.locator('.area-text-colours')).toContainText(
    'The text colour changes from about',
  );
  await expect(item.locator('.badge')).toContainText('Pass');
  await waitForChecks(page);
  expect(await readReport(page)).toEqual(before);
  await expectNoViolations(page, 'one colour chosen');

  // A moved box keeps the choice. Asking for an estimate takes it back.
  await item.locator('[data-field="x"]').fill('89');
  await waitForChecks(page);
  await expect(field(item)).toBeVisible();
  await item.getByRole('button', { name: 'Estimate colour again for Area 1' }).click();
  await expect(group(item)).toBeVisible();
  await expect(item.locator('.area-one-colour')).toHaveCount(0);
  await expect(page.locator('#area-announcements')).toHaveText(
    /^Area 1: gradient text found, about /,
  );
});

test('a typed colour stays, and an estimate that replaces it says so', async ({ page }) => {
  const item = await addArea(page);
  await setAreaFields(item, { ...READABLE, colour: '#ffdd00' });
  await expect(item.locator('.area-text-colours')).toContainText(
    'The text colour changes from about',
  );
  await openAreaSection(item, 'measurements');
  await expect(item.locator('.area-gradient-range')).toBeVisible();
  await expect(item.locator('.area-one-colour')).toHaveCount(0);
  await expect(field(item)).toHaveValue('#ffdd00');
  await expect(group(item)).toBeHidden();

  await item.getByRole('button', { name: 'Estimate colour again for Area 1' }).click();
  await expect(page.locator('#area-announcements')).toHaveText(
    /^Area 1: text colour replaced, gradient text found, about #[0-9a-f]{6} at the top to about #[0-9a-f]{6} at the bottom\.$/,
  );
  await expect(group(item)).toBeVisible();
});

test('a gradient that only the check finds is announced as one', async ({ page }) => {
  await useStubEstimate(page, {
    colour: '#ffbe00',
    confidence: 'high',
    score: 0.5,
    runner_up: 0,
    candidates: [{ colour: '#ffbe00', score: 0.5 }],
    reason: null,
  });
  await loadImage(page, gradientLinesPath, '400x300');
  await listen(page);
  const item = await found(page);
  const words = /^Area 1: gradient text found, about /;
  await expect(page.locator('#area-announcements')).toHaveText(words);
  await item.getByRole('button', { name: 'Estimate colour again for Area 1' }).click();
  await expect(page.locator('#area-announcements')).toHaveText(words);
  const said = await page.evaluate(() => window.__said);
  expect(said.filter((text) => text.includes('#ffbe00'))).toEqual([]);
});

test('the saved file is as before and shows the gradient again', async ({ page }) => {
  const item = await found(page);
  await waitForChecks(page);
  const [{ colour }] = (await readReport(page)).areas;
  await openMoreMenu(page);
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save areas' }).click();
  const file = JSON.parse(fs.readFileSync(await (await download).path(), 'utf8'));
  expect(file.areas).toEqual([{ ...READABLE, colour, colour_estimated: true }]);

  await page.setInputFiles('#load-areas', {
    name: 'again.areas.json',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(file)),
  });
  await expect(item.locator('[data-role="gradient-colours"]')).toHaveText(COLOURS_DOWN);
  await expect(field(item)).toBeHidden();
});

for (const colorScheme of ['light', 'dark']) {
  test(`a found gradient has no violations in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await found(page, FADING);
    await expectNoViolations(page, `found gradient, ${colorScheme}`);
  });
}

test('at 320 px the colours and the sentence fit without sideways scroll', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await found(page, FADING);
  await openGradientSection(item);
  await expectNoViolations(page, 'found gradient at 320 px');
  // The fonts on GitHub are wider than here.
  await page.addStyleTag({
    content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
  });
  const area = await item.boundingBox();
  for (const part of [
    group(item),
    item.locator('[data-role="gradient-colours"] .text-colour').first(),
    item.locator('[data-role="gradient-colours"] .text-colour').last(),
    oneColourButton(item),
    item.locator('.area-gradient-range'),
  ]) {
    const box = await part.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(area.x - 0.5);
    expect(box.x + box.width).toBeLessThanOrEqual(area.x + area.width + 0.5);
  }
  expect((await oneColourButton(item).boundingBox()).height).toBeGreaterThanOrEqual(24);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test.describe('while the colour field has focus', () => {
  const GRADIENT = {
    colour: '#ffbe00',
    confidence: 'high',
    score: 0,
    runner_up: 0,
    candidates: [],
    reason: null,
    text_colours: { from: '#ffdd00', to: '#ff9e00', change: 'top_to_bottom' },
  };
  const NONE = { colour: null, confidence: 'none', score: 0, runner_up: 0, candidates: [] };

  async function fieldFocused(page) {
    await useStubEstimate(page, NONE);
    await loadImage(page, gradientLinesPath, '400x300');
    const item = await addArea(page);
    await setAreaFields(item, READABLE);
    await waitForChecks(page);
    await setStubEstimate(page, GRADIENT);
    await item.locator('[data-field="x"]').fill('89');
    await field(item).focus();
    return item;
  }

  test('a gradient that arrives moves the focus to its button', async ({ page }) => {
    const item = await fieldFocused(page);
    await expect(group(item)).toBeVisible();
    await expect(setGradientButton(item)).toBeFocused();
  });

  test('a colour that is being typed is left alone', async ({ page }) => {
    const item = await fieldFocused(page);
    await page.keyboard.type('#ff');
    await waitForChecks(page);
    await expect(field(item)).toBeFocused();
    await expect(field(item)).toHaveValue('#ff');
    await expect(group(item)).toBeHidden();
  });
});
