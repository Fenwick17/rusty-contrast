// Pure helpers for the areas JSON file: build the file object and parse and
// validate a loaded file.
//
// This module has no DOM dependencies, so it runs under `node --test` and in
// the browser unchanged. Colours are validated by an injected parser: the page
// passes the core parser through WASM, and the unit tests pass a hand-written
// stand-in with the same documented rules.
//
// The file never contains image pixels. It holds the image name and size, the
// area boxes in integer image pixels, and the analysis settings.

export const AREAS_SCHEMA_VERSION = 1;

function isPlainObject(value) {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isInteger(value) {
  return typeof value === 'number' && Number.isInteger(value);
}

/**
 * The download name for an image: `<image name>.areas.json`.
 *
 * The image name is kept exactly as loaded, including its extension, so the
 * file says which image it belongs to.
 */
export function areasFileName(imageName) {
  const name =
    typeof imageName === 'string' && imageName.trim() !== ''
      ? imageName.trim()
      : 'image';
  return `${name}.areas.json`;
}

/**
 * Build the areas file object.
 *
 * `areas` are `{ x, y, width, height, colour }` in integer image pixels.
 * `colour` may be `null` for an area whose text colour is not set; that state
 * round-trips unchanged. `settings` is the analysis request without the areas;
 * only finite numbers are kept, so the file stays small and deterministic.
 */
export function buildAreasFile({
  imageName,
  imageWidth,
  imageHeight,
  areas,
  settings,
}) {
  const cleanSettings = {};
  for (const [key, value] of Object.entries(settings ?? {})) {
    if (typeof value === 'number' && Number.isFinite(value)) {
      cleanSettings[key] = value;
    }
  }
  return {
    schema_version: AREAS_SCHEMA_VERSION,
    image: {
      name: String(imageName ?? ''),
      width: Math.round(imageWidth),
      height: Math.round(imageHeight),
    },
    areas: areas.map(({ x, y, width, height, colour }) => ({
      x: Math.round(x),
      y: Math.round(y),
      width: Math.round(width),
      height: Math.round(height),
      colour,
    })),
    settings: cleanSettings,
  };
}

/**
 * Parse and validate an areas file.
 *
 * Returns `{ ok: true, imageName, areas, settings }` with normalised
 * `#rrggbb` colours, or `{ ok: false, error }` with a message that says what is
 * wrong. Nothing is applied here; the caller decides whether to replace the
 * current areas.
 *
 * `parseColour` must return a normalised `#rrggbb` string or throw for an
 * invalid value. The page passes the core parser through WASM.
 */
export function parseAreasFile(text, { imageWidth, imageHeight, parseColour }) {
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    return {
      ok: false,
      error: 'The file is not valid JSON. Choose an areas file saved by this page.',
    };
  }
  if (!isPlainObject(data)) {
    return { ok: false, error: 'The file must contain a JSON object.' };
  }
  if (data.schema_version !== AREAS_SCHEMA_VERSION) {
    return {
      ok: false,
      error: `Unsupported schema version ${JSON.stringify(
        data.schema_version,
      )}. This page reads version ${AREAS_SCHEMA_VERSION}.`,
    };
  }
  if (!isPlainObject(data.image)) {
    return { ok: false, error: 'The file is missing its image details.' };
  }
  const { name, width, height } = data.image;
  if (!isInteger(width) || !isInteger(height) || width < 1 || height < 1) {
    return {
      ok: false,
      error: 'The file has an invalid image width or height.',
    };
  }
  if (width !== imageWidth || height !== imageHeight) {
    return {
      ok: false,
      error:
        `This file is for a ${width} by ${height} image, but the loaded ` +
        `image is ${imageWidth} by ${imageHeight}. Load the matching image ` +
        'and try again.',
    };
  }
  if (!Array.isArray(data.areas)) {
    return { ok: false, error: 'The file is missing its areas list.' };
  }

  const areas = [];
  for (let index = 0; index < data.areas.length; index += 1) {
    const raw = data.areas[index];
    const label = `Area ${index + 1}`;
    if (!isPlainObject(raw)) {
      return { ok: false, error: `${label} is not an object.` };
    }
    const { x, y, width: boxWidth, height: boxHeight, colour } = raw;
    if (![x, y, boxWidth, boxHeight].every(isInteger)) {
      return {
        ok: false,
        error: `${label} must have whole-number x, y, width and height.`,
      };
    }
    if (boxWidth < 1 || boxHeight < 1) {
      return {
        ok: false,
        error: `${label} must be at least 1 pixel wide and high.`,
      };
    }
    if (
      x < 0 ||
      y < 0 ||
      x + boxWidth > imageWidth ||
      y + boxHeight > imageHeight
    ) {
      return {
        ok: false,
        error:
          `${label} at x ${x}, y ${y}, ${boxWidth} by ${boxHeight} is ` +
          `outside the ${imageWidth} by ${imageHeight} image.`,
      };
    }

    // `null` is the documented "text colour not set" state. Anything else
    // must parse as a hex colour; a missing value is still rejected.
    let normalised = null;
    if (colour !== null) {
      try {
        normalised = parseColour(colour);
      } catch {
        normalised = null;
      }
      if (typeof normalised !== 'string') {
        return {
          ok: false,
          error:
            `${label} has an invalid colour ${JSON.stringify(colour)}. ` +
            'Use a hex colour such as #ffffff.',
        };
      }
    }
    areas.push({
      x,
      y,
      width: boxWidth,
      height: boxHeight,
      colour: normalised,
    });
  }

  return {
    ok: true,
    imageName: typeof name === 'string' ? name : '',
    areas,
    settings: isPlainObject(data.settings) ? data.settings : {},
  };
}
