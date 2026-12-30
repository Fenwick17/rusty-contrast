import test from 'node:test';
import assert from 'node:assert/strict';

import { friendlyError } from '../../errors.js';
import { MAX_PIXELS, checkSize, headerSize, heicSize } from '../../image-size.js';

// Every header here is written by hand from the format's own description.

const file = (...parts) => new Blob(parts.map((part) => Uint8Array.from(part)));
const ascii = (text) => Array.from(text, (letter) => letter.charCodeAt(0));

const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
/** `sides` is the width and height, four bytes each. */
const png = (sides) => file(PNG, [0, 0, 0, 13], ascii('IHDR'), sides, [8, 6, 0, 0, 0]);

/** A frame with this marker: length 17, 8 bits, height, width, three colours. */
const frame = (marker, [heightHigh, heightLow], [widthHigh, widthLow]) => [
  0xff, marker, 0, 17, 8, heightHigh, heightLow, widthHigh, widthLow, 3,
  1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1,
];
const JPEG_START = [0xff, 0xd8];
// 4320 = 16 x 256 + 224 = 0x10E0 and 7680 = 30 x 256 = 0x1E00.
const FRAME_8K = [[0x10, 0xe0], [0x1e, 0x00]];

const webp = (kind, content) =>
  file(ascii('RIFF'), [0, 0, 0, 0], ascii('WEBP'), ascii(kind), [content.length, 0, 0, 0], content);

const allowed = (size) => {
  try {
    checkSize(size);
    return true;
  } catch {
    return false;
  }
};

test('a PNG of exactly the limit is allowed and one column more is refused', async () => {
  // 8000 = 31 x 256 + 64 = 0x1F40. 8000 x 8000 = 64,000,000.
  const atLimit = await headerSize(png([0, 0, 0x1f, 0x40, 0, 0, 0x1f, 0x40]));
  assert.deepEqual(atLimit, { width: 8000, height: 8000 });
  assert.equal(allowed(atLimit), true);
  // 8001 x 8000 = 64,008,000.
  const over = await headerSize(png([0, 0, 0x1f, 0x41, 0, 0, 0x1f, 0x40]));
  assert.deepEqual(over, { width: 8001, height: 8000 });
  assert.equal(allowed(over), false);
});

test('the limit is 64 million pixels, and one pixel more is refused', () => {
  assert.equal(MAX_PIXELS, 64_000_000);
  assert.equal(allowed({ width: 64_000_000, height: 1 }), true);
  assert.equal(allowed({ width: 64_000_001, height: 1 }), false);
});

test('a JPEG is read at every kind of frame', async () => {
  // C0 to CF without the tables C4 and CC and the reserved C8.
  for (const marker of [
    0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf,
  ]) {
    const size = await headerSize(file(JPEG_START, frame(marker, ...FRAME_8K)));
    assert.deepEqual(size, { width: 7680, height: 4320 }, marker.toString(16));
    // 7680 x 4320 = 33,177,600.
    assert.equal(allowed(size), true);
  }
});

test('a JPEG over the limit is refused', async () => {
  // 8742 = 34 x 256 + 38 = 0x2226 and 11656 = 45 x 256 + 136 = 0x2D88.
  const size = await headerSize(file(JPEG_START, frame(0xc0, [0x22, 0x26], [0x2d, 0x88])));
  assert.deepEqual(size, { width: 11656, height: 8742 });
  // 11656 x 8742 = 11656 x 8000 + 11656 x 700 + 11656 x 42
  //              = 93,248,000 + 8,159,200 + 489,552 = 101,896,752.
  assert.equal(allowed(size), false);
});

test('the frame of a JPEG is found after other parts, not inside them', async () => {
  // A preview photo of 1 x 1 inside the first part, whose length is 2 + 21.
  const preview = [0xff, 0xe1, 0, 23, ...JPEG_START, ...frame(0xc0, [0, 1], [0, 1])];
  const table = [0xff, 0xc4, 0, 4, 0, 0];
  // The longest part there can be: a length of 65,535, which counts itself.
  const profile = [0xff, 0xe2, 0xff, 0xff, ...new Array(65_533).fill(0)];
  const extraFill = [0xff, 0xff];
  assert.deepEqual(
    await headerSize(
      file(JPEG_START, preview, table, profile, extraFill, frame(0xc2, ...FRAME_8K)),
    ),
    { width: 7680, height: 4320 },
  );
});

test('a lossy WebP is read', async () => {
  // Three bytes of frame tag, the start code, then the sides. 8001 = 0x1F41,
  // 8000 = 0x1F40, low byte first. The top two bits (0x40) are a scale.
  const size = await headerSize(
    webp('VP8 ', [0, 0, 0, 0x9d, 0x01, 0x2a, 0x41, 0x5f, 0x40, 0x5f]),
  );
  assert.deepEqual(size, { width: 8001, height: 8000 });
});

test('a lossless WebP is read', async () => {
  // 8000 and 7999 in 14 bits each, low bits first:
  // 7999 x 16384 + 8000 = 131,055,616 + 8,000 = 131,063,616 = 0x07CFDF40.
  // The bit above them (0x10 in the last byte) says there is transparency.
  const size = await headerSize(webp('VP8L', [0x2f, 0x40, 0xdf, 0xcf, 0x17, 0, 0, 0, 0, 0]));
  assert.deepEqual(size, { width: 8001, height: 8000 });
});

test('an extended WebP is read', async () => {
  // Four bytes of flags, then each side less one in three bytes, low byte first:
  // 69,999 = 1 x 65536 + 17 x 256 + 111 = 0x01116F and 999 = 0x0003E7.
  const size = await headerSize(webp('VP8X', [0, 0, 0, 0, 0x6f, 0x11, 0x01, 0xe7, 0x03, 0]));
  assert.deepEqual(size, { width: 70_000, height: 1000 });
});

test('a header that is cut off or broken gives no size, and does not throw', async () => {
  const none = {
    empty: file(),
    'not an image': file(ascii('GIF89a and then some more text here')),
    'PNG cut off in the width': file(PNG, [0, 0, 0, 13], ascii('IHDR'), [0, 0]),
    'PNG with another first part': file(PNG, [0, 0, 0, 13], ascii('IDAT'), new Array(14).fill(1)),
    'PNG with no width': png([0, 0, 0, 0, 0, 0, 0x1f, 0x40]),
    'JPEG with nothing after its start': file(JPEG_START, new Array(28).fill(0)),
    'JPEG cut off in the frame': file(JPEG_START, frame(0xc0, ...FRAME_8K).slice(0, 7)),
    'JPEG with its data before a frame': file(
      JPEG_START, [0xff, 0xda, 0, 2], frame(0xc0, ...FRAME_8K), new Array(30).fill(0),
    ),
    'JPEG whose height comes later': file(
      JPEG_START, frame(0xc0, [0, 0], [0x1e, 0]), new Array(30).fill(0),
    ),
    'WebP of an unknown kind': webp('ABCD', new Array(12).fill(1)),
    'WebP without its start code': webp('VP8 ', new Array(12).fill(1)),
    'WebP cut off': webp('VP8X', [0, 0, 0, 0, 0x6f]),
  };
  for (const [name, broken] of Object.entries(none)) {
    assert.equal(await headerSize(broken), null, name);
  }
});

test('a JPEG of endless tiny parts is given up on', async () => {
  const parts = new Array(20_000).fill([0xff, 0xe0, 0, 2]).flat();
  assert.equal(await headerSize(file(JPEG_START, parts)), null);
});

const box = (type, content) => [0, 0, 0, 8 + content.length, ...ascii(type), ...content];
const side = (width, height) => box('ispe', [0, 0, 0, 0, ...width, ...height]);
const heic = (sizes) =>
  file(
    box('ftyp', ascii('heic\0\0\0\0')),
    box('meta', [0, 0, 0, 0, ...box('hdlr', [0, 0]), ...box('iprp', box('ipco', sizes))]),
  );

test('a HEIC photo has the size of the largest picture in it', async () => {
  // A tile of 512 x 512 (0x0200) on each side of a whole of 8001 x 8000.
  const tile = side([0, 0, 2, 0], [0, 0, 2, 0]);
  const whole = side([0, 0, 0x1f, 0x41], [0, 0, 0x1f, 0x40]);
  assert.deepEqual(await heicSize(heic([...tile, ...whole, ...tile])), {
    width: 8001,
    height: 8000,
  });
});

test('a HEIC photo without a size, or cut off, gives none', async () => {
  assert.equal(await heicSize(heic([])), null);
  assert.equal(await heicSize(file(box('ftyp', ascii('heic\0\0\0\0')))), null);
  assert.equal(await heicSize(heic(side([0, 0, 2, 0], [0, 0, 2, 0])).slice(0, 60)), null);
  assert.equal(await heicSize(file()), null);
});

test('a refused image is told in megapixels, rounded up', () => {
  const said = (width, height) => {
    try {
      checkSize({ width, height });
      return null;
    } catch (error) {
      return friendlyError(`Could not decode the image: ${error.message}`);
    }
  };
  const message = (megapixels) =>
    `This image is ${megapixels} megapixels. The limit is 64 megapixels. ` +
    'Make it smaller and try again.';
  // 64,008,000 is 64.008 million.
  assert.equal(said(8001, 8000), message('64.1'));
  assert.equal(said(64_000_001, 1), message('64.1'));
  // 101,896,752 is 101.896752 million.
  assert.equal(said(11656, 8742), message('101.9'));
  // 12,000 x 8,500 = 102,000,000: a whole number is not rounded further.
  assert.equal(said(12_000, 8500), message('102.0'));
});

test('memory is blamed only when the browser gave it as the reason', () => {
  const memory =
    'This device ran out of memory loading the image. Make it smaller and try again.';
  for (const text of [
    'Could not decode the image: The ImageBitmap could not be allocated.',
    'Could not decode the image: Array buffer allocation failed',
    'Could not read the image: Data cannot be cloned, out of memory.',
    'Could not read the image: NS_ERROR_OUT_OF_MEMORY',
  ]) {
    assert.equal(friendlyError(text), memory, text);
  }
  for (const text of [
    'Could not decode the image: The source image could not be decoded.',
    'Could not decode the image: memory access out of bounds',
  ]) {
    assert.equal(
      friendlyError(text),
      'Could not decode the image. Choose a PNG, JPEG, WebP or HEIC file and try again.',
    );
  }
});
