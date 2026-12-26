import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import fs from 'node:fs';

import { setStubEstimate, useStubEstimate } from './estimate-stub.js';
import {
  addArea,
  gradientLinesPath,
  loadImage,
  openMoreMenu,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  waitForChecks,
  waitForPalette,
} from './helpers.js';

// docs/GRADIENT-TYPED-LARGE-DESIGN.md, "3. The page". The expected numbers are
// worked out by hand in docs/GRADIENT-TYPED-DESIGN.md, "Tests first, by hand".

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const HINT =
  'Gradient colours can be checked only on large text: letters at least 64 px tall in the image.';
const TOO_SMALL =
  'This text is too small to check against a gradient: letters must be at least 64 px tall in the image. Make it larger, or use one colour.';
const REVERSED =
  'The gradient seems to run the other way. Swap the two colours, or change the direction.';
const NOT_MATCHED =
  'The text in this area does not match this gradient, so it was not measured. Check the two colours and the direction, draw the box closer to the text, or use one colour. A box that covers other text or empty background can also cause this.';
const COLOURS_NOTE =
  'Use the colours you can see at the edges of the letters in the image, not the colours from your design file.';
const COLOUR_ERROR = 'Enter a hex colour, such as #ffcc00.';

const NONE = { colour: null, confidence: 'none', score: 0, runner_up: 0, candidates: [] };
const high = (colour) => ({
  colour,
  confidence: 'high',
  score: 0.5,
  runner_up: 0,
  candidates: [{ colour, score: 0.5 }],
  reason: null,
});

/** The ten bars, 112 x 100 px in all, and a box exactly round them. */
const BARS = { x: 20, y: 20, width: 112, height: 100 };

/**
 * Ten bars on white, 4 px wide and 100 px high with 8 px between them.
 * `ink(row, column)` is the grey of a pixel, from the first bar's top left.
 */
async function loadBars(page, ink) {
  await page.goto('/');
  const url = await page.evaluate((source) => {
    const ink = new Function('row', 'column', `return ${source}`);
    const canvas = document.createElement('canvas');
    canvas.width = 152;
    canvas.height = 140;
    const context = canvas.getContext('2d');
    context.fillStyle = '#ffffff';
    context.fillRect(0, 0, 152, 140);
    for (let column = 0; column < 112; column += 1) {
      for (let row = 0; column % 12 < 4 && row < 100; row += 1) {
        const v = ink(row, column);
        context.fillStyle = `rgb(${v}, ${v}, ${v})`;
        context.fillRect(20 + column, 20 + row, 1, 1);
      }
    }
    return canvas.toDataURL('image/png');
  }, ink);
  await page.setInputFiles('#file', {
    name: 'bars.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 152x140');
}

/** Black down to #c8c8c8: rows 59 to 99 fail at 4.5:1 and 74 to 99 at 3:1. */
const TO_200 = '2 * row + 1';
/** Black down to #646464, which is 5.92:1 on white, so nothing fails. */
const TO_100 = 'row + 1';

async function areaOver(page, ink, box = BARS) {
  await loadBars(page, ink);
  const item = await addArea(page);
  await setAreaFields(item, box);
  await waitForChecks(page);
  return item;
}

const group = (item) => item.getByRole('group', { name: 'Area 1 Gradient text colours' });
const start = (item) => item.getByRole('textbox', { name: /^Area 1 start colour \(\w+ of the letters\), hex$/ });
const end = (item) => item.getByRole('textbox', { name: /^Area 1 end colour \(\w+ of the letters\), hex$/ });
const direction = (item) => item.getByRole('combobox', { name: 'Area 1 gradient direction' });
const button = (item, name) => item.getByRole('button', { name: `${name} (Area 1)`, exact: true });
const setButton = (item) => button(item, 'Set gradient colours');
/** "Set gradient colours" is in a closed section when no gradient was found. */
async function openGradientSection(item) {
  const section = item.locator('.area-gradient');
  if ((await section.isVisible()) && (await section.getAttribute('open')) === null) {
    await section.locator('summary').click();
  }
}
const useButton = (item) => button(item, 'Use these colours');
const oneColour = (item) => button(item, 'Not a gradient: use one colour');
const swapButton = (item) => button(item, 'Swap the two colours');
const field = (item) => item.locator('[data-field="colour"]');
const said = (page) => page.locator('#area-announcements');

async function typeGradient(item, from, to, way = 'Top to bottom') {
  await openGradientSection(item);
  await setButton(item).click();
  await start(item).fill(from);
  await end(item).fill(to);
  await direction(item).selectOption(way);
  await useButton(item).click();
}

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

/** CAN'T CONFIRM with its reason, and no number anywhere. */
async function expectNotMeasured(item, message) {
  await expect(item.locator('.area-unconfirmed')).toHaveText(message);
  await expect(item.locator('.badge')).toContainText('Can’t confirm');
  await expect(item.locator('.area-ratio')).toHaveText('');
  await expect(item.locator('.area-stats, .area-gradient-range, .area-measurements')).toHaveCount(0);
  await expect(item.locator('[data-role="result"]')).not.toContainText(/\d:1|%/);
}

test.beforeEach(async ({ page }) => {
  await useStubEstimate(page, NONE);
});

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('two typed colours that fail in part give the fail worked out by hand', async ({
  page,
}) => {
  const item = await areaOver(page, TO_200);
  await openGradientSection(item);
  await setButton(item).click();

  // The group has its hint before anything is typed, and one field has focus.
  await expect(group(item)).toHaveAccessibleDescription(HINT);
  await expect(group(item).getByText(HINT)).toBeVisible();
  await expect(start(item)).toBeFocused();
  await expect(group(item).getByText(COLOURS_NOTE)).toBeVisible();
  await expect(direction(item)).toHaveAccessibleDescription(COLOURS_NOTE);
  await expect(field(item)).toBeHidden();
  await expect(setButton(item)).toBeHidden();
  await expect(item.locator('[data-role="result"]')).toHaveText(
    'Set both gradient colours for Area 1 to check it.',
  );
  await expectNoViolations(page, 'empty gradient fields');

  await start(item).fill('#000');
  await end(item).fill('c8c8c8');
  await expect(item.locator('[data-role="result"]')).toHaveText(
    'Choose “Use these colours” to check Area 1.',
  );
  await waitForChecks(page);
  await expect(item.locator('.badge')).toContainText('Unverified');

  await useButton(item).click();
  await expect(said(page)).toHaveText(
    'Area 1 gradient set: #000000 at the top to #c8c8c8 at the bottom.',
  );
  await expect(start(item)).toBeFocused();
  await expect(start(item)).toHaveValue('#000000');
  await expect(useButton(item)).toBeHidden();
  await expect(item.locator('.badge')).toContainText('Fail');
  await expect(item.locator('.area-reason')).toHaveText(
    'Fail: 41.00% of the background next to the text is below 4.5:1 (at most 5% may be).',
  );
  await expect(item.locator('.area-gradient-range')).toHaveText(
    'Typical contrast runs from 2.40:1 to 15.90:1 along the text. The weakest part is the bottom: 100.00% of the background next to it is below 4.5:1.',
  );
  await expect(item.locator('.area-gradient-part')).toHaveCount(0);
  await expect(page.locator('#status-summary')).toHaveText(
    '1 area: 0 pass, 1 fail, 0 can’t confirm.',
  );
  await expectNoViolations(page, 'gradient that fails');

  // An edit applies as it is made, at the limit for large text too.
  await page.locator('#large-text').check();
  await expect(item.locator('.area-reason')).toContainText('Fail: 26.00% of the background');
});

test('a readable gradient passes and is not a pass until the colours are used', async ({
  page,
}) => {
  const item = await areaOver(page, TO_100);
  await typeGradient(item, '#000000', '#646464');
  await expect(item.locator('.badge')).toContainText('Pass');
  await expect(item.locator('.area-stats')).toContainText('0.00%');
  expect((await readReport(page)).areas[0].worst_ratio).toBeCloseTo(5.92, 2);
  await expectNoViolations(page, 'gradient that passes');

  // A wrong direction is no pass, and putting it right applies at once.
  await direction(item).selectOption('Left to right');
  await expectNotMeasured(item, NOT_MATCHED);
  await expectNoViolations(page, 'gradient not matched');
  await direction(item).selectOption('Top to bottom');
  await expect(item.locator('.badge')).toContainText('Pass');
});

test('the labels and names follow the direction', async ({ page }) => {
  // Black to #6f6f6f (111) across, which is 5.02:1 on white.
  const item = await areaOver(page, 'column');
  await openGradientSection(item);
  await setButton(item).click();
  await start(item).fill('#000000');
  await end(item).fill('#6f6f6f');
  for (const [way, first, last] of [
    ['Top to bottom', 'top', 'bottom'],
    ['Bottom to top', 'bottom', 'top'],
    ['Right to left', 'right', 'left'],
    ['Left to right', 'left', 'right'],
  ]) {
    await direction(item).selectOption(way);
    await expect(group(item).getByText(`Start colour (${first} of the letters)`)).toBeVisible();
    await expect(group(item).getByText(`End colour (${last} of the letters)`)).toBeVisible();
    await expect(start(item)).toHaveAccessibleName(`Area 1 start colour (${first} of the letters), hex`);
    await expect(end(item)).toHaveAccessibleName(`Area 1 end colour (${last} of the letters), hex`);
    await expect(
      item.getByLabel(`Area 1 start colour (${first} of the letters) picker`, { exact: true }),
    ).toHaveValue('#000000');
  }
  await useButton(item).click();
  await expect(said(page)).toHaveText(
    'Area 1 gradient set: #000000 on the left to #6f6f6f on the right.',
  );
  await expect(item.locator('.badge')).toContainText('Pass');
  await expect(item.locator('.area-gradient-range')).toContainText('The weakest part is the right.');
});

test('small text says so, without a number, and one colour is one step away', async ({
  page,
}) => {
  // A box 63 px high cannot hold a letter 64 px tall.
  const item = await areaOver(page, TO_100, { ...BARS, height: 63 });
  await typeGradient(item, '#000000', '#646464');
  await expectNotMeasured(item, TOO_SMALL);
  expect((await readReport(page)).areas[0].reason).toBe('gradient_text_too_small');
  await expect(page.locator('#status-summary')).toHaveText(
    '1 area: 0 pass, 0 fail, 1 can’t confirm.',
  );
  await expect(start(item)).toHaveValue('#000000');
  await expect(oneColour(item)).toBeVisible();
  await expect(swapButton(item)).toHaveCount(0);
  await expectNoViolations(page, 'gradient text too small');

  // One pixel more is enough, and the typed colours stay.
  await item.locator('[data-field="height"]').fill('64');
  await expect(item.locator('.badge')).toContainText('Pass');
  await expect(end(item)).toHaveValue('#646464');
});

test('colours the wrong way round can be swapped', async ({ page }) => {
  const item = await areaOver(page, TO_100);
  await typeGradient(item, '#646464', '#000000');
  await expect(swapButton(item)).toBeVisible();
  await expect(item.locator('.area-unconfirmed')).toHaveText(REVERSED);
  await expect(item.locator('.area-stats')).toHaveCount(0);
  await expect(item.locator('.area-ratio')).toHaveText('');
  await expectNoViolations(page, 'gradient reversed');

  await swapButton(item).focus();
  await page.keyboard.press('Enter');
  await expect(said(page)).toHaveText('Area 1 gradient colours swapped.');
  await expect(start(item)).toBeFocused();
  await expect(start(item)).toHaveValue('#000000');
  await expect(end(item)).toHaveValue('#646464');
  await expect(direction(item)).toHaveValue('top_to_bottom');
  await expect(item.locator('.badge')).toContainText('Pass');
  await expect(swapButton(item)).toHaveCount(0);
});

test('going back to one colour restores the estimate and its marker', async ({ page }) => {
  await useStubEstimate(page, high('#323232'));
  const item = await areaOver(page, TO_100);
  await expect(field(item)).toHaveValue('#323232');
  const before = await readReport(page);

  // Opening the fields changes no result.
  await openGradientSection(item);
  await setButton(item).click();
  await waitForChecks(page);
  expect(await readReport(page)).toEqual(before);

  await start(item).fill('#000000');
  await end(item).fill('#646464');
  await useButton(item).click();
  await expect(item.locator('.badge')).toContainText('Pass');
  await waitForChecks(page);
  expect((await readReport(page)).areas[0].gradient.to).toBe('#646464');

  await oneColour(item).click();
  await expect(said(page)).toHaveText('Area 1 now uses one text colour.');
  await expect(field(item)).toBeFocused();
  await expect(field(item)).toHaveValue('#323232');
  await expect(item.locator('[data-role="colour-estimated"]')).toHaveText(
    'Estimated from the image. Check it.',
  );
  await expect(group(item)).toBeHidden();
  await expect(setButton(item)).toBeVisible();
  await waitForChecks(page);
  expect((await readReport(page)).areas).toEqual(before.areas);
  await expectNoViolations(page, 'back to one colour');
});

test('going back from an area with no colour leaves it with none', async ({ page }) => {
  const item = await areaOver(page, TO_100);
  await typeGradient(item, '#000000', '#646464');
  await expect(item.locator('.badge')).toContainText('Pass');
  await oneColour(item).click();
  await expect(field(item)).toBeFocused();
  await expect(field(item)).toHaveValue('');
  await expect(item.locator('.badge')).toContainText('Unverified');
  await expect(item.locator('[data-role="result"]')).toHaveText(
    'Set the text colour for Area 1 to check it.',
  );
});

test('one colour can be chosen while a gradient colour is half typed', async ({ page }) => {
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const item = await areaOver(page, TO_100);
  await openGradientSection(item);
  await setButton(item).click();
  await start(item).fill('#00');
  await oneColour(item).click();
  await expect(field(item)).toBeFocused();
  await expect(group(item)).toBeHidden();
  await expect(said(page)).toHaveText('Area 1 now uses one text colour.');
  expect(errors).toEqual([]);
});

test('the whole flow works with the keyboard alone', async ({ page }) => {
  const item = await areaOver(page, TO_100);
  await openGradientSection(item);
  await setButton(item).focus();
  await page.keyboard.press('Enter');
  await expect(start(item)).toBeFocused();
  await page.keyboard.type('#646464');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(end(item)).toBeFocused();
  await page.keyboard.type('#000000');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(useButton(item)).toBeFocused();
  await page.keyboard.press('Space');
  await expect(start(item)).toBeFocused();
  await expect(swapButton(item)).toBeVisible();

  // The direction is before the start colour.
  await page.keyboard.press('Shift+Tab');
  await expect(direction(item)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(direction(item)).toHaveValue('bottom_to_top');
  await expect(item.locator('.badge')).toContainText('Pass');
  await waitForChecks(page);
  await expect(direction(item)).toBeFocused();

  await oneColour(item).focus();
  await page.keyboard.press('Enter');
  await expect(field(item)).toBeFocused();
});

test('a wrong colour has an error, and the area is unverified until it is right', async ({
  page,
}) => {
  const item = await areaOver(page, TO_100);
  await openGradientSection(item);
  await setButton(item).click();
  await start(item).fill('#000000');
  await useButton(item).click();
  await expect(end(item)).toBeFocused();
  await expect(end(item)).toHaveAttribute('aria-invalid', 'true');
  await expect(end(item)).toHaveAccessibleDescription(new RegExp(COLOUR_ERROR));
  await expect(start(item)).not.toHaveAttribute('aria-invalid');
  await expect(group(item).getByText(COLOUR_ERROR).filter({ visible: true })).toHaveCount(1);
  await expectNoViolations(page, 'gradient colour missing');

  await end(item).fill('#646464');
  await expect(end(item)).not.toHaveAttribute('aria-invalid');
  await useButton(item).click();
  await expect(item.locator('.badge')).toContainText('Pass');

  await end(item).fill('#64');
  await expect(end(item)).not.toHaveAttribute('aria-invalid');
  await end(item).press('Tab');
  await expect(end(item)).toHaveAttribute('aria-invalid', 'true');
  await expect(end(item)).toHaveValue('#64');
  await expect(said(page)).toHaveText(`Area 1 end colour (bottom of the letters): ${COLOUR_ERROR}`);
  await expect(item.locator('.badge')).toContainText('Unverified');
  await expect(item.locator('[data-role="result"]')).toHaveText(
    'Set both gradient colours for Area 1 to check it.',
  );
  await expect(page.locator('#status-badge')).toContainText('Unverified');

  await end(item).fill('#646464');
  await expect(item.locator('.badge')).toContainText('Pass');
});

test('letters that show part of the gradient say which part was measured', async ({
  page,
}) => {
  // Rows 0 to 99 of a gradient that runs from row -50 to 149.
  const item = await areaOver(page, '51 + row');
  await typeGradient(item, '#000000', '#c8c8c8');
  await expect(item.locator('.area-gradient-part')).toHaveText(
    'The letters show only part of this gradient, from #333333 to #969696. That part was measured.',
  );
  await expect(item.locator('.area-reason')).toContainText('Fail: 32.00% of the background');
  await expectNoViolations(page, 'part of a gradient');
});

test('outlined gradient text is never confirmed and names no single colour', async ({
  page,
}) => {
  const item = await areaOver(page, TO_100);
  await typeGradient(item, '#000000', '#646464');
  await item.getByRole('checkbox', { name: /outline, shadow or glow/ }).check();
  await expect(item.locator('.area-unconfirmed')).toHaveText(
    'On its own, the gradient has enough contrast with the picture. This page cannot see the effect, so it cannot confirm the result. Check by eye that the text is easy to read.',
  );
  await expect(item.locator('.badge')).toContainText('Can’t confirm');
  await expectNoViolations(page, 'outlined typed gradient');
});

test('two low-confidence suggestions fill the fields', async ({ page }) => {
  await useStubEstimate(page, {
    ...NONE,
    confidence: 'low',
    candidates: [
      { colour: '#000000', score: 0.1 },
      { colour: '#646464', score: 0.1 },
    ],
  });
  const item = await areaOver(page, TO_100);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeVisible();
  await openGradientSection(item);
  await setButton(item).click();
  await expect(start(item)).toHaveValue('#000000');
  await expect(end(item)).toHaveValue('#646464');
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();
  await expect(group(item).getByText('Read from the image. Check them.')).toBeVisible();
  await expect(start(item)).toHaveAccessibleDescription(/Read from the image\. Check them\./);
  await expect(item.locator('[data-role="result"]')).toHaveText(
    'Choose “Use these colours” to check Area 1.',
  );
  await expectNoViolations(page, 'fields filled in from suggestions');
  await useButton(item).click();
  await expect(item.locator('.badge')).toContainText('Pass');

  // Unused, they come back.
  await oneColour(item).click();
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeVisible();
});

test('a moved box keeps typed colours, and only a high estimate replaces them', async ({
  page,
}) => {
  const item = await areaOver(page, TO_100);
  await typeGradient(item, '#000000', '#646464');
  await setStubEstimate(page, high('#323232'));
  await item.locator('[data-field="x"]').fill('19');
  await waitForChecks(page);
  await expect(start(item)).toHaveValue('#000000');
  expect((await readReport(page)).areas[0].gradient.from).toBe('#000000');

  const estimate = item.getByRole('button', { name: 'Estimate colour again for Area 1' });
  await setStubEstimate(page, NONE);
  await estimate.click();
  await expect(said(page)).toHaveText(
    'Area 1: could not estimate the text colour. Set it yourself.',
  );
  await expect(end(item)).toHaveValue('#646464');

  await setStubEstimate(page, high('#323232'));
  await estimate.click();
  await expect(said(page)).toHaveText(
    /^Area 1: (replaced the gradient colours with estimated #323232|gradient colours replaced, gradient text found, about .+)\.$/,
  );
  await expect(group(item)).toBeHidden();
  await expect(estimate).toBeFocused();
});

test('a palette swatch goes to the gradient colour used last', async ({ page }) => {
  const item = await areaOver(page, TO_100);
  await waitForPalette(page);
  await openGradientSection(item);
  await setButton(item).click();
  await end(item).focus();
  const swatch = page.locator('#palette-swatches .swatch').first();
  const colour = await swatch.getAttribute('data-colour');
  await swatch.click();
  await expect(end(item)).toHaveValue(colour);
  await expect(start(item)).toHaveValue('');
  await expect(said(page)).toHaveText(`Area 1 end colour (bottom of the letters) set to ${colour}`);
});

test('a typed gradient is saved and loaded with its fields', async ({ page }) => {
  const item = await areaOver(page, TO_100);
  await typeGradient(item, '#000000', '#646464');
  await expect(item.locator('.badge')).toContainText('Pass');
  await openMoreMenu(page);
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save areas' }).click();
  const file = JSON.parse(fs.readFileSync(await (await download).path(), 'utf8'));
  const gradient = { from: '#000000', to: '#646464', direction: 'top_to_bottom' };
  expect(file.areas).toEqual([{ ...BARS, colour: null, gradient }]);

  const load = async (areas) => {
    await page.setInputFiles('#load-areas', {
      name: 'again.areas.json',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify({ ...file, areas })),
    });
  };
  await load([{ ...file.areas[0], colour: '#000000' }]);
  await expect(page.locator('#error')).toContainText('both a colour and a gradient');
  await load(file.areas);
  await page.getByRole('button', { name: /^Replace/ }).click();
  await expect(item.locator('.badge')).toContainText('Pass');
  // The loaded area is selected, so it is open.
  await expect(start(item)).toHaveValue('#000000');
  await expect(end(item)).toHaveValue('#646464');
  await expect(useButton(item)).toBeHidden();
});

test('a late estimate message is not said after the gradient is set', async ({ page }) => {
  await loadBars(page, TO_100);
  const item = await addArea(page);
  await setAreaFields(item, BARS);
  await typeGradient(item, '#000000', '#646464');
  const words = 'Area 1 gradient set: #000000 at the top to #646464 at the bottom.';
  await expect(said(page)).toHaveText(words);
  await page.waitForTimeout(2500);
  await expect(said(page)).toHaveText(words);
});

for (const colorScheme of ['light', 'dark']) {
  test(`gradient fields have no violations in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const item = await areaOver(page, TO_100);
    await typeGradient(item, '#000000', 'red');
    // The error that appears does not move the button away from the click.
    await expect(end(item)).toBeFocused();
    await expect(end(item)).toHaveAttribute('aria-invalid', 'true');
    await expectNoViolations(page, `gradient fields, ${colorScheme}`);
  });
}

test('at 320 px the fields are one column with no sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await areaOver(page, TO_100, { ...BARS, height: 63 });
  await openGradientSection(item);
  await setButton(item).click();
  // The fonts on GitHub are wider than here.
  await page.addStyleTag({
    content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
  });
  const picker = item.getByLabel(/^Area 1 end colour \(bottom of the letters\) picker/);
  const fits = async (...parts) => {
    const area = await item.boundingBox();
    for (const part of parts) {
      const box = await part.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(area.x - 0.5);
      expect(box.x + box.width).toBeLessThanOrEqual(area.x + area.width + 0.5);
      expect(box.height).toBeGreaterThanOrEqual(24);
    }
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  };
  // Show an error too, which is the widest state.
  await start(item).fill('#000000');
  await useButton(item).click();
  await fits(group(item), direction(item), start(item), end(item), picker, useButton(item), oneColour(item));
  const [from, to, square] = [
    await start(item).boundingBox(),
    await end(item).boundingBox(),
    await picker.boundingBox(),
  ];
  expect(to.y).toBeGreaterThan(from.y + from.height);
  expect(Math.round(square.width)).toBeGreaterThanOrEqual(44);
  expect(Math.round(square.height)).toBeGreaterThanOrEqual(44);
  const label = await group(item).getByText('End colour (bottom of the letters)').boundingBox();
  expect(label.y + label.height).toBeLessThanOrEqual(to.y + 0.5);
  await expectNoViolations(page, 'gradient fields at 320 px');

  await end(item).fill('#646464');
  await useButton(item).click();
  await expectNotMeasured(item, TOO_SMALL);
  await fits(item.locator('.area-unconfirmed'), oneColour(item));
  await expectNoViolations(page, 'too small at 320 px');
});

test.describe('from a gradient that was found', () => {
  const found = (item) => item.getByRole('group', { name: /text colours, estimated/ });

  test('the button fills in the two colours, and nothing changes until they are used', async ({
    page,
  }) => {
    await useStubEstimate(page, {
      ...high('#ffbe00'),
      text_colours: { from: '#ffdd00', to: '#ff9e00', change: 'top_to_bottom' },
    });
    await loadImage(page, gradientLinesPath, '400x300');
    const item = await addArea(page);
    await setAreaFields(item, { x: 90, y: 10, width: 180, height: 80 });
    await expect(found(item)).toBeVisible();
    await waitForChecks(page);
    const before = await readReport(page);
    await expect(setButton(item)).toHaveCount(1);
    await expectNoViolations(page, 'found gradient with its new button');

    await setButton(item).focus();
    await page.keyboard.press('Enter');
    const { from, to } = before.areas[0].text_colours;
    await expect(start(item)).toBeFocused();
    await expect(start(item)).toHaveValue(from);
    await expect(end(item)).toHaveValue(to);
    await expect(direction(item)).toHaveValue('top_to_bottom');
    await expect(found(item)).toBeHidden();
    await expect(group(item).getByText('Read from the image. Check them.')).toBeVisible();
    await waitForChecks(page);
    expect(await readReport(page)).toEqual(before);

    // Back to one colour: one group or the other, never both, and the app says
    // that it still follows the gradient.
    await expect(oneColour(item)).toHaveCount(1);
    await oneColour(item).click();
    await expect(field(item)).toBeFocused();
    await expect(field(item)).toHaveValue(before.areas[0].colour);
    await expect(group(item)).toBeHidden();
    await expect(found(item)).toBeHidden();
    await expect(item.locator('.area-one-colour')).toContainText(
      'You chose one colour, but the picture shows a gradient',
    );
  });
});
