import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import {
  addArea,
  findButton,
  fixturePath,
  loadFixture,
  openMore,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const SECTIONS = [
  'more-files',
  'more-model',
  'more-classical',
  'more-keyboard',
  'more-colours',
  'more-advanced',
  'more-report',
];

async function expectNoViolations(page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations).toEqual([]);
}

async function rect(page, selector) {
  const box = await page.locator(selector).boundingBox();
  expect(box, `${selector} must be rendered`).not.toBeNull();
  return box;
}

/** Hold the model response so the downloading state can be observed. */
async function holdModel(page, delay) {
  await page.route('**/models/PP-OCRv6_tiny_det.onnx', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, delay));
    try {
      await route.continue();
    } catch {
      // The page aborted the request when the download was cancelled.
    }
  });
}

/** Go from a loaded image to a running download, using the toolbar only. */
async function downloadFromToolbar(page) {
  await findButton(page).click();
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  await expect(page.locator('#detector-progress')).toBeVisible();
}

test('the image and its result are both in view without scrolling', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await loadFixture(page);
  const item = await addArea(page);
  await setAreaFields(item, { width: 200, height: 200, colour: '#ffffff' });
  await expect(item.locator('.badge')).toContainText('PASS');
  await page.evaluate(() => window.scrollTo(0, 0));

  const image = await rect(page, '#interactive');
  const status = await rect(page, '#status');
  expect(image.y + image.height).toBeLessThanOrEqual(800);
  expect(status.y + status.height).toBeLessThanOrEqual(800);
  // Side by side: the result starts to the right of the image.
  expect(status.x).toBeGreaterThanOrEqual(image.x + image.width);
  await saveScreenshot(page, 'layout-desktop');
});

test('the image comes before the result on a narrow screen', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  await loadFixture(page);
  const image = await rect(page, '#interactive');
  const status = await rect(page, '#status');
  expect(status.y).toBeGreaterThanOrEqual(image.y + image.height);
  await saveScreenshot(page, 'layout-narrow');
});

test('a tall image is scaled to fit the window', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  // 300x1200: at the full column width it would be over 2000 px high.
  const buffer = await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = 300;
    canvas.height = 1200;
    canvas.getContext('2d').fillRect(0, 0, 300, 1200);
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
    return Array.from(new Uint8Array(await blob.arrayBuffer()));
  });
  await page.setInputFiles('#file', {
    name: 'tall.png',
    mimeType: 'image/png',
    buffer: Buffer.from(buffer),
  });
  await expect(page.locator('#image-status')).toContainText('Loaded 300x1200');
  const image = await rect(page, '#interactive');
  expect(image.height).toBeLessThanOrEqual(800);
  // The shape is unchanged: the height is four times the width.
  expect(Math.abs(image.height - image.width * 4)).toBeLessThan(1);
});

test('the empty page says what to do and hides it once an image loads', async ({
  page,
}) => {
  await page.goto('/');
  await expect(page.locator('#empty-state')).toBeVisible();
  await expect(page.locator('#empty-state')).toContainText('never leaves');
  await expectNoViolations(page);
  await saveScreenshot(page, 'layout-empty');
  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#empty-state')).toBeHidden();
  await expect(page.locator('#interactive')).toBeVisible();
});

test('every "More" section starts closed and opens from the keyboard', async ({
  page,
}) => {
  await loadFixture(page);
  for (const id of SECTIONS) {
    const section = page.locator(`#${id}`);
    await expect(section).not.toHaveAttribute('open');
    await section.locator('summary').focus();
    await page.keyboard.press('Enter');
    await expect(section).toHaveAttribute('open');
  }
});

for (const mode of [
  { name: 'light', media: { colorScheme: 'light' } },
  { name: 'dark', media: { colorScheme: 'dark' } },
  { name: 'forced colours', media: { forcedColors: 'active' } },
]) {
  test(`the open "More" sections have no violations: ${mode.name}`, async ({
    page,
  }) => {
    await page.emulateMedia(mode.media);
    await loadFixture(page);
    for (const id of SECTIONS) {
      await openMore(page, id);
    }
    await expectNoViolations(page);
    await page.setViewportSize({ width: 320, height: 800 });
    const overflow = await page.evaluate(
      () =>
        document.documentElement.scrollWidth -
        document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
    await saveScreenshot(page, `layout-more-${mode.name.replace(' ', '-')}`);
  });
}

test('each checkbox sits on the same line as its label', async ({ page }) => {
  await loadFixture(page);
  for (const id of ['large-text', 'show-heatmap']) {
    const box = await rect(page, `#${id}`);
    const label = await rect(page, `label[for="${id}"]`);
    expect(label.x).toBeGreaterThanOrEqual(box.x + box.width);
    const boxMiddle = box.y + box.height / 2;
    const labelMiddle = label.y + label.height / 2;
    expect(Math.abs(boxMiddle - labelMiddle)).toBeLessThan(4);
  }
});

test('the page states the download size before any image is loaded', async ({
  page,
}) => {
  await page.goto('/');
  // The size is the manifest total, recomputed from the files by a unit test.
  await expect(page.locator('#detector-status')).toContainText('16.7 MB');
  await expect(page.locator('#detector-status')).toBeVisible();
});

test('download progress and cancel show beside the toolbar, not in "More"', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await holdModel(page, 3000);
  await loadFixture(page);
  await downloadFromToolbar(page);
  await expect(page.locator('#more-model')).not.toHaveAttribute('open');
  const cancel = await rect(page, '#detector-cancel');
  expect(cancel.y + cancel.height).toBeLessThanOrEqual(800);
  await expect(findButton(page)).toBeFocused();
  await expectNoViolations(page);
  await saveScreenshot(page, 'layout-downloading');
});

test('a late dialog close event does not take focus from Cancel', async ({
  page,
}) => {
  // The browser sends `close` some time after the dialog has closed. On a busy
  // machine the user can already be on another control by then.
  await page.addInitScript(() => {
    const add = HTMLDialogElement.prototype.addEventListener;
    HTMLDialogElement.prototype.addEventListener = function (type, listener) {
      add.call(this, type, (event) =>
        type === 'close'
          ? setTimeout(() => listener(event), 500)
          : listener(event),
      );
    };
  });
  await holdModel(page, 3000);
  await loadFixture(page);
  await downloadFromToolbar(page);
  await page.locator('#detector-cancel').focus();
  await page.waitForTimeout(700);
  await expect(page.locator('#detector-cancel')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('#detector-status')).toContainText(
    'Download cancelled',
  );
});

test('cancelling a toolbar download returns focus to a visible control', async ({
  page,
}) => {
  await holdModel(page, 3000);
  await loadFixture(page);
  await downloadFromToolbar(page);
  await page.locator('#detector-cancel').focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('#detector-status')).toContainText(
    'Download cancelled',
  );
  await expect(findButton(page)).toBeFocused();
});

for (const control of ['detector-cancel', 'detector-download']) {
  test(`focus is not lost when a download finishes with #${control} focused`, async ({
    page,
  }) => {
    await holdModel(page, 800);
    await page.goto('/');
    await openMore(page, 'more-model');
    await page.locator('#detector-download').click();
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    // Closing the dialog returns focus to the button that opened it.
    await expect(page.locator('#detector-download')).toBeFocused();
    await page.locator(`#${control}`).focus();
    await expect(page.locator('#detector-status')).toContainText('ready', {
      timeout: 60_000,
    });
    await expect(page.locator('#detector-remove')).toBeFocused();
  });
}

test('an area box is still described by the keyboard help while it is closed', async ({
  page,
}) => {
  await loadFixture(page);
  await addArea(page);
  await expect(page.locator('#more-keyboard')).not.toHaveAttribute('open');
  // Ask the browser's own accessibility tree, not a reimplementation of it.
  const client = await page.context().newCDPSession(page);
  const { root } = await client.send('DOM.getDocument');
  const { nodeId } = await client.send('DOM.querySelector', {
    nodeId: root.nodeId,
    selector: '#area-boxes .area-box',
  });
  const { nodes } = await client.send('Accessibility.getPartialAXTree', {
    nodeId,
    fetchRelatives: false,
  });
  expect(nodes[0].description?.value ?? '').toContain('arrow key');
});
