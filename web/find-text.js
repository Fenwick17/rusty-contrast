// Pure helpers for turning found text lines into areas. No DOM, so they run
// under `node --test` unchanged.

import {
  areaName,
  canMeasure,
  clampArea,
  isTurned,
  turnedAreasOverlap,
  turnedCorners,
} from './state.js';

/**
 * True when two areas share a pixel. Areas that only touch do not overlap.
 * When either is turned, the core's separating-axis rule decides.
 */
export function areasOverlap(a, b) {
  if (isTurned(a) || isTurned(b)) {
    return turnedAreasOverlap(a, b);
  }
  return (
    a.x < b.x + b.width &&
    b.x < a.x + a.width &&
    a.y < b.y + b.height &&
    b.y < a.y + a.height
  );
}

/**
 * The first area that `id` overlaps, as `[first, second]` page numbers with
 * the smaller first, or `null`. Only areas with a colour or a gradient count: the
 * others are not measured, so they cause no overlap error.
 */
export function overlapFor(areas, id) {
  const index = areas.findIndex((area) => area.id === id);
  if (index < 0 || !canMeasure(areas[index])) {
    return null;
  }
  const other = areas.findIndex(
    (area, at) => at !== index && canMeasure(area) && areasOverlap(area, areas[index]),
  );
  if (other < 0) {
    return null;
  }
  return [Math.min(index, other) + 1, Math.max(index, other) + 1];
}

/**
 * True while two areas, by id, still stop the check: both are on the page, both
 * are measured and they overlap.
 */
export function stillOverlap(areas, ids) {
  const [first, second] = ids.map((id) => areas.find((area) => area.id === id));
  return canMeasure(first) && canMeasure(second) && areasOverlap(first, second);
}

/** How far a turned corner may be past the edge and still count as on it. */
const ON_THE_EDGE = 1e-9;

/**
 * The area with a larger box, as `{ area }`, or why it cannot be, as
 * `{ refused }`. The box grows by a quarter of the letter height on each side,
 * the amount the advice on the page gives. The page does not know the letter
 * height, so the height of the box stands for it: the box is round one line. The
 * growth is rounded to whole pixels, at least one.
 *
 * An upright box stops at the edges of the image. A turned one grows in its own
 * frame, about the same centre, and must fit inside the image as a whole.
 */
export function largerArea(areas, id, imageWidth, imageHeight) {
  const index = areas.findIndex((area) => area.id === id);
  const area = areas[index];
  const refuse = (why) => ({ refused: `Can't make ${areaName(index)} larger${why}` });
  const by = Math.max(1, Math.round(area.height / 4));
  const left = area.x - by;
  const top = area.y - by;
  const right = area.x + area.width + by;
  const bottom = area.y + area.height + by;
  let larger = { ...area, x: left, y: top, width: right - left, height: bottom - top };
  if (isTurned(area)) {
    // The stored box must be inside the image too, or it would be moved there.
    const stored = clampArea(larger, imageWidth, imageHeight);
    const fits =
      ['x', 'y', 'width', 'height'].every((key) => stored[key] === larger[key]) &&
      turnedCorners(larger).every(
        ({ x, y }) =>
          Math.min(x, y, imageWidth - x, imageHeight - y) >= -ON_THE_EDGE,
      );
    if (!fits) {
      return refuse(': it would not fit inside the image.');
    }
  } else {
    const x = Math.max(0, left);
    const y = Math.max(0, top);
    larger = {
      ...area,
      x,
      y,
      width: Math.min(imageWidth, right) - x,
      height: Math.min(imageHeight, bottom) - y,
    };
    if (larger.width === area.width && larger.height === area.height) {
      return refuse(': it already fills the image.');
    }
  }
  const other = areas.findIndex((each, at) => at !== index && areasOverlap(each, larger));
  return other < 0
    ? { area: larger }
    : refuse(` without overlapping ${areaName(other)}.`);
}

/**
 * Split found lines into those to add and those to skip.
 *
 * The analysis rejects overlapping areas, so a line that overlaps an existing
 * area, or a line already kept, is skipped. Existing areas are never changed.
 */
export function splitFound(found, existing) {
  const add = [];
  const skipped = [];
  for (const line of found) {
    const taken = [...existing, ...add].some((area) => areasOverlap(area, line));
    (taken ? skipped : add).push(line);
  }
  return { add, skipped };
}

/** The results that need attention, the most urgent first. */
const ATTENTION_ORDER = ['fail', 'unconfirmed', 'unverified'];

/**
 * The place of the area that most needs attention: the first fail, then the
 * first that cannot be confirmed, then the first with no result, then the first.
 */
export function mostUrgent(statuses) {
  for (const status of ATTENTION_ORDER) {
    const index = statuses.indexOf(status);
    if (index >= 0) {
      return index;
    }
  }
  return 0;
}

/** The result of a search, in plain words. */
export function foundMessage({ estimated, unset, skipped }) {
  const total = estimated + unset + skipped;
  if (total === 0) {
    return (
      'No text found. That does not mean the image passes: add areas ' +
      'yourself where there is text.'
    );
  }
  const parts = [`Found ${total} line${total === 1 ? '' : 's'} of text.`];
  if (skipped === total) {
    parts.push(
      total === 1
        ? 'It overlaps an area you already have, so nothing was added.'
        : 'They all overlap areas you already have, so nothing was added.',
    );
    return parts.join(' ');
  }
  if (estimated > 0) {
    parts.push(
      `${estimated} ${estimated === 1 ? 'has' : 'have'} an estimated colour.`,
    );
  }
  if (unset > 0) {
    parts.push(`${unset} ${unset === 1 ? 'needs' : 'need'} a text colour.`);
  }
  if (skipped > 0) {
    parts.push(
      skipped === 1
        ? '1 was not added because it overlaps another area.'
        : `${skipped} were not added because they overlap other areas.`,
    );
  }
  return parts.join(' ');
}

/**
 * Where a new area goes. The first covers the image. Later ones take the first
 * free space, in smaller sizes if needed, because an overlap stops the check.
 */
export function freeRect(areas, imageWidth, imageHeight) {
  const whole = { x: 0, y: 0, width: imageWidth, height: imageHeight };
  if (areas.length === 0) {
    return whole;
  }
  for (const scale of [0.3, 0.2, 0.1, 0.05]) {
    const width = Math.max(1, Math.round(imageWidth * scale));
    const height = Math.max(1, Math.round((imageHeight * scale) / 2));
    const stepX = Math.max(1, Math.round(width / 2));
    const stepY = Math.max(1, Math.round(height / 2));
    for (let y = 0; y + height <= imageHeight; y += stepY) {
      for (let x = 0; x + width <= imageWidth; x += stepX) {
        const rect = { x, y, width, height };
        if (!areas.some((area) => areasOverlap(area, rect))) {
          return rect;
        }
      }
    }
  }
  return whole;
}
