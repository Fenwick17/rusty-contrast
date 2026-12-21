import { expect, test } from '@playwright/test';

import {
  addArea,
  loadFixture,
  readReport,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

// Does the check ever measure the page's own drawings (the red FAIL tint, the
// area outline and its handles, the heatmap)? The core worker reads the decoded
// file, never the visible canvas, so the numbers must not change when the
// overlay is on screen. docs/OVERLAY-MEASURE-CHECK.md has the trace.

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

// The fixture's right half is #b0b7c7 with white text: it fails (2.01:1), so
// the area gets the red FAIL tint and the heatmap.
const RIGHT = { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' };

/** The check's request for one typed, upright area, with the page's settings. */
function requestFor(area) {
  const value = (id) => document.getElementById(id).valueAsNumber;
  return JSON.stringify({
    areas: [area],
    threshold: document.getElementById('large-text').checked ? 3.0 : 4.5,
    text_tolerance: Math.round(value('text-tolerance')),
    edge_radius: Math.round(value('edge-radius')),
    max_failing_pct: value('max-failing-pct'),
    max_text_share: value('max-text-share'),
  });
}

/** The measured numbers of each area, without the parts that are not numbers. */
function numbers(report) {
  return report.areas.map((area) => ({
    status: area.status,
    worst_ratio: area.worst_ratio,
    p05_ratio: area.p05_ratio,
    median_ratio: area.median_ratio,
    failing_pct: area.failing_pct,
    text_pixel_count: area.text_pixel_count,
    background_pixel_count: area.background_pixel_count,
  }));
}

test('the drawn overlay never reaches the measurement', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await loadFixture(page);
  const item = await addArea(page);
  await setAreaFields(item, RIGHT);
  await expect(item.locator('.area-select .badge')).toContainText('FAIL');
  await waitForChecks(page);
  const before = await readReport(page);
  expect(before.areas).toHaveLength(1);

  // The overlay is on screen: inside the box, the visible canvas no longer
  // holds the file's pixels.
  const changed = await page.evaluate(async ({ x, y, width, height }) => {
    const canvas = document.getElementById('interactive');
    const shown = canvas.getContext('2d').getImageData(x, y, width, height).data;
    const input = document.getElementById('file');
    const bitmap = await createImageBitmap(input.files[0], { colorSpaceConversion: 'none' });
    const original = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d');
    original.drawImage(bitmap, 0, 0);
    const file = original.getImageData(x, y, width, height).data;
    let count = 0;
    for (let index = 0; index < file.length; index += 4) {
      if (
        file[index] !== shown[index] ||
        file[index + 1] !== shown[index + 1] ||
        file[index + 2] !== shown[index + 2]
      ) {
        count += 1;
      }
    }
    return count;
  }, RIGHT);
  expect(changed).toBeGreaterThan(0);

  // Check again while the overlay is drawn: move the box away and back, so the
  // page sends two new requests and ends on the first one.
  await setAreaFields(item, { width: 199 });
  await waitForChecks(page);
  await setAreaFields(item, { width: 200 });
  await waitForChecks(page);
  const after = await readReport(page);
  expect(numbers(after)).toEqual(numbers(before));

  // The same request in the core directly: on the file's pixels it gives the
  // page's numbers, and on the visible canvas (with the overlay) it does not,
  // so the first comparison above could have failed.
  const direct = await page.evaluate(
    async ({ area, requestSource }) => {
      const request = new Function(`return (${requestSource})`)()(area);
      const core = await import('/pkg/contrasty_wasm.js');
      await core.default();
      const measure = (rgba, width, height) => {
        const output = core.analyse_flat(rgba, width, height, request);
        try {
          return JSON.parse(output.report_json);
        } finally {
          output.free();
        }
      };
      const input = document.getElementById('file');
      const bitmap = await createImageBitmap(input.files[0], { colorSpaceConversion: 'none' });
      const original = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d');
      original.drawImage(bitmap, 0, 0);
      const file = original.getImageData(0, 0, bitmap.width, bitmap.height).data;
      const canvas = document.getElementById('interactive');
      const shown = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
      return {
        file: measure(file, bitmap.width, bitmap.height),
        shown: measure(shown, canvas.width, canvas.height),
      };
    },
    { area: RIGHT, requestSource: requestFor.toString() },
  );
  expect(numbers(direct.file)).toEqual(numbers(after));
  expect(numbers(direct.shown)).not.toEqual(numbers(after));
});
