import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';

import { useStubDetector } from './detector-stub.js';
import {
  addArea,
  areaItem,
  canvasAreas,
  findButton,
  findStatus,
  findText,
  findTextClassical,
  loadImage,
  openMore,
  photoFixturePath,
  repoRoot,
  saveScreenshot,
  setAreaFields,
  textRowsFixturePath,
  waitForChecks,
} from './helpers.js';

const photoContrast2 = path.join(
  repoRoot,
  'tests/corpus/real/photo-contrast-2.jpg',
);
const photoContrast2Areas = path.join(
  repoRoot,
  'tests/corpus/real/photo-contrast-2.jpg.areas.json',
);

function intersectionOverUnion(a, b) {
  const x0 = Math.max(a.x, b.x);
  const y0 = Math.max(a.y, b.y);
  const x1 = Math.min(a.x + a.width, b.x + b.width);
  const y1 = Math.min(a.y + a.height, b.y + b.height);
  const intersection = Math.max(0, x1 - x0) * Math.max(0, y1 - y0);
  const union = a.width * a.height + b.width * b.height - intersection;
  return union > 0 ? intersection / union : 0;
}

/** Read the `fill` truth colours from `tests/corpus/colours.toml`. */
function readTruthColours(text) {
  const colours = {};
  let file = null;
  for (const line of text.split('\n')) {
    const fileMatch = line.match(/^file\s*=\s*"([^"]+)"/);
    if (fileMatch) {
      file = fileMatch[1];
      continue;
    }
    const fillMatch = line.match(/^fill\s*=\s*"([0-9a-fA-F]{6})"/);
    if (fillMatch && file) {
      colours[file] = fillMatch[1].toLowerCase();
    }
  }
  return colours;
}

function hexToRgb(hex) {
  const value = hex.replace(/^#/, '');
  return [
    Number.parseInt(value.slice(0, 2), 16),
    Number.parseInt(value.slice(2, 4), 16),
    Number.parseInt(value.slice(4, 6), 16),
  ];
}

/** Download the model through the panel if it is not already stored. */
async function ensureModelReady(page) {
  await expect(page.locator('#detector-status')).toContainText(
    /not downloaded|ready/,
    { timeout: 30_000 },
  );
  const status = await page.locator('#detector-status').textContent();
  if (status.includes('not downloaded')) {
    await openMore(page, 'more-model');
    await page.locator('#detector-download').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.locator('#detector-status')).toContainText('ready', {
      timeout: 120_000,
    });
  }
}

// The real model's IoU on photo-contrast-2 is covered by detector.spec.js and
// by the explicit-button test below. The automatic flow is exercised on the
// photographic fixture, and the hard-to-reach states use a stub.

const MODEL_URLS = [
  '/vendor/ort.wasm.min.mjs',
  '/vendor/ort-wasm-simd-threaded.mjs',
  '/vendor/ort-wasm-simd-threaded.wasm',
  '/models/PP-OCRv6_tiny_det.onnx',
];

function isModelRequest(url) {
  return MODEL_URLS.some((suffix) => url.endsWith(suffix));
}

async function tabUntil(page, selector, limit = 80) {
  for (let press = 0; press < limit; press += 1) {
    if (
      await page.evaluate(
        (target) => document.activeElement?.matches(target),
        selector,
      )
    ) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  throw new Error(`Tab order did not reach ${selector}`);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('the flat graphics search never touches the model', async ({
  page,
}) => {
  const modelRequests = [];
  page.on('request', (request) => {
    if (isModelRequest(request.url())) {
      modelRequests.push(request.url());
    }
  });
  await page.addInitScript(() => {
    const OriginalWorker = window.Worker;
    window.__workers = [];
    window.Worker = class extends OriginalWorker {
      constructor(url, options) {
        window.__workers.push(String(url));
        super(url, options);
      }
    };
  });

  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findTextClassical(page);

  await expect(page.locator('#area-list > li')).toHaveCount(3);
  expect(modelRequests).toEqual([]);
  const workers = await page.evaluate(() => window.__workers);
  expect(workers.some((url) => url.includes('detector-worker.js'))).toBe(false);
});

test.describe('the real model through the find flow', () => {
  test('downloads from the find flow and runs detection once', async ({
    page,
  }) => {
    test.setTimeout(180_000);
    const modelRequests = [];
    page.on('request', (request) => {
      if (isModelRequest(request.url())) {
        modelRequests.push(request.url());
      }
    });

    await page.setViewportSize({ width: 1000, height: 900 });
    await page.goto('/');
    await page.setInputFiles('#file', photoFixturePath);
    await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
    await expect(findButton(page)).toBeEnabled();

    // The question comes first and makes no model request.
    await findButton(page).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await expect(page.locator('#detector-confirm-heading')).toBeFocused();
    expect(modelRequests).toEqual([]);

    // Confirming downloads the model, then detection runs once automatically.
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.locator('#detector-status')).toContainText('ready', {
      timeout: 120_000,
    });
    await expect(findStatus(page)).toContainText(/Found|No text found/, {
      timeout: 120_000,
    });
  });

  test('finds text on a real photo', async ({
    page,
  }) => {
    test.setTimeout(180_000);
    await page.setViewportSize({ width: 1000, height: 900 });
    await page.goto('/');
    await page.setInputFiles('#file', photoContrast2);
    await expect(page.locator('#image-status')).toContainText('Loaded 1280x720');

    await ensureModelReady(page);
    await findButton(page).click();
    await expect(findStatus(page)).toContainText(/Found|No text found/, {
      timeout: 120_000,
    });
    await expect(page.locator('#missing-text')).toBeVisible();

    // At least one found area overlaps a labelled line with IoU >= 0.5. This
    // does not require every line to be found.
    const found = await canvasAreas(page);
    expect(found.length).toBeGreaterThan(0);
    const labelled = JSON.parse(
      fs.readFileSync(photoContrast2Areas, 'utf8'),
    ).areas;
    const best = Math.max(
      ...found.flatMap((box) =>
        labelled.map((area) => intersectionOverUnion(area, box)),
      ),
    );
    expect(best).toBeGreaterThanOrEqual(0.5);
  });

  test('the real model estimates a High colour within 16 per channel of the truth', async ({
    page,
  }) => {
    test.setTimeout(180_000);
    const truth = readTruthColours(
      fs.readFileSync(path.join(repoRoot, 'tests/corpus/colours.toml'), 'utf8'),
    );

    for (const name of ['photo-contrast-4.jpg', 'photo-contrast-2.jpg']) {
      const imagePath = path.join(repoRoot, 'tests/corpus/real', name);
      await page.setViewportSize({ width: 1000, height: 900 });
      await page.goto('/');
      await page.setInputFiles('#file', imagePath);
      await expect(page.locator('#image-status')).toContainText(
        'Loaded 1280x720',
      );
      await ensureModelReady(page);

      await findButton(page).click();
      await expect(findStatus(page)).toContainText(/Found|No text found/, {
        timeout: 120_000,
      });

      // Only a High estimate sets a colour, so every colour here is one.
      const truthRgb = hexToRgb(truth[name]);
      const colours = (await canvasAreas(page))
        .map((area) => area.colour)
        .filter((colour) => colour !== null);
      const highCount = colours.length;
      const matched = colours.some((colour) =>
        hexToRgb(colour).every(
          (channel, index) => Math.abs(channel - truthRgb[index]) <= 16,
        ),
      );

      // Do not require every line to be found or every line to be High. At
      // least one High estimate must be within 16 per channel of the truth.
      expect(highCount).toBeGreaterThan(0);
      expect(matched).toBe(true);
    }
  });
});

test.describe('the find flow with a stubbed detector', () => {
  test('works on a flat graphic and measures the lines at once', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');
    await findText(page);

    await expect(findStatus(page)).toHaveText(
      'Found 2 lines of text. 1 has an estimated colour. 1 needs a text colour.',
    );
    await expect(page.locator('#area-list > li')).toHaveCount(2);
    // The first half of `text_rows` holds the white lines, so it is High.
    const area = areaItem(page);
    await expect(area.locator('[data-field="colour"]')).toHaveValue('#ffffff');
    await expect(area.locator('.badge')).not.toContainText('UNVERIFIED');
    await expect(area.locator('.badge')).not.toContainText('NOT RUN');
    // The half with no text has no colour, so it is never a pass.
    await expect(areaItem(page, 1).locator('.badge')).toContainText(
      'UNVERIFIED',
    );
    await expect(page.locator('#status-badge')).not.toContainText('PASS');
  });

  test('asks before downloading, then searches once by itself', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'not-downloaded', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(0);

    // Saying no changes nothing and gives focus back.
    await page
      .getByRole('dialog')
      .getByRole('button', { name: 'Cancel' })
      .click();
    await expect(findButton(page)).toBeFocused();
    await expect(page.locator('#area-list > li')).toHaveCount(0);
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(0);

    await findButton(page).click();
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(findStatus(page)).toContainText('Found 2 lines of text.');
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(1);
  });

  test('a line with no colour is not measured until one is set', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');
    await findText(page);

    await expect(findStatus(page)).toHaveText(
      'Found 2 lines of text. 2 need a text colour.',
    );
    const area = areaItem(page);
    await expect(area.locator('[data-field="colour"]')).toHaveValue('');
    await expect(area.locator('.badge')).toContainText('UNVERIFIED');
    await expect(area.locator('[data-role="result"]')).toContainText(
      'Set the text colour for Area 1 to check it.',
    );
    // No colour means no analysis request and no report.
    await expect
      .poll(async () => (await page.locator('#report-json').textContent()) ?? '')
      .toBe('');

    // Use a colour that exists in the box, so the analysis has text pixels.
    const colour = await page.evaluate(() => {
      const canvas = document.getElementById('interactive');
      const context = canvas.getContext('2d');
      const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
      return `#${[r, g, b]
        .map((value) => value.toString(16).padStart(2, '0'))
        .join('')}`;
    });
    await area.locator('[data-field="colour"]').fill(colour);
    await expect
      .poll(async () => {
        const text = await page.locator('#report-json').textContent();
        return text ? JSON.parse(text).areas.length : 0;
      })
      .toBe(1);
    await expect(area.locator('[data-role="result"]')).not.toContainText(
      'Set the text colour',
    );
    await expect(
      areaItem(page, 1).locator('[data-role="result"]'),
    ).toContainText('Set the text colour for Area 2 to check it.');
  });

  test('a second search adds nothing and causes no overlap error', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await loadImage(page, textRowsFixturePath, '400x200');
    await findText(page);
    const before = await canvasAreas(page);
    await findText(page);
    await expect(findStatus(page)).toHaveText(
      'Found 2 lines of text. They all overlap areas you already have, so nothing was added.',
    );
    expect(await canvasAreas(page)).toEqual(before);
    await expect(findButton(page)).toBeFocused();
    await expect(page.locator('#error')).toBeEmpty();
  });

  test('an area the user made is kept, and the line under it is skipped', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await loadImage(page, textRowsFixturePath, '400x200');
    const mine = { x: 10, y: 10, width: 50, height: 50, colour: '#123456' };
    await setAreaFields(await addArea(page), mine);
    await findText(page);
    await expect(findStatus(page)).toHaveText(
      'Found 2 lines of text. 1 needs a text colour. 1 was not added because it overlaps another area.',
    );
    const areas = await canvasAreas(page);
    expect(areas).toHaveLength(2);
    expect(areas[0]).toMatchObject(mine);
    expect(areas[1]).toMatchObject({ x: 200, y: 0, width: 200, height: 200 });
    await expect(page.locator('#error')).toBeEmpty();
  });

  test('missing text can be added without covering the found lines', async ({
    page,
  }) => {
    await useStubDetector(page, {
      status: 'ready',
      boxes: [{ x: 40, y: 30, width: 122, height: 24 }],
    });
    await loadImage(page, textRowsFixturePath, '400x200');
    await expect(page.locator('#missing-text')).toBeHidden();
    await findText(page);
    await expect(page.locator('#missing-text')).toContainText(
      'Is any text missing?',
    );
    await page.getByRole('button', { name: 'Add missing text' }).click();
    await expect(page.locator('#area-list > li')).toHaveCount(2);
    await expect(areaItem(page, 1).locator('.area-body')).toBeVisible();
    // A new area is 120x30 here. The top left corner is free: the line starts
    // at y 30, and areas that only touch do not overlap.
    expect((await canvasAreas(page))[1]).toMatchObject({
      x: 0,
      y: 0,
      width: 120,
      height: 30,
    });
    // Longer than the analysis delay, so an overlap error would have shown.
    await waitForChecks(page);
    await expect(page.locator('#error')).toBeEmpty();
  });

  test('after a search the page says a box may not be text', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await loadImage(page, photoFixturePath, '400x200');
    const prompt = page.locator('#not-text');
    await expect(prompt).toBeHidden();
    await findText(page);
    await expect(prompt).toBeVisible();
    await expect(prompt).toHaveText(
      'Is any box not text? The search can also box things in the picture that are not text. Delete any box that is not text, or it will count in the result.',
      { useInnerText: true },
    );
    // Next to the other question, and both stay while a found box is left.
    await expect(page.locator('#missing-text + #not-text')).toHaveCount(1);
    await areaItem(page, 0).getByRole('button', { name: 'Delete Area 1' }).click();
    await expect(page.locator('#area-list > li')).toHaveCount(1);
    await expect(prompt).toBeVisible();
    await expect(page.locator('#missing-text')).toBeVisible();

    // A new image has not been searched yet.
    await loadImage(page, textRowsFixturePath, '400x200');
    await expect(prompt).toBeHidden();
    await expect(page.locator('#missing-text')).toBeHidden();
  });

  test('deleting every found box with the keyboard takes the question away', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');
    await findText(page);
    await expect(page.locator('#result-heading')).toBeFocused();
    const addButton = page.getByRole('button', { name: 'Add area', exact: true });
    for (const left of [1, 0]) {
      await expect(page.locator('#not-text')).toBeVisible();
      await page.locator('#area-boxes [tabindex="0"]').focus();
      await page.keyboard.press('Delete');
      await expect(page.locator('#area-list > li')).toHaveCount(left);
      await expect(addButton).toBeFocused();
    }
    await expect(page.locator('#not-text')).toBeHidden();
    await expect(page.locator('#missing-text')).toBeVisible();

    // The next action works from where the focus is. A box made by hand does
    // not bring the question back; a new search that finds lines does.
    await page.keyboard.press('Enter');
    await expect(page.locator('#area-list > li')).toHaveCount(1);
    await expect(page.locator('#not-text')).toBeHidden();
    await page.locator('#area-boxes [tabindex="0"]').focus();
    await page.keyboard.press('Delete');
    await expect(page.locator('#area-list > li')).toHaveCount(0);
    await findText(page);
    await expect(page.locator('#area-list > li')).toHaveCount(2);
    await expect(page.locator('#not-text')).toBeVisible();
  });

  test('a found box that was moved still counts as found', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await loadImage(page, photoFixturePath, '400x200');
    await findText(page);
    await areaItem(page, 1).getByRole('button', { name: /^Area 2/ }).click();
    await areaItem(page, 1).getByRole('button', { name: 'Delete Area 2' }).click();
    await expect(page.locator('#area-list > li')).toHaveCount(1);
    const [before] = await canvasAreas(page);
    await page.locator('#area-boxes [tabindex="0"]').focus();
    await page.keyboard.press('Shift+ArrowLeft');
    await expect
      .poll(async () => (await canvasAreas(page))[0].width)
      .not.toBe(before.width);
    await expect(page.locator('#not-text')).toBeVisible();
  });

  test('areas drawn by hand do not ask whether a box is text', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await loadImage(page, textRowsFixturePath, '400x200');
    await addArea(page);
    await waitForChecks(page);
    await expect(page.locator('#area-list > li')).toHaveCount(1);
    await expect(page.locator('#not-text')).toBeHidden();
    await expect(page.locator('#missing-text')).toBeHidden();
  });

  test('works with the keyboard only', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await tabUntil(page, '#find-text');
    await page.keyboard.press('Enter');
    await expect(page.locator('#result-heading')).toBeFocused();
    await expect(findStatus(page)).toContainText('Found 2 lines of text.');
    // The first line needs a colour, so its field is a few tabs away.
    await tabUntil(page, '[data-field="colour"]', 5);
  });

  test('cancel during detection announces it and changes nothing', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'slow' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'Preparing image',
    );
    await expect(
      page.getByRole('button', { name: 'Cancel detection' }),
    ).toBeVisible();
    await page.getByRole('button', { name: 'Cancel detection' }).click();
    await expect(page.locator('#find-text-model-status')).toHaveText(
      'Detection cancelled. Nothing changed.',
    );
    await expect(page.locator('#area-list > li')).toHaveCount(0);
    await expect(page.locator('#find-text')).toBeFocused();
    expect(
      await page.evaluate(() => document.activeElement === document.body),
    ).toBe(false);
  });

  test('a second press while running is ignored', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'slow' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'Preparing image',
    );
    await expect(page.locator('#find-text')).toBeDisabled();
    await expect(page.locator('#find-text')).toHaveAttribute(
      'aria-describedby',
      'find-text-model-status',
    );

    await page.locator('#find-text').click({ force: true });
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(1);

    await page.getByRole('button', { name: 'Cancel detection' }).click();
  });

  test('no text found never claims a pass', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'no-text' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');
    await findText(page);

    await expect(findStatus(page)).toHaveText(
      'No text found. That does not mean the image passes: add areas yourself where there is text.',
    );
    await expect(page.locator('#missing-text')).toBeVisible();
    // Nothing was boxed, so there is no box to ask about, also after one is
    // drawn by hand.
    await expect(page.locator('#not-text')).toBeHidden();
    await expect(findButton(page)).toBeFocused();
    await addArea(page);
    await expect(page.locator('#area-list > li')).toHaveCount(1);
    await expect(page.locator('#missing-text')).toBeVisible();
    await expect(page.locator('#not-text')).toBeHidden();
    await expect(page.locator('#status-badge')).not.toContainText('PASS');
  });

  test('missing model files reset the panel to not downloaded', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'missing' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'The model files are missing from browser storage.',
    );
    await expect(page.locator('#detector-status')).toContainText(
      'not downloaded',
    );
    await expect(page.locator('#find-text-model-download')).toBeVisible();
    await expect(page.locator('#find-text')).toBeFocused();
  });

  test('an unsupported browser shows the reason and the manual fallback', async ({
    page,
  }) => {
    await useStubDetector(page, {
      support: 'unsupported',
      status: 'not-downloaded',
    });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'This browser does not support WebAssembly SIMD',
    );
    await expect(page.locator('#find-text-model-status')).toContainText(
      'You can still draw areas yourself.',
    );
    await expect(page.locator('#find-text-model-download')).toBeHidden();
  });

  test('a worker failure is reported', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'worker' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'The text detection worker failed. Try again.',
    );
    await expect(page.locator('#find-text')).toBeFocused();
  });

  test('an image too small is reported', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'input' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await findButton(page).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'The image is too small to analyse.',
    );
  });

  test('save and load round-trip a not-set colour', async ({ page }, testInfo) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');
    await findText(page);

    const area = page.locator('#area-list > li').first();
    await expect(area.locator('[data-field="colour"]')).toHaveValue('');

    const downloadPromise = page.waitForEvent('download');
    await openMore(page, 'more-files');
    await page.getByRole('button', { name: 'Save areas' }).click();
    const download = await downloadPromise;
    const savedPath = testInfo.outputPath('not-set.areas.json');
    await download.saveAs(savedPath);
    const saved = JSON.parse(fs.readFileSync(savedPath, 'utf8'));
    expect(saved.areas[0].colour).toBeNull();

    await page.reload();
    await loadImage(page, photoFixturePath, '400x200');
    await page.setInputFiles('#load-areas', savedPath);
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('button', { name: 'Replace areas' }).click();
    await expect(page.locator('#area-list > li')).toHaveCount(2);

    const loaded = page.locator('#area-list > li').first();
    await expect(loaded.locator('[data-field="colour"]')).toHaveValue('');
    await expect(loaded.locator('.badge')).toContainText('UNVERIFIED');
    await expect(loaded.locator('[data-role="result"]')).toContainText(
      'Set the text colour for Area 1 to check it.',
    );
  });
});
