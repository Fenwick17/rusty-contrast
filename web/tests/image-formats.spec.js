import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';

import { fixturePath, readReport, repoRoot, setAreaFields } from './helpers.js';

const format = (name) =>
  path.join(repoRoot, 'tests/fixtures/formats', `flat_parity_split_${name}`);

/** The page's report for a white text colour in each half of the split picture. */
async function reportFor(page, file) {
  await page.goto('/');
  await page.setInputFiles('#file', file);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  const add = page.getByRole('button', { name: 'Add area' }).first();
  await expect(add).toBeEnabled();
  for (const [index, x] of [0, 200].entries()) {
    await add.click();
    await setAreaFields(page.locator('#area-list > li').nth(index), {
      x,
      y: 0,
      width: 200,
      height: 200,
      colour: '#ffffff',
    });
  }
  await expect(page.locator('#status-badge')).toContainText('Fail');
  await expect.poll(async () => (await readReport(page)).areas.length).toBe(2);
  return readReport(page);
}

test('a lossless WebP and HEIC give exactly the report of the PNG', async ({ page }) => {
  const png = await reportFor(page, fixturePath);
  expect(await reportFor(page, format('lossless.webp'))).toEqual(png);
  expect(await reportFor(page, format('lossless.heic'))).toEqual(png);
});

test('a HEIC photo stored in tiles is measured', async ({ page }) => {
  // White on #1E3A5F is 11.50:1 and white on #B0B7C7 is 2.01:1.
  const { areas } = await reportFor(page, format('tiles.heic'));
  expect(Math.abs(areas[0].median_ratio - 11.5)).toBeLessThan(0.2);
  expect(Math.abs(areas[1].median_ratio - 2.01)).toBeLessThan(0.05);
});

test('a turned HEIC photo is shown the right way up', async ({ page }) => {
  await page.goto('/');
  await page.setInputFiles('#file', format('turned.heic'));
  await expect(page.locator('#image-status')).toContainText('Loaded 200x400');
});

test('HEIC is known by its content, not its name', async ({ page }) => {
  await page.goto('/');
  await page.setInputFiles('#file', {
    name: 'photo.jpg',
    mimeType: 'image/jpeg',
    buffer: fs.readFileSync(format('lossless.heic')),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
});

test('the HEIC reader is fetched only for a HEIC photo, from this site', async ({
  page,
  baseURL,
}) => {
  const urls = [];
  page.on('request', (request) => {
    if (!/^(data|blob):/.test(request.url())) {
      urls.push(request.url());
    }
    expect(request.method()).toBe('GET');
  });
  const readerUrls = () => urls.filter((url) => url.includes('heic'));
  await page.goto('/');
  await page.setInputFiles('#file', format('lossless.webp'));
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  expect(readerUrls()).toEqual([]);

  await page.setInputFiles('#file', format('turned.heic'));
  await expect(page.locator('#image-status')).toContainText('Loaded 200x400');
  expect(readerUrls().length).toBeGreaterThan(0);
  expect(urls.every((url) => url.startsWith(baseURL))).toBe(true);
});

test('the page says when it is opening a HEIC photo, and another image replaces it', async ({
  page,
}) => {
  let release;
  const held = new Promise((resolve) => {
    release = resolve;
  });
  await page.route('**/pkg-heic/*.wasm', async (route) => {
    await held;
    await route.continue().catch(() => {});
  });
  await page.goto('/');
  await page.setInputFiles('#file', format('turned.heic'));
  await expect(page.locator('#formats')).toHaveText('Opening the HEIC photo…');
  await expect(page.locator('#formats')).toBeVisible();
  await expect(page.locator('#image-status')).toHaveText('Opening the HEIC photo…');
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

  const ended = page.workers().find((worker) => worker.url().includes('heic'));
  const closed = ended.waitForEvent('close');
  await page.setInputFiles('#file', fixturePath);
  await closed;
  release();
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await expect(page.locator('#error')).toHaveText('');
});

test('a HEIC photo that cannot be read says what to do', async ({ page }) => {
  const whole = fs.readFileSync(format('lossless.heic'));
  await page.goto('/');
  await page.setInputFiles('#file', {
    name: 'broken.heic',
    mimeType: '',
    buffer: whole.subarray(0, whole.length / 2),
  });
  await expect(page.getByRole('alert')).toHaveText(
    'Could not decode the image. Choose a PNG, JPEG, WebP or HEIC file and try again.',
  );
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(page.locator('#formats')).toHaveText('PNG, JPEG, WebP or HEIC.');
  await expect(page.locator('#image-status')).toHaveText('No image loaded.');
});

test('a reader that does not load says so, and the same photo can be tried again', async ({
  page,
}) => {
  await page.route('**/pkg-heic/**', (route) => route.abort());
  await page.goto('/');
  await page.setInputFiles('#file', format('lossless.heic'));
  await expect(page.getByRole('alert')).toContainText('HEIC photos could not load');
  // An empty input is what lets a browser report the same file again.
  await expect(page.locator('#file')).toHaveValue('');

  await page.unroute('**/pkg-heic/**');
  await page.setInputFiles('#file', format('lossless.heic'));
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await expect(page.locator('#error')).toHaveText('');
});
