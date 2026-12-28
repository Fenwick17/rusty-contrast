import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

import { FORMATS, isHeic } from '../../image-file.js';

/** The first box of a HEIF file: size, "ftyp", main brand, version, other brands. */
function head(main, others = [], after = '') {
  const size = 16 + others.length * 4;
  return new Uint8Array(
    Buffer.from(`\0\0\0${String.fromCharCode(size)}ftyp${main}\0\0\0\0${others.join('')}${after}`, 'latin1'),
  );
}

test('a HEIC photo is known by its main brand or its other brands', () => {
  assert.equal(isHeic(head('heic', ['mif1', 'heic'])), true);
  assert.equal(isHeic(head('heix')), true);
  assert.equal(isHeic(head('mif1', ['miaf', 'heic'])), true);
});

test('other files are not HEIC', () => {
  assert.equal(isHeic(head('avif', ['mif1', 'miaf'])), false);
  assert.equal(isHeic(head('isom', ['mp42'])), false);
  // A brand after the end of the first box does not count.
  assert.equal(isHeic(head('avif', ['mif1'], 'heic')), false);
  assert.equal(isHeic(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])), false);
  assert.equal(isHeic(new Uint8Array()), false);
});

test('the page names the same formats before and after the script runs', async () => {
  const html = await readFile(new URL('../../index.html', import.meta.url), 'utf8');
  assert.ok(html.includes(`<p id="formats" class="help">${FORMATS}.</p>`));
});
