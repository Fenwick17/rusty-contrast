import test from 'node:test';
import assert from 'node:assert/strict';

import { parseSiteHeaders } from '../../site-headers.mjs';

const block = (values, path = '/*') =>
  `[build]\n  command = 'x "y"'\n\n[[headers]]\n  for = "${path}"\n  [headers.values]\n${values}`;

test('the headers are read, and the other sections are left alone', () => {
  assert.deepEqual(
    parseSiteHeaders(block('    # why\n    X-One = "a \'self\'; b"\n    X-Two = "c=()"\n')),
    { 'X-One': "a 'self'; b", 'X-Two': 'c=()' },
  );
});

test('a header that cannot be read is an error, never left out', () => {
  assert.throws(() => parseSiteHeaders(block('    X-One = \'\'\'\n')), /line 7/);
  assert.throws(() => parseSiteHeaders(block('    X-One = "a"\n    X-One = "b"\n')), /twice/);
  assert.throws(() => parseSiteHeaders(block('    X-One = "a"\n', '/x')), /only one block/);
  assert.throws(
    () => parseSiteHeaders(`${block('    X-One = "a"\n')}${block('    X-Two = "b"\n')}`),
    /only one block/,
  );
  assert.throws(() => parseSiteHeaders('[build]\n'), /no headers/);
});
