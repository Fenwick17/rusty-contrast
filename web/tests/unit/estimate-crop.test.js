import test from 'node:test';
import assert from 'node:assert/strict';

import {
  ESTIMATE_RING_FRACTION,
  ESTIMATE_RING_MIN,
  estimateCropRect,
  estimateRingWidth,
} from '../../estimate-crop.js';

// Hand-computed values. The ring width is max(4, round(0.3 * height)).

test('the ring constants match the estimator', () => {
  assert.equal(ESTIMATE_RING_MIN, 4);
  assert.equal(ESTIMATE_RING_FRACTION, 0.3);
});

test('the ring width uses the minimum below a 14 px box', () => {
  // round(0.3 * 10) = 3, so the minimum 4 wins.
  assert.equal(estimateRingWidth(10), 4);
  // round(0.3 * 13) = 4, exactly the minimum.
  assert.equal(estimateRingWidth(13), 4);
  // round(0.3 * 14) = 4.2 -> 4.
  assert.equal(estimateRingWidth(14), 4);
});

test('the ring width rounds the fraction above the minimum', () => {
  // round(0.3 * 15) = 4.5 -> 5 (round half up).
  assert.equal(estimateRingWidth(15), 5);
  // round(0.3 * 20) = 6.
  assert.equal(estimateRingWidth(20), 6);
  // round(0.3 * 100) = 30.
  assert.equal(estimateRingWidth(100), 30);
});

test('a box in the middle is expanded on every side', () => {
  // 100x100 image, box (40, 40, 20, 20). pad = round(0.3 * 20) = 6.
  // Crop: x 34..66, y 34..66, so 32x32. The area sits at (6, 6).
  assert.deepEqual(estimateCropRect({ x: 40, y: 40, width: 20, height: 20 }, 100, 100), {
    x: 34,
    y: 34,
    width: 32,
    height: 32,
    areaX: 6,
    areaY: 6,
  });
});

test('a box at the left edge clips the ring on the left', () => {
  // Box (0, 40, 20, 20), pad 6. Crop x 0..26 (26 wide), y 34..66 (32 high).
  assert.deepEqual(estimateCropRect({ x: 0, y: 40, width: 20, height: 20 }, 100, 100), {
    x: 0,
    y: 34,
    width: 26,
    height: 32,
    areaX: 0,
    areaY: 6,
  });
});

test('a box at the top edge clips the ring on the top', () => {
  // Box (40, 0, 20, 20), pad 6. Crop x 34..66 (32 wide), y 0..26 (26 high).
  assert.deepEqual(estimateCropRect({ x: 40, y: 0, width: 20, height: 20 }, 100, 100), {
    x: 34,
    y: 0,
    width: 32,
    height: 26,
    areaX: 6,
    areaY: 0,
  });
});

test('a box at the right edge clips the ring on the right', () => {
  // Box (80, 40, 20, 20), pad 6. Crop x 74..100 (26 wide), y 34..66 (32 high).
  assert.deepEqual(estimateCropRect({ x: 80, y: 40, width: 20, height: 20 }, 100, 100), {
    x: 74,
    y: 34,
    width: 26,
    height: 32,
    areaX: 6,
    areaY: 6,
  });
});

test('a box at the bottom edge clips the ring on the bottom', () => {
  // Box (40, 80, 20, 20), pad 6. Crop x 34..66 (32 wide), y 74..100 (26 high).
  assert.deepEqual(estimateCropRect({ x: 40, y: 80, width: 20, height: 20 }, 100, 100), {
    x: 34,
    y: 74,
    width: 32,
    height: 26,
    areaX: 6,
    areaY: 6,
  });
});

test('a box at the top-left corner clips two sides', () => {
  // Box (0, 0, 20, 20), pad 6. Crop x 0..26, y 0..26, so 26x26.
  assert.deepEqual(estimateCropRect({ x: 0, y: 0, width: 20, height: 20 }, 100, 100), {
    x: 0,
    y: 0,
    width: 26,
    height: 26,
    areaX: 0,
    areaY: 0,
  });
});

test('a box at the bottom-right corner clips two sides', () => {
  // Box (80, 80, 20, 20), pad 6. Crop x 74..100, y 74..100, so 26x26.
  assert.deepEqual(estimateCropRect({ x: 80, y: 80, width: 20, height: 20 }, 100, 100), {
    x: 74,
    y: 74,
    width: 26,
    height: 26,
    areaX: 6,
    areaY: 6,
  });
});

test('a box covering the whole image has no ring to add', () => {
  // Box (0, 0, 100, 100), pad 30. Every side is clipped, so the crop is the
  // image and the area offset is zero.
  assert.deepEqual(estimateCropRect({ x: 0, y: 0, width: 100, height: 100 }, 100, 100), {
    x: 0,
    y: 0,
    width: 100,
    height: 100,
    areaX: 0,
    areaY: 0,
  });
});

test('a tiny image is never expanded past its bounds', () => {
  // 3x3 image, box (0, 0, 3, 3). pad = max(4, round(0.9)) = 4, but every side
  // is clipped, so the crop is the 3x3 image.
  assert.deepEqual(estimateCropRect({ x: 0, y: 0, width: 3, height: 3 }, 3, 3), {
    x: 0,
    y: 0,
    width: 3,
    height: 3,
    areaX: 0,
    areaY: 0,
  });
});

test('a 1x1 box in a 10x10 image uses the minimum ring', () => {
  // pad = max(4, round(0.3)) = 4. Crop x 0..5, y 0..5, so 5x5.
  assert.deepEqual(estimateCropRect({ x: 0, y: 0, width: 1, height: 1 }, 10, 10), {
    x: 0,
    y: 0,
    width: 5,
    height: 5,
    areaX: 0,
    areaY: 0,
  });
});

test('the crop always contains the area', () => {
  const cases = [
    { area: { x: 10, y: 10, width: 20, height: 20 }, width: 100, height: 100 },
    { area: { x: 0, y: 0, width: 100, height: 100 }, width: 100, height: 100 },
    { area: { x: 95, y: 95, width: 5, height: 5 }, width: 100, height: 100 },
    { area: { x: 1, y: 2, width: 3, height: 4 }, width: 5, height: 6 },
  ];
  for (const { area, width, height } of cases) {
    const crop = estimateCropRect(area, width, height);
    assert.ok(crop.x <= area.x, 'crop starts at or before the area');
    assert.ok(crop.y <= area.y, 'crop starts at or before the area');
    assert.ok(crop.x + crop.width >= area.x + area.width, 'crop covers the right edge');
    assert.ok(crop.y + crop.height >= area.y + area.height, 'crop covers the bottom edge');
    assert.equal(crop.areaX, area.x - crop.x);
    assert.equal(crop.areaY, area.y - crop.y);
  }
});
