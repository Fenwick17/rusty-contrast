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
function clampInt(value, min, max) {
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
  if (isTurned(area)) {
    return resizeTurnedArea(area, handle, dx, dy, imageWidth, imageHeight);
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
  if (isTurned(area)) {
    const { u, v } = toLocal(area, point);
    return Math.abs(u) <= area.width / 2 && Math.abs(v) <= area.height / 2;
  }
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

/**
 * The eight handle positions of an area, in image pixels. A turned area's
 * handles sit on its turned edges.
 */
export function handlePositions(area) {
  if (isTurned(area)) {
    const halfWidth = area.width / 2;
    const halfHeight = area.height / 2;
    const at = (u, v) => fromLocal(area, u, v);
    return {
      nw: at(-halfWidth, -halfHeight),
      n: at(0, -halfHeight),
      ne: at(halfWidth, -halfHeight),
      e: at(halfWidth, 0),
      se: at(halfWidth, halfHeight),
      s: at(0, halfHeight),
      sw: at(-halfWidth, halfHeight),
      w: at(-halfWidth, 0),
    };
  }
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

// Turned areas (docs/ROTATION-DESIGN.md). An area keeps its unturned box,
// `x`, `y`, `width` and `height`, and an optional `angle` in degrees,
// clockwise on screen, about the box centre. A missing angle is 0, and at 0
// every helper above takes exactly its upright path.

/** How far two boxes may reach into each other and still only touch. */
const TOUCHING = 1e-9;

/** True when an area has a non-zero angle. */
export function isTurned(area) {
  return typeof area?.angle === 'number' && area.angle !== 0;
}

/**
 * The sine and cosine of an angle in degrees. Whole quarter turns are exact,
 * as in the core, so a box turned by 90 or 180 degrees has exact corners.
 */
function sinCos(angle) {
  const quarters = angle / 90;
  if (Number.isInteger(quarters)) {
    return [
      { sin: 0, cos: 1 },
      { sin: 1, cos: 0 },
      { sin: 0, cos: -1 },
      { sin: -1, cos: 0 },
    ][((quarters % 4) + 4) % 4];
  }
  const radians = (angle * Math.PI) / 180;
  return { sin: Math.sin(radians), cos: Math.cos(radians) };
}

function centreOf(area) {
  return { x: area.x + area.width / 2, y: area.y + area.height / 2 };
}

/** An image point in the box's own frame: `(u, v)` from the centre. */
function toLocal(area, point) {
  const { sin, cos } = sinCos(area.angle ?? 0);
  const centre = centreOf(area);
  const dx = point.x - centre.x;
  const dy = point.y - centre.y;
  return { u: cos * dx + sin * dy, v: cos * dy - sin * dx };
}

/** The image point at `(u, v)` in the box's own frame. */
function fromLocal(area, u, v) {
  const { sin, cos } = sinCos(area.angle ?? 0);
  const centre = centreOf(area);
  return { x: centre.x + cos * u - sin * v, y: centre.y + sin * u + cos * v };
}

/** The four corners of an area in image pixels, in order nw, ne, se, sw. */
export function turnedCorners(area) {
  const halfWidth = area.width / 2;
  const halfHeight = area.height / 2;
  return [
    [-halfWidth, -halfHeight],
    [halfWidth, -halfHeight],
    [halfWidth, halfHeight],
    [-halfWidth, halfHeight],
  ].map(([u, v]) => fromLocal(area, u, v));
}

/**
 * The pixels a turned area touches, clipped to the image: the axis-aligned
 * bounds of its corners, as the core takes them. At angle 0 this is the box.
 */
export function turnedBounds(area, imageWidth, imageHeight) {
  if (!isTurned(area)) {
    return { x: area.x, y: area.y, width: area.width, height: area.height };
  }
  const corners = turnedCorners(area);
  const xs = corners.map((corner) => corner.x);
  const ys = corners.map((corner) => corner.y);
  const left = clamp(Math.floor(Math.min(...xs)), 0, imageWidth);
  const top = clamp(Math.floor(Math.min(...ys)), 0, imageHeight);
  const right = clamp(Math.ceil(Math.max(...xs)), 0, imageWidth);
  const bottom = clamp(Math.ceil(Math.max(...ys)), 0, imageHeight);
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/**
 * Whether two areas share any area, by the separating-axis test on their
 * corners, as the core decides it. Boxes that only touch do not overlap.
 */
export function turnedAreasOverlap(a, b) {
  const aTurn = sinCos(a.angle ?? 0);
  const bTurn = sinCos(b.angle ?? 0);
  const aCorners = turnedCorners(a);
  const bCorners = turnedCorners(b);
  const axes = [
    [aTurn.cos, aTurn.sin],
    [-aTurn.sin, aTurn.cos],
    [bTurn.cos, bTurn.sin],
    [-bTurn.sin, bTurn.cos],
  ];
  return axes.every(([across, down]) => {
    const extent = (corners) => {
      const along = corners.map((corner) => corner.x * across + corner.y * down);
      return [Math.min(...along), Math.max(...along)];
    };
    const [aLeast, aMost] = extent(aCorners);
    const [bLeast, bMost] = extent(bCorners);
    return !(aMost - bLeast <= TOUCHING || bMost - aLeast <= TOUCHING);
  });
}

/**
 * Resize a turned area from one handle, in the box's own frame.
 *
 * The drag is turned into the box frame and rounded to whole pixels, the
 * named edges move, and the opposite edges stay where they are in the image.
 * The new stored box is rounded to whole pixels and clamped to the image as a
 * move is.
 */
function resizeTurnedArea(area, handle, dx, dy, imageWidth, imageHeight) {
  const { sin, cos } = sinCos(area.angle);
  const stepU = Math.round(cos * dx + sin * dy);
  const stepV = Math.round(cos * dy - sin * dx);
  let left = -area.width / 2;
  let right = area.width / 2;
  let top = -area.height / 2;
  let bottom = area.height / 2;
  if (handle.includes('w')) {
    left = Math.min(left + stepU, right - 1);
  }
  if (handle.includes('e')) {
    right = Math.max(right + stepU, left + 1);
  }
  if (handle.includes('n')) {
    top = Math.min(top + stepV, bottom - 1);
  }
  if (handle.includes('s')) {
    bottom = Math.max(bottom + stepV, top + 1);
  }
  const width = right - left;
  const height = bottom - top;
  const centre = fromLocal(area, (left + right) / 2, (top + bottom) / 2);
  return clampArea(
    {
      ...area,
      x: Math.round(centre.x - width / 2),
      y: Math.round(centre.y - height / 2),
      width,
      height,
    },
    imageWidth,
    imageHeight,
  );
}

/**
 * Where the rotate handle goes: `offset` image pixels outside the middle of
 * the box's top edge, or of its bottom edge when a handle `margin` pixels
 * round that spot would leave the image. Returns `{ x, y, side }`.
 */
export function rotateHandlePosition(area, offset, margin, imageWidth, imageHeight) {
  const reach = area.height / 2 + offset;
  const top = fromLocal(area, 0, -reach);
  const fits =
    top.x - margin >= 0 &&
    top.y - margin >= 0 &&
    top.x + margin <= imageWidth &&
    top.y + margin <= imageHeight;
  if (fits) {
    return { ...top, side: 'top' };
  }
  return { ...fromLocal(area, 0, reach), side: 'bottom' };
}

/**
 * The area turned to `degrees`, wrapped to whole degrees from -179 to 180. At
 * 0 the `angle` key is left out, so an upright area is the same object shape
 * as before rotation existed.
 */
export function withAngle(area, degrees) {
  const angle = wrapAngle(degrees);
  const rest = { ...area };
  delete rest.angle;
  return angle === 0 ? rest : { ...rest, angle };
}

/**
 * Whole degrees from -179 to 180. -180 and 180 are the same turn and are
 * given as 180; turning past 180 carries on from -179.
 */
export function wrapAngle(degrees) {
  const whole = Math.round(degrees);
  const wrapped = (((whole + 180) % 360) + 360) % 360 - 180;
  return wrapped === -180 ? 180 : wrapped + 0;
}

/**
 * Read the angle field's number. A value from -180 to 180 gives whole degrees,
 * with -180 given as 180; anything else, including an empty field (NaN), is
 * `{ ok: false }` and must not change the area.
 */
export function parseAngleInput(value) {
  if (!Number.isFinite(value) || value < -180 || value > 180) {
    return { ok: false };
  }
  return { ok: true, angle: wrapAngle(value) };
}

/**
 * The angle after dragging the rotate handle: the start angle turned by the
 * pointer's turn about the centre, in whole degrees. With `snap` (Shift) the
 * result is the nearest multiple of 15 degrees.
 */
export function angleFromDrag({ centre, start, current, startAngle, snap = false }) {
  if (current.x === centre.x && current.y === centre.y) {
    return wrapAngle(startAngle);
  }
  const bearing = (point) =>
    (Math.atan2(point.y - centre.y, point.x - centre.x) * 180) / Math.PI;
  const raw = startAngle + bearing(current) - bearing(start);
  return wrapAngle(snap ? Math.round(raw / 15) * 15 : raw);
}

/**
 * The turn for a key on a focused area box, in degrees, or `null`. `]` turns
 * clockwise and `[` anticlockwise by 1 degree, by 15 with Shift. Shift with
 * those keys types `}` and `{` on many layouts. Ctrl, Alt and Meta are left to
 * the browser and assistive technology.
 */
export function keyToRotation(key, modifiers) {
  const { shift = false, alt = false, ctrl = false, meta = false } = modifiers ?? {};
  if (alt || ctrl || meta) {
    return null;
  }
  const step = shift ? 15 : 1;
  if (key === ']' || key === '}') {
    return step;
  }
  if (key === '[' || key === '{') {
    return -step;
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
 * True while typing more, or nothing more, can make `value` a colour: an optional
 * leading `#` and at most six hex digits.
 */
export function canBecomeColour(value) {
  return /^#?[0-9a-f]{0,6}$/i.test(value.trim());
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

/** True when an area has a gradient in place of one text colour. */
export function hasTypedGradient(area) {
  return !hasTextColour(area) && Boolean(area?.gradient);
}

/** True for a colour from the image that the user has not typed or confirmed. */
export function isEstimate(area) {
  return area?.colourEstimated === true || area?.colourSuggested === true;
}

/** True when an area has what a check needs: a text colour or a gradient. */
export function canMeasure(area) {
  return hasTextColour(area) || hasTypedGradient(area);
}

/**
 * The analysis request entry for one area with a text colour or a gradient.
 *
 * The optional fields are sent only when set, so an upright area without
 * markers gives the same request JSON as before rotation existed. `angle`
 * (degrees clockwise about the box centre) is sent only when it is not 0.
 * A suggestion the user chose stays an estimate until they confirm it.
 * `suggested` is sent with it only for text with an outline, shadow or glow.
 */
export function requestArea(area) {
  return {
    x: area.x,
    y: area.y,
    width: area.width,
    height: area.height,
    ...(hasTypedGradient(area) ? { gradient: area.gradient } : { colour: area.colour }),
    ...(area.outlined ? { outlined: true } : {}),
    ...(isEstimate(area) ? { estimated: true } : {}),
    ...(area.outlined && area.colourSuggested ? { suggested: true } : {}),
    ...(typeof area.angle === 'number' && area.angle !== 0
      ? { angle: area.angle }
      : {}),
  };
}

/** The settings a result depends on, as named in the request. */
const RESULT_SETTINGS = [
  'threshold',
  'text_tolerance',
  'edge_radius',
  'max_failing_pct',
  'max_text_share',
];

/**
 * The ids of the areas whose result in the report is out of date: the area or
 * a setting has changed since. `checked` is the request the report answers, with
 * its area ids in `ids`, and `request` is what would be asked now. A setting that is
 * left out means the core's default, which `settings` (the report's) gives.
 */
export function outdatedAreas({ areas, request, ids, checked, settings }) {
  const setting = (from, key) => from[key] ?? settings?.[key];
  const sameSettings = RESULT_SETTINGS.every(
    (key) => setting(request, key) === setting(checked, key),
  );
  return areas
    .filter((area) => {
      const at = ids.indexOf(area.id);
      return (
        at >= 0 &&
        canMeasure(area) &&
        !(
          sameSettings &&
          JSON.stringify(requestArea(area)) === JSON.stringify(checked.areas[at])
        )
      );
    })
    .map((area) => area.id);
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

/** How far a channel can be off and still be the same colour, as in the core. */
const SAME_COLOUR = 12;

/** True when two `#rrggbb` colours are close enough to count as the same. */
export function sameColour(a, b) {
  return [1, 3, 5].every(
    (at) =>
      Math.abs(
        Number.parseInt(a.slice(at, at + 2), 16) - Number.parseInt(b.slice(at, at + 2), 16),
      ) <= SAME_COLOUR,
  );
}

/**
 * The colours to keep on an area after an estimate, for the page to offer.
 *
 * A Low estimate keeps all of its candidates. A High one keeps the best
 * candidate that is not the estimated colour itself: the finder's colour can
 * differ from every candidate, or be the second one.
 */
export function offeredColours(estimate) {
  const colours = (Array.isArray(estimate?.candidates) ? estimate.candidates : [])
    .map((candidate) => candidate?.colour)
    .filter((colour) => typeof colour === 'string' && colour !== '');
  if (estimate?.confidence === 'low') {
    return colours;
  }
  if (estimate?.confidence !== 'high' || typeof estimate.colour !== 'string') {
    return [];
  }
  return colours.filter((colour) => !sameColour(colour, estimate.colour)).slice(0, 1);
}

/**
 * The colour "Not right? Try #xxxxxx" offers, or null: the other candidate of a
 * High estimate, or that estimate once the other candidate was chosen.
 */
export function otherPossibility(area) {
  return hasTextColour(area) && isEstimate(area)
    ? (area.colourCandidates?.[0] ?? null)
    : null;
}

/** Return the next unused area id. */
export function nextAreaId(areas) {
  return areas.reduce((max, area) => Math.max(max, area.id), 0) + 1;
}

/** Human-readable name for an area at a zero-based index. */
export function areaName(index) {
  return `Area ${index + 1}`;
}