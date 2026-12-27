import { test, expect } from '@playwright/test';

import { addArea, loadFixture } from './helpers.js';

// Four device pixels to a CSS pixel, so a 1px line has pixels of its own.
test.use({ deviceScaleFactor: 4 });

const CHECKBOX = 'input[type="checkbox"]';
const MARGIN = 10;

/** WCAG 2.x contrast ratio of two [r, g, b] colours, worked out by hand. */
function contrast(a, b) {
  const luminance = (rgb) => {
    const [red, green, blue] = rgb.map((level) => {
      const share = level / 255;
      return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
  };
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

const rgb = (css) => css.match(/rgb\((\d+), (\d+), (\d+)\)/).slice(1).map(Number);

/** The checkboxes on the page, each made reachable if a dialog or section hides it. */
async function everyCheckbox(page) {
  const count = await page.locator(CHECKBOX).count();
  return Array.from({ length: count }, (_, index) => page.locator(CHECKBOX).nth(index));
}

async function reveal(checkbox) {
  await checkbox.evaluate((node) => {
    for (const dialog of document.querySelectorAll('dialog[open]')) {
      if (!dialog.contains(node)) dialog.close();
    }
    const dialog = node.closest('dialog:not([open])');
    dialog?.showModal();
    for (let at = node.parentElement; at; at = at.parentElement) {
      if (at.matches('details')) at.open = true;
    }
  });
  await expect(checkbox).toBeVisible();
}

/** Put the focus on it with the Tab key, and set its state with the Space key. */
async function focusByKeyboard(page, checkbox, checked) {
  await checkbox.focus();
  await page.keyboard.press('Shift+Tab');
  await expect(checkbox).not.toBeFocused();
  await page.keyboard.press('Tab');
  await expect(checkbox).toBeFocused();
  if ((await checkbox.isChecked()) !== checked) {
    await page.keyboard.press('Space');
  }
  await expect(checkbox).toBeChecked({ checked });
  await expect(checkbox).toBeFocused();
  expect(await checkbox.evaluate((node) => node.matches(':focus-visible'))).toBe(true);
}

/** The painted colours at points around the checkbox: [x, y] in CSS px from its corner. */
async function paintedColours(page, box, points) {
  const clip = {
    x: Math.floor(box.x) - MARGIN,
    y: Math.floor(box.y) - MARGIN,
    width: Math.ceil(box.width) + 2 * MARGIN + 1,
    height: Math.ceil(box.height) + 2 * MARGIN + 1,
  };
  const png = (await page.screenshot({ clip })).toString('base64');
  const pixels = points.map(([x, y]) => [
    Math.floor((box.x + x - clip.x) * 4),
    Math.floor((box.y + y - clip.y) * 4),
  ]);
  return page.evaluate(
    async ({ png, pixels }) => {
      const image = new Image();
      image.src = `data:image/png;base64,${png}`;
      await image.decode();
      const canvas = new OffscreenCanvas(image.width, image.height);
      const context = canvas.getContext('2d');
      context.drawImage(image, 0, 0);
      return pixels.map(([x, y]) => [...context.getImageData(x, y, 1, 1).data].slice(0, 3));
    },
    { png, pixels },
  );
}

/** A point `distance` outside the middle of each side. */
const around = ({ width, height }, distance) => [
  [-distance, height / 2],
  [width + distance, height / 2],
  [width / 2, -distance],
  [width / 2, height + distance],
];

const ringOf = (checkbox) =>
  checkbox.evaluate((node) => {
    const style = getComputedStyle(node);
    return {
      width: style.width,
      height: style.height,
      radius: style.borderRadius,
      outlineStyle: style.outlineStyle,
      outlineWidth: style.outlineWidth,
      outlineColour: style.outlineColor,
      outlineOffset: style.outlineOffset,
      boxShadow: style.boxShadow,
    };
  });

for (const colorScheme of ['light', 'dark']) {
  for (const width of [1440, 320]) {
    test(`every checkbox has the same clear focus ring, ${colorScheme}, ${width} px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme });
      await loadFixture(page);
      await addArea(page);
      // A checkbox under the pointer has other colours.
      await page.mouse.move(0, 0);
      const checkboxes = await everyCheckbox(page);
      // The two in the toolbar and the one in the area card, at least.
      expect(checkboxes.length).toBeGreaterThanOrEqual(3);

      const rings = [];
      for (const checkbox of checkboxes) {
        await reveal(checkbox);
        for (const checked of [false, true]) {
          await focusByKeyboard(page, checkbox, checked);
          const ring = await ringOf(checkbox);
          rings.push(ring);

          const offset = Number.parseFloat(ring.outlineOffset);
          const outline = Number.parseFloat(ring.outlineWidth);
          const spread = Number.parseFloat(ring.boxShadow.match(/0px 0px 0px (\d+)px/)[1]);
          const dark = rgb(ring.outlineColour);
          const light = rgb(ring.boxShadow);
          expect(ring.outlineStyle).toBe('solid');
          expect(outline).toBeGreaterThanOrEqual(2);
          expect(spread - offset - outline).toBeGreaterThanOrEqual(2);

          // The whole ring is inside the window.
          const box = await checkbox.boundingBox();
          const view = await page.evaluate(() => [
            document.documentElement.clientWidth,
            document.documentElement.clientHeight,
          ]);
          expect(box.x - spread).toBeGreaterThanOrEqual(0);
          expect(box.y - spread).toBeGreaterThanOrEqual(0);
          expect(box.x + box.width + spread).toBeLessThanOrEqual(view[0]);
          expect(box.y + box.height + spread).toBeLessThanOrEqual(view[1]);

          // Both tones are painted on all four sides, so nothing clips or covers them.
          const middleOfOutline = around(box, offset + outline / 2);
          const middleOfHalo = around(box, (offset + outline + spread) / 2);
          expect(await paintedColours(page, box, middleOfOutline)).toEqual(Array(4).fill(dark));
          expect(await paintedColours(page, box, middleOfHalo)).toEqual(Array(4).fill(light));

          const [border, fill, ...backgrounds] = await paintedColours(page, box, [
            [0.5, box.height / 2],
            [3, box.height / 2],
            ...around(box, spread + 1.5),
          ]);
          for (const neighbour of [border, fill, ...backgrounds]) {
            const best = Math.max(contrast(dark, neighbour), contrast(light, neighbour));
            expect(best, `ring next to rgb(${neighbour})`).toBeGreaterThanOrEqual(3);
          }
          expect(contrast(dark, light)).toBeGreaterThanOrEqual(3);

          // Without focus, its edge stands out from what is behind it.
          await checkbox.evaluate((node) => node.blur());
          const [edge, ...behind] = await paintedColours(page, box, [
            [0.5, box.height / 2],
            ...around(box, spread + 1.5),
          ]);
          for (const background of behind) {
            expect(contrast(edge, background), `edge rgb(${edge})`).toBeGreaterThanOrEqual(3);
          }
        }
      }
      for (const ring of rings) {
        expect(ring).toEqual(rings[0]);
      }
    });
  }
}

test('with forced colours every checkbox has a system outline and no halo', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' });
  await loadFixture(page);
  await addArea(page);
  const highlight = await page.evaluate(() => {
    const probe = document.createElement('p');
    probe.style.color = 'Highlight';
    document.body.append(probe);
    const { color } = getComputedStyle(probe);
    probe.remove();
    return color;
  });
  for (const checkbox of await everyCheckbox(page)) {
    await reveal(checkbox);
    await focusByKeyboard(page, checkbox, await checkbox.isChecked());
    expect(await ringOf(checkbox)).toMatchObject({
      outlineStyle: 'solid',
      outlineWidth: '2px',
      outlineColour: highlight,
      outlineOffset: '2px',
      boxShadow: 'none',
    });
  }
});
