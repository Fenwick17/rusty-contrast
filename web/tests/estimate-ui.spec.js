import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';
import fs from 'node:fs';

import { useStubDetector } from './detector-stub.js';
import { THIN_LOW, useStubEstimate } from './estimate-stub.js';
import {
  findStatus,
  findText,
  loadImage,
  openArea,
  openAreaSection,
  openMoreMenu,
  saveScreenshot,
  textRowsFixturePath,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

// Boxes over `text_rows_400x200.png`, chosen so the estimator is deterministic:
// the first white line is High, a box over the second white and orange lines is
// Low, and a blank navy box is None.
const HIGH_BOX = { x: 40, y: 30, width: 122, height: 24 };
const HIGH_BOX_2 = { x: 40, y: 90, width: 122, height: 24 };
const LOW_BOX = { x: 40, y: 90, width: 122, height: 84 };
const NONE_BOX = { x: 200, y: 0, width: 100, height: 50 };

async function expectNoViolations(page, state) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(
    results.violations,
    `${state} accessibility violations:\n${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

/** The only or first area, with its row open. */
async function firstArea(page) {
  const area = page.locator('#area-list > li.area-item').first();
  await openArea(area);
  return area;
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(
    page,
    testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase(),
  );
});

test('a High estimate pre-fills the colour and shows the marker', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', boxes: [HIGH_BOX] });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);

  await expect(findStatus(page)).toHaveText(
    'Found 1 line of text. 1 has an estimated colour.',
  );

  const area = await firstArea(page);
  await openAreaSection(area, 'measurements');
  await expect(area.locator('.area-estimated')).toBeVisible();
  await expect(area.locator('.area-estimated')).toHaveText(
    'Colour estimated from the image. Estimated colours can be wrong, especially for outlined or shadowed text.',
  );
  await expect(area.locator('[data-field="colour"]')).toHaveValue('#ffffff');
  const marker = area.locator('[data-role="colour-estimated"]');
  await expect(marker).toBeVisible();
  await expect(marker).toHaveText('Estimated from the image. Check it.');
  await expect(area.locator('[data-role="figures"]')).toContainText(
    'Colour estimated from the image.',
  );
  // The marker announcement must not drop focus to the page body.
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);
});

test('Low and None estimates leave the colour not set and unverified', async ({
  page,
}) => {
  await useStubDetector(page, {
    status: 'ready',
    boxes: [LOW_BOX, NONE_BOX],
  });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);

  await expect(findStatus(page)).toHaveText(
    'Found 2 lines of text. 2 need a text colour.',
  );
  await expect(page.locator('.area-estimated')).toHaveCount(0);

  const area = await firstArea(page);
  await expect(area.locator('[data-field="colour"]')).toHaveValue('');
  await expect(area.locator('[data-role="colour-estimated"]')).toBeHidden();
  await expect(area.locator('.badge')).toContainText('Unverified');
  await expect(area.locator('[data-role="result"]')).toContainText(
    'Choose a possible text colour or set the text colour for Area 1 to check it.',
  );
  await expect(area.locator('.colour-suggestion').first()).toBeVisible();
});

test('one search mixes estimated and not-estimated areas', async ({ page }) => {
  await useStubDetector(page, {
    status: 'ready',
    boxes: [HIGH_BOX, LOW_BOX],
  });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);

  await expect(page.locator('#area-list > li.area-item')).toHaveCount(2);

  const first = page.locator('#area-list > li.area-item').nth(0);
  const second = page.locator('#area-list > li.area-item').nth(1);
  // The line that still needs a colour is the one left open.
  await expect(second.locator('[data-field="colour"]')).toBeVisible();
  await expect(first.locator('[data-field="colour"]')).toBeHidden();
  await openArea(first);
  await expect(first.locator('[data-field="colour"]')).toHaveValue('#ffffff');
  await expect(first.locator('[data-role="colour-estimated"]')).toBeVisible();
  await openArea(second);
  await expect(second.locator('[data-field="colour"]')).toHaveValue('');
  await expect(second.locator('[data-role="colour-estimated"]')).toBeHidden();
});

test('editing the colour removes the marker and clearing returns to not set', async ({
  page,
}) => {
  await useStubDetector(page, { status: 'ready', boxes: [HIGH_BOX] });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);

  const area = await firstArea(page);
  const marker = area.locator('[data-role="colour-estimated"]');
  await expect(marker).toBeVisible();

  await area.locator('[data-field="colour"]').fill('#123456');
  await expect(area.locator('[data-field="colour"]')).toHaveValue('#123456');
  await expect(marker).toBeHidden();
  await expect(area.locator('[data-role="result"]')).not.toContainText(
    'Colour estimated from the image.',
  );

  await area.locator('[data-field="colour"]').fill('');
  await expect(area.locator('[data-field="colour"]')).toHaveValue('');
  await expect(marker).toBeHidden();
  await expect(area.locator('.badge')).toContainText('Unverified');
  await expect(area.locator('[data-role="result"]')).toContainText(
    'Set the text colour for Area 1 to check it.',
  );
});

test('the picker also removes the marker', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', boxes: [HIGH_BOX] });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);

  const area = await firstArea(page);
  const marker = area.locator('[data-role="colour-estimated"]');
  await expect(marker).toBeVisible();

  await area.locator('[data-field="colour-picker"]').fill('#123456');
  await expect(area.locator('[data-field="colour"]')).toHaveValue('#123456');
  await expect(marker).toBeHidden();
});

test('save and load round-trip the marker and a user-set colour', async ({
  page,
}, testInfo) => {
  await useStubDetector(page, {
    status: 'ready',
    boxes: [HIGH_BOX, LOW_BOX],
  });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);

  await expect(page.locator('#area-list > li.area-item')).toHaveCount(2);
  const second = page.locator('#area-list > li.area-item').nth(1);
  await second.locator('[data-field="colour"]').fill('#123456');

  const downloadPromise = page.waitForEvent('download');
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Save areas' }).click();
  const download = await downloadPromise;
  const savedPath = testInfo.outputPath('estimated.areas.json');
  await download.saveAs(savedPath);
  const saved = JSON.parse(fs.readFileSync(savedPath, 'utf8'));
  expect(saved.schema_version).toBe(1);
  expect(saved.areas[0]).toMatchObject({
    colour: '#ffffff',
    colour_estimated: true,
  });
  expect(saved.areas[1]).toMatchObject({ colour: '#123456' });
  expect(saved.areas[1]).not.toHaveProperty('colour_estimated');

  await page.reload();
  await loadImage(page, textRowsFixturePath, '400x200');
  await page.setInputFiles('#load-areas', savedPath);
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await expect(page.locator('#area-list > li.area-item')).toHaveCount(2);

  const loadedFirst = page.locator('#area-list > li.area-item').nth(0);
  const loadedSecond = page.locator('#area-list > li.area-item').nth(1);
  await openArea(loadedFirst);
  await expect(loadedFirst.locator('[data-field="colour"]')).toHaveValue(
    '#ffffff',
  );
  await expect(
    loadedFirst.locator('[data-role="colour-estimated"]'),
  ).toBeVisible();
  await expect(
    loadedFirst.locator('[data-role="figures"]'),
  ).toContainText('Colour estimated from the image.');
  await openArea(loadedSecond);
  await expect(loadedSecond.locator('[data-field="colour"]')).toHaveValue(
    '#123456',
  );
  await expect(
    loadedSecond.locator('[data-role="colour-estimated"]'),
  ).toBeHidden();
});

test('the announcement handles singular and plural', async ({ page }) => {
  // One line, one estimated.
  await useStubDetector(page, { status: 'ready', boxes: [HIGH_BOX] });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  await expect(findStatus(page)).toHaveText(
    'Found 1 line of text. 1 has an estimated colour.',
  );

  // Two lines, two estimated.
  await useStubDetector(page, {
    status: 'ready',
    boxes: [HIGH_BOX, HIGH_BOX_2],
  });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  await expect(findStatus(page)).toHaveText(
    'Found 2 lines of text. 2 have an estimated colour.',
  );

  // One line, none estimated.
  await useStubDetector(page, { status: 'ready', boxes: [NONE_BOX] });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  await expect(findStatus(page)).toHaveText(
    'Found 1 line of text. 1 needs a text colour.',
  );
});

test('Find text adds the thin note without another announcement', async ({
  page,
}) => {
  await useStubEstimate(page, THIN_LOW);
  await useStubDetector(page, {
    status: 'ready',
    boxes: [HIGH_BOX, HIGH_BOX_2],
  });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  await expect(findStatus(page)).toHaveText(
    'Found 2 lines of text. 2 need a text colour.',
  );

  const areas = page.locator('#area-list > li.area-item');
  for (const index of [0, 1]) {
    await openArea(areas.nth(index));
    await expect(areas.nth(index).locator('[data-role="thin-note"]')).toHaveText(
      'This text is very thin, so the detected colour may be off. Check it or type your own.',
    );
  }
  // Longer than the delay of an automatic announcement.
  await page.waitForTimeout(3000);
  await expect(page.locator('#area-announcements')).not.toContainText(
    'very thin',
  );
});

test('the estimated states have no accessibility violations', async ({
  page,
}) => {
  await useStubDetector(page, {
    status: 'ready',
    boxes: [HIGH_BOX, LOW_BOX],
  });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findText(page);
  await expect(page.locator('#area-list > li.area-item')).toHaveCount(2);
  await expectNoViolations(page, 'estimated area');
});

test('the estimated flow works with the keyboard only', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', boxes: [HIGH_BOX] });
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadImage(page, textRowsFixturePath, '400x200');

  // Reach Find text with Tab and press it with Enter.
  for (let press = 0; press < 80; press += 1) {
    if (
      await page.evaluate(
        () =>
          document.activeElement?.id === 'find-text',
      )
    ) {
      break;
    }
    await page.keyboard.press('Tab');
  }
  await page.keyboard.press('Enter');
  await expect(page.locator('#result-heading')).toBeFocused();
  await expect(findStatus(page)).toHaveText(
    'Found 1 line of text. 1 has an estimated colour.',
  );

  // The selected area is open. Reach its row, close it and open it again.
  for (let press = 0; press < 20; press += 1) {
    if (
      await page.evaluate(() =>
        document.activeElement?.matches('.area-select'),
      )
    ) {
      break;
    }
    await page.keyboard.press('Tab');
  }
  await page.keyboard.press('Enter');
  await expect(page.locator('.area-select')).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Enter');
  await expect(page.locator('#area-list > li.area-item')).toHaveCount(1);
  const area = page.locator('#area-list > li.area-item').first();
  await expect(area.locator('[data-field="colour"]')).toHaveValue('#ffffff');
  await expect(area.locator('[data-role="colour-estimated"]')).toBeVisible();
  expect(
    await page.evaluate(() => document.activeElement === document.body),
  ).toBe(false);
});
