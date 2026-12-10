import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';

import { estimateCropRect } from '../estimate-crop.js';
import { loadImage, repoRoot, saveScreenshot } from './helpers.js';

const REAL_DIR = path.join(repoRoot, 'tests/corpus/real');

function corpusImages() {
  return fs
    .readdirSync(REAL_DIR)
    .filter((name) => name.endsWith('.jpg'))
    .sort();
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

/**
 * The crop is not used by the page. This test records why.
 *
 * The estimator's ring is clipped identically in the crop, but its
 * `MAX_COMPONENT_HEIGHT_PERCENT` cap is relative to the frame height. A crop
 * with a smaller height can reject a component the full frame keeps, which
 * changes the runner-up and, on one labelled box, the confidence. The page
 * therefore passes the full frame. If this test starts failing because the
 * corpus changed, re-check the crop before changing the page.
 */
test('the crop matches the full frame except where the component cap is frame-relative', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  const mismatches = [];
  let checked = 0;

  for (const name of corpusImages()) {
    const areasPath = path.join(REAL_DIR, `${name}.areas.json`);
    if (!fs.existsSync(areasPath)) {
      continue;
    }
    const file = JSON.parse(fs.readFileSync(areasPath, 'utf8'));
    const { image, areas } = file;
    await loadImage(
      page,
      path.join(REAL_DIR, name),
      `${image.width}x${image.height}`,
    );

    const crops = areas.map((area) =>
      estimateCropRect(area, image.width, image.height),
    );
    const results = await page.evaluate(
      async ({ areas, crops, width, height }) => {
        const wasm = await import('/pkg/framecheck_wasm.js');
        await wasm.default();
        const canvas = document.getElementById('interactive');
        const context = canvas.getContext('2d');
        const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
        const out = [];
        for (let index = 0; index < areas.length; index += 1) {
          const area = areas[index];
          const crop = crops[index];
          const full = JSON.parse(
            wasm.estimate_text_colour(
              data,
              width,
              height,
              area.x,
              area.y,
              area.width,
              area.height,
            ),
          );
          const cropData = new Uint8ClampedArray(crop.width * crop.height * 4);
          for (let y = 0; y < crop.height; y += 1) {
            const source = ((crop.y + y) * width + crop.x) * 4;
            cropData.set(
              data.subarray(source, source + crop.width * 4),
              y * crop.width * 4,
            );
          }
          const cropped = JSON.parse(
            wasm.estimate_text_colour(
              cropData,
              crop.width,
              crop.height,
              crop.areaX,
              crop.areaY,
              area.width,
              area.height,
            ),
          );
          out.push({ full, cropped });
        }
        return out;
      },
      { areas, crops, width: image.width, height: image.height },
    );

    results.forEach((result, index) => {
      checked += 1;
      if (JSON.stringify(result.full) !== JSON.stringify(result.cropped)) {
        mismatches.push({
          name,
          area: areas[index],
          full: result.full,
          cropped: result.cropped,
        });
      }
    });
  }

  // 34 labelled boxes over the fourteen real images.
  expect(checked).toBe(34);
  // The crop is equivalent on 32 boxes. On these two the smaller frame height
  // makes the component cap reject a component the full frame keeps.
  expect(mismatches.map((mismatch) => mismatch.name)).toEqual([
    'photo-contrast-1.jpg',
    'photo-contrast-6.jpg',
  ]);
  // The estimated colour is the same; only the runner-up and, on
  // photo-contrast-6, the confidence differ.
  for (const mismatch of mismatches) {
    expect(mismatch.cropped.colour).toBe(mismatch.full.colour);
  }
  const confidenceChanged = mismatches.find(
    (mismatch) => mismatch.cropped.confidence !== mismatch.full.confidence,
  );
  expect(confidenceChanged?.name).toBe('photo-contrast-6.jpg');
  expect(confidenceChanged.full.confidence).toBe('high');
  expect(confidenceChanged.cropped.confidence).toBe('low');
});
