import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';

import { useStubDetector } from './detector-stub.js';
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
  repoRoot,
  saveScreenshot,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

const REAL_DIR = path.join(repoRoot, 'tests/corpus/real');
const MODEL_BOXES = JSON.parse(
  fs.readFileSync(
    path.join(
      repoRoot,
      'crates/framecheck-cli/tests/fixtures/colour-method-c-boxes.json',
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
  await expect(buttons.first()).toBeVisible({ timeout: 5000 });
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
  await expect(buttons).toHaveCount(2, { timeout: 5000 });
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
  await expect(buttons).toHaveCount(2, { timeout: 5000 });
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
  await expect(item.locator('.colour-suggestion').first()).toBeVisible({
    timeout: 5000,
  });

  const colourInput = item.locator('[data-field="colour"]');
  await colourInput.fill('#123456');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();

  // Move the box a little so another automatic estimate runs.
  const { x, y, width, height } = modelBox(file, 2);
  await setAreaFields(item, { x: x + 1, y: y + 1, width, height });
  await page.waitForTimeout(900);
  await expect(colourInput).toHaveValue('#123456');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);

  // The explicit button also leaves a typed colour alone.
  await item
    .getByRole('button', { name: 'Estimate text colour for Area 1' })
    .click();
  await expect(colourInput).toHaveValue('#123456');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);

  // Clearing the colour lets the next estimate offer the suggestions again.
  await colourInput.fill('');
  await item
    .getByRole('button', { name: 'Estimate text colour for Area 1' })
    .click();
  await expect(item.locator('.colour-suggestion').first()).toBeVisible({
    timeout: 5000,
  });
});

test('High and None estimates show no suggestions', async ({ page }) => {
  // High: photo-text-black line 2 sets the colour, so the group stays hidden.
  await loadPhoto(page, 'photo-text-black.jpg', '1280x720');
  let item = await drawModelLine(page, 'photo-text-black.jpg', 2);
  await expect(item.locator('[data-field="colour"]')).toHaveValue(
    /#[0-9a-f]{6}/,
    { timeout: 5000 },
  );
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();

  // None: there is nothing but background in this box.
  await loadImage(page, gradientLinesPath, '400x300');
  item = await addArea(page);
  await setAreaFields(item, { x: 290, y: 20, width: 90, height: 60 });
  await page.waitForTimeout(900);
  await expect(item.locator('[data-field="colour"]')).toHaveValue('');
  await expect(item.locator('.colour-suggestion')).toHaveCount(0);
  await expect(item.locator('[data-role="colour-suggestions"]')).toBeHidden();
});

test('the suggestions work with the keyboard only', async ({ page }) => {
  const file = 'photo-contrast-6.jpg';
  await loadPhoto(page, file, '1280x720');
  const item = await drawModelLine(page, file, 2);
  const buttons = item.locator('.colour-suggestion');
  await expect(buttons.first()).toBeVisible({ timeout: 5000 });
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
  await expect(buttons.first()).toBeVisible({ timeout: 5000 });
  const hex = await buttons.first().getAttribute('data-colour');
  await buttons.first().click();
  await expect(item.locator('[data-field="colour"]')).toHaveValue(hex);

  const downloadPromise = page.waitForEvent('download');
  await openMore(page, 'more-files');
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
  await expect(item.locator('.colour-suggestion')).toHaveCount(2, {
    timeout: 5000,
  });
  await expectNoViolations(page, 'low-confidence suggestions');
});
