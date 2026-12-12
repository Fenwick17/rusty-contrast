import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import path from 'node:path';

import {
  addArea,
  loadImage,
  repoRoot,
  saveScreenshot,
  setAreaFields,
  textRowsFixturePath,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

async function expectNoViolations(page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(results.violations).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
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
