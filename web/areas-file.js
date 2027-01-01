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

const GRADIENT_DIRECTIONS = [
  'top_to_bottom',
  'left_to_right',
  'bottom_to_top',
  'right_to_left',
];

/** Settings that older files can hold. The page ignores them. */
const UNUSED_SETTINGS = [
  'text_tolerance',
  'edge_radius',
  'max_failing_pct',
  'max_text_share',
];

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
 * round-trips unchanged. An area whose colour was estimated from the image
 * carries `colourEstimated: true`, written as the optional additive
 * `colour_estimated: true`. An area whose colour was chosen from a
 * low-confidence suggestion carries `colourSuggested: true`, written as the
 * optional additive `colour_suggested: true`. An area the user marked as
 * outlined text carries `outlined: true`. An area whose colour is `null` may
 * carry the gradient of its text, `gradient: { from, to, direction }`; a
 * reader that does not know it sees an area with no colour. A rotated area carries `angle`
 * in degrees, written only when it is not 0. `settings` is the analysis
 * request without the areas; only finite numbers are kept, so the file stays
 * small and deterministic.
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
    areas: areas.map(
      ({
        x,
        y,
        width,
        height,
        colour,
        colourEstimated,
        colourSuggested,
        outlined,
        gradient,
        angle,
      }) => {
        const area = {
          x: Math.round(x),
          y: Math.round(y),
          width: Math.round(width),
          height: Math.round(height),
          colour,
        };
        // The markers are additive and optional: omit them for a user-set
        // colour so older readers and existing files are unchanged.
        if (colourEstimated === true) {
          area.colour_estimated = true;
        }
        if (colourSuggested === true) {
          area.colour_suggested = true;
        }
        if (outlined === true) {
          area.outlined = true;
        }
        if (gradient && colour === null) {
          const { from, to, direction } = gradient;
          area.gradient = { from, to, direction };
        }
        // A rotated area saves its angle; an upright one leaves it out, so
        // files with no rotation are unchanged.
        if (typeof angle === 'number' && angle !== 0) {
          area.angle = angle;
        }
        return area;
      },
    ),
    settings: cleanSettings,
  };
}

/**
 * True when a file's settings hold an unused one that is not what the check uses.
 * `defaults` are the settings of a report, so no default is repeated here.
 */
export function hasUnusedSettings(saved, defaults) {
  return UNUSED_SETTINGS.some(
    (key) =>
      typeof saved[key] === 'number' &&
      typeof defaults?.[key] === 'number' &&
      saved[key] !== defaults[key],
  );
}

/** A gradient with normalised colours, or `null` when it is not valid. */
function parseGradient(raw, parseColour) {
  if (!isPlainObject(raw) || !GRADIENT_DIRECTIONS.includes(raw.direction)) {
    return null;
  }
  try {
    const from = parseColour(raw.from);
    const to = parseColour(raw.to);
    if (typeof from !== 'string' || typeof to !== 'string') {
      return null;
    }
    return { from, to, direction: raw.direction };
  } catch {
    return null;
  }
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
    const colourEstimatedRaw = raw.colour_estimated;
    const colourSuggestedRaw = raw.colour_suggested;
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

    // The estimated marker is optional and additive. A missing field means the
    // colour is the user's; a present field must be a boolean. An estimated
    // colour with no colour is contradictory and rejected.
    let colourEstimated = false;
    if (colourEstimatedRaw !== undefined) {
      if (typeof colourEstimatedRaw !== 'boolean') {
        return {
          ok: false,
          error:
            `${label} has an invalid colour_estimated value ` +
            `${JSON.stringify(colourEstimatedRaw)}. Use true or false.`,
        };
      }
      colourEstimated = colourEstimatedRaw;
    }
    if (colourEstimated && normalised === null) {
      return {
        ok: false,
        error: `${label} says its colour is estimated but has no colour.`,
      };
    }

    // The suggested marker is optional and additive, with the same rules as
    // the estimated marker: a missing field means the colour is the user's, a
    // present field must be a boolean, and a suggested colour with no colour
    // is contradictory.
    let colourSuggested = false;
    if (colourSuggestedRaw !== undefined) {
      if (typeof colourSuggestedRaw !== 'boolean') {
        return {
          ok: false,
          error:
            `${label} has an invalid colour_suggested value ` +
            `${JSON.stringify(colourSuggestedRaw)}. Use true or false.`,
        };
      }
      colourSuggested = colourSuggestedRaw;
    }
    if (colourSuggested && normalised === null) {
      return {
        ok: false,
        error: `${label} says its colour is suggested but has no colour.`,
      };
    }

    // The outline marker is optional and additive. It does not need a colour.
    if (raw.outlined !== undefined && typeof raw.outlined !== 'boolean') {
      return {
        ok: false,
        error:
          `${label} has an invalid outlined value ` +
          `${JSON.stringify(raw.outlined)}. Use true or false.`,
      };
    }

    // The gradient is optional and additive, and takes the place of a colour.
    let gradient = null;
    if (raw.gradient !== undefined) {
      if (normalised !== null) {
        return {
          ok: false,
          error: `${label} has both a colour and a gradient. Use one of them.`,
        };
      }
      const parsed = parseGradient(raw.gradient, parseColour);
      if (parsed === null) {
        return {
          ok: false,
          error:
            `${label} has an invalid gradient ${JSON.stringify(raw.gradient)}. ` +
            'Use two hex colours, "from" and "to", and a "direction": ' +
            `${GRADIENT_DIRECTIONS.join(', ')}.`,
        };
      }
      gradient = parsed;
    }

    // The angle is optional and additive: degrees clockwise about the box
    // centre, with x, y, width and height the unrotated box. A missing angle
    // is 0. -180 and 180 are the same turn and load as 180.
    let angle = 0;
    if (raw.angle !== undefined) {
      if (
        typeof raw.angle !== 'number' ||
        !Number.isFinite(raw.angle) ||
        raw.angle < -180 ||
        raw.angle > 180
      ) {
        const shown =
          typeof raw.angle === 'number'
            ? String(raw.angle)
            : JSON.stringify(raw.angle);
        return {
          ok: false,
          error:
            `${label} has an angle of ${shown}. ` +
            'Use a number of degrees from -180 to 180.',
        };
      }
      angle = raw.angle === -180 ? 180 : raw.angle;
    }

    const area = {
      x,
      y,
      width: boxWidth,
      height: boxHeight,
      colour: normalised,
    };
    if (colourEstimated) {
      area.colourEstimated = true;
    }
    if (colourSuggested) {
      area.colourSuggested = true;
    }
    if (raw.outlined) {
      area.outlined = true;
    }
    if (gradient !== null) {
      area.gradient = gradient;
    }
    if (angle !== 0) {
      area.angle = angle;
    }
    areas.push(area);
  }

  return {
    ok: true,
    imageName: typeof name === 'string' ? name : '',
    areas,
    settings: isPlainObject(data.settings) ? data.settings : {},
  };
}
