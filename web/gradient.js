// The gradient a person types for the text of an area: its wording and what each
// step changes (docs/GRADIENT-TYPED-LARGE-DESIGN.md, section 3). No DOM, so it
// is unit tested.
//
// An area in use has `gradient: { from, to, direction }` and `colour: null`; the
// analysis and the areas file read only those. `gradientForm` is what the fields
// hold and is only for the page:
//   from, to    the text of the two hex fields, as typed
//   direction   one of GRADIENT_DIRECTIONS
//   applied     true once "Use these colours" was pressed
//   fromImage   true while both colours are as read from the image
//   errors      which colours show an error
//   last        the colour used last, which a palette swatch fills
//   before      the one colour the area had, to go back to
//   box         where the area was when it had that colour

import { hasTypedGradient, normaliseColour } from './state.js';

/** The directions, as the core names them, with where the two colours are. */
export const GRADIENT_DIRECTIONS = Object.freeze([
  { value: 'top_to_bottom', label: 'Top to bottom', places: ['top', 'bottom'] },
  { value: 'left_to_right', label: 'Left to right', places: ['left', 'right'] },
  { value: 'bottom_to_top', label: 'Bottom to top', places: ['bottom', 'top'] },
  { value: 'right_to_left', label: 'Right to left', places: ['right', 'left'] },
]);

export const GRADIENT_HINT =
  'Gradient colours can be checked only on large text: letters at least 64 px tall in the image.';

export const GRADIENT_COLOURS_NOTE =
  'Use the colours you can see at the edges of the letters in the image, not the colours from your design file.';

export const GRADIENT_COLOUR_ERROR = 'Enter a hex colour, such as #ffcc00.';

/** How far a channel can be off and still be the same colour, as in the core. */
const SAME_COLOUR = 12;

const ENDS = ['from', 'to'];

const PLACE_WORDS = {
  top: 'at the top',
  bottom: 'at the bottom',
  left: 'on the left',
  right: 'on the right',
};

/** Where the start and the end colour are for a direction. */
function placesOf(direction) {
  return GRADIENT_DIRECTIONS.find(({ value }) => value === direction).places;
}

/** "Start colour (top of the letters)" or "End colour (bottom of the letters)". */
export function endLabel(end, direction) {
  const [start, finish] = placesOf(direction);
  return end === 'from'
    ? `Start colour (${start} of the letters)`
    : `End colour (${finish} of the letters)`;
}

/** "gradient set: #ffffff at the top to #ffcc00 at the bottom." */
export function gradientSetWords({ from, to, direction }) {
  const [start, finish] = placesOf(direction).map((place) => PLACE_WORDS[place]);
  return `gradient set: ${from} ${start} to ${to} ${finish}.`;
}

/** The gradient the fields describe, or null while a colour is not valid. */
function gradientOf({ from, to, direction }) {
  const colours = [from, to].map(normaliseColour);
  return colours.includes(null)
    ? null
    : { from: colours[0], to: colours[1], direction };
}

/** True once the area is checked against its gradient fields. */
export function usesGradient(area) {
  return area?.gradientForm?.applied === true;
}

/**
 * True while a colour in use is only half typed. The area keeps its last valid
 * gradient until the field is left, but the result is not for what it shows.
 */
export function isGradientHalfTyped(area) {
  return usesGradient(area) && hasTypedGradient(area) && !gradientOf(area.gradientForm);
}

/** Which of the two colours show an error. */
export function gradientErrors(area) {
  return area.gradientForm.errors;
}

/**
 * Show the gradient fields. They start with the gradient `found` in the image,
 * or the two low-confidence suggestions, or empty. Nothing that is measured or
 * saved changes until `applyGradient`.
 */
export function openGradient(area, found = null) {
  const suggested = area.colourCandidates ?? [];
  const [from, to] = found
    ? [found.from, found.to]
    : area.colour === null && suggested.length === 2
      ? suggested
      : ['', ''];
  return {
    ...area,
    gradientForm: {
      from,
      to,
      direction: found?.change ?? 'top_to_bottom',
      applied: false,
      fromImage: from !== '',
      errors: { from: false, to: false },
      last: 'from',
      before: null,
    },
  };
}

/** A loaded area, with its gradient in the fields when it has one. */
export function loadedGradient(area) {
  if (!hasTypedGradient(area)) {
    return area;
  }
  const open = openGradient(area);
  return {
    ...open,
    gradientForm: { ...open.gradientForm, ...area.gradient, applied: true },
  };
}

/**
 * Change one field: `from`, `to` or `direction`.
 *
 * Until the colours are in use only the field changes. After that an edit
 * applies as it is typed. A half-typed colour is left alone until `commit`; then
 * it shows an error, and the area has nothing to measure until it is put right.
 */
export function editGradient(area, field, value, { commit = false } = {}) {
  const form = { ...area.gradientForm, [field]: value };
  let halfTyped = false;
  if (ENDS.includes(field)) {
    const colour = normaliseColour(value);
    form.last = field;
    if (value !== area.gradientForm[field]) {
      form.fromImage = false;
    }
    if (colour) {
      form.errors = { ...form.errors, [field]: false };
      if (commit) {
        form[field] = colour;
      }
    } else if (commit) {
      form.errors = { ...form.errors, [field]: true };
    } else {
      halfTyped = value.trim() !== '';
    }
  }
  return {
    ...area,
    gradientForm: form,
    gradient: form.applied && !halfTyped ? gradientOf(form) : area.gradient,
  };
}

/**
 * Use the two colours in place of the one colour. When one is not valid it shows
 * its error and nothing else changes.
 */
export function applyGradient(area) {
  const form = area.gradientForm;
  const gradient = gradientOf(form);
  if (!gradient) {
    const errors = {
      from: normaliseColour(form.from) === null,
      to: normaliseColour(form.to) === null,
    };
    return { ...area, gradientForm: { ...form, errors } };
  }
  return {
    ...area,
    colour: null,
    colourEstimated: false,
    colourSuggested: false,
    colourCandidates: [],
    thinText: false,
    textColours: null,
    gradient,
    gradientForm: {
      ...form,
      ...gradient,
      applied: true,
      box: boxOf(area),
      before: {
        colour: area.colour,
        colourEstimated: area.colourEstimated,
        colourSuggested: area.colourSuggested,
        colourCandidates: area.colourCandidates,
        thinText: area.thinText,
        textColours: area.textColours,
      },
    },
  };
}

/** Swap the two colours and keep the direction. */
export function swapGradient(area) {
  const form = { ...area.gradientForm };
  [form.from, form.to] = [form.to, form.from];
  form.errors = { from: form.errors.to, to: form.errors.from };
  return { ...area, gradientForm: form, gradient: gradientOf(form) };
}

const boxOf = ({ x, y, width, height, angle = 0 }) => [x, y, width, height, angle].join();

/** True when the area has moved since its gradient replaced its one colour. */
export function movedWithGradient(area) {
  const box = area.gradientForm?.box;
  return box !== undefined && box !== boxOf(area);
}

/** Go back to one colour: the one the area had before, or none. */
export function leaveGradient(area) {
  const before = area.gradientForm.before;
  return {
    ...area,
    ...before,
    // The note for thin text is about one box.
    thinText: (before ?? area).thinText === true && !movedWithGradient(area),
    gradient: null,
    gradientForm: null,
    oneColour: true,
  };
}

/** What to do before the area can be checked, or null when nothing is missing. */
export function gradientPrompt(area, number) {
  const form = area?.gradientForm;
  if (!form || hasTypedGradient(area)) {
    return null;
  }
  return form.applied || !gradientOf(form)
    ? `Set both gradient colours for Area ${number} to check it.`
    : `Choose “Use these colours” to check Area ${number}.`;
}

/** True when the result says these colours run the other way. */
export function canSwapGradient(area, areaResult) {
  return (
    hasTypedGradient(area) &&
    areaResult?.reason === 'gradient_reversed' &&
    ['from', 'to', 'direction'].every(
      (key) => areaResult.gradient?.[key] === area.gradient[key],
    )
  );
}

function sameColour(a, b) {
  return [1, 3, 5].every(
    (at) =>
      Math.abs(
        Number.parseInt(a.slice(at, at + 2), 16) - Number.parseInt(b.slice(at, at + 2), 16),
      ) <= SAME_COLOUR,
  );
}

/** Which part was measured when the letters do not show the whole gradient. */
export function partOfGradientNote(areaResult) {
  const { from, to, seen_from: seenFrom, seen_to: seenTo } = areaResult?.gradient ?? {};
  if (!seenFrom || !seenTo || (sameColour(from, seenFrom) && sameColour(to, seenTo))) {
    return null;
  }
  return `The letters show only part of this gradient, from ${seenFrom} to ${seenTo}. That part was measured.`;
}
