// Why an area has no result, in the numbers shown on the page.
//
// The image is black bars on white, so a typed black is 21:1, a pass. Expected
// texts and numbers are written by hand.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { barsFile, loadBars } from './bars.js';
import { setStubEstimate } from './estimate-stub.js';
import {
  addArea,
  openArea,
  openMore,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const BLACK = {
  colour: '#000000',
  confidence: 'high',
  score: 1,
  runner_up: 0,
  candidates: [{ colour: '#000000', score: 1 }],
};
const ROWS = [
  { x: 20, y: 15, width: 360, height: 60 },
  { x: 20, y: 115, width: 360, height: 60 },
  { x: 20, y: 215, width: 360, height: 60 },
];
const HOW_TO_FIX =
  'Move or resize one of them so their boxes do not share any pixels.';
const WAITING = 'Waiting for a valid result.';
const NOT_VALID = 'Not checked: the colour is not valid.';

const row = (item) => item.locator('.area-select');
const badge = (item) => item.locator('.area-select .badge');
const field = (item, name) => item.locator(`[data-field="${name}"]`);
const overall = (page) => page.locator('#status-badge');
const alert = (page) => page.getByRole('alert');
const said = (page) => page.evaluate(() => window.__said);
const forget = (page) =>
  page.evaluate(() => {
    window.__said = [];
  });

/** Three areas, one on each row of bars. Those in `unset` get no colour. */
async function trio(page, { unset = [] } = {}) {
  await loadBars(page);
  const items = [];
  for (const [at, box] of ROWS.entries()) {
    const item = await addArea(page);
    await setAreaFields(
      item,
      unset.includes(at + 1) ? box : { ...box, colour: '#000000' },
    );
    items.push(item);
  }
  for (const [at, item] of items.entries()) {
    await expect(badge(item)).toHaveText(unset.includes(at + 1) ? 'Unverified' : 'Pass');
  }
  return items;
}

/** The reason is shown once, and is the description of the area's row. */
async function expectReason(item, text) {
  await expect(badge(item)).toHaveText('Not run');
  await expect(badge(item).locator('svg, img')).toHaveCount(0);
  await expect(row(item)).toHaveAccessibleDescription(text);
  await expect(item.getByText(text, { exact: true }).filter({ visible: true })).toHaveCount(1);
  await expect(item.getByText('No result yet.')).toHaveCount(0);
}

async function expectNoReason(item) {
  await expect(row(item)).toHaveAccessibleDescription('');
  await expect(item.getByText(/^Not checked/)).toHaveCount(0);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('overlap: the two areas and every other area say why', async ({ page }) => {
  const [first, second, third] = await trio(page);
  await field(third, 'y').fill('140');
  await expect(alert(page)).toHaveText(`Areas 2 and 3 overlap. ${HOW_TO_FIX}`);
  await expectReason(first, 'Not checked while Areas 2 and 3 overlap.');
  await expectReason(second, 'Not checked: Areas 2 and 3 overlap.');
  await expectReason(third, 'Not checked: Areas 2 and 3 overlap.');
  await expect(page.locator('#status-summary')).toHaveText(WAITING);

  // The same on an open card that the focus is not in.
  await openArea(first);
  await expectReason(first, 'Not checked while Areas 2 and 3 overlap.');

  await openArea(third);
  await field(third, 'y').fill('215');
  for (const item of [first, second, third]) {
    await expect(badge(item)).toHaveText('Pass');
    await expectNoReason(item);
  }
});

test('overlap: the numbers are those on the page when an area has no colour', async ({
  page,
}) => {
  const [first, second, third] = await trio(page, { unset: [1] });
  await field(third, 'y').fill('140');
  await expect(alert(page)).toHaveText(`Areas 2 and 3 overlap. ${HOW_TO_FIX}`);
  await expectReason(second, 'Not checked: Areas 2 and 3 overlap.');
  await expectReason(third, 'Not checked: Areas 2 and 3 overlap.');
  // An area with no colour keeps its own wording.
  await expect(badge(first)).toHaveText('Unverified');
  await expectNoReason(first);
  await openArea(first);
  await expect(first.locator('.area-result')).toHaveText(
    'Set the text colour for Area 1 to check it.',
  );

  // Nothing that is checked changes here, only the numbers.
  await first.getByRole('button', { name: 'Delete Area 1' }).click();
  await expect(alert(page)).toHaveText(`Areas 1 and 2 overlap. ${HOW_TO_FIX}`);
  const items = page.locator('#area-list > li');
  await expect(items).toHaveCount(2);
  await expectReason(items.nth(0), 'Not checked: Areas 1 and 2 overlap.');
  await expectReason(items.nth(1), 'Not checked: Areas 1 and 2 overlap.');
});

for (const { id, value, name } of [
  { id: 'text-tolerance', value: '300', name: 'Text tolerance (per channel)' },
  { id: 'edge-radius', value: '-1', name: 'Edge radius (px)' },
  { id: 'max-failing-pct', value: '200', name: 'Max failing (%)' },
  { id: 'max-text-share', value: '2', name: 'Max text share (0–1)' },
]) {
  test(`a setting out of range: ${id}`, async ({ page }) => {
    const items = await trio(page);
    await openMore(page, 'more-advanced');
    const input = page.locator(`#${id}`);
    const good = await input.inputValue();
    await input.fill(value);
    for (const item of items) {
      await expectReason(item, `Not checked: ${name} is out of range.`);
    }
    await input.fill(good);
    for (const item of items) {
      await expect(badge(item)).toHaveText('Pass');
      await expectNoReason(item);
    }
  });
}

test('a colour that is not valid: only its own area says so', async ({ page }) => {
  const [first, second] = await trio(page);
  await openArea(second);
  await page.waitForTimeout(1000);
  await forget(page);
  await field(second, 'colour').fill('#12');
  await expectReason(second, NOT_VALID);
  await expect(badge(first)).toHaveText('Pass');
  await expectNoReason(first);
  // Said at once, and not again for each character.
  expect(await said(page)).toContain('Area 2 not checked: the colour is not valid.');
  await field(second, 'colour').fill('#1');
  await page.waitForTimeout(2500);
  const about = (await said(page)).filter((text) => text.includes('not valid'));
  expect(about).toEqual(['Area 2 not checked: the colour is not valid.']);

  await field(second, 'colour').fill('#000');
  await expect(badge(second)).toHaveText('Pass');
  await expectNoReason(second);
});

test('an invalid colour in an area that has none keeps its wording', async ({ page }) => {
  const [first] = await trio(page, { unset: [1] });
  await openArea(first);
  await field(first, 'colour').fill('#12');
  await expect(badge(first)).toHaveText('Unverified');
  await expectNoReason(first);
  await expect(first.locator('.area-result')).toHaveText(
    'Set the text colour for Area 1 to check it.',
  );
});

test('the image could not be read', async ({ page }) => {
  await loadBars(page);
  const worker = page.workers().find((each) => each.url().includes('core-worker'));
  await worker.evaluate(() => {
    OffscreenCanvas.prototype.getContext = () => null;
  });
  await page.setInputFiles('#file', await barsFile(page, 'second.png'));
  await expect(page.locator('#image-status')).toContainText('second.png');
  const item = await addArea(page);
  await setAreaFields(item, { ...ROWS[0], colour: '#000000' });
  await expectReason(item, 'Not checked: the image could not be read.');
});

test('a result that is only late gives no reason', async ({ page }) => {
  const [, , third] = await trio(page);
  await page.evaluate(() => {
    window.__delay = 2500;
  });
  await field(third, 'colour').fill('#080808');
  await expect(badge(third)).toHaveText('Not run', { timeout: 2000 });
  await expectNoReason(third);
  await expect(third.getByText('No result yet.')).toBeVisible();
  await expect(badge(third)).toHaveText('Pass');
});

test('a reason goes when its cause does, before a slow check ends', async ({ page }) => {
  const [first, , third] = await trio(page);
  await field(third, 'y').fill('140');
  await expectReason(first, 'Not checked while Areas 2 and 3 overlap.');
  await page.evaluate(() => {
    window.__delay = 2500;
  });
  await field(third, 'y').fill('215');
  await expect(badge(first)).toHaveText('Not run');
  await expectNoReason(first);
  await expectNoReason(third);
  await expect(badge(first)).toHaveText('Pass');
});

test('an overlap made by an automatic estimate is said later, with its reason', async ({
  page,
}) => {
  const [, , third] = await trio(page, { unset: [1, 3] });
  await field(third, 'y').fill('140');
  await page.waitForTimeout(3500);
  await setStubEstimate(page, BLACK);
  await forget(page);
  await page.locator('#area-boxes .area-box[data-area-id="3"]').focus();
  await page.keyboard.press('ArrowLeft');
  await expectReason(third, 'Not checked: Areas 2 and 3 overlap.');
  const moved = 'Area 3 changed. Width 360, height 60, position x 19, y 140.';
  expect(await said(page)).toEqual([moved]);
  await expect
    .poll(() => said(page))
    .toEqual([
      moved,
      `Area 3: text colour estimated #000000. Result: Not run. ${WAITING} Not checked: Areas 2 and 3 overlap.`,
    ]);
  await page.waitForTimeout(3000);
  expect(await said(page)).toHaveLength(2);
});

test('the headline says Pass only when every row has a current result', async ({ page }) => {
  await loadBars(page);
  // Checked on every frame, so a pass that shows for a moment counts too.
  await page.evaluate(() => {
    window.__wrong = [];
    const look = () => {
      const headline = document.getElementById('status-badge').textContent;
      const rows = [...document.querySelectorAll('#area-list .area-select .badge')].map(
        (each) => each.textContent,
      );
      if (headline === 'Pass' && !(rows.length > 0 && rows.every((text) => text === 'Pass'))) {
        window.__wrong.push(rows.join());
      }
      requestAnimationFrame(look);
    };
    look();
  });
  const items = page.locator('#area-list > li');
  /** `rows` are the badges, and `boxes` the "y colour" of what was checked. */
  const expectState = async (headline, rows, boxes) => {
    await expect(badge(page.locator('#area-list'))).toHaveText(rows);
    await expect(overall(page)).toHaveText(headline);
    await page.waitForTimeout(1300);
    await expect(badge(page.locator('#area-list'))).toHaveText(rows);
    await expect(overall(page)).toHaveText(headline);
    expect(await page.evaluate(() => window.__wrong)).toEqual([]);
    if (boxes) {
      const report = JSON.parse(await page.locator('#report-json').textContent());
      expect(report.areas.map(({ area, colour }) => `${area.y} ${colour}`)).toEqual(boxes);
    } else {
      await expect(page.locator('#report-json')).toHaveText('');
    }
  };

  const first = await addArea(page);
  await setAreaFields(first, { ...ROWS[0], colour: '#000000' });
  await expectState('Pass', ['Pass'], ['15 #000000']);

  const second = await addArea(page);
  await setAreaFields(second, ROWS[1]);
  await expectState('Unverified', ['Pass', 'Unverified'], ['15 #000000']);
  await field(second, 'colour').fill('#000000');
  await expectState('Pass', ['Pass', 'Pass'], ['15 #000000', '115 #000000']);

  await field(second, 'y').fill('40');
  await expectState('Not run', ['Not run', 'Not run'], null);
  await field(second, 'colour').fill('#12');
  await expectState('Not run', ['Not run', 'Not run'], null);
  await field(second, 'colour').fill('#000000');
  await expectState('Not run', ['Not run', 'Not run'], null);
  await field(second, 'y').fill('115');
  await expectState('Pass', ['Pass', 'Pass'], ['15 #000000', '115 #000000']);

  await field(second, 'colour').fill('#12');
  await expectState('Unverified', ['Pass', 'Not run'], null);
  await field(second, 'colour').fill('#000000');
  await expectState('Pass', ['Pass', 'Pass'], ['15 #000000', '115 #000000']);

  await field(second, 'y').fill('40');
  await expectState('Not run', ['Not run', 'Not run'], null);
  await items.nth(0).locator('.area-select').click();
  await items.nth(0).getByRole('button', { name: 'Delete Area 1' }).click();
  await expectState('Pass', ['Pass'], ['40 #000000']);
});

for (const { width, media } of [
  { width: 1440, media: { colorScheme: 'light' } },
  { width: 390, media: { colorScheme: 'dark' } },
  { width: 320, media: { forcedColors: 'active' } },
]) {
  test(`the reasons fit and the field being edited stays at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.emulateMedia(media);
    const [first, second, third] = await trio(page);
    const input = field(third, 'y');
    await input.focus();
    const before = await input.boundingBox();
    await input.fill('140');
    await expectReason(first, 'Not checked while Areas 2 and 3 overlap.');
    await expectReason(second, 'Not checked: Areas 2 and 3 overlap.');
    await expectReason(third, 'Not checked: Areas 2 and 3 overlap.');
    const after = await input.boundingBox();
    expect(Math.abs(after.y - before.y)).toBeLessThan(1);
    const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(results.violations).toEqual([]);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth),
    ).toBeLessThanOrEqual(0);
    for (const item of [first, second, third]) {
      const reason = item.getByText(/^Not checked/).filter({ visible: true });
      expect(
        await reason.evaluate((each) => each.scrollWidth - each.clientWidth),
      ).toBeLessThanOrEqual(0);
    }
  });
}
