import { expect, test } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import AxeBuilder from '@axe-core/playwright';

import {
  addArea,
  areaItem,
  loadFixture,
  loadImage,
  openArea,
  openAreaSection,
  repoRoot,
  saveScreenshot,
  screenshotSlug,
  setAreaFields,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

async function expectNoSidewaysScroll(page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

// The fixture's right half is #b0b7c7 (2.01:1 against white, as in
// area-rows.spec.js). White text blended into it is lighter still, so every
// background pixel is below both 4.5:1 and 3:1: the failing share is 100%.
const LEFT = { x: 0, y: 0, width: 200, height: 200, colour: '#ffffff' };
const RIGHT = { x: 200, y: 0, width: 200, height: 200, colour: '#ffffff' };
const REASON_45 =
  'Fail: 100.00% of the background next to the text is below 4.5:1 (at most 5% may be).';
const REASON_3 =
  'Fail: 100.00% of the background next to the text is below 3:1 (at most 5% may be).';

async function addLeftAndRight(page) {
  await loadFixture(page);
  const left = await addArea(page);
  await setAreaFields(left, LEFT);
  const right = await addArea(page);
  await setAreaFields(right, RIGHT);
  await expect(right.locator('.area-select .badge')).toContainText('Fail');
  await expect(left.locator('.area-select .badge')).toContainText('Pass');
  return { left, right };
}

test('a failing area says why on its row and in its details', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const { left, right } = await addLeftAndRight(page);
  const row = right.locator('.area-select');

  await expect(right.locator('.area-reason')).toHaveText(REASON_45);
  await expect(row).toHaveAccessibleDescription(REASON_45);
  await expect(right.locator('.area-ratio-label')).toHaveText('typical');
  await expect(row).toHaveAccessibleName('Area 2 typical 2.01:1 Fail');
  // A pass has no reason.
  await expect(left.locator('.area-reason')).toBeHidden();
  await expect(left.locator('.area-select')).toHaveAccessibleDescription('');

  // Shown while the row is closed.
  await row.click();
  await expect(row).toHaveAttribute('aria-expanded', 'false');
  await expect(right.locator('.area-reason')).toBeVisible();

  await openArea(right);
  await openAreaSection(right, 'measurements');
  await expect(right.locator('.area-fail-reason')).toHaveText(REASON_45);
  await expect(
    right.locator('.area-stats dt .visually-hidden').filter({ hasText: 'Typical contrast' }),
  ).toHaveText('Typical contrast (middle value)');
  await expectNoViolations(page, 'fail reason');
});

test('the fail reason uses 3:1 for large text', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const { right } = await addLeftAndRight(page);
  await page.locator('#large-text').check();
  await expect(right.locator('.area-reason')).toHaveText(REASON_3);
});

test('at 320 px the fail reason wraps without sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const { right } = await addLeftAndRight(page);
  const reason = right.locator('.area-reason');
  await expect(reason).toHaveText(REASON_45);
  const item = await right.boundingBox();
  const box = await reason.boundingBox();
  expect(box.x).toBeGreaterThanOrEqual(item.x - 0.5);
  expect(box.x + box.width).toBeLessThanOrEqual(item.x + item.width + 0.5);
  await expectNoSidewaysScroll(page);
  await expectNoViolations(page, 'fail reason at 320 px');
});

// photo-contrast-small.jpg has white text with a black outline. Its fill is
// #fffdff (tests/corpus/colours.toml). Given as an estimate, the page cannot
// confirm it; given by the user, the fill passes (outlined-text.spec.js).
const REAL_DIR = path.join(repoRoot, 'tests/corpus/real');
const OUTLINED = 'photo-contrast-small.jpg';
const FILL = '#fffdff';
const ESTIMATED_MESSAGE =
  'The text seems to have an outline, shadow or glow, so the estimated colour cannot be confirmed. If it has none, confirm the colour to measure it as given.';

async function loadEstimatedOutline(page, testInfo) {
  const saved = JSON.parse(
    fs.readFileSync(path.join(REAL_DIR, `${OUTLINED}.areas.json`), 'utf8'),
  );
  saved.settings = {};
  for (const area of saved.areas) {
    area.colour = FILL;
    area.colour_estimated = true;
  }
  const file = testInfo.outputPath('estimated.areas.json');
  fs.writeFileSync(file, JSON.stringify(saved));
  await loadImage(page, path.join(REAL_DIR, OUTLINED), '');
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  const item = areaItem(page);
  await openArea(item);
  await expect(item.locator('.area-select .badge')).toContainText('Can’t confirm');
  return item;
}

const confirmButton = (item) =>
  item.getByRole('button', { name: 'Confirm this colour (Area 1)' });

test('an estimated colour that looks outlined can be confirmed', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const item = await loadEstimatedOutline(page, testInfo);
  await expect(item.locator('.area-unconfirmed')).toHaveText(ESTIMATED_MESSAGE);
  await expect(item.locator('.area-unconfirmed')).not.toContainText(
    'set the text colour yourself',
  );
  const button = confirmButton(item);
  await expect(button).toBeVisible();
  await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
  await expectNoViolations(page, 'confirm button');

  await button.focus();
  await page.keyboard.press('Enter');

  const field = item.locator('[data-field="colour"]');
  await expect(field).toBeFocused();
  await expect(field).toHaveValue(FILL);
  await expect(page.locator('#area-announcements')).toHaveText(
    `Area 1 text colour confirmed as ${FILL}.`,
  );
  await expect(button).toHaveCount(0);
  await expect(item.locator('[data-role="colour-estimated"]')).toBeHidden();
  await expect(item.locator('.area-select .badge')).toContainText('Pass');
  await expect(field).toBeFocused();
  await expectNoViolations(page, 'after confirming');
});

test('confirming is the same as typing the same colour', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const item = await loadEstimatedOutline(page, testInfo);
  await confirmButton(item).click();
  await expect(item.locator('.area-select .badge')).toContainText('Pass');
  const confirmed = await page.locator('#report-json').textContent();

  const typed = await loadEstimatedOutline(page, testInfo);
  const field = typed.locator('[data-field="colour"]');
  await field.fill(FILL);
  await field.press('Enter');
  await expect(typed.locator('.area-select .badge')).toContainText('Pass');
  await expect(page.locator('#report-json')).toHaveText(confirmed);
});

test('ticked outline text keeps its own message and its confirm button', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const item = await loadEstimatedOutline(page, testInfo);
  const outline = page.getByRole('checkbox', {
    name: 'This text has an outline, shadow or glow (Area 1)',
  });
  await outline.focus();
  await page.keyboard.press('Space');
  const message = item.locator('.area-unconfirmed');
  await expect(message).toHaveText(
    `On its own, ${FILL} has enough contrast with the picture. Type or confirm the text colour so it can get a pass.`,
  );
  await expect(message).not.toContainText('set the text colour yourself');
  await expect(confirmButton(item)).toBeVisible();
  await expect(outline).toBeFocused();
  await expectNoViolations(page, 'ticked outline');
});

test('at 320 px the confirm button fits without sideways scroll', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await loadEstimatedOutline(page, testInfo);
  const button = confirmButton(item);
  await expect(button).toBeVisible();
  const area = await item.boundingBox();
  const box = await button.boundingBox();
  expect(box.x + box.width).toBeLessThanOrEqual(area.x + area.width + 0.5);
  expect(box.height).toBeGreaterThanOrEqual(24);
  await expectNoSidewaysScroll(page);
  await expectNoViolations(page, 'confirm button at 320 px');
});

// White fills 56.25% of this box, over the 40% limit, and the measured result
// would otherwise pass (tests/cases.toml, flat_reliability_low_unverified).
const SHARE_FIXTURE = 'tests/fixtures/generated/flat_white_text_on_e8e8e8_400x200.png';
const SHARE_BOX = { x: 0, y: 0, width: 400, height: 200, colour: '#ffffff' };
const SHARE_REASON =
  'This colour covers 56.25% of the box (at most 40% may be covered), so it may be the background, not the text. ' +
  'Draw the box larger, by about a quarter of the letter height on each side, or check the colour.';

async function addOverShareArea(page, { withUnset = false } = {}) {
  await loadImage(page, path.join(repoRoot, SHARE_FIXTURE), '400x200');
  const item = await addArea(page);
  if (withUnset) {
    // Before the first covers the image, which leaves no place for another.
    await addArea(page);
  }
  await setAreaFields(item, SHARE_BOX);
  await expect(item.locator('.area-select .badge')).toContainText('Can’t confirm');
  return item;
}

test('a typed colour over the text-share limit says why on its row', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const item = await addOverShareArea(page);
  const row = item.locator('.area-select');

  await expect(item.locator('.area-reason')).toHaveText(SHARE_REASON);
  await expect(item.locator('.area-reason')).toBeVisible();
  await expect(row).toHaveAccessibleDescription(SHARE_REASON);
  // The same words as an estimated colour that cannot be confirmed.
  await expect(row).toHaveAccessibleName('Area 1 typical 21.00:1 Can’t confirm');
  await expect(page.locator('#status-badge')).toContainText('Can’t confirm');
  await expect(page.locator('#status-summary')).toHaveText(
    '1 area: 0 pass, 0 fail, 1 can’t confirm.',
  );
  await expect(page.locator('#results-panel, #area-list').getByText('Unverified')).toHaveCount(0);
  await expect(page.locator('#interactive')).toHaveAttribute(
    'aria-label',
    /Overall result: can’t confirm\.$/,
  );
  // The core's own warning is only among the measurement details.
  const warning = page.getByText(/^area 1: text share .* exceeds the 40\.0% limit$/);
  await expect(page.locator('#warnings li')).toHaveCount(0);
  await expect(item.locator('.area-measurements .area-warnings li')).toHaveCount(1);
  await expect(warning.filter({ visible: true })).toHaveCount(0);
  await item.getByText('Measurement details').click();
  await expect(warning.filter({ visible: true })).toHaveCount(1);
  await expectNoViolations(page, 'text-share reason');

  // With the limit raised above the share the area passes and has no reason.
  await page.locator('#more-advanced').evaluate((element) => {
    for (let details = element; details; details = details.parentElement?.closest('details')) {
      details.open = true;
    }
  });
  await page.getByLabel('Max text share (0–1)').fill('0.9');
  await expect(row.locator('.badge')).toContainText('Pass');
  await expect(item.locator('.area-reason')).toBeHidden();
  await expect(row).toHaveAccessibleDescription('');
});

test('an area with no colour stays UNVERIFIED beside one that cannot be confirmed', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const item = await addOverShareArea(page, { withUnset: true });
  const unset = areaItem(page, 1);
  await expect(unset.locator('.area-select .badge')).toContainText('Unverified');
  await expect(item.locator('.area-select .badge')).toContainText('Can’t confirm');
  // An area that was not measured outweighs one that was.
  await expect(page.locator('#status-badge')).toContainText('Unverified');
  await expect(page.locator('#status-summary')).toHaveText(
    '2 areas: 0 pass, 0 fail, 1 can’t confirm, 1 unverified.',
  );
  await expect(page.locator('#interactive')).toHaveAttribute(
    'aria-label',
    /Overall result: unverified\.$/,
  );
  await expectNoViolations(page, 'unset and unconfirmed areas');
});

test('at 320 px the text-share reason wraps without sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 });
  const item = await addOverShareArea(page);
  await expect(item.locator('.area-reason')).toHaveText(SHARE_REASON);
  await expectNoSidewaysScroll(page);
  await expectNoViolations(page, 'text-share reason at 320 px');
});
