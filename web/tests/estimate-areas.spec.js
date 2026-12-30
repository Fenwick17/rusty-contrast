import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import fs from 'node:fs';
import path from 'node:path';

import {
  addArea,
  areaItem,
  canvasBox,
  constrainStage,
  loadImage,
  openArea,
  openAreaSection,
  readReport,
  repoRoot,
  saveScreenshot,
  setAreaFields,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

const photoContrast4 = path.join(
  repoRoot,
  'tests/corpus/real/photo-contrast-4.jpg',
);
const areasFile = JSON.parse(
  fs.readFileSync(
    path.join(repoRoot, 'tests/corpus/real/photo-contrast-4.jpg.areas.json'),
    'utf8',
  ),
);
const coloursToml = fs.readFileSync(
  path.join(repoRoot, 'tests/corpus/colours.toml'),
  'utf8',
);
const truthMatch = coloursToml.match(
  /file = "photo-contrast-4\.jpg"\s*\nfill = "([0-9a-f]{6})"/,
);
if (!truthMatch) {
  throw new Error('photo-contrast-4.jpg has no fill colour in colours.toml');
}
const TRUTH = `#${truthMatch[1]}`;

// The labelled lines come from the areas file. Lines 1 ("Colour"), 2
// ("Contrast") and 3 ("Test") are High and within 16 per channel of the truth
// under Method C. The main tests use line 2; the Estimate button test uses
// line 3. Line 1 was Low and wrong under Method A, so it has its own test.
const LINE_ONE = areasFile.areas[0];
const HIGH_LINE = areasFile.areas[1];
const TEST_LINE = areasFile.areas[2];

// A box over empty sky. The estimator does not return High here, so the area
// stays not set. (A box at the very top-left returns a false High, so it is not
// used.)
const EMPTY_SKY = { x: 100, y: 20, width: 200, height: 80 };

const STAGE_WIDTH = 400;
const SCALE = STAGE_WIDTH / areasFile.image.width;

function channelDistance(a, b) {
  const parse = (hex) =>
    [1, 3, 5].map((start) => Number.parseInt(hex.slice(start, start + 2), 16));
  const [ar, ag, ab] = parse(a);
  const [br, bg, bb] = parse(b);
  return Math.max(Math.abs(ar - br), Math.abs(ag - bg), Math.abs(ab - bb));
}

/** Wait until the colour input holds a value within `tolerance` of `truth`. */
async function expectColourNear(locator, truth, tolerance = 16) {
  await expect
    .poll(async () => {
      const value = await locator.inputValue();
      return value !== '' && channelDistance(value, truth) <= tolerance;
    })
    .toBe(true);
}

async function waitForReportAreas(page, count) {
  await expect
    .poll(async () => {
      const text = await page.locator('#report-json').textContent();
      if (!text) {
        return -1;
      }
      return JSON.parse(text).areas.length;
    })
    .toBe(count);
}

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

async function drawBox(page, from, to) {
  const box = await canvasBox(page);
  await page.mouse.move(box.x + from.x, box.y + from.y);
  await page.mouse.down();
  await page.mouse.move(box.x + to.x, box.y + to.y, { steps: 8 });
  await page.mouse.up();
}

/** Draw a box around a labelled line and set its exact image-pixel geometry. */
async function drawLabelledLine(page, line) {
  await drawBox(
    page,
    { x: line.x * SCALE, y: line.y * SCALE },
    { x: (line.x + line.width) * SCALE, y: (line.y + line.height) * SCALE },
  );
  const item = areaItem(page);
  await setAreaFields(item, {
    x: line.x,
    y: line.y,
    width: line.width,
    height: line.height,
  });
  return item;
}

/**
 * Set an area's geometry without focusing one of its inputs.
 *
 * The focus tests need the estimate to be pending while focus is somewhere
 * else. Filling an input would leave focus in the area list and blurring it
 * would commit a change, so the input event is dispatched directly instead.
 */
async function setAreaFieldsQuietly(item, area) {
  for (const [field, value] of [
    ['width', area.width],
    ['height', area.height],
    ['x', area.x],
    ['y', area.y],
  ]) {
    if (value === undefined) {
      continue;
    }
    await item.locator(`[data-field="${field}"]`).evaluate((input, next) => {
      input.value = String(next);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }, value);
  }
}

/** Add an area and set its geometry without leaving focus in an input. */
async function addQuietLine(page, line) {
  const item = await addArea(page);
  await setAreaFieldsQuietly(item, line);
  return item;
}

/**
 * Prepare two areas: a failing Area 1 and an uncoloured Area 2 over a High line
 * whose estimate is pending. Area 1 fails all round its text, which reads as a
 * sentence. With `table` it is wider, so that one region covers under 80% of it
 * and it has a regions table.
 */
async function prepareFocusScenario(page, { table = false } = {}) {
  await loadPhoto(page);
  const areaA = await drawLabelledLine(
    page,
    table ? { ...HIGH_LINE, x: 0, width: HIGH_LINE.x + HIGH_LINE.width } : HIGH_LINE,
  );
  if (table) {
    await page.locator('#large-text').check();
    await setAreaFields(areaA, { colour: TRUTH });
  }
  await expectColourNear(areaA.locator('[data-field="colour"]'), TRUTH);
  await expect(areaA.locator('.badge')).toContainText('Fail');
  const areaB = await addQuietLine(page, TEST_LINE);
  // Adding Area 2 closed Area 1. Open it again so its controls can take focus.
  await openArea(areaA);
  await openAreaSection(areaA, 'measurements');
  await expect(
    areaA.locator(table ? '.regions-scroll' : '.regions-everywhere'),
  ).toBeVisible();
  return { areaA, areaB };
}

/**
 * Focus `target`, let Area 2's estimate finish and re-render the panel, then
 * require the very same element to still be `document.activeElement`.
 */
async function expectFocusSurvivesEstimate(page, target, areaB) {
  await target.focus();
  await expect(target).toBeFocused();
  await target.evaluate((element) => {
    window.__focusBeforeEstimate = element;
  });
  await expect(areaB.locator('[data-field="colour"]')).toHaveValue(
    /#[0-9a-f]{6}/,
  );
  await waitForReportAreas(page, 2);
  expect(
    await page.evaluate(
      () => document.activeElement === window.__focusBeforeEstimate,
    ),
  ).toBe(true);
}

async function loadPhoto(page) {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, photoContrast4, '1280x720');
  await constrainStage(page, STAGE_WIDTH);
  await page.locator('#interactive').scrollIntoViewIfNeeded();
}

async function tabUntil(page, selector, limit = 80, key = 'Tab') {
  for (let press = 0; press < limit; press += 1) {
    if (
      await page.evaluate(
        (target) => document.activeElement?.matches(target),
        selector,
      )
    ) {
      return;
    }
    await page.keyboard.press(key);
  }
  const active = await page.evaluate(() => {
    const element = document.activeElement;
    return element
      ? `${element.tagName.toLowerCase()} ${element.id || element.getAttribute('data-field') || ''}`.trim()
      : 'none';
  });
  throw new Error(`Tab order did not reach ${selector}; stopped on ${active}`);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('a hand-drawn area estimates the text colour and shows the marker', async ({
  page,
}) => {
  await loadPhoto(page);
  const item = await drawLabelledLine(page, HIGH_LINE);

  const colourInput = item.locator('[data-field="colour"]');
  await expectColourNear(colourInput, TRUTH);
  const marker = item.locator('[data-role="colour-estimated"]');
  await expect(marker).toBeVisible();
  await expect(marker).toHaveText('Estimated from the image. Check it.');
  await expect(item.locator('[data-role="figures"]')).toContainText(
    'Colour estimated from the image.',
  );
  await expect(page.locator('#area-announcements')).toHaveText(
    /Area 1: text colour estimated #[0-9a-f]{6}\./,
  );

  await waitForReportAreas(page, 1);
  const report = await readReport(page);
  expect(report.areas).toHaveLength(1);
  expect(channelDistance(report.areas[0].colour, TRUTH)).toBeLessThanOrEqual(16);
  expect(report.areas[0].status).toBe('fail');

  await expectNoViolations(page, 'estimated hand-drawn area');
});

test('a hand-drawn area on line 1 ends with a High estimate near the truth', async ({
  page,
}) => {
  await loadPhoto(page);
  const item = await drawLabelledLine(page, LINE_ONE);

  const colourInput = item.locator('[data-field="colour"]');
  await expectColourNear(colourInput, TRUTH);
  // The page sets the colour only for a High estimate, so the visible marker
  // is the observable High signal. Under Method A this line was Low and wrong.
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();

  await waitForReportAreas(page, 1);
  const report = await readReport(page);
  expect(report.areas).toHaveLength(1);
  expect(channelDistance(report.areas[0].colour, TRUTH)).toBeLessThanOrEqual(16);
});

test('a box over empty sky stays not set with the message', async ({ page }) => {
  await loadPhoto(page);
  await drawBox(
    page,
    { x: EMPTY_SKY.x * SCALE, y: EMPTY_SKY.y * SCALE },
    {
      x: (EMPTY_SKY.x + EMPTY_SKY.width) * SCALE,
      y: (EMPTY_SKY.y + EMPTY_SKY.height) * SCALE,
    },
  );
  const item = areaItem(page);
  await setAreaFields(item, EMPTY_SKY);

  // The estimate runs after the box settles and does not return High, so the
  // colour stays not set. The low-confidence candidates are offered instead.
  await waitForChecks(page);
  await expect(item.locator('[data-field="colour"]')).toHaveValue('');
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
  await expect(item.locator('[data-role="result"]')).toContainText(
    'Choose a possible text colour or set the text colour for Area 1 to check it.',
  );
  await expect(item.locator('.colour-suggestion').first()).toBeVisible();
  // The per-area result carries the message; the page-level alert stays empty.
  await expect(page.locator('#error')).toBeEmpty();

  await expectNoViolations(page, 'not-set hand-drawn area');
});

test('typing a colour then moving the box does not change the typed colour', async ({
  page,
}) => {
  await loadPhoto(page);
  const item = await drawLabelledLine(page, HIGH_LINE);
  const colourInput = item.locator('[data-field="colour"]');
  await colourInput.fill('#123456');

  // Move the box to empty sky. The automatic estimate must not overwrite the
  // colour the user typed.
  await setAreaFields(item, EMPTY_SKY);
  await waitForChecks(page);

  await expect(colourInput).toHaveValue('#123456');
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();

  await waitForReportAreas(page, 1);
  const report = await readReport(page);
  expect(report.areas).toHaveLength(1);
  expect(report.areas[0].colour).toBe('#123456');

  await expectNoViolations(page, 'user colour after a move');
});

test('the Estimate button replaces a typed colour', async ({ page }) => {
  await loadPhoto(page);
  const item = await drawLabelledLine(page, TEST_LINE);
  const colourInput = item.locator('[data-field="colour"]');
  await colourInput.fill('#123456');

  await item
    .getByRole('button', { name: 'Estimate colour again for Area 1' })
    .click();

  await expectColourNear(colourInput, TRUTH);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expect(page.locator('#area-announcements')).toHaveText(
    /Area 1: replaced #123456 with estimated #[0-9a-f]{6}\./,
  );

  // A report for the typed colour can still arrive before the new one.
  await expect(page.locator('#report-json')).toContainText(
    await colourInput.inputValue(),
  );
  await waitForReportAreas(page, 1);
  const report = await readReport(page);
  expect(channelDistance(report.areas[0].colour, TRUTH)).toBeLessThanOrEqual(16);

  await expectNoViolations(page, 'replaced user colour');
});

test('a box moved from a High line to empty sky clears the old estimate', async ({
  page,
}) => {
  await loadPhoto(page);
  const item = await drawLabelledLine(page, HIGH_LINE);
  const colourInput = item.locator('[data-field="colour"]');
  await expectColourNear(colourInput, TRUTH);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();

  await setAreaFields(item, EMPTY_SKY);
  await expect(colourInput).toHaveValue('');
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
  await expect(item.locator('[data-role="result"]')).toContainText(
    'Choose a possible text colour or set the text colour for Area 1 to check it.',
  );
  await expect(item.locator('.colour-suggestion').first()).toBeVisible();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1: could not estimate the text colour. Set it yourself.',
  );

  await expectNoViolations(page, 'cleared estimate');
});

test('the estimate is announced once per settled change, not per drag step', async ({
  page,
}) => {
  await loadPhoto(page);
  const item = await drawLabelledLine(page, HIGH_LINE);
  await expectColourNear(item.locator('[data-field="colour"]'), TRUTH);

  await page.evaluate(() => {
    window.__estimateAnnouncements = [];
    const region = document.getElementById('area-announcements');
    const observer = new MutationObserver(() => {
      window.__estimateAnnouncements.push(region.textContent);
    });
    observer.observe(region, {
      childList: true,
      characterData: true,
      subtree: true,
    });
  });

  // Drag the box from the High line to a dark part of the photo where the
  // estimator does not return High. The estimate timer resets on every pointer
  // move, so only the settled box is estimated.
  const box = await canvasBox(page);
  const start = {
    x: box.x + (HIGH_LINE.x + HIGH_LINE.width / 2) * SCALE,
    y: box.y + (HIGH_LINE.y + HIGH_LINE.height / 2) * SCALE,
  };
  const end = { x: start.x - 209, y: start.y + 64 };
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(end.x, end.y, { steps: 12 });
  await page.mouse.up();

  await expect(item.locator('[data-field="colour"]')).toHaveValue('', );
  const announcements = await page.evaluate(
    () => window.__estimateAnnouncements,
  );
  const estimateMessages = announcements.filter((text) =>
    /text colour estimated|could not estimate the text colour/.test(text),
  );
  expect(estimateMessages).toEqual([
    'Area 1: could not estimate the text colour. Set it yourself.',
  ]);
});

test('the estimate flow works with the keyboard only and focus is never lost', async ({
  page,
}) => {
  await loadPhoto(page);

  await tabUntil(page, '#add-area');
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);

  const item = areaItem(page);
  await openPositionByKeyboard(page);
  for (const [field, value] of [
    ['width', HIGH_LINE.width],
    ['height', HIGH_LINE.height],
    ['x', HIGH_LINE.x],
    ['y', HIGH_LINE.y],
  ]) {
    await tabUntil(page, `[data-field="${field}"]`);
    await page.keyboard.press('Control+a');
    await page.keyboard.type(String(value));
    await page.keyboard.press('Tab');
    expect(
      await page.evaluate(() => document.activeElement === document.body),
    ).toBe(false);
  }

  const colourInput = item.locator('[data-field="colour"]');
  await expectColourNear(colourInput, TRUTH);

  await tabUntil(
    page,
    'li[data-area-id="1"] button[data-action="estimate"]',
  );
  await page.keyboard.press('Enter');
  await expectColourNear(colourInput, TRUTH);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);
});

/** Reach the closed "Position, size and angle" section and open it with Enter. */
async function openPositionByKeyboard(page) {
  await tabUntil(page, 'details[data-group="position"] > summary');
  await page.keyboard.press('Enter');
}

/** Set a labelled box with the keyboard, then go back to the colour field. */
async function typeBoxThenTabToColour(page, line) {
  await tabUntil(page, '#add-area');
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list > li')).toHaveCount(1);
  await openPositionByKeyboard(page);
  // The size comes first: a full-image area has no room to move. Width is
  // typed again last because it is nearest to the colour field.
  for (const [field, value] of [
    ['width', line.width],
    ['height', line.height],
    ['x', line.x],
    ['y', line.y],
    ['width', line.width],
  ]) {
    await tabUntil(page, `[data-field="${field}"]`);
    await page.keyboard.press('Control+a');
    await page.keyboard.type(String(value));
  }
  await tabUntil(page, '[data-field="colour"]', 12, 'Shift+Tab');
  await expect(
    areaItem(page).locator('[data-field="colour"]'),
  ).toBeFocused();
}

test('an estimate fills the colour field that already has keyboard focus', async ({
  page,
}) => {
  await loadPhoto(page);
  await typeBoxThenTabToColour(page, HIGH_LINE);

  const item = areaItem(page);
  const colourInput = item.locator('[data-field="colour"]');
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expectColourNear(colourInput, TRUTH);
  await expect(colourInput).toBeFocused();
  await expectNoViolations(page, 'estimate in the focused colour field');

  // Typing replaces the estimate, as it does when tabbing into a filled field.
  await page.keyboard.type('#123456');
  await expect(colourInput).toHaveValue('#123456');
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
});

test('an estimate fills the colour picker that already has keyboard focus', async ({
  page,
}) => {
  await loadPhoto(page);
  await typeBoxThenTabToColour(page, HIGH_LINE);
  await page.keyboard.press('Tab');

  const item = areaItem(page);
  const picker = item.locator('[data-field="colour-picker"]');
  await expect(picker).toBeFocused();
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expectColourNear(picker, TRUTH);
  await expect(picker).toBeFocused();
});

test('a re-render does not overwrite a colour the user is part way through typing', async ({
  page,
}) => {
  const { areaA, areaB } = await prepareFocusScenario(page);
  const colourInput = areaA.locator('[data-field="colour"]');
  await colourInput.focus();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('#12');
  // Area 2's row is closed, so its field is read, not looked at.
  await expect(areaB.locator('[data-field="colour"]')).toHaveValue(
    /#[0-9a-f]{6}/,
  );
  await expect(colourInput).toHaveValue('#12');
  await expect(colourInput).toBeFocused();
  await expect(colourInput).not.toHaveAttribute('aria-invalid');
  await page.keyboard.press('Enter');
  await expect(colourInput).toHaveValue('#12');
  await expect(colourInput).toBeFocused();
  await expect(colourInput).toHaveAttribute('aria-invalid', 'true');
});

// An estimate finishing re-renders the whole areas panel. Each of these tests
// puts focus on a different control in Area 1, lets Area 2's pending estimate
// finish, and requires the same element to still be document.activeElement.

test('an estimate finishing keeps focus on the Delete button', async ({
  page,
}) => {
  const { areaA, areaB } = await prepareFocusScenario(page);
  await expectFocusSurvivesEstimate(
    page,
    areaA.getByRole('button', { name: 'Delete Area 1' }),
    areaB,
  );
});

test('an estimate finishing keeps focus on the colour field', async ({
  page,
}) => {
  const { areaA, areaB } = await prepareFocusScenario(page);
  await expectFocusSurvivesEstimate(
    page,
    areaA.locator('[data-field="colour"]'),
    areaB,
  );
});

test('an estimate finishing keeps focus on the Estimate button', async ({
  page,
}) => {
  const { areaA, areaB } = await prepareFocusScenario(page);
  await expectFocusSurvivesEstimate(
    page,
    areaA.getByRole('button', { name: 'Estimate colour again for Area 1' }),
    areaB,
  );
});

test('an estimate finishing keeps focus on the failing-regions scroll wrapper', async ({
  page,
}) => {
  const { areaA, areaB } = await prepareFocusScenario(page, { table: true });
  await expectFocusSurvivesEstimate(
    page,
    areaA.locator('.regions-scroll'),
    areaB,
  );
});

test('an estimate finishing keeps focus on the Add area button', async ({
  page,
}) => {
  const { areaB } = await prepareFocusScenario(page);
  await expectFocusSurvivesEstimate(
    page,
    page.getByRole('button', { name: 'Add area' }).first(),
    areaB,
  );
});

test('a pending estimate does not replace a delete announcement', async ({
  page,
}) => {
  await loadPhoto(page);

  // Area 1 is coloured so it can be deleted without cancelling an estimate.
  const doomed = await drawLabelledLine(page, HIGH_LINE);
  await doomed.locator('[data-field="colour"]').fill('#123456');

  // Area 2 has no colour and sits over a High line, so its estimate is pending.
  await addQuietLine(page, TEST_LINE);

  // Delete Area 1 before Area 2's 600 ms estimate completes.
  await openArea(doomed);
  await doomed.getByRole('button', { name: 'Delete Area 1' }).click();
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 1 area remaining.',
  );

  // Past the estimate debounce, the delete announcement has not been replaced.
  await page.waitForTimeout(900);
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 deleted. 1 area remaining.',
  );

  // The estimate is announced only after the delete has had time to be read.
  await expect(page.locator('#area-announcements')).toHaveText(
    /Area 1: text colour estimated #[0-9a-f]{6}\./,
  );
  await expect(areaItem(page, 0).locator('[data-field="colour"]')).toHaveValue(
    /#[0-9a-f]{6}/,
  );
});
