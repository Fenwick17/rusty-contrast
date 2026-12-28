// The two "Add area" buttons and what happens after a click.
//
// Expected boxes are worked out by hand. On a 400x200 image a new area is 30% of
// the width by 15% of the height, 120x30, in the first free place from the top
// left, tried every 60 px across and 15 px down.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { useStubDetector } from './detector-stub.js';
import {
  areaItem,
  canvasAreas,
  findStatus,
  findButton,
  findText,
  loadImage,
  saveScreenshot,
  screenshotSlug,
  textRowsFixturePath,
  waitForChecks,
} from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const PROMPT =
  'Check the boxes. If text was missed, add an area and move it over the text. Delete any box that is not text, or it will count in the result.';
const NO_ROOM =
  'No free space for a new area. Delete a box or make one smaller, then try again.';
const added = (number) =>
  `Area ${number} added. Drag it over the text, or move it with the arrow keys.`;

const FIRST = { x: 0, y: 0, width: 120, height: 30 };
const SECOND = { x: 120, y: 0, width: 120, height: 30 };
// It starts at y 30, so the first place at the top left stays free.
const FOUND = { x: 40, y: 30, width: 122, height: 24 };
const WHOLE = { x: 0, y: 0, width: 400, height: 200 };

const headerButton = (page) => page.locator('#add-area');
const promptButton = (page) => page.locator('#add-area-prompt');
const areaBox = (page, number) =>
  page.getByRole('group', { name: new RegExp(`^Area ${number}, x`) });
const announced = (page) => page.locator('#area-announcements');
const noRoom = (page) => page.locator('#no-room');

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

async function load(page, boxes = [FOUND], more = {}) {
  await useStubDetector(page, { status: 'ready', boxes, ...more });
  await loadImage(page, textRowsFixturePath, '400x200');
}

async function expectNoViolations(page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
}

/** The new area is selected, open, in view, focused and announced. */
async function expectAdded(page, number) {
  await expect(page.locator('#area-list > li')).toHaveCount(number);
  await expect(areaItem(page, number - 1).locator('.area-select')).toHaveAttribute(
    'aria-expanded',
    'true',
  );
  await expect(areaItem(page, number - 1).locator('.area-body')).toBeVisible();
  await expect(areaBox(page, number)).toBeFocused();
  await expect(areaBox(page, number)).toBeInViewport({ ratio: 1 });
  await expect(announced(page)).toHaveText(added(number));
}

test('both buttons have the same name and description', async ({ page }) => {
  await load(page);
  await expect(promptButton(page)).toBeHidden();
  await findText(page);
  await expect(page.locator('#missing-text p').first()).toHaveText(PROMPT, {
    useInnerText: true,
  });
  await expect(page.getByRole('button', { name: 'Add area', exact: true })).toHaveCount(2);
  for (const button of [headerButton(page), promptButton(page)]) {
    await expect(button).toHaveAccessibleName('Add area');
    await expect(button).toHaveAccessibleDescription(
      'Adds a box to the image for you to move over the text.',
    );
  }
});

for (const [where, button] of [
  ['header', headerButton],
  ['prompt', promptButton],
]) {
  test(`the ${where} button opens, focuses and announces the new area`, async ({ page }) => {
    await load(page);
    await findText(page);
    await button(page).click();
    await expectAdded(page, 2);
    expect((await canvasAreas(page))[1]).toMatchObject(FIRST);
  });
}

test('two clicks before any search add two areas that do not overlap', async ({ page }) => {
  await load(page);
  await expectNoViolations(page);
  await headerButton(page).click();
  await expectAdded(page, 1);
  await headerButton(page).click();
  await expectAdded(page, 2);
  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject(FIRST);
  expect(areas[1]).toMatchObject(SECOND);
  await waitForChecks(page);
  await expect(page.locator('#error')).toBeEmpty();
});

test('two clicks after a search add two areas that do not overlap', async ({ page }) => {
  await load(page);
  await findText(page);
  await expectNoViolations(page);
  await promptButton(page).click();
  await expectAdded(page, 2);
  await promptButton(page).click();
  await expectAdded(page, 3);
  const areas = await canvasAreas(page);
  expect(areas[0]).toMatchObject(FOUND);
  expect(areas[1]).toMatchObject(FIRST);
  expect(areas[2]).toMatchObject(SECOND);
  await expectNoViolations(page);
});

test('the new box is scrolled into view on a small window', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 400 });
  await load(page);
  await findText(page);
  // The image is above the window when the prompt is at its top.
  await page
    .locator('#missing-text')
    .evaluate((element) => element.scrollIntoView({ block: 'start' }));
  await expect(page.locator('#interactive')).not.toBeInViewport();
  await promptButton(page).click();
  await expectAdded(page, 2);
  // The handles at its corners are 24 px, centred on them, so 12 px stick out.
  const box = await areaBox(page, 2).boundingBox();
  expect(box.y).toBeGreaterThanOrEqual(12);

  // It can be dragged as the message says. On a screen this small the handles
  // cover most of it; the widest gap is in the right half. The image is 288 px
  // wide here, so 72 px on the screen are 100 image px.
  const from = { x: box.x + box.width * 0.75, y: box.y + box.height / 2 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 72, from.y + 72, { steps: 4 });
  await page.mouse.up();
  const moved = (await canvasAreas(page))[1];
  expect(moved).toMatchObject({ width: 120, height: 30 });
  expect(Math.abs(moved.x - 100)).toBeLessThanOrEqual(1);
  expect(Math.abs(moved.y - 100)).toBeLessThanOrEqual(1);
});

test('with no free space nothing is added and the page says what to do', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await load(page, [WHOLE]);
  await findText(page);
  await expect(noRoom(page)).toBeHidden();
  for (const button of [headerButton(page), promptButton(page)]) {
    await button.focus();
    await page.keyboard.press('Enter');
    await expect(noRoom(page)).toHaveText(NO_ROOM);
    await expect(noRoom(page)).toBeInViewport({ ratio: 1 });
    await expect(announced(page)).toHaveText(NO_ROOM);
    await expect(button).toBeFocused();
    await expect(page.locator('#area-list > li')).toHaveCount(1);
  }
  await waitForChecks(page);
  await expect(noRoom(page)).toBeVisible();
  await expectNoViolations(page);

  // Making the box smaller makes room, so the message goes and a click works.
  await areaBox(page, 1).focus();
  await page.locator('#step-size').evaluate((select) => {
    select.value = '50';
  });
  await page.keyboard.press('Shift+ArrowUp');
  await expect(noRoom(page)).toBeHidden();
  await promptButton(page).click();
  await expectAdded(page, 2);
  // The box is 150 high now. The first row that is free starts at y 150.
  expect((await canvasAreas(page))[1]).toMatchObject({ ...FIRST, y: 150 });
});

test('the keyboard alone adds, moves, resizes and deletes an area', async ({ page }) => {
  await load(page);
  await findText(page);
  await promptButton(page).focus();
  await page.keyboard.press('Enter');
  await expectAdded(page, 2);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(areaBox(page, 2)).toBeFocused();
  expect((await canvasAreas(page))[1]).toMatchObject({ x: 1, y: 0, width: 121, height: 30 });
  // The estimate and the check that follow do not take the focus.
  await waitForChecks(page);
  await expect(areaBox(page, 2)).toBeFocused();
  await page.keyboard.press('Delete');
  await expect(headerButton(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await expectAdded(page, 2);
});

test('a search that ends leaves the box the user is moving alone', async ({ page }) => {
  await useStubDetector(page, { status: 'ready', mode: 'slow' });
  await loadImage(page, textRowsFixturePath, '400x200');
  await findButton(page).click();
  await expect(page.getByRole('button', { name: 'Cancel detection' })).toBeFocused();
  await headerButton(page).click();
  await expectAdded(page, 1);
  // The line that the stub finds is at (20, 20), so move out of its way:
  // three steps of 50 to the right.
  await page.locator('#step-size').evaluate((select) => {
    select.value = '50';
  });
  for (let press = 0; press < 3; press += 1) {
    await page.keyboard.press('ArrowRight');
  }
  await expect(findStatus(page)).toHaveText(/^Found 1 line of text/);
  await expect(page.locator('#area-list > li')).toHaveCount(2);
  await waitForChecks(page);
  await expect(areaBox(page, 1)).toBeFocused();
  await expect(areaItem(page, 0).locator('.area-select')).toHaveAttribute(
    'aria-expanded',
    'true',
  );
});
