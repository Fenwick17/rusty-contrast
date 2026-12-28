import { expect, test } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import AxeBuilder from '@axe-core/playwright';

import {
  addArea,
  areaItem,
  loadImage,
  openArea,
  openMoreMenu,
  readReport,
  repoRoot,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';
import { useStubEstimate } from './estimate-stub.js';

const REAL_DIR = path.join(repoRoot, 'tests/corpus/real');

/** Load a corpus photo with its labelled lines and the given text colour. */
async function loadLines(page, testInfo, name, colour) {
  const saved = JSON.parse(
    fs.readFileSync(path.join(REAL_DIR, `${name}.areas.json`), 'utf8'),
  );
  saved.settings = {};
  for (const area of saved.areas) {
    area.colour = colour;
  }
  const file = testInfo.outputPath('lines.areas.json');
  fs.writeFileSync(file, JSON.stringify(saved));
  await loadImage(page, path.join(REAL_DIR, name), '1280x720');
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await openArea(areaItem(page));
}

// The messages for marked text that is not confirmed.
const CANNOT_SEE =
  'This page cannot see the effect, so it cannot confirm the result. Check by eye that';
const fillFails = (colour) =>
  `On its own, ${colour} does not have enough contrast with the picture. ${CANNOT_SEE} the effect goes all the way round every letter.`;
const fillPasses = (colour) =>
  `On its own, ${colour} has enough contrast with the picture. ${CANNOT_SEE} the text is easy to read.`;
const toConfirm = (colour) =>
  `On its own, ${colour} has enough contrast with the picture. Type or confirm the text colour so it can get a pass.`;

const outlineBox = (page, number = 1) =>
  page.getByRole('checkbox', {
    name: `This text has an outline, shadow or glow (Area ${number})`,
  });

// Both photos have a black outline. The fills are in tests/corpus/colours.toml.
for (const { name, colour, before, message } of [
  {
    name: 'photo-contrast-people-outline.jpg',
    colour: '#ff0101',
    before: 'Fail',
    message: fillFails('#ff0101'),
  },
  {
    name: 'photo-contrast-small.jpg',
    colour: '#fffdff',
    before: 'Pass',
    message: fillPasses('#fffdff'),
  },
]) {
  test(`outlined text that would ${before} cannot be confirmed`, async ({
    page,
  }, testInfo) => {
    await loadLines(page, testInfo, name, colour);
    const item = areaItem(page);
    const badge = item.locator('.area-select .badge');
    await expect(badge).toContainText(before);

    await outlineBox(page).focus();
    await page.keyboard.press('Space');
    await expect(badge).toContainText('Can’t confirm');
    await expect(outlineBox(page)).toBeFocused();
    await expect(item.locator('.area-unconfirmed')).toHaveText(message);
    await expect(page.locator('#status-summary')).toContainText('1 can’t confirm');
    const report = await readReport(page);
    expect(report.areas[0].status).toBe('unverified');
    expect(report.areas[1].reason).toBeUndefined();

    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations).toEqual([]);
    await saveScreenshot(page, `outlined-${before.toLowerCase()}`);

    await page.keyboard.press('Space');
    await expect(badge).toContainText(before);
    await expect(item.locator('.area-unconfirmed')).toHaveCount(0);
  });
}

test('the outline setting is saved and loaded', async ({ page }, testInfo) => {
  await loadLines(page, testInfo, 'photo-contrast-small.jpg', '#fffdff');
  await outlineBox(page).check();
  await openMoreMenu(page);
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save areas' }).click();
  const file = testInfo.outputPath('outlined.areas.json');
  await (await downloadPromise).saveAs(file);
  const saved = JSON.parse(fs.readFileSync(file, 'utf8'));
  expect(saved.areas.map((area) => area.outlined)).toEqual([true, undefined]);

  await page.reload();
  await loadImage(
    page,
    path.join(REAL_DIR, 'photo-contrast-small.jpg'),
    '1280x720',
  );
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await openArea(areaItem(page));
  await expect(outlineBox(page)).toBeChecked();
  await expect(areaItem(page).locator('.area-select .badge')).toContainText(
    'Can’t confirm',
  );
});

test('the checkbox keeps its size when its label wraps', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 320, height: 800 });
  await loadLines(page, testInfo, 'photo-contrast-small.jpg', '#fffdff');
  const box = await outlineBox(page).boundingBox();
  expect(box.width).toBeGreaterThanOrEqual(24);
  expect(box.height).toBeGreaterThanOrEqual(24);
});

const DEPENDS_ON_EFFECT =
  "Can't confirm: without its outline, shadow or glow, this text would not have enough contrast with the picture. Check by eye that the effect goes all the way round every letter.";
const BARS = { x: 28, y: 28, width: 132, height: 44, colour: '#ffffff' };

const PASSES =
  'Pass: the text colour has enough contrast with the picture at every distance checked from the letters, so the result does not depend on the outline, shadow or glow. Check by eye that the text is easy to read.';

const BLACK_OUTLINE = [['#000000', 5]];

/**
 * Load five white bars, 8 wide and 40 high, 30 apart, with bands of colour round
 * them, the widest first: a black outline of 5 px unless told otherwise. White is
 * 21:1 on black, 1.32:1 on #e0e0e0, 2.16:1 on #b0b0b0 and 10.36:1 on #404040.
 * The bars are 40 high, so distances up to 40 / 4 + 3 = 13 px are checked.
 * `across` is the width of a bar.
 */
async function loadBars(page, background, bands = BLACK_OUTLINE, across = 8) {
  await page.goto('/');
  const url = await page.evaluate(([fill, around, bar]) => {
    const canvas = document.createElement('canvas');
    canvas.width = 188;
    canvas.height = 100;
    const context = canvas.getContext('2d');
    context.fillStyle = fill;
    context.fillRect(0, 0, 188, 100);
    for (const [colour, wider] of [...around, ['#ffffff', 0]]) {
      context.fillStyle = colour;
      for (let x = 30; x < 180; x += 30) {
        context.fillRect(x - wider, 30 - wider, bar + 2 * wider, 40 + 2 * wider);
      }
    }
    return canvas.toDataURL('image/png');
  }, [background, bands, across]);
  await page.setInputFiles('#file', {
    name: 'bars.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 188x100');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
}

async function addBars(page, background, { bands, across, box = BARS } = {}) {
  await loadBars(page, background, bands, across);
  const item = await addArea(page);
  await setAreaFields(item, box);
  return item;
}

test('text that needs its outline says so, for the keyboard and a screen reader', async ({
  page,
}) => {
  const item = await addBars(page, '#e0e0e0');
  const message = item.locator('.area-unconfirmed');
  await outlineBox(page).focus();
  await page.keyboard.press('Space');

  await expect(message).toHaveText(DEPENDS_ON_EFFECT);
  await expect(message).toBeVisible();
  await expect(item.locator('.area-select .badge')).toHaveText(/Can.t confirm/);
  await expect(outlineBox(page)).toBeFocused();
  // Plain text, before the figures it is about.
  await expect(item.locator('[data-role="result"]:has(.area-unconfirmed) ~ .area-figures > .area-stats')).toHaveCount(1);
  expect(await message.evaluate((node) => node.tagName)).toBe('P');
  // Nothing new is announced.
  const live = page.locator('[aria-live], [role="status"], [role="alert"]');
  for (const text of await live.allTextContents()) {
    expect(text).not.toContain('without its outline');
  }
  // The saved report keeps its own words.
  const [area] = (await readReport(page)).areas;
  expect(area.depends_on_effect).toBe(true);
  expect(area.status).toBe('unverified');
  expect(area.message).toMatch(/^On its own, the text colour #ffffff/);

  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);

  // Leaving the outline out brings the verdict back, and the focus stays.
  await page.keyboard.press('Space');
  await expect(message).toHaveCount(0);
  await expect(outlineBox(page)).toBeFocused();
});

test('the message fits a 320 px viewport', async ({ page }) => {
  const item = await addBars(page, '#e0e0e0');
  await outlineBox(page).check();
  await page.setViewportSize({ width: 320, height: 800 });
  // The CI runner's font is wider than the one here.
  await page.addStyleTag({ content: '* { font-family: "DejaVu Sans" !important; }' });
  const message = item.locator('.area-unconfirmed');
  await expect(message).toHaveText(DEPENDS_ON_EFFECT);
  await message.scrollIntoViewIfNeeded();
  const { x, width } = await message.boundingBox();
  expect(x).toBeGreaterThanOrEqual(0);
  expect(x + width).toBeLessThanOrEqual(320);
  const [scroll, client] = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    document.documentElement.clientWidth,
  ]);
  expect(scroll).toBeLessThanOrEqual(client);
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);
  await saveScreenshot(page, 'outlined-depends-320');
});

test('focus stays on the area box when its result is drawn again', async ({ page }) => {
  const item = await addBars(page, '#e0e0e0');
  await outlineBox(page).check();
  const message = item.locator('.area-unconfirmed');
  await expect(message).toHaveText(DEPENDS_ON_EFFECT);
  const box = page.locator('.area-box').first();
  await box.focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => (await readReport(page)).areas[0].area.x).toBe(29);
  await expect(message).toHaveText(DEPENDS_ON_EFFECT);
  await expect(box).toBeFocused();
});

test('text that does not need its outline passes, for the keyboard and a screen reader', async ({
  page,
}) => {
  const item = await addBars(page, '#404040');
  const badge = item.locator('.area-select .badge');
  const ratio = item.locator('.area-select .area-ratio');
  const message = item.locator('.area-passed');
  await expect(badge).toContainText('Pass');
  // Between two bars 12 px are background and 6 px of the outline are measured,
  // so the middle value is the background's.
  await expect(ratio).toHaveText('10.36:1');
  await expect(message).toHaveCount(0);
  const live = page.locator('[aria-live], [role="status"], [role="alert"]');

  await outlineBox(page).focus();
  await page.keyboard.press('Space');
  await expect(message).toHaveText(PASSES);
  await expect(message).toBeVisible();
  await expect(badge).toContainText('Pass');
  await expect(ratio).toHaveText('10.36:1');
  await expect(item.locator('.area-unconfirmed')).toHaveCount(0);
  await expect(outlineBox(page)).toBeFocused();
  // Plain text, before the figures it is about.
  await expect(item.locator('[data-role="result"]:has(.area-passed) ~ .area-figures > .area-stats')).toHaveCount(1);
  expect(await message.evaluate((node) => node.tagName)).toBe('P');
  // Nothing new is announced.
  for (const text of await live.allTextContents()) {
    expect(text).not.toContain('every distance');
  }
  const [area] = (await readReport(page)).areas;
  expect(area.status).toBe('pass');
  expect(area.note).toBe('effect_not_needed');
  expect(area.reason).toBeUndefined();
  expect(area.depends_on_effect).toBeUndefined();
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);

  // The focus stays on the area box when its result is drawn again.
  const box = page.locator('.area-box').first();
  await box.focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => (await readReport(page)).areas[0].area.x).toBe(29);
  await expect(message).toHaveText(PASSES);
  await expect(box).toBeFocused();

  // Without the mark it is a pass like any other.
  await outlineBox(page).focus();
  await page.keyboard.press('Space');
  await expect(message).toHaveCount(0);
  await expect(badge).toContainText('Pass');
  await expect(outlineBox(page)).toBeFocused();
});

test('the pass message fits a 320 px viewport', async ({ page }) => {
  const item = await addBars(page, '#404040');
  await outlineBox(page).check();
  await page.setViewportSize({ width: 320, height: 800 });
  await page.addStyleTag({ content: '* { font-family: "DejaVu Sans" !important; }' });
  const message = item.locator('.area-passed');
  await expect(message).toHaveText(PASSES);
  await message.scrollIntoViewIfNeeded();
  const { x, width } = await message.boundingBox();
  expect(x).toBeGreaterThanOrEqual(0);
  expect(x + width).toBeLessThanOrEqual(320);
  const [scroll, client] = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    document.documentElement.clientWidth,
  ]);
  expect(scroll).toBeLessThanOrEqual(client);
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);
  await saveScreenshot(page, 'outlined-passes-320');
});

// The messages of today stay where there is no pass.
for (const { name, background, bands, box, plain } of [
  {
    // Every distance is 10.36:1, but most of a box of the whole picture is
    // #e0e0e0: the dark band is 156 x 68 of 188 x 100, so 43% fails.
    name: 'when the whole box does not agree',
    background: '#e0e0e0',
    bands: [['#404040', 14]],
    box: { x: 0, y: 0, width: 188, height: 100, colour: '#ffffff' },
    plain: 'Fail',
  },
  {
    // Every distance is 2.16:1. A FAIL is not given for text with an effect.
    name: 'for text that fails everywhere',
    background: '#b0b0b0',
    bands: [],
    plain: 'Fail',
  },
]) {
  test(`marked text cannot be confirmed ${name}`, async ({ page }) => {
    const item = await addBars(page, background, { bands, box });
    const badge = item.locator('.area-select .badge');
    await expect(badge).toContainText(plain);
    await outlineBox(page).check();
    await expect(badge).toContainText('Can’t confirm');
    await expect(item.locator('.area-unconfirmed')).toHaveText(fillFails('#ffffff'));
    await expect(item.locator('.area-passed')).toHaveCount(0);
    const [area] = (await readReport(page)).areas;
    expect(area.status).toBe('unverified');
    expect(area.failed).toBe(false);
    expect(area.depends_on_effect).toBeUndefined();
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations).toEqual([]);
  });
}

for (const [marker, name] of [
  ['colour_estimated', 'an estimated'],
  ['colour_suggested', 'a suggested'],
]) {
  test(`${name} colour gives no pass until the user types one`, async ({ page }, testInfo) => {
    await loadBars(page, '#404040');
    const file = testInfo.outputPath('marked.areas.json');
    const area = { ...BARS, [marker]: true, outlined: true };
    const image = { name: 'bars.png', width: 188, height: 100 };
    fs.writeFileSync(
      file,
      JSON.stringify({ schema_version: 1, image, settings: {}, areas: [area] }),
    );
    await page.setInputFiles('#load-areas', file);
    await page.getByRole('button', { name: 'Replace areas' }).click();
    const item = areaItem(page);
    await openArea(item);
    await expect(item.locator('.area-unconfirmed')).toHaveText(toConfirm('#ffffff'));
    await expect(item.locator('.area-select .badge')).toContainText('Can’t confirm');
    await setAreaFields(item, { colour: '#fffffe' });
    await expect(item.locator('.area-passed')).toHaveText(PASSES);
  });
}

test('an estimated colour keeps the other message', async ({ page }, testInfo) => {
  await loadBars(page, '#e0e0e0');
  const file = testInfo.outputPath('estimated.areas.json');
  const area = { ...BARS, colour_estimated: true, outlined: true };
  const image = { name: 'bars.png', width: 188, height: 100 };
  fs.writeFileSync(
    file,
    JSON.stringify({ schema_version: 1, image, settings: {}, areas: [area] }),
  );
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await openArea(areaItem(page));
  const message = areaItem(page).locator('.area-unconfirmed');
  await expect(message).toHaveText(fillFails('#ffffff'));
  // A colour the user types is their own.
  await setAreaFields(areaItem(page), { colour: '#fffffe' });
  await expect(message).toHaveText(DEPENDS_ON_EFFECT);
});

/** Load the bars with one area of an areas file, for the markers it can hold. */
async function loadMarkedBars(page, testInfo, { background = '#404040', across, ...area }) {
  await loadBars(page, background, undefined, across);
  const file = testInfo.outputPath('marked-bars.areas.json');
  const image = { name: 'bars.png', width: 188, height: 100 };
  fs.writeFileSync(
    file,
    JSON.stringify({ schema_version: 1, image, settings: {}, areas: [{ ...BARS, ...area }] }),
  );
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await openArea(areaItem(page));
  return areaItem(page);
}

async function expectAccessible(page) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations).toEqual([]);
}

async function expectNoSidewaysScroll(page) {
  const [scroll, client] = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    document.documentElement.clientWidth,
  ]);
  expect(scroll).toBeLessThanOrEqual(client);
}

test('a colour picked from the suggestions never passes for marked text', async ({ page }) => {
  // White is the letters and black the outline; both pass on #404040 or on each other.
  await useStubEstimate(page, {
    colour: '#ffffff',
    confidence: 'low',
    score: 0.1,
    runner_up: 0.09,
    candidates: [
      { colour: '#ffffff', score: 0.1 },
      { colour: '#000000', score: 0.09 },
    ],
  });
  await loadBars(page, '#404040');
  const item = await addArea(page);
  const { colour, ...box } = BARS;
  await setAreaFields(item, box);
  await outlineBox(page).check();
  await item.getByRole('button', { name: /option 1/ }).click();

  await expect(item.locator('[data-field="colour"]')).toHaveValue(colour);
  await expect(item.locator('.area-select .badge')).toContainText('Can’t confirm');
  await expect(item.locator('.area-unconfirmed')).toHaveText(toConfirm(colour));
  await expect(item.locator('.area-passed')).toHaveCount(0);
  expect((await readReport(page)).areas[0].status).toBe('unverified');

  // Confirmed, it is the user's colour.
  await confirmButton(item).click();
  await expect(item.locator('.area-passed')).toHaveText(PASSES);
});

// Bars 16 wide: 5 x 16 x 40 = 3,200 text pixels. They are 58.82% of a tight box
// of 136 x 40. A quarter of the letter height is 10 px: with that on each side
// the box is 156 x 60 and they are 34.18%.
const TIGHT = { x: 30, y: 30, width: 136, height: 40, colour: '#ffffff' };
const SHARE_REASON =
  'This colour covers 58.82% of the box (at most 40% may be covered), so it may be the background, not the text. ' +
  'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.';

test('marked text that only the 40% limit stops is told to draw a larger box, and that works', async ({
  page,
}) => {
  const item = await addBars(page, '#404040', { across: 16, box: TIGHT });
  await outlineBox(page).focus();
  await page.keyboard.press('Space');
  const row = item.locator('.area-select');
  const reason = item.locator(':scope > .area-reason');
  await expect(item.locator('.area-unconfirmed')).toHaveText(fillPasses('#ffffff'));
  await expect(reason).toHaveText(SHARE_REASON);
  await expect(reason).toBeVisible();
  await expect(row).toHaveAccessibleDescription(SHARE_REASON);
  await expect(row.locator('.badge')).toContainText('Can’t confirm');
  await expect(outlineBox(page)).toBeFocused();
  const live = page.locator('[aria-live], [role="status"], [role="alert"]');
  for (const text of await live.allTextContents()) {
    expect(text).not.toContain('Draw the box larger');
    expect(text).not.toContain('cannot see the effect');
  }
  // The second look changes nothing in the report.
  const report = await readReport(page);
  expect(report.settings.max_text_share).toBe(0.4);
  expect(report.areas).toHaveLength(1);
  expect(report.areas[0].status).toBe('unverified');
  expect(report.areas[0].reason).toBe('outlined_fill_passes');
  await expectAccessible(page);

  await page.setViewportSize({ width: 320, height: 800 });
  await page.addStyleTag({ content: '* { font-family: "DejaVu Sans" !important; }' });
  await expect(reason).toBeVisible();
  await expectNoSidewaysScroll(page);
  await expectAccessible(page);
  await saveScreenshot(page, 'outlined-share-320');

  await setAreaFields(item, { x: 20, y: 20 });
  await setAreaFields(item, { width: 156, height: 60 });
  await expect(item.locator('.area-passed')).toHaveText(PASSES);
  await expect(reason).toBeHidden();
  await expect(row).toHaveAccessibleDescription('');
});

test('marked text over the limit gets no such advice when something else stops it', async ({
  page,
}) => {
  // The black outline is 7 px wide and fills the gaps of 14 px, so all of the
  // tight box passes at 21:1. Further out white is 1.32:1 on #e0e0e0.
  const item = await addBars(page, '#e0e0e0', {
    bands: [['#000000', 7]],
    across: 16,
    box: TIGHT,
  });
  const reason = item.locator(':scope > .area-reason');
  // Not marked, the limit is the reason.
  await expect(reason).toHaveText(SHARE_REASON);
  await outlineBox(page).check();
  await expect(item.locator('.area-unconfirmed')).toHaveText(fillPasses('#ffffff'));
  await expect(reason).toBeHidden();
  await expect(item.locator('.area-select')).toHaveAccessibleDescription('');
  const [area] = (await readReport(page)).areas;
  expect(area.reason).toBe('outlined_fill_passes');
  expect(area.reliability).toBe('low');
});

const CONFIRM_HINT =
  'Confirm the estimated colour if it matches the letters. It is then checked as if you typed it.';
const confirmButton = (item) =>
  item.getByRole('button', { name: 'Confirm this colour (Area 1)' });

test('an estimated colour of marked text can be confirmed with the keyboard', async ({
  page,
}, testInfo) => {
  const item = await loadMarkedBars(page, testInfo, { colour_estimated: true, outlined: true });
  const button = confirmButton(item);
  const hint = item.locator('.area-confirm-hint');
  await expect(item.locator('.area-unconfirmed')).toHaveText(toConfirm('#ffffff'));
  await expect(hint).toHaveText(CONFIRM_HINT);
  await expect(button).toHaveAccessibleDescription(CONFIRM_HINT);
  // Read in order: the message, the hint, the button, the figures.
  await expect(
    item.locator('[data-role="result"]:has(.area-unconfirmed) + .area-controls:has(.area-confirm-hint + .confirm-colour) + .area-figures > .area-stats'),
  ).toHaveCount(1);
  await expectAccessible(page);

  // Shift+Tab reaches it from the checkbox below it, and drawing the result again keeps the focus.
  await outlineBox(page).focus();
  for (let i = 0; i < 6 && !(await button.evaluate((it) => it === document.activeElement)); i += 1) {
    await page.keyboard.press('Shift+Tab');
  }
  await expect(button).toBeFocused();
  await page.locator('#large-text').evaluate((input) => input.click());
  await expect.poll(async () => (await readReport(page)).settings.threshold).toBe(3);
  await expect(button).toBeFocused();
  const said = page.locator('#area-announcements');
  await expect(said).not.toContainText('confirm');

  await page.keyboard.press('Enter');
  await expect(item.locator('.area-passed')).toHaveText(PASSES);
  const field = item.locator('[data-field="colour"]');
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('#ffffff');
  await expect(said).toHaveText('Area 1 text colour confirmed as #ffffff.');
  await expect(button).toHaveCount(0);
  await expect(hint).toHaveCount(0);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
  await expect(outlineBox(page)).toBeChecked();
  await expectAccessible(page);
});

test('the confirm button and its hint fit a 320 px viewport', async ({ page }, testInfo) => {
  const item = await loadMarkedBars(page, testInfo, { colour_estimated: true, outlined: true });
  await page.setViewportSize({ width: 320, height: 800 });
  await page.addStyleTag({ content: '* { font-family: "DejaVu Sans" !important; }' });
  await expect(item.locator('.area-unconfirmed')).toHaveText(toConfirm('#ffffff'));
  for (const part of [
    item.locator('.area-unconfirmed'),
    confirmButton(item),
    item.locator('.area-confirm-hint'),
  ]) {
    await part.scrollIntoViewIfNeeded();
    const box = await part.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(320);
    expect(box.height).toBeGreaterThanOrEqual(24);
  }
  await expectNoSidewaysScroll(page);
  await expectAccessible(page);
  await saveScreenshot(page, 'outlined-confirm-320');
});

test('an estimate over the limit is confirmed first and then told to draw a larger box', async ({
  page,
}, testInfo) => {
  const item = await loadMarkedBars(page, testInfo, {
    ...TIGHT,
    across: 16,
    colour_estimated: true,
    outlined: true,
  });
  const reason = item.locator(':scope > .area-reason');
  await expect(confirmButton(item)).toBeVisible();
  await expect(reason).toBeHidden();
  await confirmButton(item).click();
  await expect(reason).toHaveText(SHARE_REASON);
});
