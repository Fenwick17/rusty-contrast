import test from 'node:test';
import assert from 'node:assert/strict';

import {
  GRADIENT_COLOURS_NOTE,
  GRADIENT_DIRECTIONS,
  GRADIENT_HINT,
  applyGradient,
  canSwapGradient,
  editGradient,
  endLabel,
  gradientErrors,
  gradientPrompt,
  gradientSetWords,
  isGradientHalfTyped,
  leaveGradient,
  loadedGradient,
  movedWithGradient,
  openGradient,
  partOfGradientNote,
  swapGradient,
} from '../../gradient.js';
import { buildAreasFile, parseAreasFile } from '../../areas-file.js';
import { canMeasure, normaliseColour, requestArea } from '../../state.js';

const BOX = { id: 1, x: 1, y: 2, width: 30, height: 80 };
const UNSET = { ...BOX, colour: null };
const ESTIMATED = {
  ...BOX,
  colour: '#ff9000',
  colourEstimated: true,
  textColours: { from: '#ff3f2d', to: '#ffc701', change: 'left_to_right' },
};

/** An area with both colours typed, not used yet. */
function typed(area = UNSET, from = '#ffffff', to = '#ffcc00') {
  return editGradient(editGradient(openGradient(area), 'from', from), 'to', to);
}

test('the note under the direction asks for the colours in the image', () => {
  assert.equal(
    GRADIENT_COLOURS_NOTE,
    'Use the colours you can see at the edges of the letters in the image, not the colours from your design file.',
  );
});

test('the hint is the approved sentence', () => {
  assert.equal(
    GRADIENT_HINT,
    'Gradient colours can be checked only on large text: letters at least 64 px tall in the image.',
  );
});

test('the four directions have their names and place both colours', () => {
  assert.deepEqual(
    GRADIENT_DIRECTIONS.map(({ value, label }) => [
      value,
      label,
      endLabel('from', value),
      endLabel('to', value),
    ]),
    [
      ['top_to_bottom', 'Top to bottom', 'Start colour (top of the letters)', 'End colour (bottom of the letters)'],
      ['left_to_right', 'Left to right', 'Start colour (left of the letters)', 'End colour (right of the letters)'],
      ['bottom_to_top', 'Bottom to top', 'Start colour (bottom of the letters)', 'End colour (top of the letters)'],
      ['right_to_left', 'Right to left', 'Start colour (right of the letters)', 'End colour (left of the letters)'],
    ],
  );
});

test('the announcement places both colours', () => {
  const words = (direction) =>
    gradientSetWords({ from: '#ffffff', to: '#ffcc00', direction });
  assert.equal(
    words('top_to_bottom'),
    'gradient set: #ffffff at the top to #ffcc00 at the bottom.',
  );
  assert.equal(
    words('right_to_left'),
    'gradient set: #ffffff on the right to #ffcc00 on the left.',
  );
});

test('opening the fields changes nothing that is measured or saved', () => {
  const open = openGradient(ESTIMATED);
  assert.deepEqual(requestArea(open), requestArea(ESTIMATED));
  const file = (area) =>
    buildAreasFile({ imageName: 'a', imageWidth: 90, imageHeight: 90, areas: [area] });
  assert.deepEqual(file(typed(ESTIMATED)), file(ESTIMATED));
  assert.equal(canMeasure(openGradient(UNSET)), false);
  assert.equal(canMeasure(typed()), false);
});

test('the fields start with a found gradient, else two suggestions, else empty', () => {
  const start = (area, found) => {
    const { from, to, direction, fromImage } = openGradient(area, found).gradientForm;
    return [from, to, direction, fromImage];
  };
  assert.deepEqual(start(ESTIMATED, ESTIMATED.textColours), [
    '#ff3f2d',
    '#ffc701',
    'left_to_right',
    true,
  ]);
  const low = { ...UNSET, colourCandidates: ['#111111', '#222222'] };
  assert.deepEqual(start(low), ['#111111', '#222222', 'top_to_bottom', true]);
  // One suggestion does not say which end it is.
  for (const area of [UNSET, { ...UNSET, colourCandidates: ['#111111'] }, ESTIMATED]) {
    assert.deepEqual(start(area, null), ['', '', 'top_to_bottom', false]);
  }
});

test('using the colours replaces the one colour and is never an estimate', () => {
  const used = applyGradient(typed(ESTIMATED, 'FFF', '#fc0'));
  assert.deepEqual(requestArea({ ...used, outlined: true, angle: 5 }), {
    x: 1,
    y: 2,
    width: 30,
    height: 80,
    gradient: { from: '#ffffff', to: '#ffcc00', direction: 'top_to_bottom' },
    outlined: true,
    angle: 5,
  });
  assert.equal(used.colour, null);
  assert.equal(used.colourEstimated, false);
  assert.equal(canMeasure(used), true);
});

test('using a wrong or missing colour shows its error and changes nothing else', () => {
  const used = applyGradient(editGradient(openGradient(ESTIMATED), 'from', '#ff'));
  assert.deepEqual(gradientErrors(used), { from: true, to: true });
  assert.deepEqual(requestArea(used), requestArea(ESTIMATED));
  const one = applyGradient(typed(UNSET, '#ffffff', 'red'));
  assert.deepEqual(gradientErrors(one), { from: false, to: true });
});

test('once used, edits apply, and a wrong colour leaves nothing to measure', () => {
  const used = applyGradient(typed());
  assert.equal(editGradient(used, 'to', '#000').gradient.to, '#000000');
  assert.equal(
    editGradient(used, 'direction', 'left_to_right').gradient.direction,
    'left_to_right',
  );
  // Half typed: the last colours stand and no error flashes.
  const half = editGradient(used, 'to', '#ff');
  assert.deepEqual(half.gradient, used.gradient);
  assert.deepEqual(gradientErrors(half), { from: false, to: false });
  // Left like that, or emptied: not measured.
  const left = editGradient(half, 'to', '#ff', { commit: true });
  assert.equal(canMeasure(left), false);
  assert.deepEqual(gradientErrors(left), { from: false, to: true });
  assert.equal(canMeasure(editGradient(used, 'to', '')), false);
  // Put right.
  const right = editGradient(left, 'to', '#ffcc00');
  assert.deepEqual(gradientErrors(right), { from: false, to: false });
  assert.deepEqual(right.gradient, used.gradient);
});

test('colours read from the image are the user’s after an edit', () => {
  const read = openGradient(ESTIMATED, ESTIMATED.textColours);
  assert.equal(applyGradient(read).gradientForm.fromImage, true);
  assert.equal(editGradient(read, 'direction', 'right_to_left').gradientForm.fromImage, true);
  assert.equal(editGradient(read, 'to', '#ffc702').gradientForm.fromImage, false);
});

test('the prompt says what is missing, and nothing once there is a gradient', () => {
  assert.equal(gradientPrompt(UNSET, 2), null);
  assert.equal(
    gradientPrompt(openGradient(UNSET), 2),
    'Set both gradient colours for Area 2 to check it.',
  );
  assert.equal(
    gradientPrompt(typed(), 2),
    'Choose “Use these colours” to check Area 2.',
  );
  assert.equal(gradientPrompt(applyGradient(typed()), 2), null);
  assert.equal(
    gradientPrompt(editGradient(applyGradient(typed()), 'to', ''), 2),
    'Set both gradient colours for Area 2 to check it.',
  );
});

test('swapping keeps the direction', () => {
  assert.deepEqual(swapGradient(applyGradient(typed())).gradient, {
    from: '#ffcc00',
    to: '#ffffff',
    direction: 'top_to_bottom',
  });
});

test('swapping is offered only for a reversed result about these colours', () => {
  const used = applyGradient(typed());
  const result = { reason: 'gradient_reversed', gradient: { ...used.gradient } };
  assert.equal(canSwapGradient(used, result), true);
  assert.equal(canSwapGradient(swapGradient(used), result), false);
  assert.equal(canSwapGradient(used, { ...result, reason: 'gradient_not_matched' }), false);
  assert.equal(canSwapGradient(ESTIMATED, { reason: 'steep_gradient' }), false);
});

test('one colour comes back as it was, with its marker', () => {
  for (const area of [UNSET, ESTIMATED, { ...BOX, colour: '#123456' }]) {
    const back = leaveGradient(applyGradient(typed(area)));
    assert.deepEqual(requestArea(back), requestArea(area));
    assert.equal(back.gradientForm, null);
    assert.equal(back.oneColour, true);
  }
  // Before the colours are used, the area's own colour is still there.
  assert.deepEqual(requestArea(leaveGradient(typed(ESTIMATED))), requestArea(ESTIMATED));
  // The box stays where it was moved to.
  const moved = { ...applyGradient(typed({ ...ESTIMATED, thinText: true })), x: 9 };
  assert.equal(movedWithGradient(moved), true);
  assert.equal(movedWithGradient({ ...moved, x: 1 }), false);
  assert.equal(movedWithGradient(typed()), false);
  assert.equal(leaveGradient(moved).thinText, false);
  assert.equal(leaveGradient({ ...moved, x: 1 }).thinText, true);
  assert.equal(leaveGradient(moved).x, 9);
  assert.equal(leaveGradient(moved).colour, '#ff9000');
});

test('an old estimate to go back to does not outlive a move', () => {
  const chosen = {
    ...BOX,
    colour: '#282828',
    colourSuggested: true,
    colourCandidates: ['#fc0202'],
  };
  const used = applyGradient(typed(chosen));
  assert.deepEqual(leaveGradient(used).colourCandidates, ['#fc0202']);
  const moved = leaveGradient({ ...used, x: 9 });
  assert.deepEqual(moved.colourCandidates, []);
  assert.equal(moved.colour, '#282828');
  assert.equal(moved.colourSuggested, true);
});

test('a gradient is saved and loads with its fields filled in', () => {
  const used = applyGradient(typed());
  const text = JSON.stringify(
    buildAreasFile({ imageName: 'a', imageWidth: 90, imageHeight: 90, areas: [used] }),
  );
  const { areas } = parseAreasFile(text, {
    imageWidth: 90,
    imageHeight: 90,
    parseColour: normaliseColour,
  });
  const loaded = loadedGradient(areas[0]);
  assert.deepEqual(loaded.gradient, used.gradient);
  assert.equal(loaded.gradientForm.applied, true);
  assert.equal(loaded.gradientForm.from, '#ffffff');
  assert.equal(leaveGradient(loaded).colour, null);
  assert.equal(loadedGradient(ESTIMATED), ESTIMATED);
});

test('the note says which part the letters show when it is not all of it', () => {
  const note = (seen_from, seen_to) =>
    partOfGradientNote({
      gradient: { from: '#000000', to: '#c8c8c8', seen_from, seen_to },
    });
  assert.equal(
    note('#333333', '#969696'),
    'The letters show only part of this gradient, from #333333 to #969696. That part was measured.',
  );
  // 12 levels is the same colour; 13 in one channel is not.
  assert.equal(note('#0c0c0c', '#bcbcbc'), null);
  assert.match(note('#00000d', '#c8c8c8'), /from #00000d to #c8c8c8/);
  assert.match(note('#000000', '#c8bbc8'), /from #000000 to #c8bbc8/);
  assert.equal(note(undefined, undefined), null);
  assert.equal(partOfGradientNote({}), null);
  assert.equal(partOfGradientNote(undefined), null);
});

test('a colour in use is half typed until it is valid or left', () => {
  assert.equal(isGradientHalfTyped(UNSET), false);
  // Not in use yet, so the area's result is still for its one colour.
  assert.equal(isGradientHalfTyped(editGradient(openGradient(UNSET), 'from', '#12')), false);
  let area = openGradient(UNSET);
  area = applyGradient(editGradient(editGradient(area, 'from', '#000000'), 'to', '#646464'));
  assert.equal(isGradientHalfTyped(area), false);
  area = editGradient(area, 'to', '#64');
  assert.equal(isGradientHalfTyped(area), true);
  assert.equal(isGradientHalfTyped(editGradient(area, 'to', '#646464')), false);
});
