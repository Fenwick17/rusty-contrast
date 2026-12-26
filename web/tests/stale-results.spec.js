// A result that is out of date must never show as a pass.
//
// The image is black bars on white, so a typed black is 21:1, a pass, and every
// other result here is "Not run" because no check has covered what is shown.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import {
  addArea,
  areaItem,
  canvasBox,
  loadFixture,
  openArea,
  openAreaSection,
  openMore,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';
import { setStubEstimate, useStubEstimate } from './estimate-stub.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const NONE = { colour: null, confidence: 'none', score: 0, runner_up: 0, candidates: [] };
const BLACK = {
  colour: '#000000',
  confidence: 'high',
  score: 1,
  runner_up: 0,
  candidates: [{ colour: '#000000', score: 1 }],
};
const FIRST = { x: 20, y: 15, width: 360, height: 60 };
const SECOND = { x: 20, y: 115, width: 360, height: 60 };
const OVERLAP =
  'Areas 1 and 2 overlap. Move or resize one of them so their boxes do not share any pixels.';
const ONE_PASS = '1 area: 1 pass, 0 fail, 0 can’t confirm.';
const TWO_PASS = '2 areas: 2 pass, 0 fail, 0 can’t confirm.';
const WAITING = 'Waiting for a valid result.';

const badge = (item) => item.locator('.area-select .badge');
const field = (item, name) => item.locator(`[data-field="${name}"]`);
const overall = (page) => page.locator('#status-badge');
const summary = (page) => page.locator('#status-summary');
const drawn = (page) => page.locator('#interactive');

/** Black bars in three rows on white, as a file for the picker. */
async function barsFile(page, name = 'bars.png') {
  const url = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 400;
    canvas.height = 300;
    const context = canvas.getContext('2d');
    context.fillStyle = '#ffffff';
    context.fillRect(0, 0, 400, 300);
    context.fillStyle = '#000000';
    for (const y of [30, 130, 230]) {
      for (let x = 40; x < 360; x += 30) {
        context.fillRect(x, y, 6, 30);
      }
    }
    return canvas.toDataURL('image/png');
  });
  return { name, mimeType: 'image/png', buffer: Buffer.from(url.split(',')[1], 'base64') };
}

/** Load the bars. Checks and image loads can be held back or broken later. */
async function loadBars(page) {
  await useStubEstimate(page, NONE);
  await page.addInitScript(() => {
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...rest) {
      const delay = message?.method === 'analyseFlat' ? (window.__delay ?? 0) : 0;
      if (delay === 0) {
        post.call(this, message, ...rest);
      } else {
        setTimeout(() => post.call(this, message, ...rest), delay);
      }
    };
    // Every text the two polite regions are given, in order.
    window.__said = [];
    document.addEventListener('DOMContentLoaded', () => {
      for (const id of ['status', 'area-announcements']) {
        const region = document.getElementById(id);
        new MutationObserver(() => {
          if (region.getAttribute('aria-live') !== 'off') {
            window.__said.push(region.textContent.replace(/\s+/g, ' ').trim());
          }
        }).observe(region, { childList: true, characterData: true, subtree: true });
      }
    });
  });
  await page.goto('/');
  await page.setInputFiles('#file', await barsFile(page));
  await expect(page.getByRole('button', { name: 'Add area' })).toBeEnabled();
}

async function onePass(page) {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, { ...FIRST, colour: '#000000' });
  await expect(badge(item)).toHaveText('Pass');
  await expect(item.locator('.area-ratio')).toHaveText('21.00:1');
  await expect(summary(page)).toHaveText(ONE_PASS);
  return item;
}

async function twoPasses(page) {
  const first = await onePass(page);
  const second = await addArea(page);
  await setAreaFields(second, { ...SECOND, colour: '#000000' });
  await expect(summary(page)).toHaveText(TWO_PASS);
  return { first, second };
}

/** Nothing on the page is left from the old report. */
async function expectNotRun(page, items) {
  await expect(overall(page)).toHaveText('Not run');
  await expect(summary(page)).toHaveText(WAITING);
  await expect(drawn(page)).toHaveAttribute('aria-label', /Results have not run yet\.$/);
  for (const item of items) {
    await expect(badge(item)).toHaveText('Not run');
    await expect(item.locator('.area-ratio')).toHaveText('');
    await expect(item.locator('.area-stats')).toHaveCount(0);
    await expect(item.locator('.area-measurements')).toHaveCount(0);
  }
  await expect(page.locator('#report-json')).toHaveText('');
  await expect(page.locator('#warnings li')).toHaveCount(0);
  await expect(page.getByText('Showing the last valid result.')).toHaveCount(0);
}

/** How many pixels of the raw heatmap are not see-through. */
const heatPixels = (page) =>
  page.locator('#heatmap').evaluate((canvas) => {
    const { data } = canvas
      .getContext('2d')
      .getImageData(0, 0, canvas.width, canvas.height);
    return data.filter((value, at) => at % 4 === 3 && value > 0).length;
  });

const said = (page) => page.evaluate(() => window.__said);
const forget = (page) =>
  page.evaluate(() => {
    window.__said = [];
  });

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('a: an area moved into an overlap is not run, and nor is the other', async ({ page }) => {
  const { first, second } = await twoPasses(page);
  await field(second, 'y').fill('40');
  await expect(page.getByRole('alert')).toHaveText(OVERLAP);
  await expectNotRun(page, [first, second]);
  await expect(field(second, 'y')).toBeFocused();
});

test('b: a colour typed during an overlap does not show the old pass', async ({ page }) => {
  const { first, second } = await twoPasses(page);
  await field(second, 'y').fill('40');
  await expect(page.getByRole('alert')).toHaveText(OVERLAP);
  await field(second, 'colour').fill('#eeeeee');
  await page.waitForTimeout(1300);
  await expect(page.getByRole('alert')).toHaveText(OVERLAP);
  await expectNotRun(page, [first, second]);
});

test('c: a setting out of range leaves no old pass', async ({ page }) => {
  const item = await onePass(page);
  await openMore(page, 'more-advanced');
  await page.locator('#max-failing-pct').fill('200');
  await expect(page.getByRole('alert')).toHaveText(
    'Max failing (%) must be between 0 and 100; got 200.',
  );
  await openArea(item);
  await field(item, 'colour').fill('#eeeeee');
  await page.waitForTimeout(1300);
  await expectNotRun(page, [item]);
});

test('d: an invalid typed colour is not checked until it is valid', async ({ page }) => {
  const item = await onePass(page);
  const colour = field(item, 'colour');
  await colour.fill('#12');
  await expect(colour).toHaveAttribute('aria-invalid', 'true');
  await expectNotRun(page, [item]);
  await expect(colour).toBeFocused();
  await expect(colour).toHaveValue('#12');

  await colour.fill('#000');
  await expect(badge(item)).toHaveText('Pass');
  await expect(summary(page)).toHaveText(ONE_PASS);

  // Leaving the field puts the area's valid colour back, and its result.
  await colour.fill('#12');
  await expect(badge(item)).toHaveText('Not run');
  await colour.press('Tab');
  await expect(colour).toHaveValue('#000000');
  await expect(badge(item)).toHaveText('Pass');
  await expect(overall(page)).toHaveText('Pass');
});

test('an invalid colour in one area leaves the other area its result', async ({ page }) => {
  const { first, second } = await twoPasses(page);
  await field(second, 'colour').fill('#12');
  await expect(badge(second)).toHaveText('Not run');
  await expect(badge(first)).toHaveText('Pass');
  await expect(overall(page)).toHaveText('Unverified');
  await expect(summary(page)).toHaveText(
    '2 areas: 1 pass, 0 fail, 0 can’t confirm, 1 unverified.',
  );
});

test('a half-typed gradient colour does not show the old result', async ({ page }) => {
  const item = await onePass(page);
  await item.locator('.area-gradient > summary').click();
  await item
    .locator('.area-gradient')
    .getByRole('button', { name: /^Set gradient colours/ })
    .click();
  await field(item, 'gradient-from').fill('#000000');
  await field(item, 'gradient-to').fill('#000000');
  await item.getByRole('button', { name: /^Use these colours/ }).click();
  await expect(page.locator('#report-json')).toContainText('"gradient"');
  await expect(badge(item)).not.toHaveText('Not run');

  await field(item, 'gradient-to').fill('#00');
  await expectNotRun(page, [item]);
  await field(item, 'gradient-to').fill('#000');
  await expect(badge(item)).not.toHaveText('Not run');
});

test('a slow check does not leave the old pass beside a new colour', async ({ page }) => {
  const { first, second } = await twoPasses(page);
  await page.evaluate(() => {
    window.__delay = 4000;
  });
  await field(second, 'colour').fill('#eeeeee');
  await expect(badge(second)).toHaveText('Not run', { timeout: 3000 });
  // Area 1 has not changed, so its result is still right.
  await expect(badge(first)).toHaveText('Pass');
  await expect(overall(page)).toHaveText('Unverified');
  await expect(page.locator('#report-json')).toHaveText('');
  await expect(field(second, 'colour')).toBeFocused();
  await expect(page.locator('#report-json')).toContainText('#eeeeee');
});

test('going back to what was checked during a slow check shows its result', async ({ page }) => {
  const item = await onePass(page);
  await page.evaluate(() => {
    window.__delay = 2000;
  });
  await field(item, 'x').fill('15');
  await expect(badge(item)).toHaveText('Not run', { timeout: 1900 });
  await field(item, 'x').fill('20');
  await expect(badge(item)).toHaveText('Pass');
  await expect(summary(page)).toHaveText(ONE_PASS);
});

test('an area held during a drag does not keep its old pass', async ({ page }) => {
  const item = await onePass(page);
  await drawn(page).scrollIntoViewIfNeeded();
  const box = await canvasBox(page);
  const scale = box.width / 400;
  const at = (x, y) => [box.x + x * scale, box.y + y * scale];
  await page.mouse.move(...at(200, 45));
  await page.mouse.down();
  await page.mouse.move(...at(200, 95), { steps: 5 });
  await expectNotRun(page, [item]);
  // Back to where it was checked, so nothing has changed.
  await page.mouse.move(...at(200, 45), { steps: 5 });
  await page.mouse.up();
  await expect(field(item, 'y')).toHaveValue('15');
  await expect(badge(item)).toHaveText('Pass');
});

test('deleting the last area leaves no pass', async ({ page }) => {
  const item = await onePass(page);
  await forget(page);
  await item.getByRole('button', { name: 'Delete Area 1' }).click();
  await expect(overall(page)).toHaveText('Not run');
  await expect(summary(page)).toHaveText('No areas yet.');
  // Not even for a moment.
  expect((await said(page)).filter((text) => /pass/i.test(text))).toEqual([]);
});

test('an image that cannot be read is never checked with the last image', async ({ page }) => {
  await onePass(page);
  const worker = page.workers().find((each) => each.url().includes('core-worker'));
  await worker.evaluate(() => {
    OffscreenCanvas.prototype.getContext = () => null;
  });
  await page.setInputFiles('#file', await barsFile(page, 'second.png'));
  await expect(page.locator('#image-status')).toContainText('second.png');
  const item = await addArea(page);
  await setAreaFields(item, { ...FIRST, colour: '#000000' });
  await page.waitForTimeout(1300);
  await expectNotRun(page, [item]);
  await expect(page.getByRole('alert')).toContainText('Could not read the image');
});

test('the heatmap shows nothing from the old report', async ({ page }) => {
  // White on #e8e8e8 is about 1.2:1 in the right half, a fail, so it has heat.
  await loadFixture(page);
  const left = await addArea(page);
  await setAreaFields(left, { x: 0, y: 0, width: 100, height: 200, colour: '#ffffff' });
  const right = await addArea(page);
  await setAreaFields(right, { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' });
  await expect(badge(right)).toHaveText('Fail');
  expect(await heatPixels(page)).toBeGreaterThan(0);

  await field(right, 'x').fill('50');
  await expect(page.getByRole('alert')).toHaveText(OVERLAP);
  await expectNotRun(page, [left, right]);
  expect(await heatPixels(page)).toBe(0);
});

test('results return when the check works again, and focus stays', async ({ page }) => {
  const { first, second } = await twoPasses(page);
  const top = field(second, 'y');
  await top.fill('40');
  await expectNotRun(page, [first, second]);
  await top.fill('115');
  await expect(badge(first)).toHaveText('Pass');
  await expect(badge(second)).toHaveText('Pass');
  await expect(second.locator('.area-ratio')).toHaveText('21.00:1');
  await expect(second.locator('.area-stats')).toHaveCount(1);
  await expect(summary(page)).toHaveText(TWO_PASS);
  await expect(overall(page)).toHaveText('Pass');
  await expect(page.locator('#error')).toBeEmpty();
  await expect(top).toBeFocused();
});

test('losing a result does not move the field being edited', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const { second } = await twoPasses(page);
  for (const [name, value] of [
    ['colour', '#12'],
    ['y', '40'],
  ]) {
    const input = field(second, name);
    await input.focus();
    const before = await input.boundingBox();
    await input.fill(value);
    await expect(badge(second)).toHaveText('Not run');
    const after = await input.boundingBox();
    expect(Math.abs(after.y - before.y), name).toBeLessThan(1);
  }
});

test('a loss caused by the user is said at once, and once', async ({ page }) => {
  const { second } = await twoPasses(page);
  await page.waitForTimeout(1000);
  await forget(page);
  await field(second, 'y').fill('40');
  await expect(overall(page)).toHaveText('Not run');
  // In the same moment, not after the two seconds an automatic step waits.
  expect(await said(page)).toEqual([`Not run ${WAITING}`]);
  await page.waitForTimeout(3000);
  expect(await said(page)).toEqual([`Not run ${WAITING}`]);
});

test('a loss caused by an automatic estimate is said later, with the estimate', async ({
  page,
}) => {
  const first = await onePass(page);
  // No colour yet, so it is not measured and may lie over Area 1.
  const second = await addArea(page);
  await setAreaFields(second, { ...SECOND });
  await field(second, 'y').fill('40');
  await page.waitForTimeout(3500);
  await expect(badge(first)).toHaveText('Pass');
  await setStubEstimate(page, BLACK);
  await forget(page);
  await page.locator('#area-boxes .area-box[data-area-id="2"]').focus();
  await page.keyboard.press('ArrowLeft');

  await expect(page.getByRole('alert')).toHaveText(OVERLAP);
  await expectNotRun(page, [first, second]);
  const moved = 'Area 2 changed. Width 360, height 60, position x 19, y 40.';
  expect(await said(page)).toEqual([moved]);
  await expect
    .poll(() => said(page))
    .toEqual([
      moved,
      `Area 2: text colour estimated #000000. Result: Not run. ${WAITING}`,
    ]);
  await page.waitForTimeout(3000);
  expect(await said(page)).toHaveLength(2);
});

test('focus inside figures that go moves to the area row', async ({ page }) => {
  const { first } = await twoPasses(page);
  await openArea(first);
  await openAreaSection(first, 'measurements');
  // A setting changed from outside the page's focus, as an automatic step does.
  await first.locator('.area-measurements > summary').focus();
  await page.locator('#max-failing-pct').evaluate((input) => {
    input.value = '200';
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await expect(badge(first)).toHaveText('Not run');
  await expect(first.locator('.area-select')).toBeFocused();
});

for (const moves of [false, true]) {
  test(`after a slow check focus ${moves ? 'stays where the user went' : 'returns to the figures'}`, async ({
    page,
  }) => {
    const item = await onePass(page);
    await openAreaSection(item, 'measurements');
    const section = item.locator('.area-measurements > summary');
    await section.focus();
    await page.evaluate(() => {
      window.__delay = 2500;
      const input = document.querySelector('#area-list [data-field="x"]');
      input.value = '15';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await expect(badge(item)).toHaveText('Not run', { timeout: 2000 });
    await expect(item.locator('.area-select')).toBeFocused();
    if (moves) {
      await field(item, 'outlined').focus();
    }
    await expect(badge(item)).toHaveText('Pass');
    await expect(moves ? field(item, 'outlined') : section).toBeFocused();
  });
}

for (const { width, media } of [
  { width: 1440, media: { colorScheme: 'light' } },
  { width: 390, media: { colorScheme: 'dark' } },
  { width: 320, media: { forcedColors: 'active' } },
]) {
  test(`the not run state has no violations at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.emulateMedia(media);
    const { first, second } = await twoPasses(page);
    await field(second, 'y').fill('40');
    await expectNotRun(page, [first, second]);
    const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(results.violations).toEqual([]);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth),
    ).toBeLessThanOrEqual(0);
  });
}
