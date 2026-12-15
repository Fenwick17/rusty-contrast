import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

import {
  addArea,
  canvasAreas,
  canvasBox,
  loadImage,
  openMore,
  readReport,
  repoRoot,
  saveScreenshot,
  setAreaFields,
  textRowsFixturePath,
} from './helpers.js';

// Rotated areas in the page (docs/ROTATION-DESIGN.md section 3). The fixture
// is 400x200; the test area is (100, 60) 200x80, centre (200, 100).
const AREA = { x: 100, y: 60, width: 200, height: 80, colour: '#ffffff' };

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    `rotation-${testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}`,
  );
});

async function setUp(page) {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  const item = await addArea(page);
  await setAreaFields(item, AREA);
  await expect.poll(async () => (await canvasAreas(page))[0]?.x).toBe(AREA.x);
  return item;
}

/** The area centre in page coordinates. */
async function centreOnPage(page, area = AREA) {
  const canvas = await canvasBox(page);
  const scale = canvas.width / 400;
  return {
    x: canvas.x + (area.x + area.width / 2) * scale,
    y: canvas.y + (area.y + area.height / 2) * scale,
  };
}

function rotateHandle(page) {
  return page.getByRole('button', { name: 'Rotate Area 1' });
}

/**
 * Drag the rotate handle round the centre to `degrees` clockwise from where
 * the handle starts, keeping the same distance from the centre.
 */
async function dragRotateHandle(page, degrees, { shift = false } = {}) {
  const handle = await rotateHandle(page).boundingBox();
  const start = { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 };
  const centre = await centreOnPage(page);
  const radius = Math.hypot(start.x - centre.x, start.y - centre.y);
  const from = Math.atan2(start.y - centre.y, start.x - centre.x);
  const to = from + (degrees * Math.PI) / 180;
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  if (shift) {
    await page.keyboard.down('Shift');
  }
  await page.mouse.move(centre.x + radius * Math.cos(to), centre.y + radius * Math.sin(to), {
    steps: 8,
  });
  await page.mouse.up();
  if (shift) {
    await page.keyboard.up('Shift');
  }
}

test('the rotate handle is a 24 px target outside the middle of the top edge', async ({
  page,
}) => {
  await setUp(page);
  const handle = rotateHandle(page);
  await expect(handle).toHaveAttribute('tabindex', '-1');
  const box = await handle.boundingBox();
  expect(box.width).toBeGreaterThanOrEqual(24);
  expect(box.height).toBeGreaterThanOrEqual(24);
  // Centred over the box's middle, above its top edge (image y 60).
  const canvas = await canvasBox(page);
  const scale = canvas.width / 400;
  expect(Math.abs(box.x + box.width / 2 - (canvas.x + 200 * scale))).toBeLessThan(1);
  expect(box.y + box.height).toBeLessThanOrEqual(canvas.y + 60 * scale);
});

test('the rotate handle flips below the box when the top edge would clip it', async ({
  page,
}) => {
  const item = await setUp(page);
  await setAreaFields(item, { y: 0 });
  await expect.poll(async () => (await canvasAreas(page))[0]?.y).toBe(0);
  const canvas = await canvasBox(page);
  const scale = canvas.width / 400;
  const box = await rotateHandle(page).boundingBox();
  // The box ends at image y 80; the handle is below it and inside the stage.
  expect(box.y).toBeGreaterThanOrEqual(canvas.y + 80 * scale);
  expect(box.y + box.height).toBeLessThanOrEqual(canvas.y + canvas.height);
});

test('dragging the rotate handle turns the box about its centre', async ({ page }) => {
  await setUp(page);
  await dragRotateHandle(page, 90);
  await expect.poll(async () => (await canvasAreas(page))[0]).toEqual({
    id: 1,
    ...AREA,
    angle: 90,
  });
  await expect(page.locator('.area-box').first()).toHaveCSS(
    'transform',
    // rotate(90deg) as a matrix: cos 0, sin 1.
    /^matrix\((6\.12\d*e-17|0), 1, -1, (6\.12\d*e-17|0), 0, 0\)$/,
  );
});

test('Shift while dragging snaps to 15-degree steps', async ({ page }) => {
  await setUp(page);
  // 37 degrees is 2.47 steps of 15, so Shift gives 30.
  await dragRotateHandle(page, 37, { shift: true });
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(30);
  await dragRotateHandle(page, -37);
  // Without Shift the turn is in whole degrees: 30 - 37 = -7.
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(-7);
});

test('drawing a new box makes an upright box', async ({ page }) => {
  await setUp(page);
  await dragRotateHandle(page, 45);
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(45);
  const canvas = await canvasBox(page);
  const scale = canvas.width / 400;
  // Draw in the empty strip below the turned box, from image (10, 180) to
  // (60, 195).
  await page.mouse.move(canvas.x + 10 * scale, canvas.y + 180 * scale);
  await page.mouse.down();
  await page.mouse.move(canvas.x + 60 * scale, canvas.y + 195 * scale, { steps: 4 });
  await page.mouse.up();
  await expect.poll(async () => (await canvasAreas(page)).length).toBe(2);
  const drawn = (await canvasAreas(page))[1];
  expect(drawn).not.toHaveProperty('angle');
});

function angleField(item) {
  return item.getByRole('spinbutton', { name: 'Angle (degrees)' });
}

test('the angle field is in the area group with its description', async ({ page }) => {
  const item = await setUp(page);
  const group = item.getByRole('group', { name: 'Area 1 position and size' });
  const field = angleField(group);
  await expect(field).toHaveAttribute('type', 'number');
  await expect(field).toHaveAttribute('min', '-180');
  await expect(field).toHaveAttribute('max', '180');
  await expect(field).toHaveAttribute('step', '1');
  await expect(field).toHaveValue('0');
  await expect(field).toHaveAccessibleDescription(
    'Or press [ and ] while the area is focused. Shift turns by 15 degrees.',
  );
  await expect(field).not.toHaveAttribute('aria-invalid', 'true');
});

test('typing an angle turns the area and keeps focus in the field', async ({ page }) => {
  const item = await setUp(page);
  const field = angleField(item);
  await field.fill('30');
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(30);
  await expect(field).toBeFocused();
  // Back to 0 leaves no angle at all.
  await field.fill('0');
  await expect.poll(async () => (await canvasAreas(page))[0]).toEqual({ id: 1, ...AREA });
  await expect(field).toBeFocused();
});

test('an entry of -180 shows as 180 once applied', async ({ page }) => {
  const item = await setUp(page);
  const field = angleField(item);
  await field.fill('-180');
  await field.blur();
  await expect(field).toHaveValue('180');
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(180);
});

test('an out-of-range or empty angle shows an error and leaves the area', async ({
  page,
}) => {
  const item = await setUp(page);
  const field = angleField(item);
  await field.fill('30');
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(30);

  const error = 'Enter a number of degrees from -180 to 180.';
  for (const value of ['200', '-180.5']) {
    await field.fill(value);
    await expect(field).toHaveAttribute('aria-invalid', 'true');
    await expect(item.getByText(error)).toBeVisible();
    await expect(field).toHaveAccessibleDescription(
      `Or press [ and ] while the area is focused. Shift turns by 15 degrees. ${error}`,
    );
    await expect(field).toBeFocused();
    expect((await canvasAreas(page))[0].angle).toBe(30);
  }

  // An empty field is an error once it is left, and the area keeps 30.
  await field.fill('');
  await field.blur();
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(item.getByText(error)).toBeVisible();
  expect((await canvasAreas(page))[0].angle).toBe(30);

  // A valid value clears the error.
  await field.fill('45');
  await expect(field).not.toHaveAttribute('aria-invalid', 'true');
  await expect(item.getByText(error)).toBeHidden();
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(45);
});

function areaBox(page) {
  return page.locator('#area-boxes .area-box').first();
}

test('[ and ] turn the focused box by 1 degree, and by 15 with Shift', async ({
  page,
}) => {
  await setUp(page);
  const box = areaBox(page);
  await box.focus();
  await expect(box).toBeFocused();
  const angle = async () => (await canvasAreas(page))[0].angle ?? 0;

  await page.keyboard.press(']');
  await expect.poll(angle).toBe(1);
  await page.keyboard.press('Shift+BracketRight');
  await expect.poll(angle).toBe(16);
  await page.keyboard.press('[');
  await expect.poll(angle).toBe(15);
  await page.keyboard.press('Shift+BracketLeft');
  await expect.poll(angle).toBe(0);
  await page.keyboard.press('[');
  await expect.poll(angle).toBe(-1);
  // Rotating never moves focus.
  await expect(box).toBeFocused();

  // Arrow keys still move the box in the image frame.
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => (await canvasAreas(page))[0]).toEqual({
    id: 1,
    ...AREA,
    x: AREA.x + 1,
    angle: -1,
  });
  await expect(box).toBeFocused();
});

test('[ and ] do nothing while a field has focus', async ({ page }) => {
  const item = await setUp(page);
  await item.locator('[data-field="x"]').focus();
  await page.keyboard.press(']');
  await page.waitForTimeout(300);
  expect((await canvasAreas(page))[0]).not.toHaveProperty('angle');
});

test('a turn is announced once, after the keys stop, and named on the box', async ({
  page,
}) => {
  await setUp(page);
  const box = areaBox(page);
  await box.focus();
  const region = page.locator('#area-announcements');
  for (let press = 0; press < 3; press += 1) {
    await page.keyboard.press('Shift+BracketRight');
  }
  await expect(region).toHaveText('Area 1 rotated to 45 degrees.');
  await expect(box).toHaveAttribute(
    'aria-label',
    'Area 1, x 100, y 60, 200 by 80, rotated 45 degrees',
  );
  await expect(page.locator('#interactive')).toHaveAttribute(
    'aria-label',
    /^Image 400 by 200 pixels with 1 area, 1 rotated area\./,
  );
  // Back to 0: the rotated part is left out again.
  for (let press = 0; press < 3; press += 1) {
    await page.keyboard.press('Shift+BracketLeft');
  }
  await expect(region).toHaveText('Area 1 rotated to 0 degrees.');
  await expect(box).toHaveAttribute('aria-label', 'Area 1, x 100, y 60, 200 by 80');
  await expect(page.locator('#interactive')).toHaveAttribute(
    'aria-label',
    /^Image 400 by 200 pixels with 1 area\./,
  );
});

test('a turn into another area is allowed and gives the overlap message', async ({
  page,
}) => {
  const first = await setUp(page);
  // Area 2 starts 5 px below area 1. At 15 degrees area 1's lowest corner is
  // at y 100 + 100·sin 15 + 40·cos 15 ≈ 164.5, past y 145.
  const second = await addArea(page);
  await setAreaFields(second, { x: 100, y: 145, width: 200, height: 40, colour: '#ffffff' });
  await expect.poll(async () => (await canvasAreas(page)).length).toBe(2);
  await expect(page.locator('#error')).toBeEmpty();

  await first.locator('.area-select').click();
  const box = page.locator('#area-boxes .area-box[data-area-id="1"]');
  await box.focus();
  await page.keyboard.press('Shift+BracketRight');
  const overlap =
    'Areas 1 and 2 overlap. Move or resize one of them so their boxes do not share any pixels.';
  await expect(page.locator('#area-announcements')).toHaveText(
    `Area 1 rotated to 15 degrees. ${overlap}`,
  );
  await expect(page.getByRole('alert')).toHaveText(overlap);
  expect((await canvasAreas(page))[0].angle).toBe(15);
  await expect(box).toBeFocused();
});

/** Record what the page asks the core worker, from inside the worker. */
async function recordCoreRequests(page) {
  const worker = page.workers().find((each) => each.url().includes('core-worker'));
  await worker.evaluate(() => {
    self.requests = [];
    self.addEventListener('message', ({ data }) => self.requests.push(data));
  });
  return () => worker.evaluate(() => self.requests);
}

test('a turned area is estimated turned, an upright one as before', async ({ page }) => {
  const item = await setUp(page);
  const requests = await recordCoreRequests(page);
  const estimate = item.getByRole('button', { name: 'Estimate text colour for Area 1' });

  await estimate.click();
  await expect
    .poll(async () => (await requests()).map((request) => request.method))
    .toContain('estimateTextColour');

  await angleField(item).fill('30');
  await estimate.click();
  await expect
    .poll(async () =>
      (await requests())
        .filter((request) => request.method === 'estimateAreaColour')
        .map((request) => request.args[0]),
    )
    .toContainEqual({ x: 100, y: 60, width: 200, height: 80, angle: 30 });
});

test('a turn that reaches past the image is measured, clipped to the image', async ({
  page,
}) => {
  const item = await setUp(page);
  // The stored box stays inside the image, as for a move; its turned corners
  // reach past the top edge and the check clips them.
  await setAreaFields(item, { x: 0, y: 0 });
  await angleField(item).fill('45');
  await expect
    .poll(async () => (await reportSoFar(page))?.areas[0]?.area)
    .toEqual({ x: 0, y: 0, width: 200, height: 80, angle: 45 });
  await expect(page.locator('#error')).toBeEmpty();
  expect((await canvasAreas(page))[0]).toMatchObject({ x: 0, y: 0, angle: 45 });
});

test('the area thumbnail shows the turned bounds', async ({ page }) => {
  const item = await setUp(page);
  const crop = item.locator('.area-crop');
  // Upright 200x80: 80 high and 200 wide.
  await expect(crop).toHaveJSProperty('width', 200);
  // At 90 degrees the box covers x 160 to 240 and y 0 to 200 (centre (200,
  // 100)): bounds 80x200, so the 80-pixel-high thumbnail is 32 wide.
  await angleField(item).fill('90');
  await expect(crop).toHaveJSProperty('width', 32);
  await expect(crop).toHaveJSProperty('height', 80);
});

test('a turned area survives save and load', async ({ page }, testInfo) => {
  const item = await setUp(page);
  await angleField(item).fill('-30');
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(-30);

  const downloadPromise = page.waitForEvent('download');
  await openMore(page, 'more-files');
  await page.getByRole('button', { name: 'Save areas' }).click();
  const savedPath = testInfo.outputPath('turned.areas.json');
  await (await downloadPromise).saveAs(savedPath);
  const saved = JSON.parse(fs.readFileSync(savedPath, 'utf8'));
  expect(saved.areas).toEqual([{ ...AREA, angle: -30 }]);

  await page.reload();
  await loadImage(page, textRowsFixturePath, '400x200');
  await page.setInputFiles('#load-areas', savedPath);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await expect.poll(async () => (await canvasAreas(page))[0]).toEqual({
    id: 1,
    ...AREA,
    angle: -30,
  });
  const loaded = page.locator('#area-list > li').first();
  await loaded.locator('.area-select').click();
  await loaded.locator('details[data-group="position"] summary').click();
  await expect(angleField(loaded)).toHaveValue('-30');
  await expect(areaBox(page)).toHaveAttribute(
    'aria-label',
    'Area 1, x 100, y 60, 200 by 80, rotated -30 degrees',
  );
});

test('a turned area in a loaded file gives the CLI result', async ({ page }, testInfo) => {
  test.setTimeout(240_000);
  // The first white line of text_rows, with its padded box turned 8 degrees.
  const area = { x: 33, y: 23, width: 136, height: 38, colour: '#ffffff', angle: 8 };
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  const file = testInfo.outputPath('turned-line.areas.json');
  fs.writeFileSync(
    file,
    JSON.stringify({
      schema_version: 1,
      image: { name: path.basename(textRowsFixturePath), width: 400, height: 200 },
      areas: [area],
      // The CLI's defaults, so both sides measure with the same settings.
      settings: { threshold: 4.5, text_tolerance: 12, edge_radius: 2, max_failing_pct: 5 },
    }),
  );
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await expect.poll(async () => (await reportSoFar(page))?.areas[0]?.area?.angle).toBe(8);
  const report = await readReport(page);

  const heatmapPath = testInfo.outputPath('turned-line-heatmap.png');
  const cli = spawnSync(
    'cargo',
    [
      'run',
      '-q',
      '-p',
      'contrasty-cli',
      '--',
      'contrast',
      '--image',
      textRowsFixturePath,
      '--area',
      '33,23,136,38,#ffffff,8',
      '--format',
      'json',
      '--heatmap',
      heatmapPath,
    ],
    { cwd: repoRoot, encoding: 'utf8' },
  );
  expect([0, 1], cli.stderr).toContain(cli.status);
  expect(report).toEqual(JSON.parse(cli.stdout));
  expect(await heatmapPixels(page)).toEqual(await decodePngInPage(page, heatmapPath));
});

async function heatmapPixels(page) {
  return page.locator('#heatmap').evaluate((canvas) => {
    const context = canvas.getContext('2d');
    return Array.from(context.getImageData(0, 0, canvas.width, canvas.height).data);
  });
}

async function decodePngInPage(page, filePath) {
  const base64 = fs.readFileSync(filePath).toString('base64');
  return page.evaluate(async (encoded) => {
    const bytes = Uint8Array.from(atob(encoded), (character) => character.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }), {
      colorSpaceConversion: 'none',
    });
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    context.drawImage(bitmap, 0, 0);
    const data = context.getImageData(0, 0, bitmap.width, bitmap.height).data;
    bitmap.close?.();
    return Array.from(data);
  }, base64);
}

/** The report once there is one, or `null` before the first check ends. */
async function reportSoFar(page) {
  const text = await page.locator('#report-json').textContent();
  return text ? JSON.parse(text) : null;
}

for (const width of [320, 640]) {
  test(`at ${width} px a turned area causes no sideways scroll`, async ({ page }) => {
    // 640 CSS px is a 1280 px window at 200% zoom; 320 is the reflow width.
    await page.setViewportSize({ width, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');
    const item = await addArea(page);
    // The full width of the image, turned 45 degrees, reaches far past it.
    await setAreaFields(item, { x: 0, y: 60, width: 400, height: 80, colour: '#ffffff' });
    await angleField(item).fill('45');
    await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(45);

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);

    const stage = await page.locator('#stage').boundingBox();
    const handle = await rotateHandle(page).boundingBox();
    expect(handle.x).toBeGreaterThanOrEqual(stage.x - 0.5);
    expect(handle.y).toBeGreaterThanOrEqual(stage.y - 0.5);
    expect(handle.x + handle.width).toBeLessThanOrEqual(stage.x + stage.width + 0.5);
    expect(handle.y + handle.height).toBeLessThanOrEqual(stage.y + stage.height + 0.5);

    // The angle field and its help wrap inside the position grid.
    const grid = await item.locator('.area-position-fields').boundingBox();
    for (const part of [angleField(item), item.getByText('Or press [ and ]')]) {
      const box = await part.boundingBox();
      expect(box.x).toBeGreaterThanOrEqual(grid.x - 0.5);
      expect(box.x + box.width).toBeLessThanOrEqual(grid.x + grid.width + 0.5);
    }
  });
}

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

test('axe finds no violations in any rotation state', async ({ page }) => {
  const item = await setUp(page);
  await expectNoViolations(page, 'angle 0');

  const field = angleField(item);
  await field.fill('30');
  await expect.poll(async () => (await canvasAreas(page))[0].angle).toBe(30);
  await expectNoViolations(page, 'rotated');

  await areaBox(page).focus();
  await expectNoViolations(page, 'rotated box focused');

  await rotateHandle(page).hover();
  await expectNoViolations(page, 'rotate handle hovered');
  await rotateHandle(page).focus();
  await expect(rotateHandle(page)).toBeFocused();
  await expectNoViolations(page, 'rotate handle focused');

  await field.fill('200');
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expectNoViolations(page, 'invalid angle');
  await field.fill('0');
  await expect(field).not.toHaveAttribute('aria-invalid', 'true');

  // Area 2 just below area 1; turning area 1 by 15 degrees makes them overlap.
  const second = await addArea(page);
  await setAreaFields(second, { x: 100, y: 145, width: 200, height: 40, colour: '#ffffff' });
  await item.locator('.area-select').click();
  await page.locator('#area-boxes .area-box[data-area-id="1"]').focus();
  await page.keyboard.press('Shift+BracketRight');
  await expect(page.getByRole('alert')).toContainText('Areas 1 and 2 overlap');
  await expectNoViolations(page, 'overlap message');

  await page.setViewportSize({ width: 320, height: 800 });
  await expectNoViolations(page, '320 px');
});
