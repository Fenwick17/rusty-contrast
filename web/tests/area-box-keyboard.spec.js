import { test, expect } from '@playwright/test';
import {
  addArea,
  areaItem,
  canvasAreas,
  constrainStage,
  loadFixture,
  openArea,
  openMore,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

async function waitForReportAreas(page, count) {
  await expect
    .poll(async () => {
      const text = await page.locator('#report-json').textContent();
      if (!text) {
        return -1;
      }
      return JSON.parse(text).areas.length;
    })
    .toBe(count);
}

/** Press Tab until the active element matches `selector`, then assert it did. */
async function tabUntil(page, selector, limit = 60) {
  for (let press = 0; press < limit; press += 1) {
    if (await page.evaluate((target) => document.activeElement?.matches(target), selector)) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  const active = await page.evaluate(() => {
    const element = document.activeElement;
    return element
      ? `${element.tagName.toLowerCase()} ${element.id || element.getAttribute('data-field') || ''}`.trim()
      : 'none';
  });
  throw new Error(`Tab order did not reach ${selector}; stopped on ${active}`);
}

function firstBox(page) {
  return page.locator('#area-boxes .area-box').first();
}

test('the announcement live region exists before any area and is polite and atomic', async ({
  page,
}) => {
  await page.goto('/');

  const region = page.locator('#area-announcements');
  await expect(region).toHaveCount(1);
  await expect(region).toHaveAttribute('role', 'status');
  await expect(region).toHaveAttribute('aria-live', 'polite');
  await expect(region).toHaveAttribute('aria-atomic', 'true');

  const style = await region.evaluate((element) => {
    const computed = getComputedStyle(element);
    return {
      display: computed.display,
      visibility: computed.visibility,
      width: computed.width,
      height: computed.height,
      overflow: computed.overflow,
      ariaHidden: element.getAttribute('aria-hidden'),
      hidden: element.hidden,
    };
  });
  expect(style.display).not.toBe('none');
  expect(style.visibility).not.toBe('hidden');
  expect(style.ariaHidden).toBeNull();
  expect(style.hidden).toBe(false);
  // The standard clip technique hides it visually without display:none.
  expect(style.width).toBe('1px');
  expect(style.height).toBe('1px');
  expect(style.overflow).toBe('hidden');
});

test('Tab from the areas list reaches the selected area box with a visible focus indicator', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 40,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  // Start in the areas list. The selected area's box is the only box with
  // tabindex 0, so continuing the tab order reaches it.
  await item.locator('.area-select').focus();
  await expect(item.locator('.area-select')).toBeFocused();
  await tabUntil(page, '#area-boxes .area-box[tabindex="0"]');

  const box = page.locator('#area-boxes .area-box[tabindex="0"]');
  await expect(box).toBeFocused();
  await expect(box).toHaveAttribute('role', 'group');
  await expect(box).toHaveAttribute('aria-roledescription', 'adjustable area');
  await expect(box).toHaveAttribute('aria-label', 'Area 1, x 100, y 40, 80 by 60');
  await expect(box).toHaveAttribute('aria-describedby', 'area-keyboard-help');

  const style = await box.evaluate((element) => {
    const computed = getComputedStyle(element);
    return {
      outlineStyle: computed.outlineStyle,
      outlineWidth: Number.parseFloat(computed.outlineWidth),
      boxShadow: computed.boxShadow,
    };
  });
  expect(style.outlineStyle).not.toBe('none');
  expect(style.outlineWidth).toBeGreaterThan(0);
  expect(style.boxShadow).not.toBe('none');
});

test('focusing a box selects it and keeps the list in sync', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const first = await addArea(page);
  await setAreaFields(first, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  const second = await addArea(page);
  await setAreaFields(second, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 2);

  // The second area is selected after it is added, so only its box is in the tab order.
  await expect(second.locator('.area-select')).toHaveAttribute('aria-expanded', 'true');
  const boxes = page.locator('#area-boxes .area-box');
  await expect(boxes.nth(0)).toHaveAttribute('tabindex', '-1');
  await expect(boxes.nth(1)).toHaveAttribute('tabindex', '0');

  // Focusing the first box selects the first area and moves the roving tabindex.
  await boxes.nth(0).focus();
  await expect(boxes.nth(0)).toBeFocused();
  await expect(first.locator('.area-select')).toHaveAttribute('aria-expanded', 'true');
  await expect(second.locator('.area-select')).toHaveAttribute('aria-expanded', 'false');
  await expect(boxes.nth(0)).toHaveAttribute('tabindex', '0');
  await expect(boxes.nth(1)).toHaveAttribute('tabindex', '-1');
});

test('plain and Ctrl arrows move by the step size and clamp to the image', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 40,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const box = firstBox(page);
  await box.focus();
  await expect(box).toBeFocused();

  // Step 1 (the default).
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('101');
  await page.keyboard.press('Control+ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('102');
  await page.keyboard.press('ArrowDown');
  await expect(item.locator('[data-field="y"]')).toHaveValue('41');

  // Step 10.
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('10');
  await box.focus();
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('112');
  await page.keyboard.press('Control+ArrowDown');
  await expect(item.locator('[data-field="y"]')).toHaveValue('51');

  // Step 50.
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('50');
  await box.focus();
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('162');
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('212');
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('262');
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('312');
  await page.keyboard.press('ArrowRight');
  // 312 + 50 = 362, clamped to 400 - 80 = 320.
  await expect(item.locator('[data-field="x"]')).toHaveValue('320');
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('320');

  // Clamp at the left edge.
  for (let press = 0; press < 8; press += 1) {
    await page.keyboard.press('ArrowLeft');
  }
  await expect(item.locator('[data-field="x"]')).toHaveValue('0');

  // Clamp at the bottom edge: y max = 200 - 60 = 140.
  for (let press = 0; press < 4; press += 1) {
    await page.keyboard.press('ArrowDown');
  }
  await expect(item.locator('[data-field="y"]')).toHaveValue('140');
  await page.keyboard.press('ArrowDown');
  await expect(item.locator('[data-field="y"]')).toHaveValue('140');

  // Clamp at the top edge.
  for (let press = 0; press < 4; press += 1) {
    await page.keyboard.press('ArrowUp');
  }
  await expect(item.locator('[data-field="y"]')).toHaveValue('0');

  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject({ x: 0, y: 0, width: 80, height: 60 });
});

test('Shift and Shift+Alt arrows resize to exact hand-computed rectangles', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 50,
    width: 100,
    height: 50,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const box = firstBox(page);
  await box.focus();
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('10');
  await box.focus();

  // Start: (100, 50, 100, 50).
  await page.keyboard.press('Shift+ArrowRight');
  // 'e' +10: (100, 50, 110, 50).
  await expect(item.locator('[data-field="x"]')).toHaveValue('100');
  await expect(item.locator('[data-field="y"]')).toHaveValue('50');
  await expect(item.locator('[data-field="width"]')).toHaveValue('110');
  await expect(item.locator('[data-field="height"]')).toHaveValue('50');

  await page.keyboard.press('Shift+ArrowDown');
  // 's' +10: (100, 50, 110, 60).
  await expect(item.locator('[data-field="height"]')).toHaveValue('60');

  await page.keyboard.press('Shift+ArrowLeft');
  // 'e' -10: (100, 50, 100, 60).
  await expect(item.locator('[data-field="width"]')).toHaveValue('100');

  await page.keyboard.press('Shift+ArrowUp');
  // 's' -10: (100, 50, 100, 50).
  await expect(item.locator('[data-field="height"]')).toHaveValue('50');

  await page.keyboard.press('Shift+Alt+ArrowRight');
  // 'w' +10: left 110, right 200, width 90: (110, 50, 90, 50).
  await expect(item.locator('[data-field="x"]')).toHaveValue('110');
  await expect(item.locator('[data-field="width"]')).toHaveValue('90');

  await page.keyboard.press('Shift+Alt+ArrowLeft');
  // 'w' -10: left 100, right 200, width 100: (100, 50, 100, 50).
  await expect(item.locator('[data-field="x"]')).toHaveValue('100');
  await expect(item.locator('[data-field="width"]')).toHaveValue('100');

  await page.keyboard.press('Shift+Alt+ArrowDown');
  // 'n' +10: top 60, bottom 100, height 40: (100, 60, 100, 40).
  await expect(item.locator('[data-field="y"]')).toHaveValue('60');
  await expect(item.locator('[data-field="height"]')).toHaveValue('40');

  await page.keyboard.press('Shift+Alt+ArrowUp');
  // 'n' -10: top 50, bottom 100, height 50: (100, 50, 100, 50).
  await expect(item.locator('[data-field="y"]')).toHaveValue('50');
  await expect(item.locator('[data-field="height"]')).toHaveValue('50');

  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject({ x: 100, y: 50, width: 100, height: 50 });
});

test('resizing stops at a minimum of 1x1', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 50,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const box = firstBox(page);
  await box.focus();
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('50');
  await box.focus();

  // Shrink the width from the top-left anchor: 'e' with -50.
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(item.locator('[data-field="width"]')).toHaveValue('30');
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(item.locator('[data-field="width"]')).toHaveValue('1');
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(item.locator('[data-field="width"]')).toHaveValue('1');

  // Shrink the height from the top-left anchor: 's' with -50.
  await page.keyboard.press('Shift+ArrowUp');
  await expect(item.locator('[data-field="height"]')).toHaveValue('10');
  await page.keyboard.press('Shift+ArrowUp');
  await expect(item.locator('[data-field="height"]')).toHaveValue('1');
  await page.keyboard.press('Shift+ArrowUp');
  await expect(item.locator('[data-field="height"]')).toHaveValue('1');

  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject({ x: 100, y: 50, width: 1, height: 1 });
});

test('arrow keys in a number input keep normal text editing', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 40,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const xInput = item.locator('[data-field="x"]');
  await xInput.focus();
  await expect(xInput).toBeFocused();
  await xInput.fill('100');
  await page.keyboard.press('Control+ArrowRight');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(xInput).toHaveValue('100');

  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject({ x: 100, y: 40, width: 80, height: 60 });
});

test('keyboard adjustments announce one standard message after the debounce', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 40,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const box = firstBox(page);
  await box.focus();
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('10');
  await box.focus();

  await page.evaluate(() => {
    window.__announcements = [];
    const region = document.getElementById('area-announcements');
    const observer = new MutationObserver(() => {
      window.__announcements.push(region.textContent);
    });
    observer.observe(region, { childList: true, characterData: true, subtree: true });
  });

  // A burst of three moves: 100 + 10 + 10 + 10 = 130.
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');

  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 changed. Width 80, height 60, position x 130, y 40.',
    { timeout: 2000 },
  );
  const announcements = await page.evaluate(() => window.__announcements);
  expect(announcements).toEqual([
    'Area 1 changed. Width 80, height 60, position x 130, y 40.',
  ]);

  // A Shift resize grows the width from 80 to 90.
  await page.keyboard.press('Shift+ArrowRight');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 changed. Width 90, height 60, position x 130, y 40.',
    { timeout: 2000 },
  );

  // A Shift+Alt resize moves the left edge right: 130 + 10 = 140, so the
  // width shrinks from 90 to 80.
  await page.keyboard.press('Shift+Alt+ArrowRight');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 changed. Width 80, height 60, position x 140, y 40.',
    { timeout: 2000 },
  );

  // A delete is announced immediately and moves focus to Add area.
  await page.keyboard.press('Delete');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 0 areas remaining.',
  );
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeFocused();
});

test('the box aria-label updates on the debounce, not on every key press', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 40,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const box = firstBox(page);
  await box.focus();
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('10');
  await box.focus();
  await expect(box).toHaveAttribute('aria-label', 'Area 1, x 100, y 40, 80 by 60');

  await page.keyboard.press('ArrowRight');
  // The label still states the previous geometry until the debounce fires.
  expect(await box.getAttribute('aria-label')).toBe('Area 1, x 100, y 40, 80 by 60');
  // After the debounce it states the new geometry.
  await expect(box).toHaveAttribute('aria-label', 'Area 1, x 110, y 40, 80 by 60', {
    timeout: 2000,
  });
});

test('an adjustment blocked by the image edge or minimum size says why', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 100,
    y: 40,
    width: 80,
    height: 60,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  const box = firstBox(page);
  await box.focus();
  await openMore(page, 'more-keyboard');
  await page.locator('#step-size').selectOption('10');
  await box.focus();

  // Move to the left edge with the number input, then a further left move is
  // blocked.
  await setAreaFields(item, { x: 0 });
  await box.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 changed. Width 80, height 60, position x 0, y 40. At the left edge.',
    { timeout: 2000 },
  );

  // Shrink to 1x1 with the number inputs, then a Shift+ArrowLeft cannot shrink
  // the width any further.
  await setAreaFields(item, { width: 1, height: 1 });
  await box.focus();
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 changed. Width 1, height 1, position x 0, y 40. At minimum size.',
    { timeout: 2000 },
  );
});

test('a delete announces the correct singular and plural remaining count', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  // Three areas: deleting one leaves two (plural).
  for (let index = 0; index < 3; index += 1) {
    const item = await addArea(page);
    await setAreaFields(item, {
      x: index * 50,
      y: 0,
      width: 40,
      height: 40,
    });
  }
  await expect(page.locator('#area-list > li')).toHaveCount(3);

  await page.locator('#area-boxes .area-box').first().focus();
  await page.keyboard.press('Delete');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 2 areas remaining.',
  );

  // Two areas: deleting one leaves one (singular).
  await page.locator('#area-boxes .area-box').first().focus();
  await page.keyboard.press('Delete');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 1 area remaining.',
  );

  // One area: deleting it leaves zero.
  await page.locator('#area-boxes .area-box').first().focus();
  await page.keyboard.press('Delete');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 0 areas remaining.',
  );
});

test('Delete, Backspace and the list Delete button remove an area and focus Add area', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const first = await addArea(page);
  await setAreaFields(first, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  const second = await addArea(page);
  await setAreaFields(second, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 2);

  // Delete the first area with Delete while its box is focused; another remains.
  await page.locator('#area-boxes .area-box').first().focus();
  await page.keyboard.press('Delete');
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeFocused();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 1 area remaining.',
  );

  // Delete the last area with Backspace.
  await page.locator('#area-boxes .area-box').first().focus();
  await page.keyboard.press('Backspace');
  await expect(page.locator('#area-list > li')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeFocused();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 0 areas remaining.',
  );

  // The list Delete button follows the same rule.
  const third = await addArea(page);
  await setAreaFields(third, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  const fourth = await addArea(page);
  await setAreaFields(fourth, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 2);
  await openArea(areaItem(page, 0));
  await page.getByRole('button', { name: 'Delete Area 1' }).click();
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeFocused();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 1 area remaining.',
  );
});
