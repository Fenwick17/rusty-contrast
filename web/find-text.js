// Pure helpers for turning found text lines into areas. No DOM, so they run
// under `node --test` unchanged.

import { canMeasure, isTurned, turnedAreasOverlap } from './state.js';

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
