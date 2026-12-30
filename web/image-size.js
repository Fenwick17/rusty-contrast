// Reads how large an image is before the browser decodes it, so one that would
// need too much memory is refused first. Only a few bytes of the file are read.
//
// This module has no DOM dependencies and is covered by `node --test`.

/** The most pixels (width x height) the page opens. See "Image size limit" in docs/DECISIONS.md. */
export const MAX_PIXELS = 64_000_000;

// Far more parts than a real photo has before its size. A broken file can hold
// millions of tiny ones.
const MAX_PARTS = 2_000;

async function viewOf(file, start, length) {
  return new DataView(await file.slice(start, start + length).arrayBuffer());
}

function textAt(view, at, length) {
  let text = '';
  for (let index = at; index < at + length && index < view.byteLength; index += 1) {
    text += String.fromCharCode(view.getUint8(index));
  }
  return text;
}

function pngSize(view) {
  return textAt(view, 12, 4) === 'IHDR'
    ? { width: view.getUint32(16), height: view.getUint32(20) }
    : null;
}

function webpSize(view) {
  const uint24 = (at) => view.getUint16(at, true) + view.getUint8(at + 2) * 65_536;
  switch (textAt(view, 12, 4)) {
    case 'VP8 ':
      // The start code, then 14 bits for each side; the other two are a scale.
      return uint24(23) === 0x2a019d
        ? {
            width: view.getUint16(26, true) % 16_384,
            height: view.getUint16(28, true) % 16_384,
          }
        : null;
    case 'VP8L': {
      // The two sides follow each other in 14 bits each, less one.
      const bits = view.getUint32(21, true);
      return view.getUint8(20) === 0x2f
        ? {
            width: (bits % 16_384) + 1,
            height: (Math.floor(bits / 16_384) % 16_384) + 1,
          }
        : null;
    }
    case 'VP8X':
      return { width: uint24(24) + 1, height: uint24(27) + 1 };
    default:
      return null;
  }
}

/** Every start-of-frame marker: C0 to CF, but not the tables C4, C8 and CC. */
function isStartOfFrame(marker) {
  return marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker);
}

/** Step over the parts before the frame, such as a colour profile or a small preview. */
async function jpegSize(file) {
  let at = 2;
  for (let part = 0; part < MAX_PARTS; part += 1) {
    const view = await viewOf(file, at, 9);
    if (view.getUint8(0) !== 0xff) {
      return null;
    }
    const marker = view.getUint8(1);
    if (marker === 0xff) {
      // A marker may have any number of these before it.
      at += 1;
    } else if (isStartOfFrame(marker)) {
      return { width: view.getUint16(7), height: view.getUint16(5) };
    } else if (marker === 0xd9 || marker === 0xda) {
      // The image data, or the end of the file, before any size.
      return null;
    } else {
      at += 2 + view.getUint16(2);
    }
  }
  return null;
}

/** The boxes of a HEIF file from `start` to `end`: their type and where their content is. */
async function boxesIn(file, start, end) {
  const boxes = [];
  for (let at = start; at + 8 <= end && boxes.length < MAX_PARTS; ) {
    const view = await viewOf(file, at, 16);
    let size = view.getUint32(0);
    let header = 8;
    if (size === 1) {
      size = Number(view.getBigUint64(8));
      header = 16;
    } else if (size === 0) {
      size = end - at;
    }
    if (size < header) {
      break;
    }
    boxes.push({ type: textAt(view, 4, 4), start: at + header, end: Math.min(at + size, end) });
    at += size;
  }
  return boxes;
}

/**
 * The size of a HEIC photo, or null. It can hold several pictures, such as its
 * tiles and the whole they make, so the largest one is the answer.
 */
export async function heicSize(file) {
  try {
    let boxes = await boxesIn(file, 0, file.size);
    for (const [type, skip] of [['meta', 4], ['iprp', 0], ['ipco', 0]]) {
      const box = boxes.find((each) => each.type === type);
      if (!box) {
        return null;
      }
      boxes = await boxesIn(file, box.start + skip, box.end);
    }
    let largest = null;
    for (const { type, start } of boxes) {
      if (type === 'ispe') {
        const view = await viewOf(file, start, 12);
        const size = { width: view.getUint32(4), height: view.getUint32(8) };
        if (!largest || size.width * size.height > largest.width * largest.height) {
          largest = size;
        }
      }
    }
    return largest && known(largest);
  } catch {
    return null;
  }
}

/** A size with an empty side says nothing. */
function known(size) {
  return size && size.width > 0 && size.height > 0 ? size : null;
}

/**
 * The size in the header of a PNG, JPEG or WebP file, before any turn the file
 * asks for. Null for any other file, and for a header that is broken or cut off.
 */
export async function headerSize(file) {
  try {
    const view = await viewOf(file, 0, 30);
    if (textAt(view, 0, 8) === '\x89PNG\r\n\x1a\n') {
      return known(pngSize(view));
    }
    if (textAt(view, 0, 4) === 'RIFF' && textAt(view, 8, 4) === 'WEBP') {
      return known(webpSize(view));
    }
    return textAt(view, 0, 2) === '\xff\xd8' ? known(await jpegSize(file)) : null;
  } catch {
    // Reading past the end of a file that is cut off.
    return null;
  }
}

/** Throw when an image has more pixels than the page opens. */
export function checkSize({ width, height }) {
  const pixels = width * height;
  if (pixels > MAX_PIXELS) {
    throw new Error(`the image has too many pixels: ${pixels}`);
  }
}
