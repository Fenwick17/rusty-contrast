import { test, expect } from '@playwright/test';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { addArea, loadFixture, setAreaFields } from './helpers.js';

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../..',
);
const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'framecheck-dogfood-'));

test.afterAll(() => {
  fs.rmSync(tempDir, { recursive: true, force: true });
});

test('UI text colours pass our own flat-mode check at 4.5:1', async ({
  page,
}, testInfo) => {
  const figures = [];
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width: 1000, height: 900 });
    await loadFixture(page);

    const left = await addArea(page);
    await setAreaFields(left, {
      x: 0,
      y: 0,
      width: 200,
      height: 200,
      colour: '#ffffff',
    });
    const right = await addArea(page);
    await setAreaFields(right, {
      x: 200,
      y: 0,
      width: 200,
      height: 200,
      colour: '#ffffff',
    });
    await expect(page.locator('#status-badge')).toContainText('FAIL');
    await expect(page.locator('#area-list > li').nth(0).locator('.badge')).toContainText(
      'PASS',
    );
    await expect(page.locator('#area-list > li').nth(1).locator('.badge')).toContainText(
      'FAIL',
    );

    const pairs = [
      ['overall badge', '#status-badge'],
      ['pass badge', '#area-list > li:nth-child(1) .badge'],
      ['fail badge', '#area-list > li:nth-child(2) .badge'],
      ['add area button', '#add-area'],
      ['selected area button', '.area-item.selected .area-number'],
      ['status summary', '#status-summary'],
    ];

    for (const [name, selector] of pairs) {
      const ratio = await measurePair(page, colorScheme, name, selector);
      const figure = `${colorScheme} ${name}: ${ratio.toFixed(2)}:1`;
      figures.push(figure);
      testInfo.annotations.push({ type: 'contrast pair', description: figure });
      console.log(`dogfood ${figure}`);
      expect(
        ratio,
        `${colorScheme} ${name} must be at least 4.5:1`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  }
});

/** Screenshot an element and measure its text/background pair with the CLI. */
async function measurePair(page, colorScheme, name, selector) {
  const locator = page.locator(selector).first();
  await expect(locator).toBeVisible();

  const colour = await locator.evaluate(
    (element) => getComputedStyle(element).color,
  );
  const textColour = rgbToHex(colour);

  const slug = `${colorScheme}-${name}`.replace(/[^a-z0-9]+/gi, '-');
  const screenshotPath = path.join(tempDir, `${slug}.png`);
  await locator.screenshot({ path: screenshotPath, animations: 'disabled' });

  const image = fs.readFileSync(screenshotPath);
  const width = image.readUInt32BE(16);
  const height = image.readUInt32BE(20);
  // Measure the interior so borders and rounded corners cannot skew the pair.
  const inset = width > 8 && height > 8 ? 3 : 0;
  const area = `${inset},${inset},${Math.max(1, width - inset * 2)},${Math.max(
    1,
    height - inset * 2,
  )},${textColour}`;

  const result = spawnSync(
    'cargo',
    [
      'run',
      '-q',
      '-p',
      'framecheck-cli',
      '--',
      'contrast',
      '--image',
      screenshotPath,
      '--area',
      area,
      '--format',
      'json',
    ],
    { cwd: repoRoot, encoding: 'utf8' },
  );
  if (result.status !== 0 && result.status !== 1) {
    throw new Error(
      `CLI exited with ${result.status} for ${name} (${colorScheme}): ${
        result.stderr ?? result.error
      }`,
    );
  }
  const report = JSON.parse(result.stdout);
  return report.areas[0].median_ratio;
}

function rgbToHex(value) {
  const match = /rgba?\(([^)]+)\)/i.exec(value);
  if (!match) {
    throw new Error(`could not parse colour ${value}`);
  }
  const [red, green, blue] = match[1]
    .split(',')
    .slice(0, 3)
    .map((channel) => Math.round(Number(channel)));
  return `#${[red, green, blue]
    .map((channel) => channel.toString(16).padStart(2, '0'))
    .join('')}`;
}
