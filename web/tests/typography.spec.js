import { test, expect } from '@playwright/test';

import { addArea, loadFixture, openMoreMenu, setAreaFields } from './helpers.js';

test('Lexend comes from this site and is downloaded once', async ({ page, baseURL }) => {
  const requests = [];
  page.on('request', (request) => requests.push(request.url()));
  await loadFixture(page);
  await page.evaluate(() => document.fonts.ready);
  expect(await page.evaluate(() => [...document.fonts].map((font) => font.status))).toEqual([
    'loaded',
  ]);
  expect(requests.filter((url) => url.endsWith('.woff2'))).toEqual([
    `${baseURL}/fonts/lexend-latin.woff2`,
  ]);
  const elsewhere = requests.filter(
    (url) => !url.startsWith(`${baseURL}/`) && !/^(blob|data):/.test(url),
  );
  expect(elsewhere).toEqual([]);
});

test('all text uses the type scale and line height 1.5', async ({ page }) => {
  await loadFixture(page);
  await setAreaFields(await addArea(page), { width: 200, height: 200, colour: '#ffffff' });
  await openMoreMenu(page);
  const wrong = await page.evaluate(() => {
    for (const details of document.querySelectorAll('details')) {
      details.open = true;
    }
    const scale = ['15px', '17px', '19px', '21px', '24px'];
    return [...document.querySelectorAll('body, body *')]
      .filter((element) => element.matches('input, select') || element.innerText?.trim())
      .filter((element) => element.checkVisibility() && !element.matches('option, [type="file"], [type="checkbox"], [type="range"], [type="color"]'))
      .filter((element) => {
        const style = getComputedStyle(element);
        const size = Number.parseFloat(style.fontSize);
        const line = Number.parseFloat(style.lineHeight);
        // Browsers choose the line height inside a text field or a select.
        const lineOk = element.matches('input, select') || Math.abs(line - size * 1.5) < 0.1;
        return !scale.includes(style.fontSize) || !lineOk;
      })
      .map((element) => `${element.tagName}.${element.className}#${element.id}`);
  });
  expect(wrong).toEqual([]);
});

test('the numbers in the position fields are not cut off at 320 px', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  await loadFixture(page);
  const item = await addArea(page);
  await setAreaFields(item, { x: 100, y: 100, width: 200, height: 100 });
  const cut = await item.locator('.area-position-fields input').evaluateAll((inputs) =>
    inputs.filter((input) => input.scrollWidth > input.clientWidth).map((input) => input.id),
  );
  expect(cut).toEqual([]);
});
