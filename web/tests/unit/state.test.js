import test from 'node:test';
import assert from 'node:assert/strict';

import {
  DEFAULT_COLOUR,
  adjustAreaForKey,
  areaAtPoint,
  areaContainsPoint,
  areaName,
  canvasPointToImage,
  clampArea,
  colourForPicker,
  handlePositions,
  hasTextColour,
  hitHandle,
  imagePointToCanvas,
  keyToAdjustment,
  moveArea,
  nextAreaId,
  normaliseColour,
  offeredColours,
  otherPossibility,
  outdatedAreas,
  requestArea,
  rectFromPoints,
  resizeArea,
  canBecomeColour,
} from '../../state.js';

test('clampArea clamps size first, then position', () => {
  assert.deepEqual(clampArea({ x: -10, y: -5, width: 500, height: 400 }, 400, 200), {
    x: 0,
    y: 0,
    width: 400,
    height: 200,
  });
  assert.deepEqual(clampArea({ x: 350, y: 190, width: 100, height: 50 }, 400, 200), {
    x: 300,
    y: 150,
    width: 100,
    height: 50,
  });
});

test('clampArea enforces a minimum size of 1x1', () => {
  assert.deepEqual(clampArea({ x: 10, y: 20, width: 0, height: -3 }, 400, 200), {
    x: 10,
    y: 20,
    width: 1,
    height: 1,
  });
});

test('clampArea keeps ids and colours', () => {
  assert.deepEqual(
    clampArea({ id: 7, colour: '#ff0000', x: -1, y: -1, width: 10, height: 10 }, 400, 200),
    { id: 7, colour: '#ff0000', x: 0, y: 0, width: 10, height: 10 },
  );
});

test('rectFromPoints normalises a drag in either direction', () => {
  const forward = rectFromPoints({ x: 10, y: 20 }, { x: 110, y: 80 }, 400, 200);
  const backward = rectFromPoints({ x: 110, y: 80 }, { x: 10, y: 20 }, 400, 200);
  assert.deepEqual(forward, { x: 10, y: 20, width: 100, height: 60 });
  assert.deepEqual(backward, forward);
});

test('rectFromPoints enforces a minimum size and clamps to the image', () => {
  assert.deepEqual(rectFromPoints({ x: 40, y: 40 }, { x: 40, y: 40 }, 400, 200), {
    x: 40,
    y: 40,
    width: 1,
    height: 1,
  });
  assert.deepEqual(rectFromPoints({ x: -10, y: -20 }, { x: 500, y: 300 }, 400, 200), {
    x: 0,
    y: 0,
    width: 400,
    height: 200,
  });
  assert.deepEqual(rectFromPoints({ x: 400, y: 200 }, { x: 400, y: 200 }, 400, 200), {
    x: 399,
    y: 199,
    width: 1,
    height: 1,
  });
});

test('moveArea translates and clamps to the image', () => {
  const area = { x: 10, y: 10, width: 50, height: 40 };
  assert.deepEqual(moveArea(area, 5, -3, 400, 200), {
    x: 15,
    y: 7,
    width: 50,
    height: 40,
  });
  assert.deepEqual(moveArea(area, -100, -100, 400, 200), {
    x: 0,
    y: 0,
    width: 50,
    height: 40,
  });
  assert.deepEqual(moveArea({ x: 300, y: 150, width: 50, height: 40 }, 200, 100, 400, 200), {
    x: 350,
    y: 160,
    width: 50,
    height: 40,
  });
});

test('resizeArea moves exactly the named edges', () => {
  const area = { x: 100, y: 50, width: 100, height: 50 };

  assert.deepEqual(resizeArea(area, 'e', 20, 0, 400, 200), {
    x: 100,
    y: 50,
    width: 120,
    height: 50,
  });
  assert.deepEqual(resizeArea(area, 'w', 20, 0, 400, 200), {
    x: 120,
    y: 50,
    width: 80,
    height: 50,
  });
  assert.deepEqual(resizeArea(area, 'n', 0, 10, 400, 200), {
    x: 100,
    y: 60,
    width: 100,
    height: 40,
  });
  assert.deepEqual(resizeArea(area, 's', 0, 10, 400, 200), {
    x: 100,
    y: 50,
    width: 100,
    height: 60,
  });
});

test('resizeArea handles all four corners', () => {
  const area = { x: 100, y: 50, width: 100, height: 50 };

  assert.deepEqual(resizeArea(area, 'nw', 10, 10, 400, 200), {
    x: 110,
    y: 60,
    width: 90,
    height: 40,
  });
  assert.deepEqual(resizeArea(area, 'ne', 10, 10, 400, 200), {
    x: 100,
    y: 60,
    width: 110,
    height: 40,
  });
  assert.deepEqual(resizeArea(area, 'se', 20, 20, 400, 200), {
    x: 100,
    y: 50,
    width: 120,
    height: 70,
  });
  assert.deepEqual(resizeArea(area, 'sw', 10, 10, 400, 200), {
    x: 110,
    y: 50,
    width: 90,
    height: 60,
  });
});

test('resizeArea stops at 1x1 and at the image edges', () => {
  const area = { x: 100, y: 50, width: 100, height: 50 };

  assert.deepEqual(resizeArea(area, 'w', 500, 0, 400, 200), {
    x: 199,
    y: 50,
    width: 1,
    height: 50,
  });
  assert.deepEqual(resizeArea(area, 'e', -500, 0, 400, 200), {
    x: 100,
    y: 50,
    width: 1,
    height: 50,
  });
  assert.deepEqual(resizeArea(area, 'se', 500, 500, 400, 200), {
    x: 100,
    y: 50,
    width: 300,
    height: 150,
  });
  assert.deepEqual(resizeArea(area, 'n', 0, -500, 400, 200), {
    x: 100,
    y: 0,
    width: 100,
    height: 100,
  });
});

test('canvasPointToImage maps a 1080x1920 image shown 360 px wide', () => {
  const rect = { left: 0, top: 0, width: 360, height: 640 };

  assert.deepEqual(canvasPointToImage({ x: 0, y: 0 }, rect, 1080, 1920), { x: 0, y: 0 });
  assert.deepEqual(canvasPointToImage({ x: 100, y: 200 }, rect, 1080, 1920), {
    x: 300,
    y: 600,
  });
  assert.deepEqual(canvasPointToImage({ x: 359, y: 639 }, rect, 1080, 1920), {
    x: 1077,
    y: 1917,
  });
  assert.deepEqual(canvasPointToImage({ x: -10, y: -10 }, rect, 1080, 1920), {
    x: 0,
    y: 0,
  });
  assert.deepEqual(canvasPointToImage({ x: 400, y: 700 }, rect, 1080, 1920), {
    x: 1080,
    y: 1920,
  });
});

test('canvasPointToImage accounts for a canvas offset on the page', () => {
  const rect = { left: 20, top: 30, width: 360, height: 640 };
  assert.deepEqual(canvasPointToImage({ x: 120, y: 230 }, rect, 1080, 1920), {
    x: 300,
    y: 600,
  });
});

test('imagePointToCanvas is the inverse mapping', () => {
  const rect = { left: 0, top: 0, width: 360, height: 640 };
  assert.deepEqual(imagePointToCanvas({ x: 300, y: 600 }, rect, 1080, 1920), {
    x: 100,
    y: 200,
  });
  assert.deepEqual(imagePointToCanvas({ x: 1080, y: 1920 }, rect, 1080, 1920), {
    x: 360,
    y: 640,
  });
});

test('areaContainsPoint includes the edges and areaAtPoint returns the topmost', () => {
  const first = { id: 1, x: 0, y: 0, width: 100, height: 100 };
  const second = { id: 2, x: 50, y: 50, width: 100, height: 100 };

  assert.equal(areaContainsPoint(first, { x: 0, y: 0 }), true);
  assert.equal(areaContainsPoint(first, { x: 100, y: 100 }), true);
  assert.equal(areaContainsPoint(first, { x: 101, y: 50 }), false);
  assert.equal(areaAtPoint([first, second], { x: 60, y: 60 }).id, 2);
  assert.equal(areaAtPoint([first, second], { x: 10, y: 10 }).id, 1);
  assert.equal(areaAtPoint([first, second], { x: 300, y: 300 }), null);
});

test('handlePositions and hitHandle find all eight handles', () => {
  const area = { x: 100, y: 50, width: 100, height: 50 };
  assert.deepEqual(handlePositions(area), {
    nw: { x: 100, y: 50 },
    n: { x: 150, y: 50 },
    ne: { x: 200, y: 50 },
    e: { x: 200, y: 75 },
    se: { x: 200, y: 100 },
    s: { x: 150, y: 100 },
    sw: { x: 100, y: 100 },
    w: { x: 100, y: 75 },
  });

  assert.equal(hitHandle(area, { x: 100, y: 50 }, 5), 'nw');
  assert.equal(hitHandle(area, { x: 150, y: 50 }, 5), 'n');
  assert.equal(hitHandle(area, { x: 200, y: 50 }, 5), 'ne');
  assert.equal(hitHandle(area, { x: 200, y: 75 }, 5), 'e');
  assert.equal(hitHandle(area, { x: 200, y: 100 }, 5), 'se');
  assert.equal(hitHandle(area, { x: 150, y: 100 }, 5), 's');
  assert.equal(hitHandle(area, { x: 100, y: 100 }, 5), 'sw');
  assert.equal(hitHandle(area, { x: 100, y: 75 }, 5), 'w');
  assert.equal(hitHandle(area, { x: 150, y: 75 }, 5), null);
  assert.equal(hitHandle(area, { x: 104, y: 54 }, 4), 'nw');
  assert.equal(hitHandle(area, { x: 106, y: 56 }, 4), null);
});

test('normaliseColour accepts three and six hex digits', () => {
  assert.equal(normaliseColour('#FFF'), '#ffffff');
  assert.equal(normaliseColour('abc'), '#aabbcc');
  assert.equal(normaliseColour('#a1b2c3'), '#a1b2c3');
  assert.equal(normaliseColour(' fff '), '#ffffff');
  assert.equal(normaliseColour('#GGG'), null);
  assert.equal(normaliseColour(''), null);
  assert.equal(normaliseColour(null), null);
  assert.equal(colourForPicker('abc'), '#aabbcc');
  assert.equal(colourForPicker('nope'), DEFAULT_COLOUR);
});

test('keyToAdjustment maps arrows to moves and resizes', () => {
  const none = { shift: false, alt: false, ctrl: false, meta: false };

  // Plain and Ctrl arrows move by the step.
  assert.deepEqual(keyToAdjustment('ArrowRight', none, 1), {
    kind: 'move',
    dx: 1,
    dy: 0,
  });
  assert.deepEqual(keyToAdjustment('ArrowLeft', none, 10), {
    kind: 'move',
    dx: -10,
    dy: 0,
  });
  assert.deepEqual(keyToAdjustment('ArrowDown', none, 50), {
    kind: 'move',
    dx: 0,
    dy: 50,
  });
  assert.deepEqual(keyToAdjustment('ArrowUp', { ...none, ctrl: true }, 10), {
    kind: 'move',
    dx: 0,
    dy: -10,
  });

  // Shift is anchored at the top-left corner: the east and south edges move.
  assert.deepEqual(keyToAdjustment('ArrowRight', { ...none, shift: true }, 10), {
    kind: 'resize',
    handle: 'e',
    dx: 10,
    dy: 0,
  });
  assert.deepEqual(keyToAdjustment('ArrowLeft', { ...none, shift: true }, 10), {
    kind: 'resize',
    handle: 'e',
    dx: -10,
    dy: 0,
  });
  assert.deepEqual(keyToAdjustment('ArrowDown', { ...none, shift: true }, 50), {
    kind: 'resize',
    handle: 's',
    dx: 0,
    dy: 50,
  });
  assert.deepEqual(keyToAdjustment('ArrowUp', { ...none, shift: true }, 50), {
    kind: 'resize',
    handle: 's',
    dx: 0,
    dy: -50,
  });

  // Shift+Alt is anchored at the bottom-right corner: the west and north edges move.
  assert.deepEqual(
    keyToAdjustment('ArrowRight', { ...none, shift: true, alt: true }, 10),
    { kind: 'resize', handle: 'w', dx: 10, dy: 0 },
  );
  assert.deepEqual(
    keyToAdjustment('ArrowLeft', { ...none, shift: true, alt: true }, 10),
    { kind: 'resize', handle: 'w', dx: -10, dy: 0 },
  );
  assert.deepEqual(
    keyToAdjustment('ArrowDown', { ...none, shift: true, alt: true }, 10),
    { kind: 'resize', handle: 'n', dx: 0, dy: 10 },
  );
  assert.deepEqual(
    keyToAdjustment('ArrowUp', { ...none, shift: true, alt: true }, 10),
    { kind: 'resize', handle: 'n', dx: 0, dy: -10 },
  );

  // Meta and non-arrow keys are not handled.
  assert.equal(keyToAdjustment('ArrowRight', { ...none, meta: true }, 10), null);
  assert.equal(keyToAdjustment('Delete', none, 10), null);
  assert.equal(keyToAdjustment('a', none, 10), null);
});

test('adjustAreaForKey applies the key to the area geometry', () => {
  const area = { x: 100, y: 50, width: 100, height: 50 };
  const none = { shift: false, alt: false, ctrl: false, meta: false };

  assert.deepEqual(adjustAreaForKey(area, 'ArrowRight', none, 10, 400, 200), {
    area: { x: 110, y: 50, width: 100, height: 50 },
    kind: 'move',
  });
  assert.deepEqual(
    adjustAreaForKey(area, 'ArrowDown', { ...none, ctrl: true }, 50, 400, 200),
    { area: { x: 100, y: 100, width: 100, height: 50 }, kind: 'move' },
  );
  assert.deepEqual(
    adjustAreaForKey(area, 'ArrowRight', { ...none, shift: true }, 10, 400, 200),
    { area: { x: 100, y: 50, width: 110, height: 50 }, kind: 'resize' },
  );
  assert.deepEqual(
    adjustAreaForKey(area, 'ArrowDown', { ...none, shift: true }, 10, 400, 200),
    { area: { x: 100, y: 50, width: 100, height: 60 }, kind: 'resize' },
  );
  assert.deepEqual(
    adjustAreaForKey(
      area,
      'ArrowRight',
      { ...none, shift: true, alt: true },
      10,
      400,
      200,
    ),
    { area: { x: 110, y: 50, width: 90, height: 50 }, kind: 'resize' },
  );
  assert.deepEqual(
    adjustAreaForKey(
      area,
      'ArrowDown',
      { ...none, shift: true, alt: true },
      10,
      400,
      200,
    ),
    { area: { x: 100, y: 60, width: 100, height: 40 }, kind: 'resize' },
  );
  assert.equal(adjustAreaForKey(area, 'Delete', none, 10, 400, 200), null);
});

test('hasTextColour treats null as not set', () => {
  assert.equal(hasTextColour({ colour: '#ffffff' }), true);
  assert.equal(hasTextColour({ colour: null }), false);
  assert.equal(hasTextColour({ colour: '' }), false);
  assert.equal(hasTextColour({}), false);
  assert.equal(hasTextColour(null), false);
});

test('ids and names are stable', () => {
  assert.equal(nextAreaId([]), 1);
  assert.equal(nextAreaId([{ id: 1 }, { id: 3 }]), 4);
  assert.equal(areaName(0), 'Area 1');
  assert.equal(areaName(9), 'Area 10');
});
test('requestArea sends an upright area exactly as before', () => {
  const area = { id: 3, x: 1, y: 2, width: 10, height: 20, colour: '#ffffff' };
  assert.deepEqual(requestArea(area), {
    x: 1,
    y: 2,
    width: 10,
    height: 20,
    colour: '#ffffff',
  });
  assert.deepEqual(Object.keys(requestArea({ ...area, angle: 0 })), [
    'x',
    'y',
    'width',
    'height',
    'colour',
  ]);
});

test('requestArea carries a loaded angle and the markers to the analysis', () => {
  const area = {
    id: 1,
    x: 1,
    y: 2,
    width: 10,
    height: 20,
    colour: '#000000',
    outlined: true,
    colourEstimated: true,
    angle: -30,
  };
  assert.deepEqual(requestArea(area), {
    x: 1,
    y: 2,
    width: 10,
    height: 20,
    colour: '#000000',
    outlined: true,
    estimated: true,
    angle: -30,
  });
});

test('requestArea sends a chosen suggestion as an estimate', () => {
  const area = { id: 1, x: 1, y: 2, width: 3, height: 4, colour: '#000000', colourSuggested: true };
  const plain = { x: 1, y: 2, width: 3, height: 4, colour: '#000000' };
  assert.deepEqual(requestArea({ ...area, outlined: true }), {
    ...plain,
    outlined: true,
    estimated: true,
    suggested: true,
  });
  assert.deepEqual(requestArea(area), { ...plain, estimated: true });
  // Confirmed or typed, it is the user's.
  assert.deepEqual(requestArea({ ...area, colourSuggested: false }), plain);
});

test('outdatedAreas names the areas that changed since they were checked', () => {
  const first = { id: 4, x: 1, y: 2, width: 3, height: 4, colour: '#000000' };
  const second = { id: 7, x: 9, y: 2, width: 3, height: 4, colour: '#000000' };
  const settings = { threshold: 4.5, text_tolerance: 12, edge_radius: 2, max_failing_pct: 5 };
  const checked = { areas: [requestArea(first), requestArea(second)], threshold: 4.5 };
  const outdated = (areas, options = {}) =>
    outdatedAreas({
      areas,
      request: { threshold: 4.5, ...options },
      ids: [4, 7],
      checked,
      settings,
    });
  assert.deepEqual(outdated([first, second]), []);
  // By id, not by place: the first was deleted.
  assert.deepEqual(outdated([second]), []);
  assert.deepEqual(outdated([first, { ...second, x: 10 }]), [7]);
  assert.deepEqual(outdated([{ ...first, colour: '#eeeeee' }, second]), [4]);
  assert.deepEqual(outdated([{ ...first, outlined: true }, second]), [4]);
  // An area that was not in the check has no result to be out of date.
  assert.deepEqual(outdated([first, second, { ...second, id: 8 }]), []);
  // The core's default, typed out, is the same setting.
  assert.deepEqual(outdated([first, second], { max_failing_pct: 5 }), []);
  assert.deepEqual(outdated([first, second], { max_failing_pct: 200 }), [4, 7]);
  assert.deepEqual(outdated([first, second], { threshold: 3 }), [4, 7]);
  assert.deepEqual(outdated([first, second], { max_text_share: 0.9 }), [4, 7]);
});

const estimateOf = (confidence, colour, ...candidates) => ({
  confidence,
  colour,
  candidates: candidates.map((candidate) => ({ colour: candidate, score: 0.1 })),
});

test('a High estimate keeps its other candidate and a Low one keeps them all', () => {
  const red = '#fc0202';
  const grey = '#282828';
  assert.deepEqual(offeredColours(estimateOf('high', red, red, grey)), [grey]);
  assert.deepEqual(offeredColours(estimateOf('high', red, red)), []);
  assert.deepEqual(offeredColours(estimateOf('high', red)), []);
  assert.deepEqual(offeredColours(estimateOf('low', red, red, grey)), [red, grey]);
  assert.deepEqual(offeredColours(estimateOf('none', null)), []);
  assert.deepEqual(offeredColours(null), []);
  assert.deepEqual(offeredColours({ confidence: 'high', colour: red }), []);
});

test('the other candidate is never the estimated colour itself', () => {
  // The finder's colour is the second candidate, 3 levels away at most.
  assert.deepEqual(
    offeredColours(estimateOf('high', '#00d7ff', '#c8d1da', '#03d6fd')),
    ['#c8d1da'],
  );
  // 12 levels is the same colour; 13 in one channel is not.
  assert.deepEqual(offeredColours(estimateOf('high', '#000000', '#0c0c0c')), []);
  assert.deepEqual(offeredColours(estimateOf('high', '#000000', '#0c0d0c')), ['#0c0d0c']);
});

test('the other possibility is only beside an estimated or suggested colour', () => {
  const area = { colour: '#fc0202', colourCandidates: ['#282828'] };
  assert.equal(otherPossibility({ ...area, colourEstimated: true }), '#282828');
  assert.equal(otherPossibility({ ...area, colourSuggested: true }), '#282828');
  assert.equal(otherPossibility(area), null);
  assert.equal(otherPossibility({ ...area, colour: null, colourEstimated: true }), null);
  assert.equal(
    otherPossibility({ ...area, colourCandidates: [], colourEstimated: true }),
    null,
  );
});

test('canBecomeColour allows an optional # and at most six hex digits', () => {
  for (const text of ['', '#', '0', '#12', '0000', 'aBcDeF', '#abcdef', ' fff ']) {
    assert.equal(canBecomeColour(text), true, text);
  }
  for (const text of ['x', '#12g', '##', '1#', '1 2', '1234567', '#1234567']) {
    assert.equal(canBecomeColour(text), false, text);
  }
});
