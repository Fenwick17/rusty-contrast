import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';

import { useStubDetector } from './detector-stub.js';
import { setStubEstimate, useStubEstimate } from './estimate-stub.js';
import {
  addArea,
  areaItem,
  findText,
  gradientLinesPath,
  loadImage,
  openAreaSection,
  openArea,
  openMoreMenu,
  readReport,
  repoRoot,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  textRowsFixturePath,
  waitForChecks,
} from './helpers.js';

// "Not right? Try #xxxxxx": the other possible text colour after a High
// estimate. The estimate is a stub, so every colour here is written by hand.

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const BOX = { x: 40, y: 30, width: 122, height: 24 };
const FIRST = '#fc0202';
const SECOND = '#282828';
const ESTIMATED = 'Estimated from the image. Check it.';
const CHOSEN = 'Chosen from a suggestion. Check it.';

function high(colour, candidates, more = {}) {
  return {
    colour,
    confidence: 'high',
    score: 0.2,
    runner_up: 0.05,
    candidates: candidates.map((candidate) => ({ colour: candidate, score: 0.1 })),
    reason: null,
    ...more,
  };
}
const TWO = high(FIRST, [FIRST, SECOND]);

const other = (item) => item.locator('[data-action="other-colour"]');
const field = (item) => item.locator('[data-field="colour"]');
const marker = (item) => item.locator('[data-role="colour-estimated"]');
const announced = (page) => page.locator('#area-announcements');
const offer = (item, colour) =>
  item.getByRole('button', { name: `Not right? Try ${colour} (Area 1)`, exact: true });

/** One settled box on a page whose estimates are stubbed. */
async function estimatedArea(page, estimate = TWO, box = BOX) {
  await useStubEstimate(page, estimate);
  await loadImage(page, textRowsFixturePath, '400x200');
  const item = await addArea(page);
  await setAreaFields(item, box);
  await waitForChecks(page);
  return item;
}

async function recordAnnouncements(page) {
  await page.evaluate(() => {
    window.__said = [];
    const region = document.getElementById('area-announcements');
    new MutationObserver(() => window.__said.push(region.textContent)).observe(
      region,
      { childList: true, characterData: true, subtree: true },
    );
  });
}
const said = (page) => page.evaluate(() => window.__said.filter((text) => text !== ''));

async function expectNoViolations(page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('a High estimate offers the other colour, and one click goes back', async ({ page }) => {
  const item = await estimatedArea(page);
  await expect(field(item)).toHaveValue(FIRST);
  await expect(marker(item)).toHaveText(ESTIMATED);
  await expect(offer(item, SECOND)).toBeVisible();
  await expect(offer(item, SECOND).locator('.colour-suggestion-chip')).toHaveCSS(
    'background-color',
    'rgb(40, 40, 40)',
  );
  await expect(offer(item, SECOND).locator('.colour-suggestion-chip')).toHaveAttribute(
    'aria-hidden',
    'true',
  );
  // The low-confidence group is not shown as well.
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();

  await offer(item, SECOND).click();
  await expect(field(item)).toHaveValue(SECOND);
  await expect(field(item)).toBeFocused();
  await expect(marker(item)).toHaveText(CHOSEN);
  await expect(announced(page)).toHaveText(
    'Area 1 text colour set to #282828 from a suggestion. Check it.',
    { timeout: 800 },
  );
  await expect.poll(async () => (await readReport(page)).areas[0].colour).toBe(SECOND);
  await expect(field(item)).toBeFocused();

  await offer(item, FIRST).click();
  await expect(field(item)).toHaveValue(FIRST);
  await expect(field(item)).toBeFocused();
  // It is the estimate again, with the checks of an estimate.
  await expect(marker(item)).toHaveText(ESTIMATED);
  await expect(announced(page)).toHaveText(
    'Area 1 text colour set back to #fc0202, estimated from the image. Check it.',
    { timeout: 800 },
  );
  await expect.poll(async () => (await readReport(page)).areas[0].colour).toBe(FIRST);
  await expect(offer(item, SECOND)).toBeVisible();
});

for (const [name, estimate] of [
  ['one candidate', high(FIRST, [FIRST])],
  ['no candidates', high(FIRST, [])],
  // Each channel is at most 12 away, so it is the same colour.
  ['a candidate that is the same colour', high(FIRST, ['#f00e0e', '#fc0202'])],
]) {
  test(`nothing is offered for High with ${name}`, async ({ page }) => {
    const item = await estimatedArea(page, estimate);
    await expect(field(item)).toHaveValue(FIRST);
    await expect(other(item)).toBeHidden();
  });
}

test('the offer is never the estimated colour itself', async ({ page }) => {
  // As on photo-text-cyan.jpg line 1: the finder's colour is the second candidate.
  const item = await estimatedArea(page, high('#00d7ff', ['#c8d1da', '#03d6fd']));
  await expect(offer(item, '#c8d1da')).toBeVisible();
});

test('a Low or None estimate has no "Not right?" button', async ({ page }) => {
  const low = { ...TWO, colour: SECOND, confidence: 'low' };
  const item = await estimatedArea(page, low);
  await expect(item.locator('.colour-suggestion')).toHaveCount(2);
  await expect(other(item)).toBeHidden();
  await item.locator('.colour-suggestion').first().click();
  await expect(marker(item)).toHaveText(CHOSEN);
  await expect(other(item)).toBeHidden();

  await field(item).fill('');
  await setStubEstimate(page, { ...TWO, colour: null, confidence: 'none', candidates: [] });
  await item.getByRole('button', { name: 'Estimate colour again for Area 1' }).click();
  await waitForChecks(page);
  await expect(other(item)).toBeHidden();
});

test('typing, picking or clearing the colour removes the offer', async ({ page }) => {
  const item = await estimatedArea(page);
  const again = item.getByRole('button', { name: 'Estimate colour again for Area 1' });
  for (const edit of [
    () => field(item).fill('#123456'),
    () => item.locator('[data-field="colour-picker"]').fill('#123456'),
    () => field(item).fill(''),
  ]) {
    await expect(other(item)).toBeVisible();
    await edit();
    await expect(other(item)).toBeHidden();
    await expect(marker(item)).toBeHidden();
    await again.click();
  }
  await expect(offer(item, SECOND)).toBeVisible();
});

test('moving the box after choosing keeps the colour and drops the old estimate', async ({
  page,
}) => {
  const item = await estimatedArea(page);
  await offer(item, SECOND).click();
  await item.locator('[data-field="x"]').fill('41');
  await expect(other(item)).toBeHidden();
  await waitForChecks(page);
  await expect(field(item)).toHaveValue(SECOND);
  await expect(marker(item)).toHaveText(CHOSEN);
  await expect(other(item)).toBeHidden();
});

test('a new offer for a moved box is not announced and keeps focus', async ({ page }) => {
  const item = await estimatedArea(page);
  await setStubEstimate(page, high(FIRST, [FIRST, '#0000ff']));
  const box = page.locator('.area-box').first();
  await box.focus();
  await recordAnnouncements(page);
  await page.keyboard.press('ArrowRight');
  await expect(offer(item, '#0000ff')).toBeVisible();
  await waitForChecks(page);
  await expect(box).toBeFocused();
  // The estimated colour did not change, so nothing is said about a colour.
  expect((await said(page)).join(' ')).not.toMatch(/colour|Not right/);
});

test('the button keeps focus when a new estimate and result arrive', async ({ page }) => {
  const item = await estimatedArea(page);
  await item.locator('[data-field="x"]').fill('41');
  await other(item).focus();
  await waitForChecks(page);
  await expect(offer(item, SECOND)).toBeFocused();
});

test('the offer works with the keyboard only', async ({ page }) => {
  const item = await estimatedArea(page);
  await field(item).focus();
  await page.keyboard.press('Tab');
  await expect(item.locator('[data-field="colour-picker"]')).toBeFocused();
  for (let press = 0; press < 6; press += 1) {
    if (await other(item).evaluate((node) => node === document.activeElement)) {
      break;
    }
    await page.keyboard.press('Tab');
  }
  await expect(other(item)).toBeFocused();
  const outline = await other(item).evaluate((node) => {
    const { outlineStyle, outlineWidth } = getComputedStyle(node);
    return [outlineStyle, Number.parseFloat(outlineWidth)];
  });
  expect(outline[0]).not.toBe('none');
  expect(outline[1]).toBeGreaterThanOrEqual(2);
  await page.keyboard.press('Enter');
  await expect(field(item)).toHaveValue(SECOND);
  await expect(field(item)).toBeFocused();
});

test('found lines offer the other colour too', async ({ page }) => {
  await useStubEstimate(page, TWO);
  await useStubDetector(page, { status: 'ready', boxes: [BOX] });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  const item = areaItem(page);
  await openArea(item);
  await expect(field(item)).toHaveValue(FIRST);
  await expect(offer(item, SECOND)).toBeVisible();
});

test('no single colour is offered beside a gradient', async ({ page }) => {
  // The real estimator, on yellow to orange letters (see gradient-found.spec.js).
  // Its other candidate is the orange end of the same gradient.
  await loadImage(page, gradientLinesPath, '400x300');
  const item = await addArea(page);
  await setAreaFields(item, { x: 90, y: 10, width: 180, height: 80 });
  await expect(item.locator('[data-role="gradient-found"]')).toBeVisible();
  await waitForChecks(page);
  await expect(other(item)).toBeHidden();

  // As one colour it is an ordinary estimate, so the other one is offered.
  await item.locator('.area-gradient > summary').click();
  await item.locator('[data-action="one-colour"]').click();
  await expect(other(item)).toBeVisible();
});

test('a chosen colour is saved as suggested and the first one as estimated', async ({
  page,
}, testInfo) => {
  const item = await estimatedArea(page);
  const save = async (name) => {
    const downloading = page.waitForEvent('download');
    await openMoreMenu(page);
    await page.getByRole('button', { name: 'Save areas' }).click();
    const file = testInfo.outputPath(name);
    await (await downloading).saveAs(file);
    return JSON.parse(fs.readFileSync(file, 'utf8')).areas;
  };
  await offer(item, SECOND).click();
  expect(await save('chosen.json')).toEqual([
    { ...BOX, colour: SECOND, colour_suggested: true },
  ]);
  await offer(item, FIRST).click();
  expect(await save('back.json')).toEqual([
    { ...BOX, colour: FIRST, colour_estimated: true },
  ]);
});

test('neither colour gives a pass on text marked as outlined', async ({ page }) => {
  // White bars with a black outline on #404040, as in outlined-text.spec.js: a
  // typed white passes at every distance.
  await useStubEstimate(page, high('#e0e0e0', ['#e0e0e0', '#ffffff']));
  await page.goto('/');
  const bars = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 188;
    canvas.height = 100;
    const context = canvas.getContext('2d');
    context.fillStyle = '#404040';
    context.fillRect(0, 0, 188, 100);
    for (const [colour, wider] of [['#000000', 5], ['#ffffff', 0]]) {
      context.fillStyle = colour;
      for (let x = 30; x < 180; x += 30) {
        context.fillRect(x - wider, 30 - wider, 8 + 2 * wider, 40 + 2 * wider);
      }
    }
    return canvas.toDataURL('image/png').split(',')[1];
  });
  await page.setInputFiles('#file', {
    name: 'bars.png',
    mimeType: 'image/png',
    buffer: Buffer.from(bars, 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 188x100');
  const item = await addArea(page);
  await setAreaFields(item, { x: 28, y: 28, width: 132, height: 44 });
  await waitForChecks(page);
  await item.locator('[data-field="outlined"]').check();
  const badge = item.locator('.area-select .badge');

  await offer(item, '#ffffff').click();
  await waitForChecks(page);
  await expect(badge).toContainText('Can’t confirm');
  await expect(item.locator('.area-passed')).toHaveCount(0);

  await offer(item, '#e0e0e0').click();
  await waitForChecks(page);
  await expect(badge).toContainText('Can’t confirm');
  await expect(item.locator('.area-passed')).toHaveCount(0);

  // The same white passes once the user types it.
  await field(item).fill('#ffffff');
  await expect(badge).toContainText('Pass');
});

for (const width of [1440, 390, 320]) {
  test(`the offer is one line, large enough and accessible at ${width} px`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    await page.setViewportSize({ width, height: 900 });
    const item = await estimatedArea(page);
    for (const colour of [SECOND, FIRST]) {
      const { height } = await offer(item, colour).boundingBox();
      expect(height).toBeGreaterThanOrEqual(44);
      // Two lines of text and the padding would be taller than this.
      expect(height).toBeLessThan(50);
      await expectNoViolations(page);
      await offer(item, colour).click();
      await waitForChecks(page);
    }
    // The fonts on GitHub are wider than here.
    await page.addStyleTag({
      content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
    });
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });
}

test('photo-contrast-people line 1 offers the pale second candidate', async ({ page }) => {
  // The real estimator: red #ff0101 is the truth in colours.toml, and the other
  // strong colour in the box is the pale sky behind it.
  await loadImage(
    page,
    path.join(repoRoot, 'tests/corpus/real/photo-contrast-people.jpg'),
    '1280x720',
  );
  const item = await addArea(page);
  await setAreaFields(item, { x: 239, y: 138, width: 352, height: 116 });
  await waitForChecks(page);
  await openAreaSection(item, 'position');
  await expect(other(item)).toBeVisible();
  const [red, green, blue] = (await other(item).locator('.colour-suggestion-chip').evaluate(
    (node) => getComputedStyle(node).backgroundColor,
  )).match(/\d+/g).map(Number);
  expect(Math.min(red, green, blue)).toBeGreaterThan(200);
});
