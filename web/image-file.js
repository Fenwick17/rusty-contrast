// Opens the image a person chooses, on this device.
//
// The browser opens PNG, JPEG and WebP by itself. Only Safari can open HEIC, so
// that is read by `heic-worker.js` in every browser: the same photo then gives
// the same pixels, and so the same result, everywhere.

import { checkSize, headerSize, heicSize } from './image-size.js';

/** For a person to read, and to put in "Choose a ... file". */
export const FORMATS = 'PNG, JPEG, WebP or HEIC';

// The names a HEIC still photo can give itself in its first box.
const HEIC_BRANDS = new Set(['heic', 'heix', 'heim', 'heis']);
// Enough for the first box of any real photo: 32 bytes or so.
const HEAD_BYTES = 256;

/**
 * True when a file starts as a HEIC photo does. The bytes are asked, not the
 * name or type: many systems give a HEIC file no type, and a phone can send a
 * JPEG that is named .heic.
 */
export function isHeic(head) {
  const text = String.fromCharCode(...head);
  if (text.slice(4, 8) !== 'ftyp') {
    return false;
  }
  const size = new DataView(head.buffer, head.byteOffset).getUint32(0);
  // The main brand, four bytes of version, then the other brands.
  for (let at = 8; at + 4 <= Math.min(size, text.length); at += 4) {
    if (at !== 12 && HEIC_BRANDS.has(text.slice(at, at + 4))) {
      return true;
    }
  }
  return false;
}

/**
 * Read a HEIC photo in a worker of its own. It ends with the photo, which gives
 * back all of its memory, or as soon as `signal` says it is not wanted.
 */
function decodeHeic(file, signal) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const worker = new Worker(new URL('./heic-worker.js', import.meta.url), {
      type: 'module',
    });
    const finish = (settle, value) => {
      worker.terminate();
      signal.removeEventListener('abort', onAbort);
      settle(value);
    };
    const onAbort = () => finish(reject, signal.reason);
    signal.addEventListener('abort', onAbort);
    worker.addEventListener('message', ({ data: { bitmap, error } }) => {
      if (bitmap) {
        finish(resolve, bitmap);
      } else {
        finish(reject, new Error(error));
      }
    });
    worker.addEventListener('error', () =>
      finish(reject, new Error('could not load the HEIC reader')),
    );
    worker.postMessage(file);
  });
}

/**
 * Ask the browser how large an image is. It reads the header for this, and
 * decodes the picture only to draw it, which never happens here.
 */
async function browserSize(file) {
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    await new Promise((resolve, reject) => {
      image.addEventListener('load', resolve);
      image.addEventListener('error', () => reject(new Error('the browser cannot open it')));
      image.src = url;
    });
    return { width: image.naturalWidth, height: image.naturalHeight };
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** The last word, if the size read from the file was not the real one. */
function withinLimit(bitmap) {
  try {
    checkSize(bitmap);
  } catch (error) {
    bitmap.close();
    throw error;
  }
  return bitmap;
}

/**
 * Decode a chosen file, unless it has too many pixels: that is known, and
 * refused, before it is decoded. `onHeic` is called first for a HEIC photo, which takes
 * longer than the others.
 */
export async function decodeImage(file, { signal, onHeic }) {
  const head = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
  const heic = isHeic(head);
  // Only Safari can say how large a HEIC photo is, so its own header is read.
  checkSize((await (heic ? heicSize : headerSize)(file)) ?? (await browserSize(file)));
  signal.throwIfAborted();
  if (heic) {
    onHeic();
    return withinLimit(await decodeHeic(file, signal));
  }
  let bitmap;
  try {
    bitmap = await createImageBitmap(file, { colorSpaceConversion: 'none' });
  } catch {
    bitmap = await createImageBitmap(file);
  }
  return withinLimit(bitmap);
}
