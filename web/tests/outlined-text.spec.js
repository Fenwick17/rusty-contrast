import { expect, test } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import AxeBuilder from '@axe-core/playwright';

import {
  areaItem,
  loadImage,
  openArea,
  openMore,
  readReport,
  repoRoot,
  saveScreenshot,
} from './helpers.js';

const REAL_DIR = path.join(repoRoot, 'tests/corpus/real');

/** Load a corpus photo with its labelled lines and the given text colour. */
async function loadLines(page, testInfo, name, colour) {
  const saved = JSON.parse(
    fs.readFileSync(path.join(REAL_DIR, `${name}.areas.json`), 'utf8'),
  );
  saved.settings = {};
  for (const area of saved.areas) {
    area.colour = colour;
  }
  const file = testInfo.outputPath('lines.areas.json');
  fs.writeFileSync(file, JSON.stringify(saved));
  await loadImage(page, path.join(REAL_DIR, name), '1280x720');
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await openArea(areaItem(page));
}

const outlineBox = (page, number = 1) =>
  page.getByRole('checkbox', {
    name: `This text has an outline, shadow or glow (Area ${number})`,
  });

// Both photos have a black outline. The fills are in tests/corpus/colours.toml.
for (const { name, colour, before, message } of [
  {
    name: 'photo-contrast-people-outline.jpg',
    colour: '#ff0101',
    before: 'FAIL',
    message: 'does not have enough contrast with what is around it',
  },
  {
    name: 'photo-contrast-small.jpg',
    colour: '#fffdff',
    before: 'PASS',
    message: 'has enough contrast with what is around it',
  },
]) {
  test(`outlined text that would ${before} cannot be confirmed`, async ({
    page,
  }, testInfo) => {
    await loadLines(page, testInfo, name, colour);
    const item = areaItem(page);
    const badge = item.locator('.area-select .badge');
    await expect(badge).toContainText(before);

    await outlineBox(page).focus();
    await page.keyboard.press('Space');
    await expect(badge).toContainText('CAN’T CONFIRM');
    await expect(outlineBox(page)).toBeFocused();
    await expect(item.locator('.area-unconfirmed')).toContainText(message);
    await expect(item.locator('.area-unconfirmed')).toContainText(
      'cannot confirm WCAG colour contrast for text with these effects. Use your own judgement.',
    );
    await expect(page.locator('#status-summary')).toContainText('1 can’t confirm');
    const report = await readReport(page);
    expect(report.areas[0].status).toBe('unverified');
    expect(report.areas[1].reason).toBeUndefined();

    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations).toEqual([]);
    await saveScreenshot(page, `outlined-${before.toLowerCase()}`);

    await page.keyboard.press('Space');
    await expect(badge).toContainText(before);
    await expect(item.locator('.area-unconfirmed')).toHaveCount(0);
  });
}

test('the outline setting is saved and loaded', async ({ page }, testInfo) => {
  await loadLines(page, testInfo, 'photo-contrast-small.jpg', '#fffdff');
  await outlineBox(page).check();
  await openMore(page, 'more-files');
  const downloadPromise = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save areas' }).click();
  const file = testInfo.outputPath('outlined.areas.json');
  await (await downloadPromise).saveAs(file);
  const saved = JSON.parse(fs.readFileSync(file, 'utf8'));
  expect(saved.areas.map((area) => area.outlined)).toEqual([true, undefined]);

  await page.reload();
  await loadImage(
    page,
    path.join(REAL_DIR, 'photo-contrast-small.jpg'),
    '1280x720',
  );
  await page.setInputFiles('#load-areas', file);
  await page.getByRole('button', { name: 'Replace areas' }).click();
  await openArea(areaItem(page));
  await expect(outlineBox(page)).toBeChecked();
  await expect(areaItem(page).locator('.area-select .badge')).toContainText(
    'CAN’T CONFIRM',
  );
});

test('the checkbox keeps its size when its label wraps', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 320, height: 800 });
  await loadLines(page, testInfo, 'photo-contrast-small.jpg', '#fffdff');
  const box = await outlineBox(page).boundingBox();
  expect(box.width).toBeGreaterThanOrEqual(24);
  expect(box.height).toBeGreaterThanOrEqual(24);
});
