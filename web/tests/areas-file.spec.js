import { test, expect } from '@playwright/test';
import fs from 'node:fs';

import {
  addArea,
  canvasAreas,
  loadImage,
  openMore,
  readReport,
  saveScreenshot,
  setAreaFields,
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
  await openMore(page, 'more-files');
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
  await expect(page.locator('#area-list > li')).toHaveCount(3);
  expect(await canvasAreas(page)).toEqual(beforeAreas);
  expect(await readReport(page)).toEqual(beforeReport);
});
