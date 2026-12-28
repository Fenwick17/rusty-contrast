import { test } from 'node:test';
import assert from 'node:assert/strict';

import { areasOverlap, foundMessage, freeRect, mostUrgent, overlapFor, splitFound } from '../../find-text.js';

const box = (x, y, width, height) => ({ x, y, width, height });

test('areas overlap only when they share a pixel', () => {
  // [0, 10) and [10, 20) touch but share nothing, as in the core.
  assert.equal(areasOverlap(box(0, 0, 10, 10), box(10, 0, 10, 10)), false);
  assert.equal(areasOverlap(box(0, 0, 10, 10), box(0, 10, 10, 10)), false);
  assert.equal(areasOverlap(box(0, 0, 10, 10), box(9, 9, 10, 10)), true);
  assert.equal(areasOverlap(box(9, 9, 10, 10), box(0, 0, 10, 10)), true);
  assert.equal(areasOverlap(box(0, 0, 30, 30), box(10, 10, 5, 5)), true);
});

test('a found line that overlaps an existing area is skipped', () => {
  const existing = [box(0, 0, 50, 20)];
  const clear = box(0, 20, 50, 20);
  const covered = box(40, 10, 50, 5);
  assert.deepEqual(splitFound([covered, clear], existing), {
    add: [clear],
    skipped: [covered],
  });
});

test('of two found lines that overlap each other, the first is kept', () => {
  const first = box(0, 0, 50, 20);
  const second = box(10, 5, 50, 20);
  assert.deepEqual(splitFound([first, second], []), {
    add: [first],
    skipped: [second],
  });
});

test('the message counts estimated, unset and skipped lines', () => {
  assert.equal(
    foundMessage({ estimated: 4, unset: 1, skipped: 0 }),
    'Found 5 lines of text. 4 have an estimated colour. 1 needs a text colour.',
  );
  assert.equal(
    foundMessage({ estimated: 1, unset: 0, skipped: 0 }),
    'Found 1 line of text. 1 has an estimated colour.',
  );
  assert.equal(
    foundMessage({ estimated: 0, unset: 2, skipped: 1 }),
    'Found 3 lines of text. 2 need a text colour. 1 was not added because it overlaps another area.',
  );
  assert.equal(
    foundMessage({ estimated: 1, unset: 0, skipped: 2 }),
    'Found 3 lines of text. 1 has an estimated colour. 2 were not added because they overlap other areas.',
  );
});

test('the message says when every found line is already covered', () => {
  assert.equal(
    foundMessage({ estimated: 0, unset: 0, skipped: 1 }),
    'Found 1 line of text. It overlaps an area you already have, so nothing was added.',
  );
  assert.equal(
    foundMessage({ estimated: 0, unset: 0, skipped: 5 }),
    'Found 5 lines of text. They all overlap areas you already have, so nothing was added.',
  );
});

test('no text found is never worded as a pass', () => {
  assert.equal(
    foundMessage({ estimated: 0, unset: 0, skipped: 0 }),
    'No text found. That does not mean the image passes: add areas yourself where there is text.',
  );
});

test('the first area is a small box, so it can be moved', () => {
  // 30% by 15% of 400x200.
  assert.deepEqual(freeRect([], 400, 200), box(0, 0, 120, 30));
});

test('a later area takes free space', () => {
  // 30% by 15% of 400x200 is 120x30, tried every 60 and 15 pixels. With the
  // left half taken, x = 240 is the first start at or past 200.
  assert.deepEqual(
    freeRect([box(0, 0, 200, 200)], 400, 200),
    box(240, 0, 120, 30),
  );
});

test('a later area shrinks to fit a narrow gap', () => {
  // Only the right-most 40 px are free. 120 and 80 wide do not fit; 10% by 5%
  // is 40x10, tried every 20 pixels, so x = 360.
  assert.deepEqual(
    freeRect([box(0, 0, 360, 200)], 400, 200),
    box(360, 0, 40, 10),
  );
});

test('with no free space there is no place for a new area', () => {
  assert.equal(freeRect([box(0, 0, 400, 200)], 400, 200), null);
});

test('an area with a gradient is measured, so its overlap counts', () => {
  const gradient = { from: '#ffffff', to: '#ffcc00', direction: 'top_to_bottom' };
  const box = { x: 0, y: 0, width: 10, height: 10 };
  const areas = [
    { id: 1, ...box, colour: null, gradient },
    { id: 2, ...box, colour: '#000000' },
  ];
  assert.deepEqual(overlapFor(areas, 1), [1, 2]);
  assert.deepEqual(overlapFor(areas, 2), [1, 2]);
});

test('the area that most needs attention is a fail, then unconfirmed, then one with no colour, then the first', () => {
  assert.equal(mostUrgent(['pass', 'unverified', 'unconfirmed', 'fail', 'fail']), 3);
  assert.equal(mostUrgent(['pass', 'unverified', 'unconfirmed', 'unconfirmed']), 2);
  assert.equal(mostUrgent(['pass', 'unverified', 'pass']), 1);
  assert.equal(mostUrgent(['pass', 'pass']), 0);
});
