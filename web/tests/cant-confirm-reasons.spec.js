import { expect, test } from '@playwright/test';
import path from 'node:path';
import AxeBuilder from '@axe-core/playwright';

import {
  addArea,
  fixturePath,
  gradientLinesPath,
  loadImage,
  readReport,
  repoRoot,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const TOO_CLOSE =
  'None of the background next to the text is below 4.5:1, but more than 5% of it is only just above. ' +
  'The text colour is estimated from the image, so this is too close to call. ' +
  'Increase the contrast a little, or check the text by eye.';

// White on #767676 is 4.54:1 (published value): above 4.5:1, and all of it is
// under 4.95:1, which an estimated colour must reach.
// Five bars, 16 wide and 40 high, every 30 px from x 10, y 10.
const BARS = { width: 156, height: 60 };
// 5 x 16 x 40 = 3,200 text pixels. In 150 x 54 = 8,100 they are 39.51% of the
// box; in 136 x 40 = 5,440 they are 58.82%.
const ROOMY = { x: 3, y: 3, width: 150, height: 54 };
const TIGHT = { x: 10, y: 10, width: 136, height: 40 };
const SHARE_REASON =
  'This colour covers 58.82% of the box (at most 40% may be covered), so it may be the background, not the text. ' +
  'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.';

async function loadBars(page) {
  await page.goto('/');
  const url = await page.evaluate(({ width, height }) => {
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    context.fillStyle = '#767676';
    context.fillRect(0, 0, width, height);
    context.fillStyle = '#ffffff';
    for (let x = 10; x < 140; x += 30) {
      context.fillRect(x, 10, 16, 40);
    }
    return canvas.toDataURL('image/png');
  }, BARS);
  await page.setInputFiles('#file', {
    name: 'bars.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 156x60');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
}

/** The bars in a roomy box, with the colour the page estimates. */
async function tooClose(page) {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, ROOMY);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expect(item.locator('.area-select .badge')).toHaveText(/Can’t confirm/);
  return item;
}

async function expectNoViolations(page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

// The wording must never change a result. The boxes, statuses and ratios are
// those of the other specs: explain-results, gradient-text and the bars above.
const SHARE_FIXTURE = 'tests/fixtures/generated/flat_white_text_on_e8e8e8_400x200.png';
const HALF = { y: 0, width: 200, height: 200, colour: '#ffffff' };
const LINE = { x: 90, width: 180, height: 80 };
for (const { name, image, size, box, status, reason, badge, typical } of [
  { name: 'white on navy', image: fixturePath, size: '400x200', box: { ...HALF, x: 0 }, status: 'pass', badge: 'Pass', typical: '11.50:1' },
  { name: 'white on light blue', image: fixturePath, size: '400x200', box: { ...HALF, x: 200 }, status: 'fail', badge: 'Fail', typical: '2.01:1' },
  { name: 'a typed colour over the limit', image: path.join(repoRoot, SHARE_FIXTURE), size: '400x200', box: { ...HALF, x: 0, width: 400 }, status: 'unverified', badge: 'Can’t confirm', typical: '21.00:1' },
  { name: 'a readable gradient', image: gradientLinesPath, size: '400x300', box: { ...LINE, y: 10 }, status: 'pass', badge: 'Pass' },
  { name: 'a fading gradient', image: gradientLinesPath, size: '400x300', box: { ...LINE, y: 110 }, status: 'fail', badge: 'Fail' },
  { name: 'a steep gradient', image: gradientLinesPath, size: '400x300', box: { ...LINE, y: 210 }, status: 'unverified', reason: 'steep_gradient', badge: 'Can’t confirm' },
  { name: 'close bars, estimated', box: ROOMY, status: 'unverified', reason: 'too_close_to_call', badge: 'Can’t confirm', typical: '4.54:1' },
  { name: 'close bars, typed', box: { ...ROOMY, colour: '#ffffff' }, status: 'pass', badge: 'Pass', typical: '4.54:1' },
  { name: 'close bars, typed in a tight box', box: { ...TIGHT, colour: '#ffffff' }, status: 'unverified', badge: 'Can’t confirm', typical: '4.54:1' },
]) {
  test(`the result stays the same: ${name}`, async ({ page }) => {
    await (image ? loadImage(page, image, size) : loadBars(page));
    const item = await addArea(page);
    await setAreaFields(item, box);
    await waitForChecks(page);
    await expect(item.locator('.area-select .badge')).toContainText(badge);
    if (typical) {
      await expect(item.locator('.area-select .area-ratio')).toHaveText(typical);
    }
    const [area] = (await readReport(page)).areas;
    expect(area.status).toBe(status);
    expect(area.reason ?? undefined).toBe(reason);
  });
}

test('a result too close to call says what was measured and promises nothing', async ({
  page,
}) => {
  const item = await tooClose(page);
  const message = item.locator('.area-unconfirmed');
  await expect(message).toHaveText(TOO_CLOSE);
  await expect(message).toBeVisible();
  await expect(item).not.toContainText('to get a result');
  await expectNoViolations(page);
});

test('the text-share limit asks for a larger box, and a larger box works', async ({
  page,
}) => {
  await loadBars(page);
  const item = await addArea(page);
  await setAreaFields(item, { ...TIGHT, colour: '#ffffff' });
  const row = item.locator('.area-select');
  await expect(item.locator(':scope > .area-reason')).toHaveText(SHARE_REASON);
  await expect(row).toHaveAccessibleDescription(SHARE_REASON);
  await expectNoViolations(page);

  await setAreaFields(item, { x: 3, y: 3 });
  await setAreaFields(item, { width: 150, height: 54 });
  await expect(row.locator('.badge')).toHaveText(/Pass/);
  await expect(row).toHaveAccessibleDescription('');
});

test('with the keyboard: the message stays, focus stays and nothing new is announced', async ({
  page,
}) => {
  const item = await tooClose(page);
  await waitForChecks(page);
  const announced = await page.locator('#area-announcements').textContent();
  expect(announced).not.toContain('too close to call');

  const row = item.locator('.area-select');
  await row.focus();
  await page.keyboard.press('Enter');
  await expect(row).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Enter');
  await expect(row).toHaveAttribute('aria-expanded', 'true');
  await expect(row).toBeFocused();
  await expect(item.locator('.area-unconfirmed')).toHaveText(TOO_CLOSE);
  await expect(page.locator('#area-announcements')).toHaveText(announced);
});

test('at 320 px both messages wrap without sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const overflow = () =>
    page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
  const item = await tooClose(page);
  // The CI runner's font is wider than the one here.
  await page.addStyleTag({ content: '* { font-family: "DejaVu Sans" !important; }' });
  await expect(item.locator('.area-unconfirmed')).toHaveText(TOO_CLOSE);
  expect(await overflow()).toBeLessThanOrEqual(0);

  await setAreaFields(item, { ...TIGHT, colour: '#ffffff' });
  await expect(item.locator(':scope > .area-reason')).toHaveText(SHARE_REASON);
  expect(await overflow()).toBeLessThanOrEqual(0);
  await expectNoViolations(page);
});
