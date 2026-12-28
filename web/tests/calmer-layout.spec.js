import fs from 'node:fs';

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { useStubDetector } from './detector-stub.js';
import {
  addArea,
  openAreaSection,
  areaItem,
  findText,
  fixturePath,
  loadFixture,
  loadImage,
  openMoreMenu,
  photoFixturePath,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  textRowsFixturePath,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

// As in area-rows.spec.js: white is 11.50:1 on the left and 2.01:1 on the right.
const LEFT = { x: 0, y: 0, width: 200, height: 200, colour: '#ffffff' };
const RIGHT = { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' };

const more = (page) => page.getByRole('button', { name: 'More', exact: true });
const menu = (page) => page.locator('#more-menu');
const row = (item) => item.locator('.area-select');

async function expectNoViolations(page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations).toEqual([]);
}

async function expectNoSidewaysScroll(page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
}

async function addLeftAndRight(page) {
  await loadFixture(page);
  const left = await addArea(page);
  await setAreaFields(left, LEFT);
  const right = await addArea(page);
  await setAreaFields(right, RIGHT);
  await expect(left.locator('.badge')).toContainText('Pass');
  await expect(right.locator('.badge')).toContainText('Fail');
  return { left, right };
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

test('the More menu opens and closes with the keyboard', async ({ page }) => {
  await loadFixture(page);
  await expect(more(page)).toHaveAttribute('aria-expanded', 'false');
  await expect(menu(page)).toBeHidden();

  await more(page).focus();
  await page.keyboard.press('Enter');
  await expect(more(page)).toHaveAttribute('aria-expanded', 'true');
  await expect(menu(page)).toBeVisible();
  await expect(more(page)).toBeFocused();

  // The actions follow the button. "Remove model" is off without a model.
  for (const id of ['find-text-classical', 'save-areas', 'load-areas']) {
    await page.keyboard.press('Tab');
    await expect(page.locator(`#${id}`)).toBeFocused();
  }
  await expect(menu(page).getByRole('button', { name: 'Remove model' })).toBeDisabled();

  await page.keyboard.press('Escape');
  await expect(menu(page)).toBeHidden();
  await expect(more(page)).toHaveAttribute('aria-expanded', 'false');
  await expect(more(page)).toBeFocused();

  // Tabbing past the end closes it and does not hold the focus.
  await page.keyboard.press('Space');
  for (let i = 0; i < 4; i += 1) {
    await page.keyboard.press('Tab');
  }
  await expect(menu(page)).toBeHidden();
  await expect(more(page)).not.toBeFocused();
  expect(await page.evaluate(() => document.activeElement !== document.body)).toBe(true);
});

test('the More menu closes on a click elsewhere and after an action', async ({ page }) => {
  await loadFixture(page);
  await openMoreMenu(page);
  await page.locator('h1').click();
  await expect(menu(page)).toBeHidden();

  await openMoreMenu(page);
  const download = page.waitForEvent('download');
  await menu(page).getByRole('button', { name: 'Save areas' }).click();
  await download;
  await expect(menu(page)).toBeHidden();
  await expect(more(page)).toBeFocused();
  await expect(page.locator('#area-announcements')).toHaveText('Saved 0 areas');
});

test('the model can be removed from the menu and from the footer', async ({ page }) => {
  await useStubDetector(page, { status: 'ready' });
  await loadImage(page, photoFixturePath, '400x200');
  const status = page.locator('#detector-status');
  const footer = page.getByRole('contentinfo');
  await openMoreMenu(page);
  await menu(page).getByRole('button', { name: 'Remove model' }).click();
  await expect(status).toContainText('The downloaded model was removed.');
  await expect(menu(page)).toBeHidden();
  await expect(more(page)).toBeFocused();

  await loadImage(page, photoFixturePath, '400x200');
  await expect(status).toHaveText(/^\s*Text detection model ready \(\d+\.\d MB stored\)\.\s*$/);
  await footer.getByRole('button', { name: 'Remove model' }).focus();
  await page.keyboard.press('Enter');
  await expect(status).toContainText('The downloaded model was removed.');
  // The button has gone, so the focus is on the one that takes its place.
  await expect(
    footer.getByRole('button', { name: 'Download text detection model' }),
  ).toBeFocused();
});

for (const [status, heard] of [
  ['absent', /^\s*Text detection model not downloaded\.\s*$/],
  ['ready', /^\s*Text detection model ready \(\d+\.\d MB stored\)\.\s*$/],
]) {
  test(`the footer says once what is stored and what runs here (${status})`, async ({
    page,
  }) => {
    if (status === 'ready') {
      await useStubDetector(page, { status });
    }
    await page.goto('/');
    const footer = page.getByRole('contentinfo');
    await expect(page.locator('#detector-status')).toHaveText(heard);
    const size = (await page.locator('#detector-size').textContent()).trim();
    expect(size).toMatch(/^\(\d+\.\d MB\)$/);
    await expect(footer.locator('p').nth(1)).toHaveText(
      `Find text needs a text detection model: a one-time download ${size} that you start yourself. It runs on this device and is stored in your browser, and you can remove it at any time. Your images never leave this device.`,
    );
    await expect(footer.locator('p')).toHaveCount(2);
  });
}

test('"Keyboard help" is one section, and only the image caption points to it', async ({
  page,
}) => {
  await loadFixture(page);
  await expect(page.locator('summary').filter({ hasText: 'Keyboard help' })).toHaveCount(1);
  await expect(page.locator('#more-keyboard > summary')).toHaveText('Keyboard help');
  await expect(page.locator('figcaption')).toHaveText(
    /^\s*Drag on the image to draw an area\. Keyboard: see Keyboard help\s+under Help and notes\.\s*$/,
  );
  await expect(page.getByRole('link', { name: 'Keyboard help' })).toHaveCount(0);
  expect((await page.locator('body').innerText()).match(/Keyboard help/g)).toHaveLength(2);
});

test('an empty page has one control to choose an image', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('button', { name: /image/i })).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Choose an image' })).toBeVisible();
  await expect(page.locator('#file')).toBeHidden();
  // Still there for a screen reader, in the same live region as before.
  const status = page.locator('#image-status');
  await expect(status).toHaveText('No image loaded.');
  await expect(status).toHaveClass('visually-hidden');
  await expect(status).toMatchAriaSnapshot('- paragraph: No image loaded.');

  await page.setInputFiles('#file', fixturePath);
  await expect(status).toContainText('Loaded 400x200');
  await expect(status).not.toHaveClass('visually-hidden');
  await expect(page.locator('#choose-image')).toBeHidden();
  await expect(page.getByLabel('Change image')).toBeVisible();
});

test('the hints of an open area are beside what they are about', async ({ page }) => {
  await loadFixture(page);
  const item = await addArea(page);
  const outlined = item.getByRole('checkbox', { name: /outline, shadow or glow/ });
  const hint = 'The page cannot see these, so a result can be wrong if the text has one. Tick this if it does.';
  await expect(item.getByText(hint)).toBeVisible();
  await expect(outlined).toHaveAccessibleDescription(hint);
  await expect(item.locator('[data-field="colour"]')).toHaveAccessibleDescription(
    /Colours are three or six hex digits, with or without a leading #\./,
  );
  await expect(page.locator('#colour-help')).toBeHidden();

  // The warning is in the details until the box is ticked. A new area is small,
  // so it is made to cover the white text first.
  await setAreaFields(item, { x: 0, y: 0, width: 400, height: 200, colour: '#ffffff' });
  await openAreaSection(item, 'measurements');
  await expect(item.locator('.area-outline-note')).toHaveText(
    'If the text has an outline, shadow or glow and the box for it is not ticked, a pass or fail can be wrong.',
  );
  await outlined.check();
  await expect(item.locator('.area-outline-note')).toHaveCount(0);
});

test('a failed download is also shown at the top of the page, and is announced once', async ({
  page,
}) => {
  await page.route('**/models/PP-OCRv6_tiny_det.onnx', (route) => route.abort());
  await loadFixture(page);
  await page.getByRole('button', { name: 'Find text', exact: true }).click();
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  const shown = page.locator('#detector-error');
  await expect(shown).toBeInViewport();
  await expect(shown).toContainText('Could not download the text detection model');
  await expect(page.locator('#detector-status')).toHaveText(await shown.textContent());
  expect(
    await shown.evaluate(
      (element) => element.closest('[aria-live], [role="status"], [role="alert"]') === null,
    ),
  ).toBe(true);
  await expectNoViolations(page);
});

test('"Find text" is the only filled button', async ({ page }) => {
  await loadFixture(page);
  await addArea(page);
  await openMoreMenu(page);
  await expect(page.locator('button.primary:visible')).toHaveText(['Find text']);
});

test('only the selected area is a card, and the others are one line', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const { left, right } = await addLeftAndRight(page);
  await expect(right.locator('.area-body')).toBeVisible();
  await expect(right.locator('.area-reason')).toBeVisible();

  await row(left).focus();
  await page.keyboard.press('Enter');
  await expect(left.locator('.area-body')).toBeVisible();
  await expect(row(left)).toBeFocused();
  await expect(right.locator('.area-body')).toBeHidden();
  // The reason is not on the closed row, but its button still has it.
  await expect(right.locator('.area-reason')).toBeHidden();
  await expect(row(right)).toHaveAccessibleName('Area 2 typical 2.01:1 Fail');
  await expect(row(right)).toHaveAccessibleDescription(/^Fail: 100\.00% of the background/);
  // Two lines of text (15 and 19 px, line height 1.5), 16 px padding, 2 px border.
  expect((await right.boundingBox()).height).toBeLessThanOrEqual(69);
});

test('a badge is only its word, with no icon', async ({ page }) => {
  await page.goto('/');
  const overall = page.locator('#status-badge');
  await expect(overall).toHaveText('Not run');
  const { left, right } = await addLeftAndRight(page);
  await expect(left.locator('.badge')).toHaveText('Pass');
  await expect(right.locator('.badge')).toHaveText('Fail');
  await expect(overall).toHaveText('Fail');
  await right.locator('[data-field="outlined"]').check();
  await expect(right.locator('.badge')).toHaveText('Can’t confirm');
  await right.locator('[data-field="colour"]').fill('');
  await expect(right.locator('.badge')).toHaveText('Unverified');
  await expect(page.locator('.badge *')).toHaveCount(0);
});

test('a found line is open after a search, also when every colour was estimated', async ({
  page,
}) => {
  await useStubDetector(page, {
    status: 'ready',
    boxes: [{ x: 36, y: 26, width: 130, height: 32 }],
  });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  await expect(areaItem(page).locator('[data-role="colour-estimated"]')).toBeVisible();
});

test('the open card keeps its focus when the result is drawn again', async ({ page }) => {
  const { right } = await addLeftAndRight(page);
  for (const selector of [
    '.area-select',
    '[data-field="colour"]',
    '[data-field="outlined"]',
    '.area-measurements > summary',
    '.area-gradient > summary',
    '[data-action="estimate"]',
  ]) {
    const control = right.locator(selector);
    await control.focus();
    await page.locator('#large-text').evaluate((input) => input.click());
    await waitForChecks(page);
    await expect(control).toBeFocused();
  }
});

test('the open card reads in order', async ({ page }) => {
  const { right } = await addLeftAndRight(page);
  const order = await right.evaluate((item) =>
    [
      '.area-select',
      '.area-reason',
      '[data-role="result"]',
      '[data-field="colour"]',
      '[data-role="colour-confirm"]',
      '[data-role="colour-estimated"]',
      '[data-field="outlined"]',
      '.area-stats',
      '.area-measurements',
      '.area-position',
      '.area-gradient',
      '[data-action="estimate"]',
      '[data-action="delete"]',
    ].map((selector) => [...item.querySelectorAll('*')].indexOf(item.querySelector(selector))),
  );
  expect(order).not.toContain(-1);
  expect(order).toEqual([...order].sort((a, b) => a - b));
});

for (const [name, size] of [
  ['desktop', { width: 1440, height: 900 }],
  ['phone', { width: 390, height: 844 }],
]) {
  test(`every control is at least 44 px high on a ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    await loadFixture(page);
    await addArea(page);
    await openMoreMenu(page);
    // The handles on the image are 24 px: larger ones would cover small text.
    const small = await page.evaluate(() =>
      [...document.querySelectorAll('button, a, summary, select, .file-button, .checkbox, .outlined-field, input:not([type="checkbox"], [type="file"])')]
        .filter((element) => element.checkVisibility() && !element.closest('#resize-handles'))
        .map((element) => [element.id || element.className || element.textContent, element.getBoundingClientRect()])
        .filter(([, box]) => box.height < 44 || box.width < 44)
        .map(([label, box]) => `${label}: ${box.width} x ${box.height}`),
    );
    expect(small).toEqual([]);
  });
}

test('a click anywhere on a checkbox field changes it', async ({ page }) => {
  await loadFixture(page);
  const input = page.locator('#large-text');
  const box = await page.locator('.checkbox:has(#large-text)').boundingBox();
  await page.mouse.click(box.x + 12, box.y + 3);
  await expect(input).toBeChecked();
  await page.mouse.click(box.x + 12, box.y + box.height / 2);
  await expect(input).not.toBeChecked();
});

for (const media of [
  { colorScheme: 'light' },
  { colorScheme: 'dark' },
  { forcedColors: 'active' },
]) {
  test(`the open menu and an open card have no violations: ${JSON.stringify(media)}`, async ({
    page,
  }) => {
    await page.emulateMedia(media);
    await addLeftAndRight(page);
    await openMoreMenu(page);
    await expectNoViolations(page);
    // The fonts on GitHub are wider than here.
    await page.addStyleTag({
      content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
    });
    for (const width of [320, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await expectNoSidewaysScroll(page);
      const box = await menu(page).boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(width);
    }
    await expectNoViolations(page);
  });
}

// Three lines of bars on white. By hand, from the WCAG 2.x formula:
//   #000000 on #ffffff: (1 + 0.05) / (0 + 0.05) = 21:1, a PASS.
//   #c8c8c8 on #ffffff: 200 / 255 = 0.7843, and ((0.7843 + 0.055) / 1.055) ^ 2.4
//   = 0.5776, so 1.05 / 0.6276 = 1.67:1, a FAIL. The same colour on text marked
//   as outlined never fails, so it is CAN'T CONFIRM (docs/OUTLINE-DESIGN.md).
const BLACK_LINE = { x: 20, y: 20, width: 160, height: 60, colour: '#000000' };
const GREY_LINE = { x: 20, y: 120, width: 160, height: 60, colour: '#c8c8c8' };
const OUTLINED_LINE = { x: 20, y: 220, width: 160, height: 60, colour: '#c8c8c8', outlined: true };

async function loadThreeLines(page) {
  await page.goto('/');
  const url = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 200;
    canvas.height = 300;
    const context = canvas.getContext('2d');
    context.fillStyle = '#ffffff';
    context.fillRect(0, 0, 200, 300);
    for (const [top, colour] of [[30, '#000000'], [130, '#c8c8c8'], [230, '#c8c8c8']]) {
      context.fillStyle = colour;
      for (let x = 30; x < 170; x += 30) {
        context.fillRect(x, top, 8, 40);
      }
    }
    return canvas.toDataURL('image/png');
  });
  await page.setInputFiles('#file', {
    name: 'lines.png',
    mimeType: 'image/png',
    buffer: Buffer.from(url.split(',')[1], 'base64'),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 200x300');
  await expect(page.getByRole('button', { name: 'Find text', exact: true })).toBeEnabled();
}

async function chooseAreasFile(page, areas) {
  await page.setInputFiles('#load-areas', {
    name: 'lines.areas.json',
    mimeType: 'application/json',
    buffer: Buffer.from(
      JSON.stringify({
        schema_version: 1,
        image: { name: 'lines.png', width: 200, height: 300 },
        areas,
        settings: { threshold: 4.5 },
      }),
    ),
  });
  await expect(page.getByRole('dialog')).toBeVisible();
}

const openRows = (page) => page.locator('.area-select[aria-expanded="true"] .area-number');

for (const { name, areas, badges, open } of [
  {
    name: 'a Fail comes before Can\u2019t confirm and Pass',
    areas: [BLACK_LINE, OUTLINED_LINE, GREY_LINE],
    badges: [/Pass/, /confirm/, /Fail/],
    open: 'Area 3',
  },
  {
    name: 'Can\u2019t confirm comes before Pass',
    areas: [BLACK_LINE, OUTLINED_LINE],
    badges: [/Pass/, /confirm/],
    open: 'Area 2',
  },
  {
    name: 'the first opens when all pass',
    // The black line as two boxes that only touch.
    areas: [
      { ...BLACK_LINE, width: 80 },
      { ...BLACK_LINE, x: 100, width: 80 },
    ],
    badges: [/Pass/, /Pass/],
    open: 'Area 1',
  },
]) {
  test(`after a file is loaded, ${name}`, async ({ page }) => {
    await loadThreeLines(page);
    await chooseAreasFile(page, areas);
    await page.getByRole('button', { name: 'Replace areas' }).click();
    await expect(page.locator('.area-select .badge')).toHaveText(badges);
    await expect(openRows(page)).toHaveText([open]);
    await expect(more(page)).toBeFocused();
    await expect(page.locator('#area-announcements')).toHaveText(/^Loaded/);
  });
}

test('after a search, the line that fails is open', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', boxes: [BLACK_LINE, GREY_LINE] });
  await loadThreeLines(page);
  await findText(page);
  await expect(page.locator('.area-select .badge')).toHaveText([/Pass/, /Fail/]);
  await expect(openRows(page)).toHaveText(['Area 2']);
  await expect(page.locator('#result-heading')).toBeFocused();
});

test('an area the user opens before the check ends stays open', async ({ page }) => {
  await loadThreeLines(page);
  await chooseAreasFile(page, [BLACK_LINE, OUTLINED_LINE, GREY_LINE]);
  // In one task, so the check cannot finish in between.
  await page.evaluate(() => {
    document.querySelector('#load-confirm-replace').click();
    document.querySelectorAll('.area-select')[1].click();
  });
  await expect(page.locator('.area-select .badge')).toHaveText([/Pass/, /confirm/, /Fail/]);
  await waitForChecks(page);
  await expect(openRows(page)).toHaveText(['Area 2']);
});

const LONG_NAME =
  'summer-campaign-banner-final-version-with-overlay-text-approved-2026-12-26-x2.png';

// 1440 px at 200% zoom has the space of 720 CSS px.
for (const [width, zoom, rows] of [
  [1440, 1, 1],
  [1440, 2, 1],
  [768, 1, 1],
  [390, 1, 2],
  [320, 1, 3],
]) {
  test(`a long file name stays on one line at ${width} px and ${zoom * 100}% zoom`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/');
    await page.evaluate((value) => {
      document.documentElement.style.zoom = String(value);
    }, zoom);
    await page.setInputFiles('#file', {
      name: LONG_NAME,
      mimeType: 'image/png',
      buffer: fs.readFileSync(fixturePath),
    });
    await expect(page.getByRole('button', { name: 'Find text', exact: true })).toBeEnabled();
    await page.evaluate(() => document.fonts.ready);

    // Cut off on screen only: the text and the title keep the whole name.
    const status = page.locator('#image-status');
    await expect(status).toHaveText(`Loaded 400x200 (${LONG_NAME})`);
    await expect(status).toHaveAttribute('title', LONG_NAME);
    await expect(status).toMatchAriaSnapshot(
      `- paragraph: Loaded 400x200 (${LONG_NAME})`,
    );
    const line = await status.evaluate((element) => ({
      cut: element.scrollWidth > element.clientWidth,
      ellipsis: getComputedStyle(element).textOverflow,
      lines: element.clientHeight / Number.parseFloat(getComputedStyle(element).lineHeight),
    }));
    expect(line.cut).toBe(true);
    expect(line.ellipsis).toBe('ellipsis');
    expect(line.lines).toBeLessThan(1.5);

    const tops = new Set();
    for (const control of [
      page.locator('.header-actions > .file-button'),
      page.getByRole('button', { name: 'Find text', exact: true }),
      page.getByRole('button', { name: 'Add area', exact: true }).first(),
      more(page),
    ]) {
      const box = await control.boundingBox();
      tops.add(Math.round(box.y));
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(width);
      const clipped = await control.evaluate(
        (element) => element.scrollWidth > element.clientWidth,
      );
      expect(clipped).toBe(false);
    }
    expect(tops.size).toBe(rows);
    if (width === 1440 && zoom === 1) {
      // The name and the buttons share the header's only row.
      const name = await status.boundingBox();
      const find = await page.locator('#find-text').boundingBox();
      expect(name.y).toBeLessThan(find.y + find.height);
      expect(name.y + name.height).toBeGreaterThan(find.y);
    }
    await expectNoSidewaysScroll(page);
    await expectNoViolations(page);
  });
}
