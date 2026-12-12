import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';

import { useStubDetector } from './detector-stub.js';
import {
  findAllText,
  loadImage,
  photoFixturePath,
  repoRoot,
  saveScreenshot,
  suggestionItems,
  textRowsFixturePath,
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

test('a flat graphic keeps the classical suggestions and never touches the model', async ({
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
  await findAllText(page);

  await expect(suggestionItems(page)).toHaveCount(3);
  await expect(page.locator('#suggestions-status')).toHaveText(
    '3 suggestions found.',
  );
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
    await expect(
      page.getByRole('button', { name: 'Find text automatically' }),
    ).toBeEnabled();

    // The classical pass says photographic, then the page offers the model.
    await page.getByRole('button', { name: 'Find text automatically' }).click();
    await expect(page.locator('#find-text-model')).toBeVisible();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'This looks like a photo',
    );
    await expect(page.locator('#find-text-model-download')).toBeVisible();
    expect(modelRequests).toEqual([]);

    // Opening the dialog still makes no model request.
    await page.locator('#find-text-model-download').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await expect(page.locator('#detector-confirm-heading')).toBeFocused();
    expect(modelRequests).toEqual([]);

    // Confirming downloads the model, then detection runs once automatically.
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.locator('#detector-status')).toContainText('ready', {
      timeout: 120_000,
    });
    await expect(page.locator('#suggestions-status')).toContainText(
      /Found|No text found/,
      { timeout: 120_000 },
    );
  });

  test('the explicit model button finds text on a real photo', async ({
    page,
  }) => {
    test.setTimeout(180_000);
    await page.setViewportSize({ width: 1000, height: 900 });
    await page.goto('/');
    await page.setInputFiles('#file', photoContrast2);
    await expect(page.locator('#image-status')).toContainText('Loaded 1280x720');

    const button = page.getByRole('button', {
      name: 'Find text with the text detection model',
    });
    await expect(button).toBeEnabled();
    await button.click();

    // The model is not downloaded yet, so the explicit flow offers it.
    await expect(page.locator('#find-text-model')).toBeVisible();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'Finding text with the text detection model needs the model.',
    );
    await expect(page.locator('#find-text-model-download')).toBeVisible();

    await page.locator('#find-text-model-download').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.locator('#detector-status')).toContainText('ready', {
      timeout: 120_000,
    });
    await expect(page.locator('#suggestions-status')).toContainText(
      /Found|No text found/,
      { timeout: 120_000 },
    );

    // The suggestions come from the model, not the classical detector.
    await expect(page.locator('#suggestions-model-note')).toBeVisible();
    await expect(page.locator('#suggestions-classical-note')).toBeHidden();
    const items = suggestionItems(page);
    await expect(items.first()).toBeVisible();
    expect(await items.count()).toBeGreaterThan(0);
    await expect(items.first()).toContainText('from the text detection model');

    // At least one model box overlaps a labelled line with IoU >= 0.5. This
    // does not require every line to be found.
    const suggestions = await page.evaluate(() =>
      JSON.parse(
        document.getElementById('interactive').dataset.suggestions ?? '[]',
      ),
    );
    const labelled = JSON.parse(
      fs.readFileSync(photoContrast2Areas, 'utf8'),
    ).areas;
    const best = Math.max(
      ...suggestions.flatMap((suggestion) =>
        labelled.map((area) => intersectionOverUnion(area, suggestion)),
      ),
    );
    expect(best).toBeGreaterThanOrEqual(0.5);
  });

  test('the real model estimates a High suggestion within 16 per channel of the truth', async ({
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

      await page
        .getByRole('button', {
          name: 'Find text with the text detection model',
        })
        .click();
      await expect(page.locator('#suggestions-status')).toContainText(
        /Found|No text found/,
        { timeout: 120_000 },
      );

      const items = suggestionItems(page);
      const count = await items.count();
      expect(count).toBeGreaterThan(0);

      const truthRgb = hexToRgb(truth[name]);
      let highCount = 0;
      let matched = false;
      for (let index = 0; index < count; index += 1) {
        const text = await items.nth(index).textContent();
        const match = text.match(/Estimated text colour (#[0-9a-f]{6})/i);
        if (!match) {
          continue;
        }
        highCount += 1;
        const estimate = hexToRgb(match[1]);
        const within = estimate.every(
          (channel, channelIndex) =>
            Math.abs(channel - truthRgb[channelIndex]) <= 16,
        );
        if (within) {
          matched = true;
        }
      }

      // Do not require every line to be found or every line to be High. At
      // least one High estimate must be within 16 per channel of the truth.
      expect(highCount).toBeGreaterThan(0);
      expect(matched).toBe(true);
    }
  });
});

test.describe('the explicit model button with a stubbed detector', () => {
  test('runs on a flat graphic the classical check would keep', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');

    await page
      .getByRole('button', {
        name: 'Find text with the text detection model',
      })
      .click();

    await expect(page.locator('#suggestions-status')).toHaveText(
      'Found 2 possible text lines. 0 have an estimated text colour. 1 has possible colours to choose from.',
    );
    await expect(page.locator('#suggestions-model-note')).toBeVisible();
    await expect(page.locator('#suggestions-classical-note')).toBeHidden();
    const items = suggestionItems(page);
    await expect(items).toHaveCount(2);
    await expect(items.nth(0)).toContainText('from the text detection model');

    await items
      .nth(0)
      .getByRole('button', { name: 'Add Suggestion 1 as an area' })
      .click();
    const area = page.locator('#area-list li').first();
    // The first half of `text_rows` holds two rows of white glyphs and one
    // equal row of #f2c400 glyphs, so white scores exactly 2x the gold. That is
    // below the 3x margin: the estimate is Low, nothing is pre-filled and both
    // colours are offered, white first. High pre-fill is in estimate-ui.spec.js.
    await expect(area.locator('[data-field="colour"]')).toHaveValue('');
    await expect(area.locator('[data-role="colour-estimated"]')).toBeHidden();
    await expect(area.locator('[data-role="result"]')).toContainText(
      'UNVERIFIED',
    );
    const colours = area.locator('.colour-suggestion');
    await expect(colours).toHaveCount(2);
    await expect(colours.nth(0)).toHaveAttribute('data-colour', '#ffffff');
    await expect(colours.nth(1)).toHaveAttribute('data-colour', '#f2c400');
    await colours.nth(0).click();
    await expect(area.locator('[data-field="colour"]')).toHaveValue('#ffffff');
    await expect(area.locator('[data-role="result"]')).not.toContainText(
      'UNVERIFIED',
    );
  });

  test('offers the download and runs detection once', async ({ page }) => {
    await useStubDetector(page, { status: 'not-downloaded', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');

    await page
      .getByRole('button', {
        name: 'Find text with the text detection model',
      })
      .click();
    await expect(page.locator('#find-text-model')).toBeVisible();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'Finding text with the text detection model needs the model.',
    );
    await expect(page.locator('#find-text-model-download')).toBeVisible();
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(0);

    await page.locator('#find-text-model-download').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('button', { name: 'Download', exact: true }).click();
    await expect(page.locator('#suggestions-status')).toHaveText(
      'Found 2 possible text lines. 0 have an estimated text colour. 1 has possible colours to choose from.',
    );
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(1);
  });

  test('cancel returns focus to the explicit model button', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'slow' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');

    const button = page.getByRole('button', {
      name: 'Find text with the text detection model',
    });
    await button.click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'Preparing image',
    );
    await page.getByRole('button', { name: 'Cancel detection' }).click();
    await expect(page.locator('#find-text-model-status')).toHaveText(
      'Detection cancelled. Nothing changed.',
    );
    await expect(button).toBeFocused();
  });

  test('a second press while running is ignored', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'slow' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, textRowsFixturePath, '400x200');

    const button = page.getByRole('button', {
      name: 'Find text with the text detection model',
    });
    await button.click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'Preparing image',
    );
    await expect(button).toBeDisabled();
    await expect(button).toHaveAttribute(
      'aria-describedby',
      'find-text-model-status',
    );

    await button.click({ force: true });
    expect(await page.evaluate(() => window.__detectorStub.calls)).toBe(1);

    await page.getByRole('button', { name: 'Cancel detection' }).click();
  });
});

test.describe('the find flow with a stubbed detector', () => {
  test('model suggestions support Add as area, colour not set, set colour, Add all and Dismiss', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');
    await findAllText(page);

    await expect(page.locator('#suggestions-status')).toHaveText(
      'Found 2 possible text lines. 0 have an estimated text colour.',
    );
    await expect(page.locator('#suggestions-model-note')).toBeVisible();
    const items = suggestionItems(page);
    await expect(items).toHaveCount(2);
    await expect(items.nth(0)).toContainText('from the text detection model');
    await expect(items.nth(0)).not.toContainText('confidence');

    await items
      .nth(0)
      .getByRole('button', { name: 'Add Suggestion 1 as an area' })
      .click();
    await expect(page.locator('#area-list li')).toHaveCount(1);
    const area = page.locator('#area-list li').first();
    await expect(area.locator('[data-field="colour"]')).toHaveValue('');
    await expect(area.locator('[data-role="result"]')).toContainText(
      'UNVERIFIED',
    );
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

    await suggestionItems(page)
      .nth(0)
      .getByRole('button', { name: 'Dismiss Suggestion 1' })
      .click();
    await expect(suggestionItems(page)).toHaveCount(0);
    await expect(page.locator('#area-list li')).toHaveCount(1);

    await findAllText(page);
    await expect(suggestionItems(page)).toHaveCount(2);
    await page.getByRole('button', { name: 'Add all' }).click();
    await expect(page.locator('#area-list li')).toHaveCount(3);
    const second = page.locator('#area-list li').nth(1);
    await expect(second.locator('[data-field="colour"]')).toHaveValue('');
    await expect(second.locator('[data-role="result"]')).toContainText(
      'Set the text colour for Area 2 to check it.',
    );
  });

  test('the model suggestion flow works with the keyboard only', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await tabUntil(page, '#find-text');
    await page.keyboard.press('Enter');
    await expect(page.locator('#suggestions-heading')).toBeFocused();
    await expect(page.locator('#suggestions-status')).toHaveText(
      'Found 2 possible text lines. 0 have an estimated text colour.',
    );

    await tabUntil(
      page,
      'li[data-suggestion-index="0"] button[data-action="add"]',
    );
    await page.keyboard.press('Enter');
    await expect(page.locator('#area-list li')).toHaveCount(1);
    await expect(suggestionItems(page)).toHaveCount(1);
    await expect(
      page.locator('li[data-suggestion-index="0"] button[data-action="add"]'),
    ).toBeFocused();

    await page.keyboard.press('Tab');
    await expect(
      page.locator('li[data-suggestion-index="0"] button[data-action="dismiss"]'),
    ).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(suggestionItems(page)).toHaveCount(0);
    await expect(page.locator('#area-list li')).toHaveCount(1);
    expect(
      await page.evaluate(() => document.activeElement === document.body),
    ).toBe(false);
  });

  test('cancel during detection announces it and changes nothing', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'slow' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await page.getByRole('button', { name: 'Find text automatically' }).click();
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
    await expect(suggestionItems(page)).toHaveCount(0);
    await expect(page.locator('#area-list li')).toHaveCount(0);
    await expect(page.locator('#find-text')).toBeFocused();
    expect(
      await page.evaluate(() => document.activeElement === document.body),
    ).toBe(false);
  });

  test('a second press while running is ignored', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'slow' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await page.getByRole('button', { name: 'Find text automatically' }).click();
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
    await findAllText(page);

    await expect(page.locator('#suggestions-status')).toHaveText(
      'No text found. That does not mean the image passes: add areas yourself where there is text.',
    );
    await expect(page.locator('#suggestions-model-note')).toBeHidden();
    await expect(page.locator('#status-badge')).not.toContainText('PASS');
  });

  test('missing model files reset the panel to not downloaded', async ({
    page,
  }) => {
    await useStubDetector(page, { status: 'ready', mode: 'missing' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await page.getByRole('button', { name: 'Find text automatically' }).click();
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

    await page.getByRole('button', { name: 'Find text automatically' }).click();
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

    await page.getByRole('button', { name: 'Find text automatically' }).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'The text detection worker failed. Try again.',
    );
    await expect(page.locator('#find-text')).toBeFocused();
  });

  test('an image too small is reported', async ({ page }) => {
    await useStubDetector(page, { status: 'ready', mode: 'input' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');

    await page.getByRole('button', { name: 'Find text automatically' }).click();
    await expect(page.locator('#find-text-model-status')).toContainText(
      'The image is too small to analyse.',
    );
  });

  test('save and load round-trip a not-set colour', async ({ page }, testInfo) => {
    await useStubDetector(page, { status: 'ready', mode: 'boxes' });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadImage(page, photoFixturePath, '400x200');
    await findAllText(page);

    await suggestionItems(page)
      .nth(0)
      .getByRole('button', { name: 'Add Suggestion 1 as an area' })
      .click();
    const area = page.locator('#area-list li').first();
    await expect(area.locator('[data-field="colour"]')).toHaveValue('');

    const downloadPromise = page.waitForEvent('download');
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
    await expect(page.locator('#area-list li')).toHaveCount(1);

    const loaded = page.locator('#area-list li').first();
    await expect(loaded.locator('[data-field="colour"]')).toHaveValue('');
    await expect(loaded.locator('[data-role="result"]')).toContainText(
      'UNVERIFIED',
    );
    await expect(loaded.locator('[data-role="result"]')).toContainText(
      'Set the text colour for Area 1 to check it.',
    );
  });
});
