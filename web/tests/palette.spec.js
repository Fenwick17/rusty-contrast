import { test, expect } from '@playwright/test';
import {
  addArea,
  gradientFixturePath,
  loadFixture,
  realFixturePath,
  setAreaFields,
  waitForPalette,
} from './helpers.js';

function swatches(page) {
  return page.locator('#palette-swatches .swatch');
}

async function swatchData(page) {
  return swatches(page).evaluateAll((buttons) =>
    buttons.map((button) => ({
      colour: button.dataset.colour,
      share: Number(button.dataset.share),
      label: button.getAttribute('aria-label'),
      disabled: button.disabled,
    })),
  );
}

/** Largest per-channel difference between two `#rrggbb` colours. */
function channelDistance(a, b) {
  const channels = (hex) =>
    [1, 3, 5].map((index) => Number.parseInt(hex.slice(index, index + 2), 16));
  const first = channels(a);
  const second = channels(b);
  return Math.max(
    Math.abs(first[0] - second[0]),
    Math.abs(first[1] - second[1]),
    Math.abs(first[2] - second[2]),
  );
}

/** The selected area's colour from the report, or null before a report exists. */
async function reportAreaColour(page) {
  const text = await page.locator('#report-json').textContent();
  if (!text) {
    return null;
  }
  try {
    return JSON.parse(text).areas?.[0]?.colour ?? null;
  } catch {
    return null;
  }
}

test('the parity fixture lists navy, pale and white with hand-computed shares', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await waitForPalette(page);

  const data = await swatchData(page);
  // 400x200 = 80,000 pixels. Each white rectangle is 60x20 = 1,200 pixels and
  // three of them cross the split, so each half loses 30x20x3 = 1,800 pixels.
  // Navy = pale = 40,000 - 1,800 = 38,200 (47.75%); white = 3,600 (4.5%).
  const expected = [
    { colour: '#1e3a5f', share: 0.4775 },
    { colour: '#b0b7c7', share: 0.4775 },
    { colour: '#ffffff', share: 0.045 },
  ];
  expect(data).toHaveLength(3);
  for (const item of expected) {
    const found = data.find((swatch) => swatch.colour === item.colour);
    expect(found, `missing swatch ${item.colour}: ${JSON.stringify(data)}`).toBeTruthy();
    expect(Math.abs(found.share - item.share)).toBeLessThanOrEqual(0.005);
  }
  expect(data[0].share).toBeGreaterThanOrEqual(data[1].share);
  expect(data[1].share).toBeGreaterThanOrEqual(data[2].share);

  expect(await page.locator('#palette-swatches').getAttribute('data-flat-graphic')).toBe(
    'true',
  );
  await expect(page.locator('#palette-photo-note')).toBeHidden();
});

test('swatches are disabled until an area is selected', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await waitForPalette(page);

  await expect(swatches(page)).toHaveCount(3);
  for (let index = 0; index < 3; index += 1) {
    await expect(swatches(page).nth(index)).toBeDisabled();
  }
  await expect(page.locator('#palette-hint')).toBeVisible();
  await expect(page.locator('#palette-hint')).toHaveText('Select an area to use a colour.');

  await addArea(page);
  for (let index = 0; index < 3; index += 1) {
    await expect(swatches(page).nth(index)).toBeEnabled();
  }
  await expect(page.locator('#palette-hint')).toBeHidden();
});

test('clicking a swatch sets the selected area colour and announces it', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await waitForPalette(page);

  const item = await addArea(page);
  await setAreaFields(item, { x: 0, y: 0, width: 200, height: 200, colour: '#1e3a5f' });
  await expect.poll(() => reportAreaColour(page)).toBe('#1e3a5f');

  const white = page.locator('#palette-swatches .swatch[data-colour="#ffffff"]');
  await expect(white).toBeEnabled();
  await white.click();

  await expect(item.locator('[data-field="colour"]')).toHaveValue('#ffffff');
  await expect.poll(() => reportAreaColour(page)).toBe('#ffffff');
  await expect(page.locator('#area-announcements')).toHaveText(
    'Area 1 colour set to #ffffff',
  );
  await expect(white).toBeFocused();
});

test('the real image palette is close to navy, pale and white', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');
  await page.setInputFiles('#file', realFixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 1080x1920');
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
  await waitForPalette(page);

  const data = await swatchData(page);
  for (const target of ['#1e3a5f', '#b0b7c7', '#ffffff']) {
    const found = data.find((swatch) => channelDistance(swatch.colour, target) <= 12);
    expect(found, `no swatch within 12 of ${target}: ${JSON.stringify(data)}`).toBeTruthy();
  }

  // The halves are 50 percent each minus the white text, so each is between 40
  // and 50 percent. The exact shares depend on the JPEG decoder and are not
  // asserted.
  const navy = data.find((swatch) => channelDistance(swatch.colour, '#1e3a5f') <= 12);
  const pale = data.find((swatch) => channelDistance(swatch.colour, '#b0b7c7') <= 12);
  expect(navy.share).toBeGreaterThanOrEqual(0.4);
  expect(navy.share).toBeLessThanOrEqual(0.5);
  expect(pale.share).toBeGreaterThanOrEqual(0.4);
  expect(pale.share).toBeLessThanOrEqual(0.5);

  expect(await page.locator('#palette-swatches').getAttribute('data-flat-graphic')).toBe(
    'true',
  );
});

test('a gradient is not a flat graphic and shows the photographic note', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await page.goto('/');
  await page.setInputFiles('#file', gradientFixturePath);
  await expect(page.locator('#image-status')).toContainText('Loaded 400x200');
  await waitForPalette(page);

  expect(await page.locator('#palette-swatches').getAttribute('data-flat-graphic')).toBe(
    'false',
  );
  await expect(page.locator('#palette-photo-note')).toBeVisible();
  await expect(page.locator('#palette-photo-note')).toHaveText(
    'This image looks photographic. Colour suggestions work best on flat graphics with solid-colour text.',
  );
  // The swatches stay visible; the note is advice, not a replacement.
  await expect(swatches(page).first()).toBeVisible();
});

test('each swatch names its colour and share for assistive technology', async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await loadFixture(page);
  await waitForPalette(page);

  const data = await swatchData(page);
  const navy = data.find((swatch) => swatch.colour === '#1e3a5f');
  expect(navy.label).toMatch(/^Use colour #1e3a5f, 47\.\d percent of the image$/);
  // The visible text carries the hex value and the share, not colour alone.
  const button = page.locator('#palette-swatches .swatch[data-colour="#1e3a5f"]');
  await expect(button.locator('.swatch-hex')).toHaveText('#1e3a5f');
  await expect(button.locator('.swatch-share')).toHaveText(/^47\.\d%$/);
});
