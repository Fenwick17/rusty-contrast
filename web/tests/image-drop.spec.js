import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';

import {
  addArea,
  addStyles,
  fixturePath,
  loadFixture,
  setAreaFields,
  textRowsFixturePath,
} from './helpers.js';

// 8001 x 8000 = 64,008,000 pixels, which is 64.1 million when rounded up.
const TOO_LARGE =
  'This image is 64.1 megapixels. The limit is 64 megapixels. Make it smaller and try again.';
const CANNOT_DECODE =
  'Could not decode the image. Choose a PNG, JPEG, WebP or HEIC file and try again.';
const ONE_AT_A_TIME = 'Drop one image at a time.';

const imageFile = (filePath) => ({
  name: path.basename(filePath),
  mimeType: 'image/png',
  buffer: fs.readFileSync(filePath),
});
const notes = { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('Not an image') };

/** Only the start of a PNG, so it has a size and no pixels at all. */
function largePng() {
  const buffer = Buffer.alloc(33);
  buffer.write('\x89PNG\r\n\x1a\n', 0, 'latin1');
  buffer.writeUInt32BE(13, 8);
  buffer.write('IHDR', 12, 'latin1');
  buffer.writeUInt32BE(8001, 16);
  buffer.writeUInt32BE(8000, 20);
  buffer.set([8, 6], 24);
  return { name: 'large.png', mimeType: 'image/png', buffer };
}

/**
 * Send drag events with these files. Returns, for each event, whether the page
 * stopped what the browser does by itself, which is to open the file.
 */
async function drag(page, selector, files, types = ['dragenter', 'dragover', 'drop']) {
  const data = files.map(({ name, mimeType, buffer }) => ({
    name,
    mimeType,
    base64: buffer.toString('base64'),
  }));
  return page.locator(selector).evaluate(
    (element, { data, types }) => {
      const dataTransfer = new DataTransfer();
      for (const { name, mimeType, base64 } of data) {
        const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
        dataTransfer.items.add(new File([bytes], name, { type: mimeType }));
      }
      return types.map((type) => {
        const event = new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer });
        element.dispatchEvent(event);
        return event.defaultPrevented;
      });
    },
    { data, types },
  );
}

async function expectNothingLoaded(page) {
  await expect(page.locator('#empty-state')).toBeVisible();
  await expect(page.locator('#empty-state')).not.toHaveClass(/drag-over/);
  await expect(page.locator('#preview-figure')).toBeHidden();
  await expect(page.locator('#image-status')).toHaveText('No image loaded.');
}

/** What the page shows for one measured area. */
async function measure(page) {
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  const item = await addArea(page);
  await setAreaFields(item, { x: 0, y: 0, width: 200, height: 200, colour: '#ffffff' });
  await expect(page.locator('#status-badge')).toContainText('Pass');
  await expect(page.locator('#report-json')).toContainText('#ffffff');
  return {
    status: await page.locator('#image-status').textContent(),
    canvas: await page.locator('#interactive').evaluate((canvas) => canvas.toDataURL()),
    report: await page.locator('#report-json').textContent(),
  };
}

test('a dropped image gives the same result as a chosen one', async ({ page }) => {
  await loadFixture(page);
  const chosen = await measure(page);

  await page.goto('/');
  // On the button, which is inside the area.
  expect(await drag(page, '#choose-image', [imageFile(fixturePath)])).toEqual([true, true, true]);
  expect(await measure(page)).toEqual(chosen);
  await expect(page.locator('#error')).toBeEmpty();
});

test('a dropped file that is not an image gets the message a chosen one gets', async ({ page }) => {
  await page.goto('/');
  await page.setInputFiles('#file', notes);
  await expect(page.locator('#error')).toHaveText(CANNOT_DECODE);

  await page.goto('/');
  await drag(page, '#empty-state', [notes]);
  await expect(page.locator('#error')).toHaveText(CANNOT_DECODE);
  await expectNothingLoaded(page);
});

test('something dropped that is not a file gets the same message', async ({ page }) => {
  await page.goto('/');
  expect(await drag(page, '#empty-state', [])).toEqual([true, true, true]);
  await expect(page.locator('#error')).toHaveText(CANNOT_DECODE);
  await expectNothingLoaded(page);
});

test('two files load nothing, and one image after that clears the message', async ({ page }) => {
  await page.goto('/');
  await drag(page, '#empty-state', [imageFile(fixturePath), imageFile(textRowsFixturePath)]);
  await expect(page.locator('#error')).toHaveText(ONE_AT_A_TIME);
  await expect(page.locator('#error')).toHaveAttribute('role', 'alert');
  await expectNothingLoaded(page);

  await drag(page, '#empty-state', [imageFile(fixturePath)]);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await expect(page.locator('#error')).toBeEmpty();
});

test('a dropped image over the size limit is refused like a chosen one', async ({ page }) => {
  await page.goto('/');
  await page.setInputFiles('#file', largePng());
  await expect(page.locator('#error')).toHaveText(TOO_LARGE);

  await page.goto('/');
  await drag(page, '#empty-state', [largePng()]);
  await expect(page.locator('#error')).toHaveText(TOO_LARGE);
  await expectNothingLoaded(page);
});

test('a file dropped outside the area does nothing', async ({ page }) => {
  await page.goto('/');
  const url = page.url();
  for (const place of ['h1', 'body']) {
    expect(await drag(page, place, [imageFile(fixturePath)])).toEqual([true, true, true]);
  }
  await expectNothingLoaded(page);

  await loadFixture(page);
  await addArea(page);
  const before = await page.locator('#image-status').textContent();
  // The file inputs would take a dropped file by themselves.
  for (const place of ['#interactive', '#file', '#load-areas', 'body']) {
    expect(await drag(page, place, [imageFile(textRowsFixturePath)])).toEqual([true, true, true]);
  }
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  await expect(page.locator('#image-status')).toHaveText(before);
  await expect(page.locator('#error')).toBeEmpty();
  expect(page.url()).toBe(url);
});

test('text can still be dragged into a field', async ({ page }) => {
  await loadFixture(page);
  const item = await addArea(page);
  const prevented = await item.locator('[data-field="colour"]').evaluate((field) =>
    ['dragenter', 'dragover', 'drop'].map((type) => {
      const dataTransfer = new DataTransfer();
      dataTransfer.setData('text/plain', '#ffffff');
      const event = new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer });
      field.dispatchEvent(event);
      return event.defaultPrevented;
    }),
  );
  expect(prevented).toEqual([false, false, false]);
});

for (const key of ['Enter', 'Space']) {
  test(`the button opens the file chooser with ${key}`, async ({ page }) => {
    const chooser = page.waitForEvent('filechooser');
    await page.goto('/');
    await page.keyboard.press('Tab');
    await expect(page.getByRole('button', { name: 'Choose an image' })).toBeFocused();
    await page.keyboard.press(key);
    await (await chooser).setFiles(fixturePath);
    await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
    await expect(page.locator('#file')).toBeFocused();
  });
}

test('the file input is rendered, but is not a second control', async ({ page }) => {
  await page.goto('/');
  const displays = await page.locator('#file').evaluate((input) => {
    const found = [];
    for (let element = input; element; element = element.parentElement) {
      found.push(getComputedStyle(element).display);
    }
    return found;
  });
  expect(displays).not.toContain('none');
  await expect(page.locator('#file')).toBeHidden();
  await expect(page.getByLabel('Change image')).toBeHidden();
});

for (const media of [
  { colorScheme: 'light' },
  { colorScheme: 'dark' },
  { forcedColors: 'active' },
]) {
  test(`dragging over the area shows it and moves nothing: ${JSON.stringify(media)}`, async ({
    page,
  }) => {
    await page.emulateMedia(media);
    await page.goto('/');
    // The fonts on GitHub are wider than here.
    await addStyles(page, '* { font-family: "DejaVu Sans", sans-serif !important; }');
    const zone = page.locator('#empty-state');
    const boxes = () =>
      page.evaluate(() =>
        Array.from(document.querySelectorAll('.page-header, .workspace *, .page-footer'), (element) => {
          const { x, y, width, height } = element.getBoundingClientRect();
          return [element.id || element.className || element.tagName, x, y, width, height];
        }),
      );
    for (const width of [320, 390, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      await expect(zone).toHaveCSS('border-top-style', 'dashed');
      await expect(zone.getByText('Drop the image here')).toBeHidden();
      const before = await boxes();

      await drag(page, '#empty-state', [notes], ['dragenter', 'dragover']);
      await expect(zone).toHaveCSS('border-top-style', 'solid');
      await expect(zone).toHaveCSS('border-top-width', '5px');
      await expect(zone).toHaveCSS('transition-duration', '0s');
      await expect(zone).toHaveCSS('animation-name', 'none');
      await expect(zone.getByText('Drop the image here')).toBeVisible();
      await expect(zone.getByText('Check the text on an image')).toBeHidden();
      expect(await boxes()).toEqual(before);
      expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

      await drag(page, '#empty-state', [notes], ['dragleave']);
      await expect(zone).toHaveCSS('border-top-style', 'dashed');
      await expect(zone.getByText('Check the text on an image')).toBeVisible();
    }
    await drag(page, '#empty-state', [], ['drop']);
    await expect(page.locator('#error')).toHaveText(CANNOT_DECODE);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  });
}
