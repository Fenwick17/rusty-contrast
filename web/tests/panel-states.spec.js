import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import path from 'node:path';

import { useStubDetector } from './detector-stub.js';
import {
  addArea,
  loadImage,
  repoRoot,
  saveScreenshot,
  setAreaFields,
  suggestionItems,
  textRowsFixturePath,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

// `text_rows` is navy with white glyphs, 24 px high, at y 30 and 90.
const ROW_ONE = { x: 36, y: 26, width: 130, height: 32 };
const ROW_TWO = { x: 36, y: 86, width: 130, height: 32 };

async function expectNoViolations(page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations).toEqual([]);
}

async function findTwoRows(page) {
  await useStubDetector(page, { status: 'ready', boxes: [ROW_ONE, ROW_TWO] });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await page
    .getByRole('button', { name: 'Find text with the text detection model' })
    .click();
  await expect(suggestionItems(page)).toHaveCount(2);
}

async function expectPanelEmptied(page) {
  await expect(suggestionItems(page)).toHaveCount(0);
  await expect(page.locator('#suggestions-actions')).toBeHidden();
  await expect(page.locator('#suggestions-status')).toHaveText(
    'No suggestions left.',
  );
  await expect(page.locator('#find-text')).toBeFocused();
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('dismissing every suggestion leaves no stale count or buttons', async ({
  page,
}) => {
  await findTwoRows(page);
  await expect(page.locator('#suggestions-actions')).toBeVisible();
  await page.getByRole('button', { name: 'Dismiss Suggestion 1' }).click();
  await expect(page.locator('#suggestions-status')).toContainText('Found 2');
  await page.getByRole('button', { name: 'Dismiss Suggestion 1' }).click();
  await expectPanelEmptied(page);
  await expectNoViolations(page);
});

test('adding the last suggestion, Add all and Dismiss all empty the panel', async ({
  page,
}) => {
  await findTwoRows(page);
  await page.getByRole('button', { name: 'Dismiss all' }).click();
  await expectPanelEmptied(page);

  const find = page.getByRole('button', {
    name: 'Find text with the text detection model',
  });
  await find.click();
  await expect(suggestionItems(page)).toHaveCount(2);
  await expect(page.locator('#suggestions-status')).toContainText('Found 2');
  await page.getByRole('button', { name: 'Add all' }).click();
  await expectPanelEmptied(page);

  await find.click();
  await expect(suggestionItems(page)).toHaveCount(2);
  await page.getByRole('button', { name: 'Dismiss Suggestion 1' }).click();
  await page
    .getByRole('button', { name: 'Add Suggestion 1 as an area' })
    .click();
  await expectPanelEmptied(page);
});

test('the colour picker does not look white while no colour is set', async ({
  page,
}) => {
  await loadImage(page, textRowsFixturePath, '400x200');
  const item = await addArea(page);
  // A box over plain navy has no text, so no estimate fills the colour in.
  await setAreaFields(item, { x: 250, y: 50, width: 100, height: 60 });

  const field = item.locator('[data-field="colour"]');
  const picker = item.locator('[data-field="colour-picker"]');
  await expect(field).toHaveValue('');
  // White would look chosen, and a browser fires no event when the picked
  // colour equals the current value, so white could not be picked.
  await expect(picker).toHaveValue('#808080');
  await expect(picker).toHaveClass(/not-set/);
  await expect(picker).toHaveAttribute(
    'aria-label',
    'Area 1 text colour picker, not set',
  );
  await expectNoViolations(page);

  await picker.fill('#ffffff');
  await expect(field).toHaveValue('#ffffff');
  await expect(picker).toHaveValue('#ffffff');
  await expect(picker).not.toHaveClass(/not-set/);
  await expect(picker).toHaveAttribute(
    'aria-label',
    'Area 1 text colour picker',
  );
});

test('the Warnings heading shows only when there is a warning', async ({
  page,
}) => {
  const heading = page.locator('#results-panel h3');
  // White text fills 56.25% of this box, over the 40% limit, so the report
  // warns that the result is unreliable (see tests/cases.toml).
  await loadImage(
    page,
    path.join(
      repoRoot,
      'tests/fixtures/generated/flat_white_text_on_e8e8e8_400x200.png',
    ),
    '400x200',
  );
  await expect(heading).toBeHidden();
  const item = await addArea(page);
  await setAreaFields(item, {
    x: 0,
    y: 0,
    width: 400,
    height: 200,
    colour: '#ffffff',
  });
  await expect(page.locator('#warnings li')).toHaveCount(1);
  await expect(heading).toBeVisible();
  await expect(heading).toHaveText('Warnings');
  await expectNoViolations(page);

  await item.getByRole('button', { name: 'Delete Area 1' }).click();
  await expect(page.locator('#warnings li')).toHaveCount(0);
  await expect(heading).toBeHidden();
});
