import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';
import { deflateSync } from 'node:zlib';

import { useStubDetector } from './detector-stub.js';
import {
  addArea,
  findText,
  fixturePath,
  loadFixture,
  readReport,
  repoRoot,
  setAreaFields,
  textRowsFixturePath,
} from './helpers.js';

// 8001 x 8000 = 64,008,000 pixels, which is 64.1 million when rounded up.
const TOO_LARGE =
  'This image is 64.1 megapixels. The limit is 64 megapixels. Make it smaller and try again.';
const OUT_OF_MEMORY =
  'This device ran out of memory loading the image. Make it smaller and try again.';
const CANNOT_DECODE =
  'Could not decode the image. Choose a PNG, JPEG, WebP or HEIC file and try again.';

/** Only the start of a PNG, so it has a size and no pixels at all. */
function pngHeader(width, height) {
  const buffer = Buffer.alloc(33);
  buffer.write('\x89PNG\r\n\x1a\n', 0, 'latin1');
  buffer.writeUInt32BE(13, 8);
  buffer.write('IHDR', 12, 'latin1');
  buffer.writeUInt32BE(width, 16);
  buffer.writeUInt32BE(height, 20);
  buffer.set([8, 6], 24);
  return { name: 'large.png', mimeType: 'image/png', buffer };
}

/** A real HEIC photo whose own record of its size is changed to 8001 x 8000. */
function largeHeic() {
  const buffer = fs.readFileSync(
    path.join(repoRoot, 'tests/fixtures/formats/flat_parity_split_lossless.heic'),
  );
  for (let at = buffer.indexOf('ispe'); at >= 0; at = buffer.indexOf('ispe', at + 4)) {
    buffer.writeUInt32BE(8001, at + 8);
    buffer.writeUInt32BE(8000, at + 12);
  }
  return { name: 'large.heic', mimeType: '', buffer };
}

/** A format the header reader does not know, so the browser is asked. */
const largeSvg = {
  name: 'large.svg',
  mimeType: 'image/svg+xml',
  buffer: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="8001" height="8000"/>'),
};

/** Count the decodes the page asks for. */
async function countDecodes(page) {
  await page.addInitScript(() => {
    window.decodes = 0;
    const original = window.createImageBitmap;
    window.createImageBitmap = (...args) => {
      window.decodes += 1;
      return original.apply(window, args);
    };
  });
}

/** Load the fixture and measure one area in it. */
async function loadAndMeasure(page) {
  await loadFixture(page);
  const item = await addArea(page);
  await setAreaFields(item, { x: 0, y: 0, width: 200, height: 200, colour: '#ffffff' });
  await expect(page.locator('#status-badge')).toContainText('Pass');
  await expect(page.locator('#report-json')).toContainText('#ffffff');
}

/** What must be the same after a load that failed. */
const pageState = (page) =>
  page.evaluate(() => ({
    canvas: document.querySelector('#interactive').toDataURL(),
    status: document.querySelector('#image-status').textContent,
    areas: Array.from(document.querySelectorAll('#area-list input'), ({ value }) => value),
    list: document.querySelector('#area-list').textContent,
    badge: document.querySelector('#status-badge').textContent,
    report: document.querySelector('#report-json').textContent,
  }));

/** Load a fixture whose reading in the worker is changed by `source`, for one width. */
async function breakWorker(page, source) {
  await page.route('**/core-worker.js', async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    const start = 'function readPixels(bitmap) {';
    expect(body).toContain(start);
    await route.fulfill({
      response,
      body: body.replace(start, `${start}\n  if (bitmap.width === 300) {${source}}`),
    });
  });
}

/** A whole PNG of 300 x 100 plain grey pixels. */
function smallPng() {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    let crc = 0xffffffff;
    for (const byte of body) {
      crc ^= byte;
      for (let bit = 0; bit < 8; bit += 1) {
        crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
      }
    }
    const whole = Buffer.alloc(body.length + 8);
    whole.writeUInt32BE(data.length, 0);
    body.copy(whole, 4);
    whole.writeUInt32BE((crc ^ 0xffffffff) >>> 0, body.length + 4);
    return whole;
  };
  const size = Buffer.alloc(13);
  size.writeUInt32BE(300, 0);
  size.writeUInt32BE(100, 4);
  size.set([8, 0], 8);
  // Each row starts with a byte that says it is stored as it is.
  const rows = Buffer.alloc(100 * 301, 0x80);
  for (let row = 0; row < 100; row += 1) {
    rows[row * 301] = 0;
  }
  return {
    name: 'small.png',
    mimeType: 'image/png',
    buffer: Buffer.concat([
      Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'),
      chunk('IHDR', size),
      chunk('IDAT', deflateSync(rows)),
      chunk('IEND', Buffer.alloc(0)),
    ]),
  };
}

for (const [name, file] of [
  ['PNG', pngHeader(8001, 8000)],
  ['HEIC photo', largeHeic()],
  ['file only the browser can size', largeSvg],
]) {
  test(`a ${name} over the limit is refused and changes nothing`, async ({ page }) => {
    await countDecodes(page);
    await loadAndMeasure(page);
    const before = await pageState(page);
    const decodes = await page.evaluate(() => window.decodes);
    const chooser = page.locator('#file');
    await chooser.focus();

    await page.setInputFiles('#file', file);
    await expect(page.getByRole('alert')).toHaveText(TOO_LARGE);
    await expect(page.getByRole('alert')).toBeVisible();
    await expect(chooser).toBeFocused();
    expect(await pageState(page)).toEqual(before);
    expect(await page.evaluate(() => window.decodes)).toBe(decodes);
    expect(page.workers().some((worker) => worker.url().includes('heic'))).toBe(false);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

    // The checker still holds the old image: its left half is #1E3A5F, 11.50:1
    // with white, and its right half #B0B7C7, 2.01:1.
    await setAreaFields(page.locator('#area-list > li').first(), { x: 200 });
    await expect(page.locator('#status-badge')).toContainText('Fail');
    const { areas } = await readReport(page);
    expect(Math.abs(areas[0].median_ratio - 2.01)).toBeLessThan(0.05);
  });
}

test('a refused file leaves the empty page empty, and a smaller one then loads', async ({
  page,
}) => {
  await page.goto('/');
  const choose = page.locator('#choose-image');
  await choose.focus();
  await page.setInputFiles('#file', pngHeader(8001, 8000));
  await expect(page.getByRole('alert')).toHaveText(TOO_LARGE);
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(choose).toBeFocused();
  await expect(page.locator('#image-status')).toHaveText('No image loaded.');
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await expect(page.locator('#error')).toHaveText('');
});

test('a size of exactly the limit goes on to be decoded', async ({ page }) => {
  await countDecodes(page);
  await page.goto('/');
  // It has no pixels, so the decoder is what refuses it.
  await page.setInputFiles('#file', pngHeader(8000, 8000));
  await expect(page.getByRole('alert')).toHaveText(CANNOT_DECODE);
  expect(await page.evaluate(() => window.decodes)).toBeGreaterThan(0);
});

test('an allowed image loads and its text is found', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'boxes' });
  await loadFixture(page);
  await page.setInputFiles('#file', textRowsFixturePath);
  await expect(page.locator('#image-status')).toContainText('text_rows');
  await findText(page);
  await expect(page.locator('#area-list > li').first()).toBeVisible();
  await expect(page.locator('#error')).toHaveText('');
});

test('a decode that runs out of memory says so and changes nothing', async ({ page }) => {
  await loadAndMeasure(page);
  const before = await pageState(page);
  await page.evaluate(() => {
    window.createImageBitmap = () =>
      Promise.reject(
        new DOMException('The ImageBitmap could not be allocated.', 'InvalidStateError'),
      );
  });
  await page.setInputFiles('#file', smallPng());
  await expect(page.getByRole('alert')).toHaveText(OUT_OF_MEMORY);
  expect(await pageState(page)).toEqual(before);
});

for (const [name, source] of [
  ['reports that it is out of memory', "throw new RangeError('Out of memory at ImageData creation');"],
  [
    'is ended by it',
    "self.postMessage = () => {}; setTimeout(() => { throw new RangeError('Array buffer allocation failed'); });",
  ],
]) {
  test(`a worker that ${name} changes nothing, and the old image is still measured`, async ({
    page,
  }) => {
    await breakWorker(page, source);
    await loadAndMeasure(page);
    const before = await pageState(page);
    await page.setInputFiles('#file', smallPng());
    await expect(page.getByRole('alert')).toHaveText(OUT_OF_MEMORY);
    expect(await pageState(page)).toEqual(before);
    await setAreaFields(page.locator('#area-list > li').first(), { x: 200 });
    await expect(page.locator('#status-badge')).toContainText('Fail');
    const { areas } = await readReport(page);
    expect(Math.abs(areas[0].median_ratio - 2.01)).toBeLessThan(0.05);
  });
}

test('a file refused while another image is being read keeps the first image in use', async ({
  page,
}) => {
  await breakWorker(
    page,
    'const end = performance.now() + 1500; while (performance.now() < end) {}',
  );
  await loadAndMeasure(page);
  const before = await pageState(page);
  await page.setInputFiles('#file', smallPng());
  // The busy note shows that the worker has started on the second image.
  await expect(page.locator('#busy-note')).toHaveText('Checking…');
  await page.setInputFiles('#file', pngHeader(8001, 8000));
  await expect(page.getByRole('alert')).toHaveText(TOO_LARGE);
  await expect(page.locator('#busy-note')).toHaveText('');
  expect(await pageState(page)).toEqual(before);
  await setAreaFields(page.locator('#area-list > li').first(), { x: 200 });
  await expect(page.locator('#status-badge')).toContainText('Fail');
  const { areas } = await readReport(page);
  expect(Math.abs(areas[0].median_ratio - 2.01)).toBeLessThan(0.05);
});
