import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import zlib from 'node:zlib';

import {
  addArea,
  canvasAreas,
  fixturePath,
  loadImage,
  openMoreMenu,
  readReport,
  saveScreenshot,
  setAreaFields,
  waitForChecks,
  textRowsFixturePath,
} from './helpers.js';

// The three `text_rows` lines, using the padded boxes from the suggestion
// tests. The first two lines are white and the third is orange #f2c400.
const AREAS = [
  { x: 33, y: 23, width: 136, height: 38, colour: '#ffffff' },
  { x: 33, y: 83, width: 136, height: 38, colour: '#ffffff' },
  { x: 33, y: 143, width: 136, height: 38, colour: '#f2c400' },
];

const IMAGE_NAME = 'text_rows_400x200.png';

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

async function addThreeAreas(page) {
  for (const area of AREAS) {
    const item = await addArea(page);
    await setAreaFields(item, area);
  }
  await expect(page.locator('#area-list > li')).toHaveCount(3);
  await waitForReportAreas(page, 3);
  // An area with no matching text pixels now gets an unverified report entry,
  // so the third area exists in the report before its colour is applied. Wait
  // for the final colours, not just the area count.
  await expect
    .poll(async () => {
      const report = await readReport(page);
      return report.areas.map((area) => area.colour);
    })
    .toEqual(AREAS.map((area) => area.colour));
}

async function loadBuffer(page, name, content) {
  await page.setInputFiles('#load-areas', {
    name,
    mimeType: 'application/json',
    buffer: Buffer.from(content),
  });
}

function validFile(overrides = {}) {
  return JSON.stringify({
    schema_version: 1,
    image: { name: IMAGE_NAME, width: 400, height: 200 },
    areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' }],
    settings: { threshold: 4.5 },
    ...overrides,
  });
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('areas, colours and results survive a save and load round trip', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await addThreeAreas(page);
  const before = await readReport(page);

  // Save: a download, no network request.
  const downloadPromise = page.waitForEvent('download');
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Save areas' }).click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toBe(`${IMAGE_NAME}.areas.json`);
  const savedPath = testInfo.outputPath('saved.areas.json');
  await download.saveAs(savedPath);
  await expect(page.locator('#area-announcements')).toHaveText('Saved 3 areas');

  const saved = JSON.parse(fs.readFileSync(savedPath, 'utf8'));
  expect(saved.schema_version).toBe(1);
  expect(saved.image).toEqual({
    name: IMAGE_NAME,
    width: 400,
    height: 200,
  });
  expect(saved.areas).toEqual(AREAS);
  expect(saved.settings).toMatchObject({ threshold: 4.5 });
  expect(saved).not.toHaveProperty('pixels');

  // Reload the page, load the same image, then load the saved file.
  await page.reload();
  await loadImage(page, textRowsFixturePath, '400x200');
  await page.setInputFiles('#load-areas', savedPath);

  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('This file has 3 areas');
  await expect(page.locator('#load-confirm-heading')).toBeFocused();
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.locator('#area-list > li')).toHaveCount(3);
  await expect(page.locator('#area-announcements')).toHaveText('Loaded 3 areas');
  await waitForReportAreas(page, 3);

  // The areas, colours and analysis results are identical.
  const after = await readReport(page);
  expect(after).toEqual(before);
  const drawn = await canvasAreas(page);
  expect(
    drawn.map(({ x, y, width, height, colour }) => ({
      x,
      y,
      width,
      height,
      colour,
    })),
  ).toEqual(AREAS);
});

test('invalid files are rejected and leave the current areas unchanged', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await addThreeAreas(page);
  const beforeReport = await readReport(page);
  const beforeAreas = await canvasAreas(page);

  const cases = [
    {
      name: 'wrong-size.areas.json',
      content: validFile({
        image: { name: IMAGE_NAME, width: 401, height: 200 },
      }),
      message: /401 by 200 image, but the loaded image is 400 by 200/,
    },
    {
      name: 'outside.areas.json',
      content: validFile({
        areas: [{ x: 395, y: 0, width: 10, height: 10, colour: '#ffffff' }],
      }),
      message: /outside the 400 by 200 image/,
    },
    {
      name: 'bad-colour.areas.json',
      content: validFile({
        areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ggg' }],
      }),
      message: /invalid colour "#ggg"/,
    },
    {
      name: 'malformed.areas.json',
      content: '{ not json',
      message: /not valid JSON/,
    },
    {
      name: 'future.areas.json',
      content: validFile({ schema_version: 2 }),
      message: /Unsupported schema version 2/,
    },
  ];

  for (const testCase of cases) {
    await loadBuffer(page, testCase.name, testCase.content);
    await expect(page.getByRole('alert')).toContainText(testCase.message);
    await expect(page.getByRole('dialog')).toBeHidden();
    await expect(page.locator('#area-list > li')).toHaveCount(3);
    expect(await canvasAreas(page)).toEqual(beforeAreas);
    expect(await readReport(page)).toEqual(beforeReport);
  }
});

test('cancelling the confirmation leaves the current areas unchanged', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await addThreeAreas(page);
  const beforeReport = await readReport(page);
  const beforeAreas = await canvasAreas(page);

  await loadBuffer(page, 'valid.areas.json', validFile());
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  // The menu that holds "Open areas file" has closed, so the focus is on More.
  await expect(page.locator('#more-button')).toBeFocused();
  await expect(page.locator('#area-list > li')).toHaveCount(3);
  expect(await canvasAreas(page)).toEqual(beforeAreas);
  expect(await readReport(page)).toEqual(beforeReport);
});

/**
 * A PNG of RGBA pixels from `pixel(x, y)`, encoded here so no binary fixture is
 * committed: 8-bit RGBA, no interlace, filter type 0 on every row.
 */
function encodePng(width, height, pixel) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
    const length = Buffer.alloc(4);
    length.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(zlib.crc32(body));
    return Buffer.concat([length, body, crc]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 6, 0, 0, 0], 8);
  const rows = Buffer.alloc(height * (1 + width * 4));
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      rows.set(pixel(x, y), y * (1 + width * 4) + 1 + x * 4);
    }
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(rows)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

test('a rotated area in a loaded file is measured rotated and saved with its angle', async ({
  page,
}, testInfo) => {
  // docs/ROTATION-DESIGN.md section 5, "45-degree measurement". In a 20 x 20
  // image the box (4, 4, 12, 12) at 45 degrees holds the pixels whose centres
  // have |dx| + |dy| <= 6√2 about (10, 10): 144 pixels. The 4 centre pixels
  // are black text, the rest inside white, everything outside #777777. With
  // edge radius 2 the edges are the 6 x 6 block round the text less the text,
  // 32 pixels, leaving 108 white background pixels: 21:1 = 1.05 / 0.05. An
  // upright box would also measure #777777, about 4.69:1.
  const limit = 6 * Math.SQRT2;
  const png = encodePng(20, 20, (x, y) => {
    const dx = x + 0.5 - 10;
    const dy = y + 0.5 - 10;
    if (Math.abs(dx) + Math.abs(dy) > limit) {
      return [0x77, 0x77, 0x77, 255];
    }
    if (x >= 9 && x <= 10 && y >= 9 && y <= 10) {
      return [0, 0, 0, 255];
    }
    return [255, 255, 255, 255];
  });
  await page.goto('/');
  await page.setInputFiles('#file', {
    name: 'diamond.png',
    mimeType: 'image/png',
    buffer: png,
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 20x20');

  const area = { x: 4, y: 4, width: 12, height: 12, colour: '#000000', angle: 45 };
  await loadBuffer(
    page,
    'diamond.png.areas.json',
    JSON.stringify({
      schema_version: 1,
      image: { name: 'diamond.png', width: 20, height: 20 },
      areas: [area],
      settings: { threshold: 4.5, text_tolerance: 12, edge_radius: 2 },
    }),
  );
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await waitForReportAreas(page, 1);

  const [measured] = (await readReport(page)).areas;
  expect(measured.area.angle).toBe(45);
  expect(measured.text_pixel_count).toBe(4);
  expect(measured.background_pixel_count).toBe(108);
  expect(measured.worst_ratio).toBeCloseTo(21, 9);
  expect(measured.median_ratio).toBeCloseTo(21, 9);

  // Saving keeps the angle.
  const downloadPromise = page.waitForEvent('download');
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Save areas' }).click();
  const savedPath = testInfo.outputPath('rotated.areas.json');
  await (await downloadPromise).saveAs(savedPath);
  const saved = JSON.parse(fs.readFileSync(savedPath, 'utf8'));
  expect(saved.schema_version).toBe(1);
  expect(saved.areas).toEqual([area]);
});

// The right half of the fixture is #b0b7c7 with white text, 2.01:1, and all of
// it is below 4.5:1, so it fails at any limit under 100%.
const FAILING = { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' };
const NOT_USED = 'This file had custom check settings. They are no longer used.';

async function loadWithSettings(page, settings) {
  await loadBuffer(
    page,
    'old.areas.json',
    JSON.stringify({
      schema_version: 1,
      image: { name: 'flat_parity_split_400x200.png', width: 400, height: 200 },
      areas: [FAILING],
      settings,
    }),
  );
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await expect(page.locator('#area-announcements')).toHaveText('Loaded 1 area');
  await waitForReportAreas(page, 1);
}

test('an old file with its own check settings cannot loosen the check', async ({
  page,
}, testInfo) => {
  await loadImage(page, fixturePath, '400x200');
  const status = page.locator('#find-text-model-status');
  await status.evaluate((element) => {
    window.__said = [];
    new MutationObserver(() => {
      if (element.textContent !== '') {
        window.__said.push(element.textContent);
      }
    }).observe(element, { childList: true });
  });
  await loadWithSettings(page, {
    threshold: 4.5,
    text_tolerance: 200,
    edge_radius: 9,
    max_failing_pct: 100,
    max_text_share: 1,
  });
  const badge = page.locator('#area-list .area-select .badge');
  await expect(badge).toHaveText('Fail');
  await expect(page.locator('#status-badge')).toHaveText('Fail');
  await expect(status).toHaveText(NOT_USED);
  await expect(status).toBeVisible();

  // Another check does not say it again.
  await page.getByRole('checkbox', { name: 'Large text (3:1)' }).check();
  await waitForChecks(page);
  await expect(badge).toHaveText('Fail');
  expect(await page.evaluate(() => window.__said)).toEqual([NOT_USED]);

  // A new file leaves the settings out.
  const downloadPromise = page.waitForEvent('download');
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Save areas' }).click();
  const savedPath = testInfo.outputPath('new.areas.json');
  await (await downloadPromise).saveAs(savedPath);
  expect(JSON.parse(fs.readFileSync(savedPath, 'utf8')).settings).toEqual({ threshold: 3 });

  // The message was about the old file.
  await page.setInputFiles('#load-areas', savedPath);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await waitForChecks(page);
  await expect(status).toBeHidden();
  await expect(badge).toHaveText('Fail');
});

test('an old file with the default check settings says nothing', async ({ page }) => {
  await loadImage(page, fixturePath, '400x200');
  // The defaults the page filled in and saved after its first check.
  await loadWithSettings(page, {
    threshold: 4.5,
    text_tolerance: 12,
    edge_radius: 2,
    max_failing_pct: 5,
  });
  await waitForChecks(page);
  await expect(page.locator('#area-list .area-select .badge')).toHaveText('Fail');
  await expect(page.locator('#find-text-model-status')).toBeHidden();
});
