import { test } from 'node:test';
import assert from 'node:assert/strict';

import { largerArea } from '../../find-text.js';

// "Make the box larger" grows a box by a quarter of the letter height on each
// side. The page has no letter height, so the box's own height stands for it.
// The images are 400x300 and every expected number is worked out by hand.
const box = (id, x, y, width, height, more = {}) => ({ id, x, y, width, height, ...more });
const grown = (areas, id) => largerArea(areas, id, 400, 300);

test('a box grows by a quarter of its height on each side and keeps the rest', () => {
  // 40 / 4 = 10 on each side.
  const area = box(1, 100, 100, 200, 40, { colour: '#ffffff', outlined: true });
  assert.deepEqual(grown([area], 1), {
    area: { ...area, x: 90, y: 90, width: 220, height: 60 },
  });
  assert.equal(area.x, 100);
});

test('the growth is whole pixels, and at least one', () => {
  // 30 / 4 = 7.5, rounded to 8.
  assert.deepEqual(grown([box(1, 39, 130, 8, 30)], 1).area, box(1, 31, 122, 24, 46));
  // 1 / 4 rounds to 0, which would do nothing.
  assert.deepEqual(grown([box(1, 50, 50, 9, 1)], 1).area, box(1, 49, 49, 11, 3));
});

test('growing stops at the edges of the image', () => {
  // The left side has 4 of the 10 px; the right goes from 204 to 214.
  assert.deepEqual(grown([box(1, 4, 100, 200, 40)], 1).area, box(1, 0, 90, 214, 60));
  // Right 396 to 400, bottom 295 to 300, left 196 to 186, top 255 to 245.
  assert.deepEqual(grown([box(1, 196, 255, 200, 40)], 1).area, box(1, 186, 245, 214, 55));
  assert.deepEqual(grown([box(1, 0, 0, 400, 300)], 1), {
    refused: "Can't make Area 1 larger: it already fills the image.",
  });
});

test('a turned box grows in its own frame and keeps its angle and centre', () => {
  // The centre (200, 120) stays: 90 + 220 / 2 and 90 + 60 / 2.
  assert.deepEqual(
    grown([box(1, 100, 100, 200, 40, { angle: 30 })], 1).area,
    box(1, 90, 90, 220, 60, { angle: 30 }),
  );
});

test('a turned box that would not fit inside the image does not grow', () => {
  const refused = "Can't make Area 1 larger: it would not fit inside the image.";
  // Turned by 90 the grown box is 220 high about its centre. At y = 110 it runs
  // from 0 to 220, which fits. At y = 109 it would start at -1.
  const at = (centre) => box(1, 100, centre - 20, 200, 40, { angle: 90 });
  assert.deepEqual(grown([at(110)], 1).area, box(1, 90, 80, 220, 60, { angle: 90 }));
  assert.deepEqual(grown([at(109)], 1), { refused });
  // The turned corners fit (0 to 300 down) but the stored box would start at -5.
  assert.deepEqual(grown([box(1, 5, 130, 280, 40, { angle: 90 })], 1), { refused });
});

test('a box does not grow over another area, measured or not', () => {
  const second = box(7, 100, 100, 200, 40, { colour: '#ffffff' });
  // The grown box ends at 100 + 40 + 10 = 150.
  const third = (y) => box(9, 100, y, 200, 40, { colour: null });
  const first = box(3, 0, 0, 20, 20);
  assert.deepEqual(grown([first, second, third(149)], 7), {
    refused: "Can't make Area 2 larger without overlapping Area 3.",
  });
  // Boxes that only touch do not overlap.
  assert.deepEqual(grown([first, second, third(150)], 7).area.height, 60);
  // Turned by 90 about (200, 175) this one starts at 175 - 30 = 145.
  assert.deepEqual(grown([first, second, box(9, 170, 155, 60, 40, { angle: 90 })], 7), {
    refused: "Can't make Area 2 larger without overlapping Area 3.",
  });
});
