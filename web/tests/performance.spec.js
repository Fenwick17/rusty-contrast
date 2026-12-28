import AxeBuilder from '@axe-core/playwright';
import { test, expect } from '@playwright/test';

import {
  addArea,
  fixturePath,
  loadFixture,
  setAreaFields,
  findButton,
  findStatus,
} from './helpers.js';
import { useStubDetector } from './detector-stub.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations).toEqual([]);
}

/** Hold back each later `method` by `window.__delay`, and count them. */
async function delayChecks(page, method = 'analyseFlat') {
  await page.addInitScript((held) => {
    window.__held = 0;
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, transfer) {
      const matches = message?.method === held;
      window.__held += matches ? 1 : 0;
      const delay = matches ? (window.__delay ?? 0) : 0;
      if (delay === 0) {
        post.call(this, message, transfer);
      } else {
        setTimeout(() => post.call(this, message, transfer), delay);
      }
    };
  }, method);
}

/** Two areas: white text on the fixture, and one with no matching text. */
async function addTwoAreas(page) {
  const first = await addArea(page);
  await setAreaFields(first, {
    x: 0, y: 0, width: 200, height: 200, colour: '#ffffff',
  });
  await expect(first.locator('.area-select .badge')).not.toContainText('Not run');
  await addArea(page);
  const second = page.locator('#area-list > li').nth(1);
  await setAreaFields(second, {
    x: 210, y: 0, width: 100, height: 200, colour: '#ff00ff',
  });
  await expect(page.locator('#report-json')).toContainText('#ff00ff');
  return second;
}

test('a visit without an image does not download the WASM module', async ({
  page,
}) => {
  const requests = [];
  page.on('request', (request) => requests.push(request.url()));
  await page.goto('/');
  await expect(page.locator('#detector-status')).toContainText('not downloaded');
  expect(requests.filter((url) => /\.(wasm|onnx)$/.test(url))).toEqual([]);

  await page.setInputFiles('#file', fixturePath);
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
  expect(requests.filter((url) => url.endsWith('.wasm'))).toHaveLength(1);
});

for (const width of [320, 390, 1350]) {
  test(`filling in the model status moves nothing at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    let release;
    const held = new Promise((resolve) => {
      release = resolve;
    });
    await page.route('**/vendor/manifest.json', async (route) => {
      await held;
      await route.continue();
    });
    await page.goto('/');
    await expect(page.locator('#detector-status')).toContainText('Checking');
    const before = await page.locator('#empty-state').boundingBox();
    release();
    await expect(page.locator('#detector-status')).toContainText('not downloaded');
    expect(await page.locator('#empty-state').boundingBox()).toEqual(before);
  });
}

test('a result stays with its own area when another is deleted', async ({
  page,
}) => {
  await delayChecks(page);
  await loadFixture(page);
  const second = await addTwoAreas(page);
  const id = await second.getAttribute('data-area-id');
  const secondBadge = page.locator(`li[data-area-id="${id}"] .area-select .badge`);
  const status = await secondBadge.textContent();
  const firstItem = page.locator('#area-list > li').first();
  expect(await firstItem.locator('.area-select .badge').textContent()).not.toBe(
    status,
  );

  await page.evaluate(() => {
    window.__delay = 3000;
  });
  await page.locator('.area-box').first().focus();
  await page.keyboard.press('Delete');
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  // The old report is still shown. It lists the deleted area first.
  await expect(page.locator('#report-json')).toContainText('#ffffff');
  expect(await secondBadge.textContent()).toBe(status);
});

test('a slow check says so, leaves the page usable and shows the last request', async ({
  page,
}) => {
  await delayChecks(page);
  await loadFixture(page);
  const item = await addArea(page);
  await setAreaFields(item, {
    x: 0, y: 0, width: 200, height: 200, colour: '#ffffff',
  });
  await expect(page.locator('#report-json')).toContainText('#ffffff');
  const note = page.locator('#busy-note');
  await expect(note).toHaveText('');
  const list = page.locator('#area-list');
  const before = await list.boundingBox();

  await page.evaluate(() => {
    window.__delay = 2000;
  });
  const colour = item.locator('[data-field="colour"]');
  await colour.fill('#eeeeee');
  await expect(note).toHaveText('Checking…');
  expect((await list.boundingBox()).y).toBe(before.y);
  await expectNoViolations(page);
  await colour.fill('#dddddd');

  await expect(page.locator('#report-json')).toContainText('#dddddd');
  await expect(note).toHaveText('');
  await expect(colour).toBeFocused();
});

test('a failed WASM download is reported, and opening the file picker tries again', async ({
  page,
}) => {
  await page.route('**/*.wasm', (route) => route.abort());
  await page.goto('/');
  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#error')).toContainText('Could not load');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeDisabled();

  await page.unroute('**/*.wasm');
  // Cancelling the picker must leave the image that is already there usable.
  const chooser = page.waitForEvent('filechooser');
  await page.locator('#file').click();
  await chooser;
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
  await expect(page.locator('#error')).toBeEmpty();
  const item = await addArea(page);
  await item.locator('[data-field="colour"]').fill('#ffffff');
  await expect(page.locator('#report-json')).toContainText('#ffffff');
});

test('cancelling while colours are estimated stops after the current line', async ({
  page,
}) => {
  await delayChecks(page, 'estimateTextColour');
  await useStubDetector(page, { status: 'ready', mode: 'boxes' });
  await loadFixture(page);
  await page.evaluate(() => {
    window.__delay = 1500;
  });
  await findButton(page).click();
  await expect.poll(() => page.evaluate(() => window.__held)).toBe(1);
  await page.getByRole('button', { name: 'Cancel detection' }).click();
  await expect(findStatus(page)).toContainText('Detection cancelled');
  await expect(findButton(page)).toBeFocused();
  // The stub finds two lines. The second was never asked for.
  expect(await page.evaluate(() => window.__held)).toBe(1);
  await expect(page.locator('#area-list > li')).toHaveCount(0);
});
