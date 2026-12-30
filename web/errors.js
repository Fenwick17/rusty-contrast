// Turn core and browser errors into messages that say what is wrong and how to
// fix it (WCAG 3.3.1 and 3.3.3). The core messages keep their CLI flag names,
// which are not useful in the page, so the page maps the known shapes here.
//
// This module has no DOM dependencies and is covered by `node --test`.

import { MAX_PIXELS } from './image-size.js';

/**
 * Give a core error the area numbers shown on the page. The core counts only the
 * areas in the request, and `numbers` holds the page's number for each of those.
 */
export function withPageNumbers(message, numbers) {
  const onPage = (number) => numbers[Number(number) - 1] ?? number;
  return String(message).replace(
    /\b(areas?) (\d+)(?: and (\d+))?/i,
    (whole, word, first, second) =>
      `${word} ${onPage(first)}${second ? ` and ${onPage(second)}` : ''}`,
  );
}

/** True for the core's raw message about a number that does not fit its setting. */
export function isUnreadableSetting(message) {
  return /invalid (request|options) JSON: invalid (value|type)/i.test(message);
}

/** The warnings of a report, with the page's area numbers as in `withPageNumbers`. */
export function warningsOnPage(warnings, numbers) {
  return warnings
    .filter((warning) => {
      const area = /^area (\d+):/.exec(warning);
      // One about an area that has been deleted has no number to give.
      return !area || numbers[area[1] - 1] !== undefined;
    })
    .map((warning) => withPageNumbers(warning, numbers));
}

/** What stopped a check, when the page has a short reason for it, or null. */
export function failureKind(message) {
  const text = String(message);
  if (/areas \d+ and \d+ overlap/i.test(text)) {
    return 'overlap';
  }
  // A number that does not fit its setting's type is an error in the request.
  if (/^--[a-z-]+ must be/i.test(text) || isUnreadableSetting(text)) {
    return 'setting';
  }
  if (/no background pixels remain in area \d+/i.test(text)) {
    return 'small';
  }
  return /could not read the image/i.test(text) ? 'image' : null;
}

/**
 * Build an actionable message for a known error, or return the original text.
 *
 * The mapping is deliberately narrow: only errors the page can actually show
 * are rewritten, and anything unexpected is passed through unchanged.
 */
export function friendlyError(message) {
  const text = String(message);

  const overlap = /areas (\d+) and (\d+) overlap/i.exec(text);
  if (overlap) {
    const [, first, second] = overlap;
    return (
      `Areas ${first} and ${second} overlap. Move or resize one of them ` +
      'so their boxes do not share any pixels.'
    );
  }

  const outOfBounds =
    /area (\d+) at \((\d+), (\d+)\) (\d+)x(\d+) is outside the (\d+)x(\d+) image/i.exec(
      text,
    );
  if (outOfBounds) {
    const [, index, x, y, width, height, frameWidth, frameHeight] = outOfBounds;
    const right = Number(x) + Number(width);
    const bottom = Number(y) + Number(height);
    const fixes = [];
    if (right > Number(frameWidth)) {
      fixes.push(
        `reduce the width to ${Math.max(0, Number(frameWidth) - Number(x))} or less`,
      );
    }
    if (bottom > Number(frameHeight)) {
      fixes.push(
        `reduce the height to ${Math.max(0, Number(frameHeight) - Number(y))} or less`,
      );
    }
    const what = [];
    if (right > Number(frameWidth)) {
      what.push('the right edge');
    }
    if (bottom > Number(frameHeight)) {
      what.push('the bottom edge');
    }
    const edges = what.join(' and ');
    const advice = fixes.length > 0 ? fixes.join(', and ') : 'move it inside the image';
    return `Area ${index} extends past ${edges} of the image; ${advice}.`;
  }

  const noText =
    /no pixels in area (\d+) match text colour (#[0-9a-f]{3,8}) within tolerance (\d+)/i.exec(
      text,
    );
  if (noText) {
    const [, index, colour, tolerance] = noText;
    return (
      `Area ${index} has no pixels matching text colour ${colour} within ` +
      `tolerance ${tolerance}. Check the colour, or raise the text tolerance ` +
      'in Advanced settings.'
    );
  }

  const noBackground = /no background pixels remain in area (\d+)/i.exec(text);
  if (noBackground) {
    return (
      `Area ${noBackground[1]} has no background pixels left after excluding ` +
      'text and edges. Make the area larger, or reduce the edge radius in ' +
      'Advanced settings.'
    );
  }

  const emptyArea = /area (\d+) has zero width or height/i.exec(text);
  if (emptyArea) {
    return `Area ${emptyArea[1]} has zero width or height; use at least 1 pixel for each.`;
  }

  const threshold = /--threshold must be between 1 and 21, got (.+)/i.exec(text);
  if (threshold) {
    return `The contrast threshold must be between 1 and 21; got ${threshold[1]}.`;
  }

  const maxFailing = /--max-failing-pct must be between 0 and 100, got (.+)/i.exec(text);
  if (maxFailing) {
    return `Max failing (%) must be between 0 and 100; got ${maxFailing[1]}.`;
  }

  const maxShare = /--max-text-share must be between 0 and 1, got (.+)/i.exec(text);
  if (maxShare) {
    return `Max text share must be between 0 and 1; got ${maxShare[1]}.`;
  }

  if (/--region-gap must be a positive integer/i.test(text)) {
    return 'Region gap must be a positive whole number.';
  }

  if (/could not load the HEIC reader/i.test(text)) {
    return (
      'The part of this page that opens HEIC photos could not load. Check your ' +
      'connection, then choose the photo again.'
    );
  }

  const tooMany = /the image has too many pixels: (\d+)/i.exec(text);
  if (tooMany) {
    // Rounded up, so an image just over the limit never reads as the limit.
    const megapixels = (Math.ceil(Number(tooMany[1]) / 100_000) / 10).toFixed(1);
    return (
      `This image is ${megapixels} megapixels. The limit is ${MAX_PIXELS / 1_000_000} ` +
      'megapixels. Make it smaller and try again.'
    );
  }

  // Only when the browser gave memory as the reason. A broken file fails too.
  if (
    /could not (decode|read) the image: .*(out.of.memory|could not be allocated|allocation failed)/i.test(
      text,
    )
  ) {
    return 'This device ran out of memory loading the image. Make it smaller and try again.';
  }

  const tooLarge = /the photo is larger than (\d+) megapixels/i.exec(text);
  if (tooLarge) {
    return (
      `This photo is too large to open. A HEIC photo can have up to ${tooLarge[1]} ` +
      'megapixels. Choose a smaller one.'
    );
  }

  if (/could not decode the image/i.test(text)) {
    return 'Could not decode the image. Choose a PNG, JPEG, WebP or HEIC file and try again.';
  }

  if (/could not load the wasm module/i.test(text)) {
    return (
      'The analysis module could not load. Reload the page; if it keeps ' +
      'failing, check that the WASM build is being served.'
    );
  }

  return text;
}
