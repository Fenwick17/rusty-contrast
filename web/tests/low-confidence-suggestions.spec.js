import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';

import { useStubDetector } from './detector-stub.js';
import { THIN_LOW, setStubEstimate, useStubEstimate } from './estimate-stub.js';
import {
  addArea,
  areaItem,
  canvasBox,
  constrainStage,
  findStatus,
  findText,
  gradientLinesPath,
  loadImage,
  openArea,
  openMore,
  openMoreMenu,
  repoRoot,
  saveScreenshot,
  setAreaFields,
  textRowsFixturePath,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

const REAL_DIR = path.join(repoRoot, 'tests/corpus/real');
const MODEL_BOXES = JSON.parse(
  fs.readFileSync(
    path.join(
      repoRoot,
      'crates/contrasty-cli/tests/fixtures/colour-method-c-boxes.json',
    ),
    'utf8',
  ),
);
const COLOURS_TOML = fs.readFileSync(
  path.join(repoRoot, 'tests/corpus/colours.toml'),
  'utf8',
);

const STAGE_WIDTH = 400;

// The rank table in docs/DETECTOR-EVAL.md ("Low-confidence suggestions")
// lists #030305 as the top kept candidate for photo-contrast-small.jpg line 1,
// with the truth #fffdff at rank 2.
const TOP_KEPT_SMALL_LINE_ONE = '#030305';

function truthFor(file) {
  const escaped = file.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = COLOURS_TOML.match(
    new RegExp(`file = "${escaped}"\\s*\\nfill = "([0-9a-f]{6})"`),
  );
  if (!match) {
    throw new Error(`${file} has no fill colour in colours.toml`);
  }
  return `#${match[1]}`;
}

function modelBox(file, line) {
  const found = MODEL_BOXES.lines.find(
    (entry) => entry.image === file && entry.line === line,
  );
  if (!found) {
    throw new Error(`${file} line ${line} has no checked-in model box`);
  }
  return found;
}

function imageSize(file) {
  const areas = JSON.parse(
    fs.readFileSync(path.join(REAL_DIR, `${file}.areas.json`), 'utf8'),
  );
  return areas.image;
}

function channelDistance(a, b) {
  const parse = (hex) =>
    [1, 3, 5].map((start) => Number.parseInt(hex.slice(start, start + 2), 16));
  const [ar, ag, ab] = parse(a);
  const [br, bg, bb] = parse(b);
  return Math.max(Math.abs(ar - br), Math.abs(ag - bg), Math.abs(ab - bb));
}

async function loadPhoto(page, file, size) {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, path.join(REAL_DIR, file), size);
  await constrainStage(page, STAGE_WIDTH);
  await page.locator('#interactive').scrollIntoViewIfNeeded();
}

async function drawBox(page, from, to) {
  const box = await canvasBox(page);
  await page.mouse.move(box.x + from.x, box.y + from.y);
  await page.mouse.down();
  await page.mouse.move(box.x + to.x, box.y + to.y, { steps: 8 });
  await page.mouse.up();
}

/** Draw a hand-drawn box over a checked-in model box and set its geometry. */
async function drawModelLine(page, file, line) {
  const box = modelBox(file, line);
  const image = imageSize(file);
  const scale = STAGE_WIDTH / image.width;
  await drawBox(
    page,
    { x: box.x * scale, y: box.y * scale },
    { x: (box.x + box.width) * scale, y: (box.y + box.height) * scale },
  );
  const item = areaItem(page);
  await setAreaFields(item, {
    x: box.x,
    y: box.y,
    width: box.width,
    height: box.height,
  });
  return item;
}

async function tabUntil(page, selector, limit = 120) {
  for (let press = 0; press < limit; press += 1) {
    if (
      await page.evaluate(
        (target) => document.activeElement?.matches(target),
        selector,
      )
    ) {
      return;
    }
    await page.keyboard.press('Tab');
  }
  const active = await page.evaluate(() => {
    const element = document.activeElement;
    return element
      ? `${element.tagName.toLowerCase()} ${
          element.id || element.getAttribute('data-field') || ''
        }`.trim()
      : 'none';
  });
  throw new Error(`Tab order did not reach ${selector}; stopped on ${active}`);
}

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(
      results.violations,
      null,
      2,
    )}`,
  ).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('a hand-drawn area on photo-contrast-6 line 2 offers a suggestion near the truth', async ({
  page,
}) => {
  const file = 'photo-contrast-6.jpg';
  const truth = truthFor(file);
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 2);

  const buttons = item.locator('.colour-suggestion');
  await expect(buttons.first()).toBeVisible();
  await expect(item.locator('.colour-suggestions-heading')).toHaveText(
    'Possible text colours (low confidence)',
  );
  await expect(item.locator('.colour-suggestions .help')).toHaveText(
    'These are guesses. A guess can be the outline or the background instead of the text. Check each one against the image.',
  );

  const hex = await buttons.first().getAttribute('data-colour');
  expect(channelDistance(hex, truth)).toBeLessThanOrEqual(16);
  await expect(buttons.first()).toHaveAttribute(
    'aria-label',
    `Use ${hex} as the text colour for Area 1 (option 1 of 2)`,
  );
  await expect(buttons.first().locator('.colour-suggestion-use')).toHaveText(
    `Use ${hex}`,
  );
  await expect(buttons.first().locator('.colour-suggestion-label')).toHaveText(
    'Option 1',
  );
  await expect(buttons.first()).toContainText(`Use ${hex}`);
  await expect(buttons.first()).toContainText('Option 1');
  await expect(buttons.first().locator('.colour-suggestion-chip')).toHaveAttribute(
    'aria-hidden',
    'true',
  );

  await buttons.first().click();
  const colourInput = item.locator('[data-field="colour"]');
  await expect(colourInput).toHaveValue(hex);
  const marker = item.locator('[data-role="colour-estimated"]');
  await expect(marker).toBeVisible();
  await expect(marker).toHaveText(
    'Chosen from a low-confidence suggestion. Check it.',
  );
  await expect(colourInput).toBeFocused();
  await expect(page.locator('#area-announcements')).toHaveText(
    `Area 1 text colour set to ${hex} from a suggestion. Check it.`,
  );
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();
});

test('photo-contrast-small line 1 offers two suggestions, one near the truth', async ({
  page,
}) => {
  const file = 'photo-contrast-small.jpg';
  const truth = truthFor(file);
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 1);

  const buttons = item.locator('.colour-suggestion');
  await expect(buttons).toHaveCount(2);
  const hexes = await buttons.evaluateAll((nodes) =>
    nodes.map((node) => node.dataset.colour),
  );
  expect(hexes).toHaveLength(2);
  expect(hexes.filter((hex) => channelDistance(hex, truth) <= 16)).toHaveLength(
    1,
  );
  await expect(buttons.nth(0).locator('.colour-suggestion-label')).toHaveText(
    'Option 1',
  );
  await expect(buttons.nth(1).locator('.colour-suggestion-label')).toHaveText(
    'Option 2',
  );
});

test('the first suggestion is the higher-scoring candidate and is named option 1', async ({
  page,
}) => {
  const file = 'photo-contrast-small.jpg';
  const truth = truthFor(file);
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 1);

  const buttons = item.locator('.colour-suggestion');
  await expect(buttons).toHaveCount(2);
  const first = buttons.nth(0);
  const second = buttons.nth(1);
  const firstHex = await first.getAttribute('data-colour');
  const secondHex = await second.getAttribute('data-colour');

  // The first button is the top kept candidate from the rank table; the second
  // is the truth at rank 2. That is the score order the estimator returns.
  expect(channelDistance(firstHex, TOP_KEPT_SMALL_LINE_ONE)).toBeLessThanOrEqual(
    16,
  );
  expect(channelDistance(secondHex, truth)).toBeLessThanOrEqual(16);
  await expect(first).toHaveAttribute(
    'aria-label',
    `Use ${firstHex} as the text colour for Area 1 (option 1 of 2)`,
  );
  await expect(second).toHaveAttribute(
    'aria-label',
    `Use ${secondHex} as the text colour for Area 1 (option 2 of 2)`,
  );
  await expect(first.locator('.colour-suggestion-label')).toHaveText(
    'Option 1',
  );
  await expect(second.locator('.colour-suggestion-label')).toHaveText(
    'Option 2',
  );
});

test('a typed colour is never replaced and hides the suggestions', async ({
  page,
}) => {
  const file = 'photo-contrast-6.jpg';
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 2);
  await expect(item.locator('.colour-suggestion').first()).toBeVisible();

  const colourInput = item.locator('[data-field="colour"]');
  await colourInput.fill('#123456');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();

  // Move the box a little so another automatic estimate runs.
  const { x, y, width, height } = modelBox(file, 2);
  await setAreaFields(item, { x: x + 1, y: y + 1, width, height });
  await waitForChecks(page);
  await expect(colourInput).toHaveValue('#123456');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);

  // The explicit button also leaves a typed colour alone.
  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();
  await expect(colourInput).toHaveValue('#123456');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);

  // Clearing the colour lets the next estimate offer the suggestions again.
  await colourInput.fill('');
  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();
  await expect(item.locator('.colour-suggestion').first()).toBeVisible();
});

test('High and None estimates show no suggestions', async ({ page }) => {
  // High: photo-text-black line 2 sets the colour, so the group stays hidden.
  await loadPhoto(page, 'photo-text-black.jpg', '1280x720');
  let item = await drawModelLine(page, 'photo-text-black.jpg', 2);
  await expect(item.locator('[data-field="colour"]')).toHaveValue(
    /#[0-9a-f]{6}/,
  );
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();

  // None: there is nothing but background in this box.
  await loadImage(page, gradientLinesPath, '400x300');
  item = await addArea(page);
  await setAreaFields(item, { x: 290, y: 20, width: 90, height: 60 });
  await waitForChecks(page);
  await expect(item.locator('[data-field="colour"]')).toHaveValue('');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();
});

test('the suggestions work with the keyboard only', async ({ page }) => {
  const file = 'photo-contrast-6.jpg';
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 2);
  const buttons = item.locator('.colour-suggestion');
  await expect(buttons.first()).toBeVisible();
  const hex = await buttons.first().getAttribute('data-colour');

  await tabUntil(page, '.colour-suggestion');
  await page.keyboard.press('Enter');
  await expect(item.locator('[data-field="colour"]')).toHaveValue(hex);
  await expect(item.locator('[data-field="colour"]')).toBeFocused();
  await expect(page.locator('#area-announcements')).toHaveText(
    `Area 1 text colour set to ${hex} from a suggestion. Check it.`,
  );
});

test('the areas file round-trips colour_suggested', async ({
  page,
}, testInfo) => {
  const file = 'photo-contrast-6.jpg';
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 2);
  const buttons = item.locator('.colour-suggestion');
  await expect(buttons.first()).toBeVisible();
  const hex = await buttons.first().getAttribute('data-colour');
  await buttons.first().click();
  await expect(item.locator('[data-field="colour"]')).toHaveValue(hex);

  const downloadPromise = page.waitForEvent('download');
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Save areas' }).click();
  const download = await downloadPromise;
  const savedPath = testInfo.outputPath('suggested.areas.json');
  await download.saveAs(savedPath);
  const saved = JSON.parse(fs.readFileSync(savedPath, 'utf8'));
  expect(saved.schema_version).toBe(1);
  expect(saved.areas[0]).toMatchObject({
    colour: hex,
    colour_suggested: true,
  });
  expect(saved.areas[0]).not.toHaveProperty('colour_estimated');

  await page.reload();
  await loadImage(page, path.join(REAL_DIR, file), '1280x720');
  await page.setInputFiles('#load-areas', savedPath);
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await expect(page.locator('#area-list > li.area-item')).toHaveCount(1);

  const loaded = areaItem(page);
  await openArea(loaded);
  await expect(loaded.locator('[data-field="colour"]')).toHaveValue(hex);
  const marker = loaded.locator('[data-role="colour-estimated"]');
  await expect(marker).toBeVisible();
  await expect(marker).toHaveText(
    'Chosen from a low-confidence suggestion. Check it.',
  );
});

test('a found line with uncertain colours is added open, with its options', async ({
  page,
}) => {
  const file = 'photo-contrast-small.jpg';
  await useStubDetector(page, {
    status: 'ready',
    boxes: [modelBox(file, 1)],
  });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, path.join(REAL_DIR, file), '1280x720');
  await findText(page);
  await expect(findStatus(page)).toHaveText(
    'Found 1 line of text. 1 needs a text colour.',
  );
  await expect(areaItem(page).locator('.colour-suggestion')).toHaveCount(2);
});

test('the low-confidence suggestions have no accessibility violations', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await loadPhoto(page, 'photo-contrast-small.jpg', '1280x720');
  const item = await drawModelLine(page, 'photo-contrast-small.jpg', 1);
  await expect(item.locator('.colour-suggestion')).toHaveCount(2);
  await expectNoViolations(page, 'low-confidence suggestions');
});

// The note for very thin text. The estimate is a stub, so each state is exact.

const THIN_NOTE =
  'This text is very thin, so the detected colour may be off. Check it or type your own.';
const PLAIN_LOW = { ...THIN_LOW, reason: null };
const HIGH = {
  colour: '#000000',
  confidence: 'high',
  score: 0.5,
  runner_up: 0,
  candidates: [{ colour: '#000000', score: 0.5 }],
  reason: null,
};
const NONE = {
  colour: null,
  confidence: 'none',
  score: 0,
  runner_up: 0,
  candidates: [],
  reason: null,
};
const THIN_BOX = { x: 40, y: 30, width: 122, height: 24 };
const AREA_NOTE = '[data-role="thin-note"]';

/** One settled box on a page whose estimates are stubbed. */
async function thinArea(page, estimate = THIN_LOW) {
  await useStubEstimate(page, estimate);
  await loadImage(page, textRowsFixturePath, '400x200');
  const item = await addArea(page);
  await setAreaFields(item, THIN_BOX);
  await waitForChecks(page);
  return item;
}

/** The text of every element that describes `locator`. A missing id fails. */
async function descriptions(locator) {
  return locator.evaluate((element) => {
    const ids = (element.getAttribute('aria-describedby') ?? '')
      .split(' ')
      .filter(Boolean);
    return ids.map((id) => {
      const target = document.getElementById(id);
      if (!target) {
        throw new Error(`aria-describedby names a missing id: ${id}`);
      }
      return target.textContent;
    });
  });
}

/** Record what `#area-announcements` says from now on. */
async function recordAnnouncements(page) {
  await page.evaluate(() => {
    window.__said = [];
    const region = document.getElementById('area-announcements');
    new MutationObserver(() => window.__said.push(region.textContent)).observe(
      region,
      { childList: true, characterData: true, subtree: true },
    );
  });
}

const said = (page) =>
  page.evaluate(() => window.__said.filter((text) => text !== ''));

test('the thin note shows for a Low estimate with the reason', async ({
  page,
}) => {
  const item = await thinArea(page);
  const note = item.locator(AREA_NOTE);
  await expect(note).toBeVisible();
  await expect(note).toHaveText(THIN_NOTE);
  await expect(item.locator('.colour-suggestion')).toHaveCount(2);

  // It comes before the heading of the suggestions.
  expect(
    await note.evaluate((element) => {
      const heading = element
        .closest('li')
        .querySelector('.colour-suggestions-heading');
      return Boolean(
        element.compareDocumentPosition(heading) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      );
    }),
  ).toBe(true);

  // It is ordinary text, not a live region.
  expect(
    await note.evaluate(
      (element) => element.closest('[aria-live], [role="status"]') === null,
    ),
  ).toBe(true);

  // Nothing is chosen for the user.
  await expect(item.locator('[data-field="colour"]')).toHaveValue('');
  await expect(item.locator('[data-field="colour"]')).toHaveAttribute(
    'placeholder',
    'Not set',
  );
  await expect(item.locator('.badge')).toContainText('Unverified');
});

for (const [name, estimate] of [
  ['Low without the reason', PLAIN_LOW],
  ['High', HIGH],
  ['None', NONE],
]) {
  test(`the thin note does not show for ${name}`, async ({ page }) => {
    const item = await thinArea(page, estimate);
    await expect(item.locator(AREA_NOTE)).toBeHidden();
    for (const described of [
      item.locator('[data-field="colour"]'),
      item.locator('[data-role="colour-suggestion-buttons"]'),
    ]) {
      expect(await descriptions(described)).not.toContain(THIN_NOTE);
    }
  });
}

test('the thin note describes the colour field and the suggestions', async ({
  page,
}) => {
  const item = await thinArea(page);
  const field = item.locator('[data-field="colour"]');
  const group = item.locator('[data-role="colour-suggestion-buttons"]');
  expect(await descriptions(field)).toContain(THIN_NOTE);
  expect(await descriptions(group)).toEqual([THIN_NOTE]);

  await item.locator('.colour-suggestion').first().click();
  expect(await descriptions(field)).toEqual(
    expect.arrayContaining([
      THIN_NOTE,
      'Chosen from a low-confidence suggestion. Check it.',
    ]),
  );

  await field.fill('#123456');
  expect(await descriptions(field)).not.toContain(THIN_NOTE);
  expect(await descriptions(group)).toEqual([]);
});

test('the thin note stays after a suggestion and goes after typing', async ({
  page,
}) => {
  const item = await thinArea(page);
  await recordAnnouncements(page);
  await item.locator('.colour-suggestion').first().click();

  const note = item.locator(AREA_NOTE);
  await expect(note).toBeVisible();
  const field = item.locator('[data-field="colour"]');
  await expect(field).toHaveValue('#282828');
  await expect(field).toBeFocused();
  await expect(item.locator('[data-role="colour-estimated"]')).toHaveText(
    'Chosen from a low-confidence suggestion. Check it.',
  );
  await waitForChecks(page);
  expect((await said(page)).join(' ')).not.toContain(THIN_NOTE);

  await field.fill('#123456');
  await expect(note).toBeHidden();
});

test('the thin note goes when the colour is picked or cleared', async ({
  page,
}) => {
  const item = await thinArea(page);
  const note = item.locator(AREA_NOTE);
  await item.locator('[data-field="colour-picker"]').fill('#123456');
  await expect(note).toBeHidden();

  await item.locator('[data-field="colour"]').fill('');
  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();
  await expect(note).toBeVisible();
  await item.locator('.colour-suggestion').first().click();
  await item.locator('[data-field="colour"]').fill('');
  await expect(note).toBeHidden();
});

test('the thin note goes when a palette colour is used', async ({ page }) => {
  const item = await thinArea(page);
  await expect(item.locator(AREA_NOTE)).toBeVisible();
  await openMore(page, 'more-colours');
  await page.locator('#palette-swatches button').first().click();
  await expect(item.locator('[data-field="colour"]')).not.toHaveValue('');
  await expect(item.locator(AREA_NOTE)).toBeHidden();
});

test('the thin note goes when the box moves or turns', async ({ page }) => {
  const item = await thinArea(page);
  const note = item.locator(AREA_NOTE);
  await item.locator('.colour-suggestion').first().click();
  await expect(note).toBeVisible();

  // The chosen colour stays, so no new estimate brings the note back.
  await item.locator('[data-field="x"]').fill('41');
  await expect(note).toBeHidden();
  await waitForChecks(page);
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#282828');
  await expect(note).toBeHidden();

  await item.locator('[data-field="colour"]').fill('');
  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();
  await item.locator('.colour-suggestion').first().click();
  await expect(note).toBeVisible();
  await item.locator('[data-field="angle"]').fill('5');
  await expect(note).toBeHidden();
});

test('the thin note goes when the box is dragged', async ({ page }) => {
  const item = await thinArea(page);
  const note = item.locator(AREA_NOTE);
  await item.locator('.colour-suggestion').first().click();
  await expect(note).toBeVisible();

  await page.locator('#interactive').scrollIntoViewIfNeeded();
  const canvas = await canvasBox(page);
  const scale = canvas.width / 400;
  const middle = {
    x: canvas.x + (THIN_BOX.x + THIN_BOX.width / 2) * scale,
    y: canvas.y + (THIN_BOX.y + THIN_BOX.height / 2) * scale,
  };
  await page.mouse.move(middle.x, middle.y);
  await page.mouse.down();
  await page.mouse.move(middle.x + 30, middle.y + 10, { steps: 4 });
  await page.mouse.up();
  await expect(item.locator('[data-field="x"]')).not.toHaveValue(
    String(THIN_BOX.x),
  );
  await expect(note).toBeHidden();
});

test('the thin note goes after a new High estimate', async ({ page }) => {
  const item = await thinArea(page);
  await expect(item.locator(AREA_NOTE)).toBeVisible();
  await setStubEstimate(page, HIGH);
  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#000000');
  await expect(item.locator(AREA_NOTE)).toBeHidden();
});

test('a settled thin box is announced once and keeps focus', async ({
  page,
}) => {
  const item = await thinArea(page);
  const note = item.locator(AREA_NOTE);
  const box = page.locator('.area-box').first();
  await box.focus();
  await recordAnnouncements(page);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(note).toBeHidden();
  await expect(note).toBeVisible();
  // Shown, but not announced yet: the new position is being read out.
  expect((await said(page)).join(' ')).not.toContain(THIN_NOTE);
  await expect(box).toBeFocused();

  await expect(page.locator('#area-announcements')).toHaveText(
    `Area 1: ${THIN_NOTE}`,
  );
  await waitForChecks(page);
  const about = (await said(page)).filter((text) =>
    /very thin|could not estimate/.test(text),
  );
  expect(about).toEqual([`Area 1: ${THIN_NOTE}`]);
  await expect(box).toBeFocused();
});

test('the Estimate button announces the thin note at once', async ({
  page,
}) => {
  const item = await thinArea(page);
  await item.locator('[data-field="colour"]').fill('');
  await recordAnnouncements(page);
  const button = item.getByRole('button', {
    name: 'Estimate colour again for Area 1',
  });
  await button.click();
  await expect(page.locator('#area-announcements')).toHaveText(
    `Area 1: ${THIN_NOTE}`,
    { timeout: 800 },
  );
  await expect(item.locator(AREA_NOTE)).toBeVisible();
  await expect(button).toBeFocused();
});

test('the Estimate button keeps a typed colour and shows no thin note', async ({
  page,
}) => {
  const item = await thinArea(page);
  await item.locator('[data-field="colour"]').fill('#123456');
  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1: could not estimate the text colour. Set it yourself.',
  );
  await expect(item.locator('[data-field="colour"]')).toHaveValue('#123456');
  await expect(item.locator(AREA_NOTE)).toBeHidden();
});

test('the thin note is not in the areas file', async ({ page }, testInfo) => {
  const item = await thinArea(page);
  await item.locator('.colour-suggestion').first().click();
  await expect(item.locator(AREA_NOTE)).toBeVisible();
  const downloadPromise = page.waitForEvent('download');
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Save areas' }).click();
  const savedPath = testInfo.outputPath('thin.areas.json');
  await (await downloadPromise).saveAs(savedPath);
  expect(JSON.parse(fs.readFileSync(savedPath, 'utf8')).areas).toEqual([
    { ...THIN_BOX, colour: '#282828', colour_suggested: true },
  ]);
});

test('the thin note has no accessibility violations and fits 320 px', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await thinArea(page);
  await expect(item.locator(AREA_NOTE)).toBeVisible();
  await expectNoViolations(page, 'thin note');
  // The fonts on GitHub are wider than here.
  await page.addStyleTag({
    content: '* { font-family: "DejaVu Sans", sans-serif !important; }',
  });
  const overflow = await page.evaluate(() => {
    const root = document.documentElement;
    return root.scrollWidth - root.clientWidth;
  });
  expect(overflow).toBeLessThanOrEqual(0);

  await item.locator('.colour-suggestion').first().click();
  await expect(item.locator(AREA_NOTE)).toBeVisible();
  await expectNoViolations(page, 'thin note after a suggestion');
});
