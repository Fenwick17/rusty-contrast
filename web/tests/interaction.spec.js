import { test, expect } from '@playwright/test';
import {
  addArea,
  areaItem,
  canvasAreas,
  canvasBox,
  constrainStage,
  loadFixture,
  openArea,
  readReport,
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

test('a mouse drag draws a box in exact image pixels', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);
  await page.locator('#interactive').scrollIntoViewIfNeeded();
  const box = await canvasBox(page);
  expect(box.width).toBeCloseTo(200, 5);
  expect(box.height).toBeCloseTo(100, 5);

  // One CSS pixel is two image pixels at this displayed size.
  // Local CSS (85, 20) -> image (170, 40); (135, 55) -> (270, 110).
  // This box sits over the fixture's white text rectangles.
  await page.mouse.move(box.x + 85, box.y + 20);
  await page.mouse.down();
  await page.mouse.move(box.x + 135, box.y + 55, { steps: 6 });
  await page.mouse.up();

  await expect(page.locator('#area-list > li')).toHaveCount(1);
  const item = areaItem(page);
  await expect(item.locator('[data-field="x"]')).toHaveValue('170');
  await expect(item.locator('[data-field="y"]')).toHaveValue('40');
  await expect(item.locator('[data-field="width"]')).toHaveValue('100');
  await expect(item.locator('[data-field="height"]')).toHaveValue('70');

  const areas = await canvasAreas(page);
  expect(areas).toHaveLength(1);
  expect(areas[0]).toMatchObject({ x: 170, y: 40, width: 100, height: 70 });
});

test('mouse and keyboard move and resize land on exact pixels', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 150,
    y: 30,
    width: 80,
    height: 120,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  await page.locator('#interactive').scrollIntoViewIfNeeded();
  let box = await canvasBox(page);

  // Move by 10x5 CSS pixels = 20x10 image pixels. Start at the centre.
  await page.mouse.move(box.x + 95, box.y + 45);
  await page.mouse.down();
  await page.mouse.move(box.x + 105, box.y + 50, { steps: 5 });
  await page.mouse.up();
  await expect(item.locator('[data-field="x"]')).toHaveValue('170');
  await expect(item.locator('[data-field="y"]')).toHaveValue('40');

  // The south-east handle is at image (250, 160) = CSS (125, 80).
  // Drag to CSS (135, 90) = image (270, 180): +20 x +20 image pixels.
  await page.locator('#interactive').scrollIntoViewIfNeeded();
  box = await canvasBox(page);
  await page.mouse.move(box.x + 125, box.y + 80);
  await page.mouse.down();
  await page.mouse.move(box.x + 135, box.y + 90, { steps: 5 });
  await page.mouse.up();
  await expect(item.locator('[data-field="x"]')).toHaveValue('170');
  await expect(item.locator('[data-field="y"]')).toHaveValue('40');
  await expect(item.locator('[data-field="width"]')).toHaveValue('100');
  await expect(item.locator('[data-field="height"]')).toHaveValue('140');

  // Keyboard: focus the selected area's box. The default step is 1 px.
  // Plain arrows move; Shift resizes from the top-left; Shift+Alt resizes
  // from the bottom-right.
  await page.locator('#area-boxes .area-box').first().focus();
  await page.keyboard.press('ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('171');
  await page.keyboard.press('ArrowDown');
  await expect(item.locator('[data-field="y"]')).toHaveValue('41');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(item.locator('[data-field="width"]')).toHaveValue('101');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(item.locator('[data-field="height"]')).toHaveValue('141');
  await page.keyboard.press('Shift+Alt+ArrowRight');
  await expect(item.locator('[data-field="x"]')).toHaveValue('172');
  await expect(item.locator('[data-field="width"]')).toHaveValue('100');
  await page.keyboard.press('Shift+Alt+ArrowDown');
  await expect(item.locator('[data-field="y"]')).toHaveValue('42');
  await expect(item.locator('[data-field="height"]')).toHaveValue('140');

  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject({ x: 172, y: 42, width: 100, height: 140 });
});

test('two areas give PASS and FAIL with known medians', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const left = await addArea(page);
  await setAreaFields(left, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  const right = await addArea(page);
  await setAreaFields(right, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });

  await waitForReportAreas(page, 2);
  await expect(page.locator('#status-badge')).toContainText('Fail');
  await expect(left.locator('.badge')).toContainText('Pass');
  await expect(right.locator('.badge')).toContainText('Fail');

  const report = await readReport(page);
  expect(report.areas).toHaveLength(2);
  expect(report.areas[0].status).toBe('pass');
  expect(Math.abs(report.areas[0].median_ratio - 11.5)).toBeLessThan(0.05);
  expect(report.areas[1].status).toBe('fail');
  expect(Math.abs(report.areas[1].median_ratio - 2.01)).toBeLessThan(0.05);

  await saveScreenshot(page, 'two-areas-pass-fail');
});

test('deleting an area removes its result', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const left = await addArea(page);
  await setAreaFields(left, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  const right = await addArea(page);
  await setAreaFields(right, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 2);

  await openArea(left);
  await left.getByRole('button', { name: 'Delete Area 1' }).click();
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  await waitForReportAreas(page, 1);

  const report = await readReport(page);
  expect(report.areas).toHaveLength(1);
  expect(report.areas[0].area.x).toBe(200);
  const remaining = areaItem(page);
  await expect(remaining.locator('.badge')).toContainText('Fail');
  await expect(remaining.locator('.area-result')).not.toContainText('No result yet');
});

test('an overlapping area shows an alert and drops the last result', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);
  await expect(page.locator('#status-badge')).toContainText('Pass');

  // Add area avoids the first area, so enlarge the second to the full image,
  // which overlaps the first. It needs a colour to be
  // part of the analysis request, where the overlap is detected.
  const overlap = await addArea(page);
  await setAreaFields(overlap, {
    x: 0,
    y: 0,
    width: 400,
    height: 200,
    colour: '#ffffff',
  });
  await expect(page.getByRole('alert')).toContainText(/overlap/i);

  // The old result is for other areas, so nothing of it stays.
  await expect(page.locator('#report-json')).toHaveText('');
  await expect(page.locator('#status-badge')).toHaveText('Not run');
  await expect(page.locator('#status-summary')).toHaveText('Waiting for a valid result.');
  await expect(item.locator('.badge')).toHaveText('Not run');
  await expect(overlap.locator('.badge')).toHaveText('Not run');
  const size = await page.locator('#interactive').evaluate((canvas) => [
    canvas.width,
    canvas.height,
  ]);
  expect(size).toEqual([400, 200]);
});

test('number inputs and the canvas stay in sync both ways', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await constrainStage(page, 200);

  const item = await addArea(page);
  await setAreaFields(item, {
    x: 150,
    y: 30,
    width: 80,
    height: 120,
    colour: '#ffffff',
  });
  await waitForReportAreas(page, 1);

  // Inputs -> state -> canvas.
  await item.locator('[data-field="x"]').fill('140');
  await item.locator('[data-field="width"]').fill('100');
  await expect
    .poll(async () => {
      const report = await readReport(page);
      return {
        x: report.areas[0].area.x,
        width: report.areas[0].area.width,
      };
    })
    .toEqual({ x: 140, width: 100 });
  const afterInput = await canvasAreas(page);
  expect(afterInput[0]).toMatchObject({ x: 140, y: 30, width: 100, height: 120 });

  // Canvas -> state -> inputs. The centre is image (190, 90) = CSS (95, 45).
  // The report update above can clear a no-text alert and shift the page, so
  // scroll and measure the canvas again before dragging.
  await page.locator('#interactive').scrollIntoViewIfNeeded();
  const dragBox = await canvasBox(page);
  await page.mouse.move(dragBox.x + 95, dragBox.y + 45);
  await page.mouse.down();
  await page.mouse.move(dragBox.x + 105, dragBox.y + 50, { steps: 5 });
  await page.mouse.up();
  await expect(item.locator('[data-field="x"]')).toHaveValue('160');
  await expect(item.locator('[data-field="y"]')).toHaveValue('40');
  const afterDrag = await canvasAreas(page);
  expect(afterDrag[0]).toMatchObject({ x: 160, y: 40, width: 100, height: 120 });
});