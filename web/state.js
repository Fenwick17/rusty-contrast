// Pure geometry and area-model helpers for the browser page.
//
// This module has no DOM dependencies so it can run under `node --test` and in
// the browser unchanged. Areas use integer image-pixel coordinates.

export const DEFAULT_COLOUR = '#ffffff';

/** The eight resize handles, in the order used for hit-testing. */
export const HANDLES = Object.freeze([
  'nw',
  'n',
  'ne',
  'e',
  'se',
  's',
  'sw',
  'w',
]);

const HEX_6 = /^[0-9a-f]{6}$/i;
const HEX_3 = /^[0-9a-f]{3}$/i;

function clamp(value, min, max) {
  return Math.min(Math.max(value, min), max);
}

/** Round to an integer and clamp it into `[min, max]`. */
export function clampInt(value, min, max) {
  const number = Number(value);
  if (!Number.isFinite(number)) {
    return min;
  }
  return clamp(Math.round(number), min, max);
}

/**
 * Clamp an area to the image bounds, keeping at least 1x1 pixels.
 *
 * Width and height are clamped first, so a position is always reachable for
 * the resulting size.
 */
export function clampArea(area, imageWidth, imageHeight) {
  const maxWidth = Math.max(1, Math.round(imageWidth));
  const maxHeight = Math.max(1, Math.round(imageHeight));
  const width = clampInt(area.width, 1, maxWidth);
  const height = clampInt(area.height, 1, maxHeight);
  const x = clampInt(area.x, 0, maxWidth - width);
  const y = clampInt(area.y, 0, maxHeight - height);
  return { ...area, x, y, width, height };
}

/**
 * Normalise two image points into a clamped rectangle.
 *
 * The result has a minimum size of 1x1 and keeps the dragged direction, so a
 * drag from bottom-right to top-left produces the same box as the reverse.
 */
export function rectFromPoints(start, end, imageWidth, imageHeight) {
  const maxWidth = Math.max(1, Math.round(imageWidth));
  const maxHeight = Math.max(1, Math.round(imageHeight));
  const startX = clampInt(start.x, 0, maxWidth);
  const startY = clampInt(start.y, 0, maxHeight);
  const endX = clampInt(end.x, 0, maxWidth);
  const endY = clampInt(end.y, 0, maxHeight);
  const left = Math.min(startX, endX);
  const top = Math.min(startY, endY);
  const width = Math.max(1, Math.abs(endX - startX));
  const height = Math.max(1, Math.abs(endY - startY));
  return clampArea({ x: left, y: top, width, height }, maxWidth, maxHeight);
}

/** Translate an area by `dx`/`dy` image pixels, clamped to the image. */
export function moveArea(area, dx, dy, imageWidth, imageHeight) {
  return clampArea(
    {
      ...area,
      x: Math.round(area.x) + Math.round(dx),
      y: Math.round(area.y) + Math.round(dy),
    },
    imageWidth,
    imageHeight,
  );
}

/**
 * Resize an area by dragging one of its eight handles.
 *
 * A handle names the edges that move: `n`, `s`, `e`, `w` and their corners.
 * Edges are clamped to the image, and the area never shrinks below 1x1.
 */
export function resizeArea(area, handle, dx, dy, imageWidth, imageHeight) {
  if (!HANDLES.includes(handle)) {
    return clampArea(area, imageWidth, imageHeight);
  }
  const maxWidth = Math.max(1, Math.round(imageWidth));
  const maxHeight = Math.max(1, Math.round(imageHeight));
  const stepX = Math.round(dx);
  const stepY = Math.round(dy);

  let left = Math.round(area.x);
  let top = Math.round(area.y);
  let right = left + Math.round(area.width);
  let bottom = top + Math.round(area.height);

  const movesWest = handle.includes('w');
  const movesEast = handle.includes('e');
  const movesNorth = handle.includes('n');
  const movesSouth = handle.includes('s');

  if (movesWest) {
    left = clamp(left + stepX, 0, maxWidth);
  }
  if (movesEast) {
    right = clamp(right + stepX, 0, maxWidth);
  }
  if (movesNorth) {
    top = clamp(top + stepY, 0, maxHeight);
  }
  if (movesSouth) {
    bottom = clamp(bottom + stepY, 0, maxHeight);
  }

  if (right - left < 1) {
    if (movesWest) {
      left = right - 1;
    } else {
      right = left + 1;
    }
    if (left < 0) {
      left = 0;
      right = 1;
    }
    if (right > maxWidth) {
      right = maxWidth;
      left = maxWidth - 1;
    }
  }
  if (bottom - top < 1) {
    if (movesNorth) {
      top = bottom - 1;
    } else {
      bottom = top + 1;
    }
    if (top < 0) {
      top = 0;
      bottom = 1;
    }
    if (bottom > maxHeight) {
      bottom = maxHeight;
      top = maxHeight - 1;
    }
  }

  return {
    ...area,
    x: left,
    y: top,
    width: right - left,
    height: bottom - top,
  };
}

/**
 * Map a key press to an area adjustment.
 *
 * Returns `{ kind: 'move', dx, dy }` or `{ kind: 'resize', handle, dx, dy }`
 * for the four arrow keys, or `null` for any other key. `step` is in image
 * pixels. Meta (Command on macOS) is never handled, so system shortcuts keep
 * working. Ctrl is accepted for moving because some operating systems reserve
 * Ctrl+arrow; plain arrows move too.
 */
export function keyToAdjustment(key, modifiers, step) {
  const { shift = false, alt = false, meta = false } = modifiers ?? {};
  if (meta) {
    return null;
  }
  const directions = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  };
  const direction = directions[key];
  if (!direction) {
    return null;
  }
  const dx = direction[0] * step;
  const dy = direction[1] * step;
  if (shift && alt) {
    // Anchored at the bottom-right corner: move the west or north edge.
    return { kind: 'resize', handle: direction[0] !== 0 ? 'w' : 'n', dx, dy };
  }
  if (shift) {
    // Anchored at the top-left corner: move the east or south edge.
    return { kind: 'resize', handle: direction[0] !== 0 ? 'e' : 's', dx, dy };
  }
  return { kind: 'move', dx, dy };
}

/**
 * Apply a key press to an area, returning the new area and what changed.
 *
 * Returns `{ area, kind }` or `null` when the key is not an adjustment. The
 * result is clamped to the image and keeps a minimum size of 1x1 through
 * `moveArea` and `resizeArea`.
 */
export function adjustAreaForKey(area, key, modifiers, step, imageWidth, imageHeight) {
  const adjustment = keyToAdjustment(key, modifiers, step);
  if (!adjustment) {
    return null;
  }
  const next =
    adjustment.kind === 'move'
      ? moveArea(area, adjustment.dx, adjustment.dy, imageWidth, imageHeight)
      : resizeArea(
          area,
          adjustment.handle,
          adjustment.dx,
          adjustment.dy,
          imageWidth,
          imageHeight,
        );
  return { area: next, kind: adjustment.kind };
}

/** True when an image point is inside an area (edges inclusive). */
export function areaContainsPoint(area, point) {
  return (
    point.x >= area.x &&
    point.x <= area.x + area.width &&
    point.y >= area.y &&
    point.y <= area.y + area.height
  );
}

/** Return the topmost area under a point, or `null`. */
export function areaAtPoint(areas, point) {
  for (let index = areas.length - 1; index >= 0; index -= 1) {
    if (areaContainsPoint(areas[index], point)) {
      return areas[index];
    }
  }
  return null;
}

/** The eight handle positions of an area, in image pixels. */
export function handlePositions(area) {
  const left = area.x;
  const top = area.y;
  const right = area.x + area.width;
  const bottom = area.y + area.height;
  const middleX = left + area.width / 2;
  const middleY = top + area.height / 2;
  return {
    nw: { x: left, y: top },
    n: { x: middleX, y: top },
    ne: { x: right, y: top },
    e: { x: right, y: middleY },
    se: { x: right, y: bottom },
    s: { x: middleX, y: bottom },
    sw: { x: left, y: bottom },
    w: { x: left, y: middleY },
  };
}

/** Return the handle within `tolerance` image pixels of a point, or `null`. */
export function hitHandle(area, point, tolerance) {
  const positions = handlePositions(area);
  for (const handle of HANDLES) {
    const position = positions[handle];
    if (
      Math.abs(position.x - point.x) <= tolerance &&
      Math.abs(position.y - point.y) <= tolerance
    ) {
      return handle;
    }
  }
  return null;
}

/**
 * Map a canvas CSS-pixel point to an image-pixel point.
 *
 * `rect` is a DOMRect-like object for the displayed canvas. The mapping uses
 * the displayed width and height independently, so it stays exact when the
 * canvas is scaled and the image has a different aspect ratio.
 */
export function canvasPointToImage(point, rect, imageWidth, imageHeight) {
  const width = Math.max(1, Math.round(imageWidth));
  const height = Math.max(1, Math.round(imageHeight));
  if (!(rect.width > 0) || !(rect.height > 0)) {
    return { x: 0, y: 0 };
  }
  return {
    x: clampInt((point.x - rect.left) * (width / rect.width), 0, width),
    y: clampInt((point.y - rect.top) * (height / rect.height), 0, height),
  };
}

/** Map an image-pixel point to a canvas CSS-pixel point. */
export function imagePointToCanvas(point, rect, imageWidth, imageHeight) {
  const width = Math.max(1, Math.round(imageWidth));
  const height = Math.max(1, Math.round(imageHeight));
  return {
    x: rect.left + (point.x * rect.width) / width,
    y: rect.top + (point.y * rect.height) / height,
  };
}

/**
 * Normalise a hex colour to `#rrggbb`, expanding three-digit shorthand.
 * Returns `null` for anything that is not a three- or six-digit hex colour.
 */
export function normaliseColour(value) {
  if (typeof value !== 'string') {
    return null;
  }
  const trimmed = value.trim().replace(/^#/, '');
  if (HEX_3.test(trimmed)) {
    const [r, g, b] = trimmed.toLowerCase();
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  if (HEX_6.test(trimmed)) {
    return `#${trimmed.toLowerCase()}`;
  }
  return null;
}

/**
 * The colour picker's value while no text colour is set. A native picker
 * cannot be empty, and it fires no event when the user picks the value it
 * already holds, so this must not be a likely text colour such as white.
 */
export const UNSET_PICKER_COLOUR = '#808080';

/** Return a valid `#rrggbb` colour for a native colour input. */
export function colourForPicker(value) {
  return normaliseColour(value) ?? DEFAULT_COLOUR;
}

/**
 * True when an area has a text colour set.
 *
 * A `null` colour means "text colour not set": the area is shown as
 * unverified and is not sent to the analysis, so no colour is guessed for it.
 */
export function hasTextColour(area) {
  return typeof area?.colour === 'string' && area.colour !== '';
}

/**
 * The analysis request entry for one area with a text colour.
 *
 * The optional fields are sent only when set, so an upright area without
 * markers gives the same request JSON as before rotation existed. `angle`
 * (degrees clockwise about the box centre) is sent only when it is not 0.
 */
export function requestArea(area) {
  return {
    x: area.x,
    y: area.y,
    width: area.width,
    height: area.height,
    colour: area.colour,
    ...(area.outlined ? { outlined: true } : {}),
    ...(area.colourEstimated ? { estimated: true } : {}),
    ...(typeof area.angle === 'number' && area.angle !== 0
      ? { angle: area.angle }
      : {}),
  };
}

/**
 * True when an area has no colour but a low-confidence estimate offered
 * possible colours to choose from.
 *
 * The candidates are a UI-only field on the area. They are never sent to the
 * analysis and never saved in the areas file.
 */
export function hasColourSuggestions(area) {
  return (
    !hasTextColour(area) &&
    Array.isArray(area?.colourCandidates) &&
    area.colourCandidates.length > 0
  );
}

/** Return the next unused area id. */
export function nextAreaId(areas) {
  return areas.reduce((max, area) => Math.max(max, area.id), 0) + 1;
}

/** Human-readable name for an area at a zero-based index. */
export function areaName(index) {
  return `Area ${index + 1}`;
}