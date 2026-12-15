import test from 'node:test';
import assert from 'node:assert/strict';

import {
  HANDLES,
  angleFromDrag,
  areaContainsPoint,
  handlePositions,
  hitHandle,
  keyToRotation,
  parseAngleInput,
  resizeArea,
  rotateHandlePosition,
  turnedAreasOverlap,
  turnedBounds,
  turnedCorners,
  withAngle,
  wrapAngle,
} from '../../state.js';
import { areasOverlap } from '../../find-text.js';

// Rotated areas, docs/ROTATION-DESIGN.md sections 1, 2 and 3. The angle is in
// degrees, clockwise on screen (y points down), about the box centre. Every
// expected value below is worked out by hand in the comment beside it.

const ROOT_HALF = Math.SQRT1_2;

function assertPoint(actual, expected, message) {
  assert.ok(
    Math.abs(actual.x - expected.x) < 1e-9 && Math.abs(actual.y - expected.y) < 1e-9,
    `${message}: got (${actual.x}, ${actual.y}), expected (${expected.x}, ${expected.y})`,
  );
}

test('turnedCorners at 0, 90 and 180 degrees are exact', () => {
  // Box (0, 0) 4x2, centre (2, 1). Corners in order nw, ne, se, sw.
  assert.deepEqual(turnedCorners({ x: 0, y: 0, width: 4, height: 2 }), [
    { x: 0, y: 0 },
    { x: 4, y: 0 },
    { x: 4, y: 2 },
    { x: 0, y: 2 },
  ]);
  // At 90 degrees sin 1, cos 0: (u, v) goes to (2 - v, 1 + u). Local nw
  // (-2, -1) is (3, -1), ne (2, -1) is (3, 3), se (2, 1) is (1, 3), sw (-2, 1)
  // is (1, -1).
  assert.deepEqual(turnedCorners({ x: 0, y: 0, width: 4, height: 2, angle: 90 }), [
    { x: 3, y: -1 },
    { x: 3, y: 3 },
    { x: 1, y: 3 },
    { x: 1, y: -1 },
  ]);
  // At 180 degrees (u, v) goes to (2 - u, 1 - v).
  assert.deepEqual(turnedCorners({ x: 0, y: 0, width: 4, height: 2, angle: 180 }), [
    { x: 4, y: 2 },
    { x: 0, y: 2 },
    { x: 0, y: 0 },
    { x: 4, y: 0 },
  ]);
});

test('turnedCorners at 45 degrees make a diamond', () => {
  // Box (0, 0) 2x2, centre (1, 1). Local nw (-1, -1) goes to
  // (1 - c + s, 1 - s - c) = (1, 1 - √2); ne (1, -1) to (1 + √2, 1).
  const [nw, ne, se, sw] = turnedCorners({ x: 0, y: 0, width: 2, height: 2, angle: 45 });
  assertPoint(nw, { x: 1, y: 1 - 2 * ROOT_HALF }, 'nw');
  assertPoint(ne, { x: 1 + 2 * ROOT_HALF, y: 1 }, 'ne');
  assertPoint(se, { x: 1, y: 1 + 2 * ROOT_HALF }, 'se');
  assertPoint(sw, { x: 1 - 2 * ROOT_HALF, y: 1 }, 'sw');
});

test('turnedBounds are the pixels the turned box touches, clipped to the image', () => {
  // The 45-degree diamond above reaches x and y from 1 - √2 ≈ -0.41 to
  // 1 + √2 ≈ 2.41: floor and ceil give -1 to 3, clipped to 0 to 3.
  assert.deepEqual(
    turnedBounds({ x: 0, y: 0, width: 2, height: 2, angle: 45 }, 10, 10),
    { x: 0, y: 0, width: 3, height: 3 },
  );
  // Box (0, 0) 4x2 at 90 degrees covers x 1 to 3 and y -1 to 3.
  assert.deepEqual(
    turnedBounds({ x: 0, y: 0, width: 4, height: 2, angle: 90 }, 10, 10),
    { x: 1, y: 0, width: 2, height: 3 },
  );
  // At angle 0 the bounds are the box.
  assert.deepEqual(turnedBounds({ x: 3, y: 4, width: 5, height: 6 }, 10, 10), {
    x: 3,
    y: 4,
    width: 5,
    height: 6,
  });
});

test('areaContainsPoint follows the turned box, edges inclusive', () => {
  // Box (0, 0) 4x2 at 90 degrees covers x 1 to 3 and y -1 to 3.
  const turned = { x: 0, y: 0, width: 4, height: 2, angle: 90 };
  assert.equal(areaContainsPoint(turned, { x: 2, y: 3 }), true);
  assert.equal(areaContainsPoint(turned, { x: 1, y: 0 }), true);
  // Inside the upright box but outside the turned one.
  assert.equal(areaContainsPoint(turned, { x: 0, y: 1 }), false);
  assert.equal(areaContainsPoint(turned, { x: 4, y: 1 }), false);
  // The 45-degree diamond holds |dx| + |dy| <= √2 about (1, 1).
  const diamond = { x: 0, y: 0, width: 2, height: 2, angle: 45 };
  assert.equal(areaContainsPoint(diamond, { x: 1, y: 0 }), true);
  assert.equal(areaContainsPoint(diamond, { x: 0, y: 0 }), false);
  assert.equal(areaContainsPoint(diamond, { x: 2, y: 2 }), false);
});

test('handlePositions and hitHandle turn with the box', () => {
  // Box (100, 50) 100x50, centre (150, 75). At 90 degrees (u, v) goes to
  // (150 - v, 75 + u).
  const area = { x: 100, y: 50, width: 100, height: 50, angle: 90 };
  assert.deepEqual(handlePositions(area), {
    nw: { x: 175, y: 25 },
    n: { x: 175, y: 75 },
    ne: { x: 175, y: 125 },
    e: { x: 150, y: 125 },
    se: { x: 125, y: 125 },
    s: { x: 125, y: 75 },
    sw: { x: 125, y: 25 },
    w: { x: 150, y: 25 },
  });
  assert.equal(hitHandle(area, { x: 174, y: 76 }, 4), 'n');
  assert.equal(hitHandle(area, { x: 150, y: 125 }, 4), 'e');
  // The upright position of n, (150, 50), is not a handle when turned.
  assert.equal(hitHandle(area, { x: 150, y: 50 }, 4), null);
});

test('resizeArea at 90 degrees moves the edge in the box frame', () => {
  // Box (100, 50) 100x50, centre (150, 75). At 90 degrees the box's u axis
  // points down the screen, so dragging e by (0, 20) moves the local right
  // edge by u 20: width 120, local centre (10, 0), image centre
  // (150, 75 + 10) = (150, 85), so x 150 - 60 = 90 and y 85 - 25 = 60. The
  // left edge stays at image (150, 75 - 50) = (150, 25).
  const area = { x: 100, y: 50, width: 100, height: 50, angle: 90 };
  assert.deepEqual(resizeArea(area, 'e', 0, 20, 400, 200), {
    x: 90,
    y: 60,
    width: 120,
    height: 50,
    angle: 90,
  });
  // Dragging n by (10, 0) moves the local top edge by v = cos·dy - sin·dx =
  // -10: height 60, local centre (0, -5), image centre (150 + 5, 75) =
  // (155, 75), so x 155 - 50 = 105 and y 75 - 30 = 45.
  assert.deepEqual(resizeArea(area, 'n', 10, 0, 400, 200), {
    x: 105,
    y: 45,
    width: 100,
    height: 60,
    angle: 90,
  });
  // Dragging e far back stops at width 1: the right edge sits at u -49 from
  // the old centre, the local centre at u -49.5, the image centre at
  // (150, 25.5), so x round(149.5) = 150 and y round(0.5) = 1.
  assert.deepEqual(resizeArea(area, 'e', 0, -200, 400, 200), {
    x: 150,
    y: 1,
    width: 1,
    height: 50,
    angle: 90,
  });
});

test('resizeArea at 45 degrees rounds the edge step to whole pixels', () => {
  // A drag of (10, 10) is u = (10 + 10)·√½ ≈ 14.14 along the box, rounded to
  // 14: width 114, local centre (7, 0), image centre (150 + 7·√½, 75 + 7·√½)
  // ≈ (154.95, 79.95), so x round(97.95) = 98 and y round(54.95) = 55.
  const area = { x: 100, y: 50, width: 100, height: 50, angle: 45 };
  assert.deepEqual(resizeArea(area, 'e', 10, 10, 400, 200), {
    x: 98,
    y: 55,
    width: 114,
    height: 50,
    angle: 45,
  });
});

test('resizeArea keeps the turned box clamped like a move', () => {
  // Today's rule: the stored box stays inside the image. Box (0, 0) 100x50 at
  // 90 degrees, centre (50, 25); dragging e by (0, 20) makes width 120 and the
  // image centre (50, 35), so x -10 and y 10. Clamped, x is 0.
  const area = { x: 0, y: 0, width: 100, height: 50, angle: 90 };
  assert.deepEqual(resizeArea(area, 'e', 0, 20, 400, 200), {
    x: 0,
    y: 10,
    width: 120,
    height: 50,
    angle: 90,
  });
});

test('rotateHandlePosition sits outside the middle of the top edge', () => {
  // Box (100, 50) 100x50, centre (150, 75). The handle is at local
  // (0, -25 - 20) = (0, -45).
  const area = { x: 100, y: 50, width: 100, height: 50 };
  assert.deepEqual(rotateHandlePosition(area, 20, 12, 400, 200), {
    x: 150,
    y: 30,
    side: 'top',
  });
  // At 90 degrees (0, -45) goes to (150 + 45, 75) = (195, 75).
  assert.deepEqual(rotateHandlePosition({ ...area, angle: 90 }, 20, 12, 400, 200), {
    x: 195,
    y: 75,
    side: 'top',
  });
});

test('rotateHandlePosition flips to the bottom edge when the top is clipped', () => {
  // Box (100, 10) 100x50, centre (150, 35): the top spot would be y -10, so the
  // handle goes to local (0, 45), image (150, 80).
  const near = { x: 100, y: 10, width: 100, height: 50 };
  assert.deepEqual(rotateHandlePosition(near, 20, 12, 400, 200), {
    x: 150,
    y: 80,
    side: 'bottom',
  });
  // The 12-pixel half handle counts: box y 32 has centre y 57 and a top spot
  // at y 12, just inside; box y 31 puts the spot at y 11, so it flips.
  const edge = { x: 100, y: 32, width: 100, height: 50 };
  assert.equal(rotateHandlePosition(edge, 20, 12, 400, 200).side, 'top');
  assert.equal(
    rotateHandlePosition({ ...edge, y: 31 }, 20, 12, 400, 200).side,
    'bottom',
  );
  // At 180 degrees the box's top is at the bottom of the screen. Box
  // (100, 150) 100x50, centre (150, 175): local (0, -45) is image y 220,
  // outside the 200-pixel image, so local (0, 45) is used: y 175 - 45 = 130.
  assert.deepEqual(
    rotateHandlePosition({ x: 100, y: 150, width: 100, height: 50, angle: 180 }, 20, 12, 400, 200),
    { x: 150, y: 130, side: 'bottom' },
  );
});

test('wrapAngle gives whole degrees from -179 to 180', () => {
  for (const [input, expected] of [
    [0, 0],
    [30, 30],
    [180, 180],
    [-180, 180],
    [181, -179],
    [-181, 179],
    [360, 0],
    [540, 180],
    [-90, -90],
    [29.4, 29],
    [-29.6, -30],
  ]) {
    assert.equal(wrapAngle(input), expected, String(input));
  }
  assert.equal(Object.is(wrapAngle(-0), 0), true);
  assert.equal(Object.is(wrapAngle(-360), 0), true);
});

test('parseAngleInput accepts -180 to 180 and shows -180 as 180', () => {
  for (const [input, expected] of [
    [0, 0],
    [30, 30],
    [-45, -45],
    [180, 180],
    [-180, 180],
    [12.4, 12],
  ]) {
    assert.deepEqual(parseAngleInput(input), { ok: true, angle: expected }, String(input));
  }
  for (const input of [Number.NaN, 181, -180.5, Infinity]) {
    assert.deepEqual(parseAngleInput(input), { ok: false }, String(input));
  }
});

test('angleFromDrag turns by the pointer angle about the centre', () => {
  const centre = { x: 0, y: 0 };
  const start = { x: 10, y: 0 };
  // From east to south is a quarter turn clockwise on screen.
  assert.equal(angleFromDrag({ centre, start, current: { x: 0, y: 10 }, startAngle: 0 }), 90);
  assert.equal(angleFromDrag({ centre, start, current: { x: 10, y: 10 }, startAngle: 0 }), 45);
  // 100 + 90 = 190 wraps to -170.
  assert.equal(
    angleFromDrag({ centre, start, current: { x: 0, y: 10 }, startAngle: 100 }),
    -170,
  );
  // atan(3 / 10) ≈ 16.70 degrees: 5 + 16.70 = 21.70 rounds to 22, and with
  // Shift snaps to 15, the nearest multiple of 15.
  const current = { x: 10, y: 3 };
  assert.equal(angleFromDrag({ centre, start, current, startAngle: 5 }), 22);
  assert.equal(angleFromDrag({ centre, start, current, startAngle: 5, snap: true }), 15);
  // A pointer on the centre gives no direction, so the angle stays.
  assert.equal(angleFromDrag({ centre, start, current: centre, startAngle: 30 }), 30);
});

test('keyToRotation turns by 1 degree, and 15 with Shift', () => {
  assert.equal(keyToRotation(']', {}), 1);
  assert.equal(keyToRotation('[', {}), -1);
  assert.equal(keyToRotation(']', { shift: true }), 15);
  assert.equal(keyToRotation('[', { shift: true }), -15);
  // Shift with [ and ] types { and } on many layouts.
  assert.equal(keyToRotation('}', { shift: true }), 15);
  assert.equal(keyToRotation('{', { shift: true }), -15);
  for (const modifiers of [{ ctrl: true }, { alt: true }, { meta: true }]) {
    assert.equal(keyToRotation(']', modifiers), null, JSON.stringify(modifiers));
  }
  assert.equal(keyToRotation('ArrowLeft', {}), null);
  assert.equal(keyToRotation('a', {}), null);
});

test('turnedAreasOverlap: 0.5 pixel apart do not overlap, 0.5 closer do', () => {
  // At 90 degrees a 10x5 box at x 0 has centre x 5 and covers x 2.5 to 7.5.
  // A 10x4 box at x 5 has centre x 10 and covers x 8 to 12: 0.5 apart. At
  // x 4 it covers 7 to 11 and reaches 0.5 into the first.
  const a = { x: 0, y: 0, width: 10, height: 5, angle: 90 };
  assert.equal(turnedAreasOverlap(a, { x: 5, y: 0, width: 10, height: 4, angle: 90 }), false);
  assert.equal(turnedAreasOverlap(a, { x: 4, y: 0, width: 10, height: 4, angle: 90 }), true);
  // A 10x5 box at x 5 covers x 7.5 to 12.5: the two only touch along an edge.
  assert.equal(turnedAreasOverlap(a, { x: 5, y: 0, width: 10, height: 5, angle: 90 }), false);
});

test('turnedAreasOverlap: boxes touching only at a corner do not overlap', () => {
  // At 90 degrees a 10x4 box at (0, 0) covers x 3 to 7 and y -3 to 7. One at
  // (4, 10) has centre (9, 12) and covers x 7 to 11 and y 7 to 17: they meet
  // at the point (7, 7).
  const a = { x: 0, y: 0, width: 10, height: 4, angle: 90 };
  const b = { x: 4, y: 10, width: 10, height: 4, angle: 90 };
  assert.equal(turnedAreasOverlap(a, b), false);
  // At (3, 9) it covers x 6 to 10 and y 6 to 16: a 1x1 overlap.
  assert.equal(turnedAreasOverlap(a, { ...b, x: 3, y: 9 }), true);
});

test('turnedAreasOverlap separates along a slanted axis', () => {
  // Two 4x2 boxes at 45 degrees with centres (2, 1) and (5, 4): along their
  // width the centres are 3·√2 ≈ 4.24 apart, more than the width 4, so there
  // is a gap of about 0.24. With centres (2, 1) and (4, 3) they are 2·√2 ≈
  // 2.83 apart and overlap.
  const a = { x: 0, y: 0, width: 4, height: 2, angle: 45 };
  assert.equal(turnedAreasOverlap(a, { x: 3, y: 3, width: 4, height: 2, angle: 45 }), false);
  assert.equal(turnedAreasOverlap(a, { x: 2, y: 2, width: 4, height: 2, angle: 45 }), true);
  // Along the axis (1, 1)·√½ the 45-degree diamond about (1, 1) has its
  // centre at 2·√½ ≈ 1.41 and reaches 1 either side, up to 2.41. The upright
  // box (2, 2) 2x2 starts at (2 + 2)·√½ ≈ 2.83 on that axis, so they are
  // apart, although their upright bounds overlap.
  const diamond = { x: 0, y: 0, width: 2, height: 2, angle: 45 };
  assert.equal(turnedAreasOverlap(diamond, { x: 2, y: 2, width: 2, height: 2 }), false);
  assert.equal(turnedAreasOverlap(diamond, { x: 1, y: 1, width: 2, height: 2 }), true);
});

test('areasOverlap in find-text uses the turned test for a turned area', () => {
  const diamond = { x: 0, y: 0, width: 2, height: 2, angle: 45 };
  assert.equal(areasOverlap(diamond, { x: 2, y: 2, width: 2, height: 2 }), false);
  assert.equal(areasOverlap({ x: 2, y: 2, width: 2, height: 2 }, diamond), false);
  // Angle 0 keeps today's integer test: touching boxes do not overlap.
  assert.equal(
    areasOverlap({ x: 0, y: 0, width: 10, height: 10, angle: 0 }, { x: 10, y: 0, width: 10, height: 10 }),
    false,
  );
});

test('the eight resize handles are unchanged', () => {
  assert.deepEqual(HANDLES, ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']);
});

test('withAngle keeps no angle key at 0, so an upright area is unchanged', () => {
  const area = { id: 1, x: 1, y: 2, width: 3, height: 4, colour: null };
  assert.deepEqual(withAngle(area, 30), { ...area, angle: 30 });
  assert.deepEqual(withAngle({ ...area, angle: 30 }, 0), area);
  assert.deepEqual(withAngle(area, -180), { ...area, angle: 180 });
  assert.deepEqual(withAngle(area, 375), { ...area, angle: 15 });
});

test('overlapFor names the first coloured area a turned area overlaps', async () => {
  const { overlapFor } = await import('../../find-text.js');
  // Area 1 at 90 degrees covers x 2.5 to 7.5 (see the overlap tests above).
  const turned = { id: 1, x: 0, y: 0, width: 10, height: 5, angle: 90, colour: '#ffffff' };
  const apart = { id: 2, x: 5, y: 0, width: 10, height: 4, angle: 90, colour: '#000000' };
  const into = { id: 3, x: 4, y: 0, width: 10, height: 4, angle: 90, colour: '#000000' };
  assert.equal(overlapFor([turned, apart], 1), null);
  // Page numbers, smaller first, as the analysis message gives them.
  assert.deepEqual(overlapFor([turned, apart, into], 1), [1, 3]);
  assert.deepEqual(overlapFor([apart, into, turned], 1), [2, 3]);
  // An area with no colour is not measured, so it causes no overlap error.
  assert.equal(overlapFor([turned, { ...into, colour: null }], 1), null);
  assert.equal(overlapFor([{ ...turned, colour: null }, into], 1), null);
});
