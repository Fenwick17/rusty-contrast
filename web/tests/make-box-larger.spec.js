// "Make the box larger", beside the two texts that tell the user to do so.
//
// Black bars on white, so a typed black is 21:1 and passes once the box holds
// enough background. Expected texts and numbers are worked out by hand.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { loadBars } from './bars.js';
import { setStubEstimate } from './estimate-stub.js';
import {
  addArea,
  canvasAreas,
  openArea,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const NO_BACKGROUND =
  'Not checked: this area has no background left to compare with. Draw it larger.';
const ADVICE = /Draw the box larger, by about a quarter of the letter height on each side/;

// One bar of the first picture is 6 by 30 at (40, 130), and one more pixel on
// each side is edge. 30 / 4 = 7.5, so a press adds 8 px on each side.
const ONE_BAR = { x: 39, y: 130, width: 8, height: 30 };
const ONE_BAR_LARGER = { x: 31, y: 122, width: 24, height: 46 };

// Five bars 16 by 40, one each 30 px: 3,200 of 136 x 40 is 58.82%. A press adds
// 10 px on each side, and 3,200 of 156 x 60 is 34.18%, under the 40% limit.
const TIGHT = { x: 30, y: 130, width: 136, height: 40 };
const TIGHT_LARGER = { x: 20, y: 120, width: 156, height: 60 };

const row = (item) => item.locator('.area-select');
const badge = (item) => item.locator('.area-select .badge');
const larger = (item) => item.getByRole('button', { name: /^Make the box larger/ });
const note = (item) => item.locator('.make-larger-note').filter({ visible: true });
const announced = (page) => page.locator('#area-announcements');

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

async function expectNoViolations(page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
}

async function expectBox(item, box) {
  for (const [name, value] of Object.entries(box)) {
    await expect(item.locator(`[data-field="${name}"]`)).toHaveValue(String(value));
  }
}

/** Set a box that may start anywhere: the size first, then the place. */
async function addBox(page, box, more = {}) {
  const item = await addArea(page);
  await setAreaFields(item, { ...box, ...more });
  await expectBox(item, box);
  return item;
}

/** Load a picture of `count` bars 16 by 40 from (30, 130), one each `step` px. */
async function loadWideBars(page, count = 5, step = 30) {
  await loadBars(page);
  const url = await page.evaluate(
    ([bars, every]) => {
      const canvas = document.createElement('canvas');
      canvas.width = 400;
      canvas.height = 300;
      const context = canvas.getContext('2d');
      context.fillStyle = '#ffffff';
      context.fillRect(0, 0, 400, 300);
      context.fillStyle = '#000000';
      for (let at = 0; at < bars; at += 1) {
        context.fillRect(30 + at * every, 130, 16, 40);
      }
      return canvas.toDataURL('image/png');
    },
    [count, step],
  );
  await page.setInputFiles('#file', {
    name: 'wide.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('wide.png');
}

async function overLimit(page) {
  await loadWideBars(page);
  const item = await addBox(page, TIGHT, { colour: '#000000' });
  await expect(item.locator(':scope > .area-reason')).toHaveText(ADVICE);
  await expect(larger(item)).toBeVisible();
  return item;
}

test('over the text-share limit: one press grows the box and it passes', async ({ page }) => {
  const item = await overLimit(page);
  await expect(larger(item)).toHaveCount(1);
  await expect(larger(item)).toHaveAccessibleName('Make the box larger (Area 1)');
  await expectNoViolations(page);
  await waitForChecks(page);
  await larger(item).focus();
  await page.keyboard.press('Enter');
  await expect(announced(page)).toHaveText('Area 1 made larger.', { timeout: 800 });
  await expectBox(item, TIGHT_LARGER);
  await expect(badge(item)).toHaveText('Pass');
  await expect(larger(item)).toHaveCount(0);
  await expect(row(item)).toBeFocused();
  await expect(row(item)).toHaveAttribute('aria-expanded', 'true');
  // The typed colour stays, also after an estimate would have run.
  await waitForChecks(page);
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#000000');
  await expect(row(item)).toBeFocused();
  const [area] = (await readReport(page)).areas;
  expect(area.area).toMatchObject(TIGHT_LARGER);
  await expectNoViolations(page);
});

test('no background left: one press grows the box and every area is checked', async ({
  page,
}) => {
  await loadBars(page);
  const first = await addBox(
    page,
    { x: 20, y: 15, width: 360, height: 60 },
    { colour: '#000000' },
  );
  const second = await addBox(page, ONE_BAR);
  await setAreaFields(second, { colour: '#000000' });
  // Its reason is below the colour while the field has the focus, with the button.
  await expect(second.getByText(NO_BACKGROUND).filter({ visible: true })).toHaveCount(1);
  await expect(larger(second)).toHaveCount(1);
  await expect(larger(first)).toHaveCount(0);
  await expectNoViolations(page);
  await larger(second).click();
  await expect(announced(page)).toHaveText('Area 2 made larger.', { timeout: 800 });
  await expect(row(second)).toBeFocused();
  await expectBox(second, ONE_BAR_LARGER);
  await expect(badge(second)).toHaveText('Pass');
  await expect(badge(first)).toHaveText('Pass');
  await expect(larger(second)).toHaveCount(0);
  await expect(row(second)).toBeFocused();
});

test('the button goes with its reason on a row that is not open', async ({ page }) => {
  await loadBars(page);
  const first = await addBox(
    page,
    { x: 20, y: 15, width: 360, height: 60 },
    { colour: '#000000' },
  );
  const second = await addBox(page, ONE_BAR, { colour: '#000000' });
  await expect(larger(second)).toBeVisible();
  await openArea(first);
  await expect(second.locator(':scope > .area-reason')).toBeVisible();
  await larger(second).click();
  await expect(badge(second)).toHaveText('Pass');
  await expect(row(second)).toBeFocused();
});

test('the button stays while the box is still too small, and works again', async ({ page }) => {
  // Ten bars one each 22 px: 6,400 of 214 x 40 is 74.77%. One press gives
  // 234 x 60, still 45.58%. The next adds 15 px: 264 x 90 and 26.94%.
  await loadWideBars(page, 10, 22);
  const item = await addBox(
    page,
    { x: 30, y: 130, width: 214, height: 40 },
    { colour: '#000000' },
  );
  const reason = item.locator(':scope > .area-reason');
  await expect(reason).toContainText('This colour covers 74.77% of the box');
  await larger(item).focus();
  await page.keyboard.press('Enter');
  // A second press before the check has ended is for the old box, so it is dropped.
  await page.keyboard.press('Enter');
  await expect(reason).toContainText('This colour covers 45.58% of the box');
  await expectBox(item, { x: 20, y: 120, width: 234, height: 60 });
  await expect(larger(item)).toBeFocused();
  await page.keyboard.press('Enter');
  await expectBox(item, { x: 5, y: 105, width: 264, height: 90 });
  await expect(badge(item)).toHaveText('Pass');
  await expect(row(item)).toBeFocused();
});

test('a box that would overlap another area does not grow, and says so', async ({ page }) => {
  await loadWideBars(page);
  const first = await addBox(page, TIGHT, { colour: '#000000' });
  // The grown box ends at 180. This area starts one pixel above that.
  const second = await addBox(page, { x: 20, y: 179, width: 100, height: 30 });
  await openArea(first);
  await waitForChecks(page);
  const before = await canvasAreas(page);
  await larger(first).focus();
  await page.keyboard.press('Enter');
  const refused = "Can't make Area 1 larger without overlapping Area 2.";
  await expect(announced(page)).toHaveText(refused, { timeout: 800 });
  await expect(note(first)).toHaveText(refused);
  await expect(larger(first)).toBeFocused();
  await expectBox(first, TIGHT);
  expect(await canvasAreas(page)).toEqual(before);
  await expect(page.locator('#error')).toHaveText('');
  await expectNoViolations(page);

  // One pixel lower the boxes only touch. The old message goes with the move.
  await setAreaFields(second, { y: 180 });
  await openArea(first);
  await expect(note(first)).toHaveCount(0);
  await larger(first).click();
  await expectBox(first, TIGHT_LARGER);
  await expect(badge(first)).toHaveText('Pass');
});

test('a turned box keeps its angle, and does not leave the image', async ({ page }) => {
  await loadWideBars(page);
  const item = await addBox(page, TIGHT, { colour: '#000000' });
  // Upside down the bars are the same.
  await item.locator('[data-field="angle"]').fill('180');
  await expect(item.locator(':scope > .area-reason')).toHaveText(ADVICE);
  await waitForChecks(page);
  await larger(item).click();
  await expectBox(item, { ...TIGHT_LARGER, angle: 180 });
  await expect(badge(item)).toHaveText('Pass');

  // 9 px from the left edge there is no room for 10 px.
  await setAreaFields(item, { width: 136, height: 40, y: 130 });
  await setAreaFields(item, { x: 9 });
  await setAreaFields(item, { width: 157 });
  await expect(item.locator(':scope > .area-reason')).toHaveText(ADVICE);
  await waitForChecks(page);
  await larger(item).click();
  const refused = "Can't make Area 1 larger: it would not fit inside the image.";
  await expect(announced(page)).toHaveText(refused, { timeout: 800 });
  await expect(note(item)).toHaveText(refused);
  await expectBox(item, { x: 9, y: 130, width: 157, height: 40, angle: 180 });
});

test('an estimate is made again after a press, as after a move', async ({ page }) => {
  await loadBars(page);
  const black = {
    colour: '#000000',
    confidence: 'high',
    score: 1,
    runner_up: 0,
    candidates: [{ colour: '#000000', score: 1 }],
  };
  await setStubEstimate(page, black);
  const item = await addBox(page, ONE_BAR);
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#000000');
  await expect(larger(item)).toBeVisible();
  await waitForChecks(page);
  await setStubEstimate(page, { ...black, colour: '#101010' });
  await larger(item).click();
  await expectBox(item, ONE_BAR_LARGER);
  // Kept until the box has settled, then replaced.
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#000000');
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#101010');
  await expect(row(item)).toBeFocused();
});

for (const width of [1440, 390, 320]) {
  test(`the button is one line, large enough and accessible at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const item = await overLimit(page);
    // The fonts on GitHub are wider than here.
    await page.addStyleTag({
      content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
    });
    const { height } = await larger(item).boundingBox();
    expect(height).toBeGreaterThanOrEqual(44);
    // Two lines of text and the padding would be taller than this.
    expect(height).toBeLessThan(50);
    await addBox(page, { x: 20, y: 171, width: 100, height: 30 });
    await openArea(item);
    await larger(item).click();
    await expect(note(item)).toBeVisible();
    await expectNoViolations(page);
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });
}
