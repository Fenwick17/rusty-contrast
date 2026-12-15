import { test, expect } from '@playwright/test';

import {
  addArea,
  canvasAreas,
  canvasBox,
  loadImage,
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
