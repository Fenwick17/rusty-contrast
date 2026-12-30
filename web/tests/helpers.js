import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../..',
);

export const fixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/flat_parity_split_400x200.png',
);

export const gradientLinesPath = path.join(
  repoRoot,
  'tests/fixtures/generated/gradient_lines_400x300.png',
);

export const hiddenLetterPath = path.join(
  repoRoot,
  'tests/fixtures/generated/hidden_letter_400x200.png',
);
export const gradientFixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/palette_gradient_400x200.png',
);

export const photoFixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/palette_photo_400x200.png',
);

export const textRowsFixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/text_rows_400x200.png',
);

export const mixedFixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/detect_mixed_400x200.png',
);

export const blindSpotFixturePath = path.join(
  repoRoot,
  'tests/fixtures/generated/detect_blind_spot_400x200.png',
);

export const realFixturePath = path.join(
  repoRoot,
  'tests/fixtures/real/colour-contrast-test.jpg',
);

export const screenshotDir = path.join(repoRoot, 'target/web-test');

export async function loadFixture(page) {
  await page.goto('/');
  await page.setInputFiles('#file', fixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  // The button only enables once both the image and the WASM module are ready.
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
}

/** Open a section under "Help and notes" the way a user does, if it is not open yet. */
export async function openMore(page, id) {
  const section = page.locator(`#${id}`);
  if ((await section.getAttribute('open')) === null) {
    await section.locator('summary').click();
  }
  await expect(section).toHaveAttribute('open');
}

/** Open the More menu in the header the way a user does, if it is closed. */
export async function openMoreMenu(page) {
  const button = page.locator('#more-button');
  if ((await button.getAttribute('aria-expanded')) === 'false') {
    await button.click();
  }
  await expect(page.locator('#more-menu')).toBeVisible();
}

/** Wait until the dominant-colour swatches have been computed and rendered. */
export async function waitForPalette(page) {
  await openMore(page, 'more-colours');
  await expect(page.locator('#palette-swatches .swatch').first()).toBeVisible();
}

/** Load an image and wait until the WASM module has enabled the controls. */
export async function loadImage(page, filePath, size) {
  await page.goto('/');
  await page.setInputFiles('#file', filePath);
  await expect(page.locator('#image-status')).toContainText(`Loaded ${size}`);
  await expect(findButton(page)).toBeEnabled();
}

export function findButton(page) {
  return page.getByRole('button', { name: 'Find text', exact: true });
}

export function findStatus(page) {
  return page.locator('#find-text-model-status');
}

/** Find text with the model and wait for the result message. */
export async function findText(page) {
  await findButton(page).click();
  await expect(findStatus(page)).toHaveText(/^(Found|No text found)/);
}

/** Find text in a flat graphic, without the model. */
export async function findTextClassical(page) {
  await openMoreMenu(page);
  await page.getByRole('button', { name: 'Search without the model' }).click();
  await expect(findStatus(page)).not.toHaveText('');
}

/**
 * Add CSS to the page for a test. Playwright's `addStyleTag` writes a <style>
 * element, which the page's policy blocks; a constructed sheet is not inline.
 */
export async function addStyles(page, css) {
  await page.evaluate((text) => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(text);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  }, css);
}

/**
 * Pin the displayed image width so the image-to-CSS scale is a known integer.
 * The 400 px fixture shown at 200 px is two image pixels per CSS pixel.
 */
export async function constrainStage(page, width = 200) {
  await addStyles(page, `#stage { width: ${width}px !important; max-width: ${width}px !important; }`);
  await page.waitForFunction(
    (expected) => {
      const canvas = document.querySelector('#interactive');
      return canvas && Math.abs(canvas.getBoundingClientRect().width - expected) < 0.5;
    },
    width,
  );
}

export function areaItem(page, index = 0) {
  return page.locator('#area-list > li').nth(index);
}

export async function addArea(page) {
  const before = await page.locator('#area-list > li').count();
  await page.getByRole('button', { name: 'Add area' }).first().click();
  await expect(page.locator('#area-list > li')).toHaveCount(before + 1);
  const item = areaItem(page, before);
  await openArea(item);
  return item;
}

/** Open an area's row and its position fields, if they are not open yet. */
export async function openArea(item) {
  const row = item.locator('.area-select');
  if ((await row.getAttribute('aria-expanded')) === 'false') {
    await row.click();
  }
  await expect(row).toHaveAttribute('aria-expanded', 'true');
  await openAreaSection(item, 'position');
}

/** Open one of the sections inside an open area: position or measurements. */
export async function openAreaSection(item, group) {
  const section = item.locator(`details[data-group="${group}"]`);
  if ((await section.getAttribute('open')) === null) {
    await section.locator('summary').click();
  }
  await expect(section).toHaveAttribute('open');
}

export async function setAreaFields(item, area) {
  await openArea(item);
  // Set the size before the position: a full-image default area has no room to
  // move until its width has been reduced.
  if (area.width !== undefined) {
    await item.locator('[data-field="width"]').fill(String(area.width));
  }
  if (area.height !== undefined) {
    await item.locator('[data-field="height"]').fill(String(area.height));
  }
  if (area.x !== undefined) {
    await item.locator('[data-field="x"]').fill(String(area.x));
  }
  if (area.y !== undefined) {
    await item.locator('[data-field="y"]').fill(String(area.y));
  }
  if (area.colour !== undefined) {
    await item.locator('[data-field="colour"]').fill(area.colour);
  }
}

/**
 * Wait until automatic work has finished, so a test can say nothing changed.
 *
 * Checks run in a worker. An estimate starts 600 ms after the last change, and
 * the "Checking" note shows 500 ms after a check starts and goes when it ends.
 */
export async function waitForChecks(page) {
  await page.waitForTimeout(1300);
  await expect(page.locator('#busy-note')).toHaveText('');
}

export async function readReport(page) {
  const text = await page.locator('#report-json').textContent();
  return JSON.parse(text);
}

export async function canvasBox(page) {
  const box = await page.locator('#interactive').boundingBox();
  if (!box) {
    throw new Error('the image canvas has no bounding box');
  }
  return box;
}

export async function canvasAreas(page) {
  const value = await page.locator('#interactive').getAttribute('data-areas');
  return JSON.parse(value ?? '[]');
}

export async function saveScreenshot(page, name) {
  fs.mkdirSync(screenshotDir, { recursive: true });
  await page.screenshot({
    path: path.join(screenshotDir, `${name}.png`),
    fullPage: true,
  });
}

export function screenshotSlug(testInfo) {
  return testInfo.title.replace(/[^a-z0-9]+/gi, '-').toLowerCase();
}