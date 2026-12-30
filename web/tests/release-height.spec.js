// The room a lost result leaves in the card goes once no check is running and
// no result is coming. The control in use stays where it is on the screen.
//
// The image has black bars on white, 6 px wide and 30 px high, the first in the
// middle row at (40, 130). A 12 by 30 box is half bar, over the 40% limit, so its
// result has a long text above the colour field. An 8 by 30 box holds only the
// bar and its edge, so black leaves no background, and red matches nothing.

import { test, expect } from '@playwright/test';
import { AxeBuilder } from '@axe-core/playwright';

import { loadBars } from './bars.js';
import { setStubEstimate } from './estimate-stub.js';
import { addArea, saveScreenshot, screenshotSlug, setAreaFields } from './helpers.js';

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];
const LABEL = 'Checking this area…';
const HINT = 'Drag a handle on the image, or change the size in Position, size and angle.';
const NO_BACKGROUND =
  'Not checked: this area has no background left to compare with. Draw it larger.';
const NO_PIXELS = 'No pixels in this area match the text colour';
const TOO_MUCH = 'This colour covers 50.00% of the box';
const FIRST = { x: 20, y: 15, width: 360, height: 60 };
const TIGHT = { x: 37, y: 130, width: 12, height: 30 };
const FULL = { x: 39, y: 130, width: 8, height: 30 };
const BLACK = {
  colour: '#000000',
  confidence: 'high',
  score: 1,
  runner_up: 0,
  candidates: [{ colour: '#000000', score: 1 }],
};
/** One line of text is 1.5 times 15 px or more, so less than this is no gap. */
const ONE_LINE = 22;

const field = (item, name) => item.locator(`[data-field="${name}"]`);
const estimate = (item) => item.locator('[data-action="estimate"]');
const label = (page) => page.getByText(LABEL, { exact: true });

const CASES = [
  {
    name: 'no background left, colour typed',
    box: FULL,
    colour: '#ff0000',
    had: NO_PIXELS,
    control: (item) => field(item, 'colour'),
    lose: (item) => field(item, 'colour').fill('#000000'),
    reason: NO_BACKGROUND,
    hint: true,
    restore: (item) => field(item, 'colour').fill('#ff0000'),
  },
  {
    name: 'no background left, on a button',
    box: FULL,
    colour: '#ff0000',
    had: NO_PIXELS,
    control: estimate,
    lose: async (item) => {
      const page = item.page();
      await setStubEstimate(page, BLACK);
      await page.evaluate(() => {
        window.__delay = 1000;
      });
      await page.keyboard.press('Enter');
      // This note comes with the estimate, not with the loss of the result, and
      // moves the button down.
      await expect(item.locator('[data-role="colour-estimated"]')).toBeVisible();
      await watchControl(page);
    },
    reason: NO_BACKGROUND,
    hint: true,
  },
  {
    name: 'overlap',
    two: true,
    box: TIGHT,
    colour: '#000000',
    had: TOO_MUCH,
    control: (item) => field(item, 'y'),
    lose: (item) => field(item, 'y').fill('40'),
    reason: 'Not checked: Areas 1 and 2 overlap.',
    restore: (item) => field(item, 'y').fill('130'),
  },
];

/** An unfinished colour keeps the room: neither typing nor its error moves the card. */
const TYPED = {
  box: TIGHT,
  colour: '#000000',
  had: TOO_MUCH,
  control: (item) => field(item, 'colour'),
};

/** The case's area with its result, its control focused, at `block` or the page top. */
async function start(page, each, width, block) {
  await page.setViewportSize({ width, height: 900 });
  await loadBars(page);
  let item = await addArea(page);
  if (each.two) {
    await setAreaFields(item, { ...FIRST, colour: '#000000' });
    await expect(item.locator('.area-select .badge')).toHaveText('Pass');
    item = await addArea(page);
  }
  await setAreaFields(item, { ...each.box, colour: each.colour });
  // Once more: a place can be out of reach until the size has changed.
  await setAreaFields(item, { x: each.box.x, y: each.box.y });
  await expect(item.getByText(each.had).filter({ visible: true })).toHaveCount(1);
  await page.waitForTimeout(1300);
  await expect(item.getByText(each.had).filter({ visible: true })).toHaveCount(1);
  const control = each.control(item);
  await control.focus();
  if (block === 'top') {
    await page.evaluate(() => window.scrollTo(0, 0));
  } else {
    await control.evaluate((input) => input.scrollIntoView({ block: 'start' }));
  }
  await watchControl(page);
  return { item, control };
}

/** Note where the focused control is on the screen, in every frame from now on. */
async function watchControl(page) {
  await page.evaluate(() => {
    cancelAnimationFrame(window.__frame);
    const active = document.activeElement;
    window.__tops = [];
    const look = () => {
      window.__tops.push(
        document.activeElement === active ? active.getBoundingClientRect().top : NaN,
      );
      window.__frame = requestAnimationFrame(look);
    };
    look();
  });
}

/** The focused control kept the focus and its place in every frame. */
async function expectStill(page) {
  // At least two more frames, however quick the steps before this were.
  const tops = await page.evaluate(async () => {
    for (let frame = 0; frame < 2; frame += 1) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
    return window.__tops;
  });
  expect(tops.length).toBeGreaterThan(1);
  for (const top of tops) {
    expect(Math.abs(top - tops[0])).toBeLessThan(1);
  }
}

/** Empty height under the last text above "Text colour", and the figures' height. */
const room = (item) =>
  item.evaluate((card) => {
    const shown = [
      ...card.querySelectorAll('.area-select, :scope > p, [data-role="result"] > *'),
    ].filter((each) => !each.hidden && !each.classList.contains('area-waiting'));
    const bottom = Math.max(...shown.map((each) => each.getBoundingClientRect().bottom));
    return {
      above: card.querySelector('.area-controls').getBoundingClientRect().top - bottom,
      figures: card.querySelector('[data-role="figures"]').getBoundingClientRect().height,
    };
  });

/** The reason is shown once, between the row and "Text colour". */
async function expectReasonAbove(item, { reason, hint }) {
  const text = item.getByText(reason, { exact: true }).filter({ visible: true });
  await expect(text).toHaveCount(1);
  const last = hint ? item.getByText(HINT, { exact: true }).filter({ visible: true }) : text;
  await expect(last).toHaveCount(1);
  const row = await item.locator('.area-select').boundingBox();
  const own = await text.boundingBox();
  const end = await last.boundingBox();
  const controls = await item.locator('.area-controls').boundingBox();
  expect(own.y).toBeGreaterThanOrEqual(row.y + row.height - 0.5);
  expect(end.y + end.height).toBeLessThanOrEqual(controls.y + 0.5);
}

async function expectNoViolations(page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  expect(violations).toEqual([]);
}

test.afterEach(async ({ page }, testInfo) => {
  await saveScreenshot(page, screenshotSlug(testInfo));
});

for (const width of [1440, 320]) {
  for (const each of CASES) {
    test(`${each.name}: the room is released at ${width}px`, async ({ page }) => {
      const { item, control } = await start(page, each, width, 'start');
      await each.lose(item);
      await expectReasonAbove(item, each);
      await expect.poll(async () => (await room(item)).above).toBeLessThan(ONE_LINE);
      expect((await room(item)).figures).toBe(0);
      await expect(label(page)).toHaveCount(0);
      await expect(control).toBeFocused();
      await expectStill(page);
      await expectNoViolations(page);

      if (each.restore) {
        await watchControl(page);
        await each.restore(item);
        await expect(item.getByText(each.had).filter({ visible: true })).toHaveCount(1);
        await expect(item.getByText(each.reason).filter({ visible: true })).toHaveCount(0);
        await expect(control).toBeFocused();
        await expectStill(page);
      }
    });

    // Nothing is left to scroll there, so room can stay, under the reason.
    test(`${each.name}: at the top of the page the reason is above and nothing moves at ${width}px`, async ({
      page,
    }) => {
      const { item, control } = await start(page, each, width, 'top');
      const before = await item.evaluate((card) => card.getBoundingClientRect().height);
      const box = await control.boundingBox();
      const inView = box.y + box.height <= 900;
      await each.lose(item);
      await expectReasonAbove(item, each);
      await expect.poll(async () => (await room(item)).figures).toBe(0);
      await page.waitForTimeout(600);
      expect((await room(item)).figures).toBe(0);
      await expect(control).toBeFocused();
      // Playwright scrolls to a control below the window before it types.
      if (inView) {
        await expectStill(page);
      }
      if (!each.hint) {
        const after = await item.evaluate((card) => card.getBoundingClientRect().height);
        expect(after).toBeLessThan(before);
      }
      await expectNoViolations(page);
    });
  }

  test(`the room is held while a check runs, and while a colour is typed, at ${width}px`, async ({ page }) => {
    const { item } = await start(page, TYPED, width, 'start');
    const places = () =>
      item.evaluate((card) => {
        const top = card.getBoundingClientRect().top;
        return ['.area-controls', '.area-position'].map(
          (part) => card.querySelector(part).getBoundingClientRect().top - top,
        );
      });
    const before = await places();
    await page.evaluate(() => {
      window.__delay = 5000;
    });
    await field(item, 'colour').fill('#010101');
    await expect(item.locator('.area-select .badge')).toHaveText('Not run', { timeout: 3000 });
    await expect(label(page)).toHaveCount(2);
    (await places()).forEach((top, at) =>
      expect(Math.abs(top - before[at])).toBeLessThan(1),
    );

    // An unfinished colour while the check of the last one still runs.
    await field(item, 'colour').fill('#12');
    await expect(label(page)).toHaveCount(0);
    const still = async () =>
      (await places()).forEach((top, at) =>
        expect(Math.abs(top - before[at])).toBeLessThan(1),
      );
    await still();
    // The check ends without a result for what is typed now.
    await page.waitForTimeout(6000);
    await still();
    await field(item, 'colour').press('Enter');
    await expect(item.getByText('Not checked: the colour is not valid.')).toHaveCount(2);
    await still();
    await expect(field(item, 'colour')).toBeFocused();
    await expectStill(page);
    await expectNoViolations(page);

    // It goes when the area is closed.
    await item.locator('.area-select').click();
    await expect
      .poll(() => item.locator('.area-select').evaluate((row) => row.style.minHeight))
      .toBe('');
  });
}
