// Ratio audit (docs/RATIO-AUDIT.md): a failing ratio must not be shown as one
// that passes. WCAG 2.x ratios are not rounded: 4.499:1 does not meet 4.5:1.
import zlib from 'node:zlib';
import { test, expect } from '@playwright/test';

import { addArea, findButton, setAreaFields } from './helpers.js';

/** A PNG of RGBA pixels from `pixel(x, y)`: 8-bit RGBA, filter 0 on each row. */
function encodePng(width, height, pixel) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
    const length = Buffer.alloc(4);
    length.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(zlib.crc32(body));
    return Buffer.concat([length, body, crc]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 6, 0, 0, 0], 8);
  const rows = Buffer.alloc(height * (1 + width * 4));
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      rows.set(pixel(x, y), y * (1 + width * 4) + 1 + x * 4);
    }
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(rows)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// Defect, kept as an expected failure until it is fixed: `test.fail` passes
// while the page still shows "4.50:1" and reports when that changes.
//
// White on #807474, worked by hand: R 128 -> 0.215861, G and B 116 ->
// 0.174647; L = 0.2126 x 0.215861 + 0.7864 x 0.174647 = 0.183410;
// 1.05 / 0.233410 = 4.4985:1. Every background pixel has that ratio, so the
// area fails with 100% below 4.5:1 and its typical ratio is 4.4985:1.
test('a failing typical ratio just under 4.5 is not shown as 4.50', async ({ page }) => {
  test.fail(true, 'Defect: toFixed(2) rounds 4.4985 up to 4.50 on a FAIL row');
  const png = encodePng(40, 20, (x, y) =>
    x >= 18 && x < 22 && y >= 5 && y < 15 ? [255, 255, 255, 255] : [0x80, 0x74, 0x74, 255],
  );
  await page.goto('/');
  await page.setInputFiles('#file', { name: 'just-under.png', mimeType: 'image/png', buffer: png });
  await expect(page.locator('#image-status')).toContainText('Loaded 40x20');
  await expect(findButton(page)).toBeEnabled();
  const area = await addArea(page);
  await setAreaFields(area, { x: 0, y: 0, width: 40, height: 20, colour: '#ffffff' });
  await expect(area.locator('.badge')).toContainText('FAIL');

  const shown = await area.locator('.area-ratio').textContent();
  expect(Number.parseFloat(shown)).toBeLessThan(4.5);
});
