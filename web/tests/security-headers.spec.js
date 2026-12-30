import { AxeBuilder } from '@axe-core/playwright';
import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';

import { siteHeaders } from '../site-headers.mjs';
import {
  addArea,
  areaItem,
  findButton,
  findStatus,
  findText,
  findTextClassical,
  loadImage,
  openArea,
  openMoreMenu,
  repoRoot,
  setAreaFields,
  textRowsFixturePath,
  waitForChecks,
} from './helpers.js';

const photo = path.join(repoRoot, 'tests/corpus/real/photo-contrast-2.jpg');
const photoAreas = JSON.parse(fs.readFileSync(`${photo}.areas.json`, 'utf8'));
const heicPhoto = path.join(
  repoRoot,
  'tests/fixtures/formats/flat_parity_split_turned.heic',
);

/**
 * Collect everything the policy blocks, in the page and in its workers.
 *
 * The browser reports a block as an event where it happened and as a console
 * error. Both are collected, because a worker's events do not reach the page.
 */
async function watchPolicy(page) {
  const found = [];
  await page.exposeFunction('__policyViolation', (text) => found.push(text));
  await page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (event) => {
      window.__policyViolation(
        `page: ${event.violatedDirective} blocked ${event.blockedURI}`,
      );
    });
  });
  page.on('worker', (worker) => {
    worker
      .evaluate(() => {
        self.addEventListener('securitypolicyviolation', (event) => {
          console.error(
            `Content Security Policy, worker: ${event.violatedDirective} blocked ${event.blockedURI}`,
          );
        });
      })
      .catch(() => {
        // The worker ended first, such as the support probe.
      });
  });
  page.on('console', (message) => {
    if (
      message.type() === 'error' &&
      /content security policy|permissions policy/i.test(message.text())
    ) {
      found.push(`console: ${message.text()}`);
    }
  });
  return found;
}

test('the page, a worker script and an unknown path carry the headers in netlify.toml', async ({
  request,
}) => {
  const expected = siteHeaders();
  for (const url of ['/', '/detector-worker.js', '/no/such/page']) {
    const headers = (await request.get(url)).headers();
    for (const [name, value] of Object.entries(expected)) {
      expect(headers[name.toLowerCase()], `${name} on ${url}`).toBe(value);
    }
  }
});

test('the headers say what docs/DECISIONS.md says', async ({ page }) => {
  const headers = (await page.goto('/')).headers();
  expect(headers['x-content-type-options']).toBe('nosniff');
  expect(headers['referrer-policy']).toBe('no-referrer');
  for (const feature of ['camera', 'microphone', 'geolocation']) {
    expect(headers['permissions-policy']).toContain(`${feature}=()`);
  }
  expect(headers['content-security-policy'].split('; ')).toEqual([
    "default-src 'self'",
    "script-src 'self' 'wasm-unsafe-eval'",
    "worker-src 'self'",
    "connect-src 'self'",
    "img-src 'self' data: blob:",
    "font-src 'self'",
    "style-src 'self'",
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
  ]);
});

test('the watcher sees a block in the page and in a worker', async ({ page }) => {
  const violations = await watchPolicy(page);
  await loadImage(page, textRowsFixturePath, '400x200');
  await page.evaluate(() => {
    const script = document.createElement('script');
    script.textContent = 'window.inlineRan = true;';
    document.body.append(script);
  });
  expect(await page.evaluate(() => window.inlineRan)).toBeUndefined();
  await expect
    .poll(() => violations.some((text) => text.startsWith('page: script-src')))
    .toBe(true);

  const isCore = (worker) => worker.url().endsWith('core-worker.js');
  const core = page.workers().find(isCore);
  await core.evaluate(() =>
    import(URL.createObjectURL(new Blob(['export {};'], { type: 'text/javascript' }))).catch(
      () => {},
    ),
  );
  await expect
    .poll(() => violations.some((text) => text.includes('worker: script-src')))
    .toBe(true);
});

test('the photo flow works under the policy, with the model downloaded and then stored', async ({
  page,
}) => {
  const violations = await watchPolicy(page);
  await loadImage(page, photo, `${photoAreas.image.width}x${photoAreas.image.height}`);

  // The first search opens the download dialog, then runs by itself.
  await findButton(page).click();
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  await expect(findStatus(page)).toHaveText(/^Found/);
  await expect(areaItem(page)).toBeVisible();
  await waitForChecks(page);
  expect(violations).toEqual([]);

  // The stored model, in a new page load.
  await loadImage(page, photo, `${photoAreas.image.width}x${photoAreas.image.height}`);
  await expect(page.locator('#detector-status')).toContainText('ready');
  await findText(page);
  await expect(findStatus(page)).toHaveText(/^Found/);
  await expect(areaItem(page)).toBeVisible();
  await waitForChecks(page);
  expect(violations).toEqual([]);
});

test('every other part of the page works under the policy', async ({ page }) => {
  const violations = await watchPolicy(page);
  await loadImage(page, textRowsFixturePath, '400x200');

  await findTextClassical(page);
  await expect(findStatus(page)).toHaveText(/^Found/);
  const count = await page.locator('#area-list > li').count();
  expect(count).toBeGreaterThan(0);
  for (let left = count; left > 0; left -= 1) {
    await openArea(areaItem(page));
    await page.getByRole('button', { name: /^Delete Area/ }).first().click();
    await expect(page.locator('#area-list > li')).toHaveCount(left - 1);
  }

  // An area by hand: its colour is estimated, then it is turned.
  const item = await addArea(page);
  await setAreaFields(item, { x: 10, y: 10, width: 200, height: 40 });
  await waitForChecks(page);
  await item.locator('[data-field="angle"]').fill('5');
  await item.locator('[data-field="angle"]').press('Tab');
  await page.locator('.area-box').first().focus();
  await page.keyboard.press(']');
  await expect(item.locator('[data-field="angle"]')).toHaveValue('6');
  await waitForChecks(page);

  // Save the areas, then open the file again.
  await openMoreMenu(page);
  const downloading = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save areas' }).click();
  const saved = await (await downloading).path();
  expect(JSON.parse(fs.readFileSync(saved, 'utf8')).areas).toHaveLength(1);
  await openMoreMenu(page);
  await page.setInputFiles('#load-areas', {
    name: 'saved.areas.json',
    mimeType: 'application/json',
    buffer: fs.readFileSync(saved),
  });
  await page.locator('#load-confirm-replace').click();
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  await waitForChecks(page);

  // HEIC has its own worker and WASM module.
  await page.setInputFiles('#file', heicPhoto);
  await expect(page.locator('#image-status')).toContainText('Loaded');
  await expect(page.locator('#image-status')).toContainText('.heic');
  await waitForChecks(page);
  expect(violations).toEqual([]);
});

test('an unknown path shows the 404 page, styled, at any depth', async ({ page }) => {
  const violations = await watchPolicy(page);
  for (const [address, scheme] of [
    ['/nothing-here', 'light'],
    ['/a/b/c', 'dark'],
  ]) {
    await page.emulateMedia({ colorScheme: scheme });
    const response = await page.goto(address);
    expect(response.status()).toBe(404);
    expect(response.headers()['content-type']).toContain('text/html');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.locator('h1')).toHaveCount(1);
    await expect(page.locator('h1')).toHaveText('Page not found');
    expect(await page.evaluate(() => document.fonts.ready.then(() => document.fonts.check('16px Lexend')))).toBe(true);
    await expect(page.locator('body')).toHaveCSS('font-family', /^"?Lexend/);
    const results = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
      .analyze();
    expect(results.violations).toEqual([]);
  }
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Go to Contrasty' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/');
  await expect(page.locator('h1')).toHaveText('Contrasty');
  expect(violations).toEqual([]);
});

test('robots.txt allows every page', async ({ request }) => {
  const response = await request.get('/robots.txt');
  expect(response.headers()['content-type']).toContain('text/plain');
  expect(await response.text()).toBe('User-agent: *\nAllow: /\n');
});

test('the page describes itself, and says so when JavaScript is off', async ({
  browser,
  page,
}) => {
  await page.goto('/');
  await expect(page.locator('meta[name="description"]')).toHaveAttribute(
    'content',
    'Checks the WCAG contrast of text over images, on your device, with no upload.',
  );
  await expect(page.locator('noscript')).toBeHidden();

  // Text matching skips <noscript>, so the text on screen is read itself.
  const context = await browser.newContext({ javaScriptEnabled: false });
  const plain = await context.newPage();
  await plain.goto('/');
  const message = plain.locator('main noscript');
  await expect(message).toBeVisible();
  const text = await message.innerText();
  expect(text).toContain('Contrasty needs JavaScript');
  expect(text).toContain('nothing you open leaves it');
  await context.close();
});
