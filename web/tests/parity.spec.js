import { test, expect } from '@playwright/test';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { openArea } from './helpers.js';

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../..',
);
const fixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/flat_parity_split_400x200.png',
);
const screenshotDir = path.join(repoRoot, 'target/web-test');
const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'contrasty-web-test-'));

test.afterEach(async ({ page }, testInfo) => {
  fs.mkdirSync(screenshotDir, { recursive: true });
  const slug = testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase();
  await page.screenshot({
    path: path.join(screenshotDir, `${slug}.png`),
    fullPage: true,
  });
});

test.afterAll(() => {
  fs.rmSync(tempDir, { recursive: true, force: true });
});

test('flat mode matches the CLI for the parity fixture', async ({ page }) => {
  await page.goto('/');
  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();

  await page.getByRole('button', { name: 'Add area' }).first().click();

  // Left area: white on navy passes at 11.50:1.
  await setArea(page, {
    x: 0,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await expect(page.locator('#status-badge')).toContainText('Pass');
  const leftReport = await readReport(page);
  expect(leftReport.areas[0].status).toBe('pass');
  expect(Math.abs(leftReport.areas[0].median_ratio - 11.5)).toBeLessThan(0.05);

  const leftCli = runCli('0,0,200,200,#ffffff');
  expect(leftReport).toEqual(leftCli.report);
  expect(await heatmapPixels(page)).toEqual(
    await decodePngInPage(page, leftCli.heatmapPath),
  );

  // Right area: white on pale fails severely at 2.01:1.
  await setArea(page, {
    x: 200,
    y: 0,
    width: 200,
    height: 200,
    colour: '#ffffff',
  });
  await expect(page.locator('#status-badge')).toContainText('Fail');
  const rightReport = await readReport(page);
  expect(rightReport.areas[0].status).toBe('fail');
  expect(Math.abs(rightReport.areas[0].median_ratio - 2.01)).toBeLessThan(0.05);
  expect(rightReport.areas[0].bands.severe.pixels).toBeGreaterThan(0);

  const rightCli = runCli('200,0,200,200,#ffffff');
  expect(rightReport).toEqual(rightCli.report);
  expect(await heatmapPixels(page)).toEqual(
    await decodePngInPage(page, rightCli.heatmapPath),
  );

  // Keep a screenshot of the successful finished page even when the test passes.
  fs.mkdirSync(screenshotDir, { recursive: true });
  await page.screenshot({
    path: path.join(screenshotDir, 'finished.png'),
    fullPage: true,
  });

  // An invalid request (overlapping areas) must surface as a readable alert,
  // not a panic, and must not keep the last result on screen. The new
  // full-image area needs a colour to join the analysis request, where the
  // overlap is detected.
  await page.getByRole('button', { name: 'Add area' }).first().click();
  await setArea(
    page,
    { x: 0, y: 0, width: 400, height: 200, colour: '#ffffff' },
    1,
  );
  await expect(page.getByRole('alert')).toContainText(/overlap/i);
  await expect(page.locator('#report-json')).toHaveText('');
  await expect(page.locator('#status-badge')).toHaveText('Not run');
});

test('a no-text area is unverified in the page and an error in the CLI', async ({
  page,
}) => {
  await page.goto('/');
  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();

  // Area 1: a colour that appears nowhere in the left half.
  await page.getByRole('button', { name: 'Add area' }).first().click();
  await setArea(
    page,
    { x: 0, y: 0, width: 200, height: 200, colour: '#ff0000' },
    0,
  );
  // Area 2: the right half, white on pale, which fails.
  await page.getByRole('button', { name: 'Add area' }).first().click();
  await setArea(
    page,
    { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' },
    1,
  );

  await expect(page.locator('#status-badge')).toContainText('Fail');
  const report = await readReport(page);
  expect(report.areas).toHaveLength(2);
  expect(report.areas[0].status).toBe('unverified');
  expect(report.areas[0].reason).toBe('no_text_pixels');
  expect(report.areas[0].message).toContain('#ff0000');
  expect(report.areas[0].text_pixel_count).toBe(0);
  expect(report.areas[1].status).toBe('fail');
  expect(Math.abs(report.areas[1].median_ratio - 2.01)).toBeLessThan(0.05);

  // The CLI keeps its documented behaviour: zero text pixels is exit 2.
  const cliError = runCliRaw('0,0,200,200,#ff0000');
  expect(cliError.status).toBe(2);
  expect(cliError.stderr).toContain(
    'no pixels in area 1 match text colour #ff0000',
  );

  // The measured area still matches the CLI exactly.
  const rightCli = runCli('200,0,200,200,#ffffff');
  expect(report.areas[1]).toEqual(rightCli.report.areas[0]);
});

async function setArea(page, area, index = 0) {
  const item = page.locator('#area-list > li').nth(index);
  await openArea(item);
  // Set the size before the position: a full-image default area has no room to
  // move until its width has been reduced.
  await item.locator('[data-field="width"]').fill(String(area.width));
  await item.locator('[data-field="height"]').fill(String(area.height));
  await item.locator('[data-field="x"]').fill(String(area.x));
  await item.locator('[data-field="y"]').fill(String(area.y));
  await item.locator('[data-field="colour"]').fill(area.colour);
}

async function readReport(page) {
  const text = await page.locator('#report-json').textContent();
  return JSON.parse(text);
}

async function heatmapPixels(page) {
  return page.locator('#heatmap').evaluate((canvas) => {
    const context = canvas.getContext('2d');
    return Array.from(
      context.getImageData(0, 0, canvas.width, canvas.height).data,
    );
  });
}

async function decodePngInPage(page, filePath) {
  const base64 = fs.readFileSync(filePath).toString('base64');
  return page.evaluate(async (encoded) => {
    const bytes = Uint8Array.from(atob(encoded), (character) =>
      character.charCodeAt(0),
    );
    const bitmap = await createImageBitmap(
      new Blob([bytes], { type: 'image/png' }),
      { colorSpaceConversion: 'none' },
    );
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

function runCli(area) {
  const heatmapPath = path.join(
    tempDir,
    `cli-${area.replace(/[^a-z0-9]+/gi, '_')}.png`,
  );
  const result = spawnSync(
    'cargo',
    [
      'run',
      '-q',
      '-p',
      'contrasty-cli',
      '--',
      'contrast',
      '--image',
      fixturePath,
      '--area',
      area,
      '--format',
      'json',
      '--heatmap',
      heatmapPath,
    ],
    { cwd: repoRoot, encoding: 'utf8' },
  );
  if (result.status !== 0 && result.status !== 1) {
    throw new Error(
      `CLI exited with ${result.status}: ${result.stderr ?? result.error}`,
    );
  }
  return {
    report: JSON.parse(result.stdout),
    heatmapPath,
  };
}

function runCliRaw(area) {
  const result = spawnSync(
    'cargo',
    [
      'run',
      '-q',
      '-p',
      'contrasty-cli',
      '--',
      'contrast',
      '--image',
      fixturePath,
      '--area',
      area,
      '--format',
      'json',
    ],
    { cwd: repoRoot, encoding: 'utf8' },
  );
  return { status: result.status, stderr: result.stderr ?? '' };
}