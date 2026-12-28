import test from 'node:test';
import assert from 'node:assert/strict';

import {
  failureKind,
  friendlyError,
  isUnreadableSetting,
  warningsOnPage,
  withPageNumbers,
} from '../../errors.js';

test('overlapping areas say how to fix them', () => {
  assert.equal(
    friendlyError('areas 2 and 3 overlap; areas must not overlap'),
    'Areas 2 and 3 overlap. Move or resize one of them so their boxes do not share any pixels.',
  );
});

test('an area past the right edge says the largest usable width', () => {
  assert.equal(
    friendlyError('area 2 at (300, 0) 200x100 is outside the 400x200 image'),
    'Area 2 extends past the right edge of the image; reduce the width to 100 or less.',
  );
});

test('an area past the bottom edge says the largest usable height', () => {
  assert.equal(
    friendlyError('area 1 at (0, 150) 100x100 is outside the 400x200 image'),
    'Area 1 extends past the bottom edge of the image; reduce the height to 50 or less.',
  );
});

test('an area past both edges names both fixes', () => {
  assert.equal(
    friendlyError('area 1 at (300, 150) 200x100 is outside the 400x200 image'),
    'Area 1 extends past the right edge and the bottom edge of the image; ' +
      'reduce the width to 100 or less, and reduce the height to 50 or less.',
  );
});

test('missing text pixels mention the colour and the tolerance', () => {
  assert.equal(
    friendlyError(
      'no pixels in area 1 match text colour #ffffff within tolerance 12; check the colour or raise --text-tolerance',
    ),
    'Area 1 has no pixels matching text colour #ffffff within tolerance 12. ' +
      'Check the colour, or raise the text tolerance in Advanced settings.',
  );
});

test('missing background pixels suggest a larger area or a smaller edge radius', () => {
  assert.equal(
    friendlyError(
      'no background pixels remain in area 2 after excluding text and edges; the area may be too small or --edge-radius too large',
    ),
    'Area 2 has no background pixels left after excluding text and edges. ' +
      'Make the area larger, or reduce the edge radius in Advanced settings.',
  );
});

test('setting errors use the page labels, not only the CLI flags', () => {
  assert.equal(
    friendlyError('--threshold must be between 1 and 21, got 30'),
    'The contrast threshold must be between 1 and 21; got 30.',
  );
  assert.equal(
    friendlyError('--max-failing-pct must be between 0 and 100, got 120'),
    'Max failing (%) must be between 0 and 100; got 120.',
  );
  assert.equal(
    friendlyError('--max-text-share must be between 0 and 1, got 2'),
    'Max text share must be between 0 and 1; got 2.',
  );
  assert.equal(
    friendlyError('--region-gap must be a positive integer'),
    'Region gap must be a positive whole number.',
  );
});

test('image and module failures say what to do', () => {
  assert.equal(
    friendlyError('Could not decode the image: The source image could not be decoded.'),
    'Could not decode the image. Choose a PNG, JPEG, WebP or HEIC file and try again.',
  );
  assert.equal(
    friendlyError('Could not load the WASM module: fetch failed'),
    'The analysis module could not load. Reload the page; if it keeps failing, ' +
      'check that the WASM build is being served.',
  );
});

test('a HEIC photo that cannot be opened says why', () => {
  assert.equal(
    friendlyError('Could not decode the image: could not load the HEIC reader'),
    'The part of this page that opens HEIC photos could not load. Check your ' +
      'connection, then choose the photo again.',
  );
  assert.equal(
    friendlyError('Could not decode the image: the photo is larger than 100 megapixels'),
    'This photo is too large to open. A HEIC photo can have up to 100 megapixels. ' +
      'Choose a smaller one.',
  );
});

test('unknown errors pass through unchanged', () => {
  assert.equal(friendlyError('something unexpected'), 'something unexpected');
  assert.equal(friendlyError(''), '');
});

test('an error names the areas by the numbers on the page', () => {
  // The check covered page areas 2, 3 and 5.
  const numbers = [2, 3, 5];
  assert.equal(
    withPageNumbers('areas 1 and 3 overlap; areas must not overlap', numbers),
    'areas 2 and 5 overlap; areas must not overlap',
  );
  assert.equal(
    withPageNumbers('no background pixels remain in area 2 after excluding text', numbers),
    'no background pixels remain in area 3 after excluding text',
  );
  assert.equal(
    withPageNumbers('--threshold must be between 1 and 21, got 0.5', numbers),
    '--threshold must be between 1 and 21, got 0.5',
  );
});

test('warnings name the areas by the numbers on the page', () => {
  // The report covers page areas 2 and 4, and one that has been deleted.
  assert.deepEqual(
    warningsOnPage(
      ['area 1: too close', 'area 2: too close', 'area 3: too close', 'about the image'],
      [2, 4, undefined],
    ),
    ['area 2: too close', 'area 4: too close', 'about the image'],
  );
});

test('a number that does not fit its setting is known as a setting out of range', () => {
  const raw = [
    'invalid request JSON: invalid value: integer `300`, expected u8 at line 1 column 9',
    'invalid request JSON: invalid type: floating point `1e25`, expected u32 at line 1 column 9',
    'invalid options JSON: invalid value: integer `300`, expected u8 at line 1 column 9',
  ];
  for (const message of raw) {
    assert.equal(isUnreadableSetting(message), true);
    assert.equal(failureKind(message), 'setting');
  }
  const limit = '--max-failing-pct must be between 0 and 100, got 200';
  assert.equal(isUnreadableSetting(limit), false);
  assert.equal(failureKind(limit), 'setting');
  assert.equal(failureKind('no background pixels remain in area 2 after excluding'), 'small');
});
