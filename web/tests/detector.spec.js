import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

import {
  repoRoot,
} from './helpers.js';

const CACHE_NAME = 'framecheck-detector-v1';
const MODEL_URLS = [
  '/vendor/ort.wasm.min.mjs',
  '/vendor/ort-wasm-simd-threaded.mjs',
  '/vendor/ort-wasm-simd-threaded.wasm',
  '/models/PP-OCRv6_tiny_det.onnx',
];
const photoContrast2 = path.join(
  repoRoot,
  'tests/corpus/real/photo-contrast-2.jpg',
);
const photoContrast2Areas = path.join(
  repoRoot,
  'tests/corpus/real/photo-contrast-2.jpg.areas.json',
);

function isModelRequest(url) {
  return MODEL_URLS.some((suffix) => url.endsWith(suffix));
}

async function cachedPaths(page) {
  return page.evaluate(async (cacheName) => {
    const cache = await caches.open(cacheName);
    const keys = await cache.keys();
    return keys.map((key) => new URL(key.url).pathname);
  }, CACHE_NAME);
}

async function openDownloadDialog(page) {
  await expect(page.locator('#detector-status')).toContainText('not downloaded');
  await page
    .getByRole('button', { name: 'Download text detection model' })
    .click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.locator('#detector-confirm-heading')).toBeFocused();
}

async function confirmDownload(page) {
  await page.getByRole('button', { name: 'Download', exact: true }).click();
}

async function downloadModel(page) {
  await openDownloadDialog(page);
  await confirmDownload(page);
  await expect(page.locator('#detector-status')).toContainText('ready', {
    timeout: 60_000,
  });
}

function intersectionOverUnion(a, b) {
  const x0 = Math.max(a.x, b.x);
  const y0 = Math.max(a.y, b.y);
  const x1 = Math.min(a.x + a.width, b.x + b.width);
  const y1 = Math.min(a.y + a.height, b.y + b.height);
  const intersection =
    Math.max(0, x1 - x0) * Math.max(0, y1 - y0);
  const union = a.width * a.height + b.width * b.height - intersection;
  return union > 0 ? intersection / union : 0;
}

test('no model file is requested before the user confirms the dialog', async ({
  page,
}) => {
  const modelRequests = [];
  page.on('request', (request) => {
    if (isModelRequest(request.url())) {
      modelRequests.push(request.url());
    }
  });

  await page.goto('/');
  await expect(page.locator('#detector-status')).toContainText(
    'not downloaded',
  );
  await openDownloadDialog(page);
  expect(modelRequests).toEqual([]);
});

test('the download shows progress, stores the files and survives a reload', async ({
  page,
}) => {
  const modelRequests = [];
  const assetRequests = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    if (isModelRequest(request.url())) {
      modelRequests.push(request.url());
    }
    if (
      url.pathname.startsWith('/vendor/') ||
      url.pathname.startsWith('/models/')
    ) {
      assetRequests.push(url.pathname);
    }
  });
  // Hold the model response so the downloading state is observable.
  await page.route('**/models/PP-OCRv6_tiny_det.onnx', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 800));
    await route.continue();
  });

  await page.goto('/');
  await openDownloadDialog(page);
  await confirmDownload(page);

  await expect(page.locator('#detector-progress')).toBeVisible();
  await expect(page.locator('#detector-status')).toContainText('Downloading');
  await expect(page.locator('#detector-status')).toContainText('ready', {
    timeout: 60_000,
  });
  await expect(
    page.getByRole('button', { name: 'Remove model' }),
  ).toBeEnabled();

  const cached = await cachedPaths(page);
  for (const url of MODEL_URLS) {
    expect(cached).toContain(url);
  }

  // A reload reads the cache and makes no model or runtime request at all.
  modelRequests.length = 0;
  assetRequests.length = 0;
  await page.reload();
  await expect(page.locator('#detector-status')).toContainText('ready');
  await expect(
    page.getByRole('button', { name: 'Remove model' }),
  ).toBeEnabled();
  expect(modelRequests).toEqual([]);
  expect(assetRequests).toEqual([]);
});

test('cancelling a download stores nothing and returns focus', async ({
  page,
}) => {
  await page.route('**/vendor/ort-wasm-simd-threaded.wasm', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 2000));
    try {
      await route.continue();
    } catch {
      // The page aborted the request when the download was cancelled.
    }
  });

  await page.goto('/');
  await openDownloadDialog(page);
  await confirmDownload(page);
  await expect(page.locator('#detector-progress')).toBeVisible();
  await expect(page.locator('#detector-status')).toContainText('Downloading');

  await page.getByRole('button', { name: 'Cancel download' }).click();
  await expect(page.locator('#detector-status')).toContainText(
    'Download cancelled',
  );
  await expect(
    page.getByRole('button', { name: 'Download text detection model' }),
  ).toBeFocused();

  const cached = await cachedPaths(page);
  expect(cached).toEqual([]);
});

const MANIFEST_ROUTE = '**/vendor/manifest.json';

/** Start a download whose current step is held, and wait for that step. */
async function startHeldDownload(page, held) {
  await openDownloadDialog(page);
  await confirmDownload(page);
  await expect(page.locator('#detector-progress')).toBeVisible();
  await held();
}

async function pressCancel(page) {
  await page.getByRole('button', { name: 'Cancel download' }).click();
}

async function expectCancelled(page) {
  await expect(page.locator('#detector-status')).toHaveText(
    'Text detection model not downloaded. ' +
      'Download cancelled; nothing was stored.',
  );
  await expect(page.locator('#detector-error')).toBeHidden();
  await expect(page.locator('#detector-error')).toBeEmpty();
  const button = page.getByRole('button', {
    name: 'Download text detection model',
  });
  await expect(button).toBeVisible();
  await expect(button).toBeFocused();
  expect(await cachedPaths(page)).toEqual([]);
}

/**
 * Answer matching requests with the headers and the first half of the body,
 * and never send the rest. A route can only fulfil a whole response, so the
 * request goes to a small local server instead. `armed` says when to start.
 */
async function holdBody(page, pattern, armed = () => true) {
  let body = null;
  const server = http.createServer((request, response) => {
    response.writeHead(200, {
      'Content-Type': 'application/octet-stream',
      'Content-Length': body.length,
    });
    response.write(body.subarray(0, Math.floor(body.length / 2)));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  await page.route(pattern, async (route) => {
    if (!armed()) {
      await route.continue();
      return;
    }
    body = await (await route.fetch()).body();
    const { pathname } = new URL(route.request().url());
    await route.continue({
      url: `http://127.0.0.1:${server.address().port}${pathname}`,
    });
  });
  return () => {
    server.closeAllConnections();
    server.close();
  };
}

/**
 * Hold calls to a browser method until `window.releaseHeld()`. `wait` resolves
 * once a call is held. `outcome` is what the held call then does.
 */
async function holdMethod(page, { owner, method, match = '', outcome }) {
  await page.addInitScript(
    ({ owner, method, match, outcome }) => {
      const prototype = window[owner].prototype;
      const original = prototype[method];
      const released = new Promise((resolve) => {
        window.releaseHeld = resolve;
      });
      prototype[method] = async function held(...args) {
        if (!String(args[0]).endsWith(match)) {
          return original.apply(this, args);
        }
        window.methodHeld = true;
        await released;
        if (outcome === 'wrong-digest') {
          return new ArrayBuffer(32);
        }
        if (outcome === 'quota') {
          throw new DOMException('Quota exceeded.', 'QuotaExceededError');
        }
        return original.apply(this, args);
      };
    },
    { owner, method, match, outcome },
  );
  return () =>
    page.waitForFunction(() => window.methodHeld === true, null, {
      timeout: 60_000,
    });
}

test('cancelling before the manifest answers is a cancellation', async ({
  page,
}) => {
  let armed = false;
  let release;
  const released = new Promise((resolve) => {
    release = resolve;
  });
  await page.route(MANIFEST_ROUTE, async (route) => {
    if (armed) {
      await released;
    }
    try {
      await route.continue();
    } catch {
      // The page aborted the request when the download was cancelled.
    }
  });
  await page.goto('/');
  await expect(page.locator('#detector-status')).toContainText('not downloaded');
  armed = true;
  const requested = page.waitForRequest(MANIFEST_ROUTE);
  await startHeldDownload(page, () => requested);
  await pressCancel(page);
  await expectCancelled(page);
  release();
});

test('cancelling while the manifest is being read is a cancellation', async ({
  page,
}) => {
  // Says when the page has the response and is reading its body. Cancelling
  // earlier would stop the request itself, which is the test above.
  await page.addInitScript(() => {
    const original = Response.prototype.json;
    window.manifestReads = 0;
    Response.prototype.json = function json() {
      window.manifestReads += 1;
      return original.call(this);
    };
  });
  let armed = false;
  const close = await holdBody(page, MANIFEST_ROUTE, () => armed);
  try {
    await page.goto('/');
    await expect(page.locator('#detector-status')).toContainText(
      'not downloaded',
    );
    armed = true;
    const reads = await page.evaluate(() => window.manifestReads);
    await startHeldDownload(page, () =>
      page.waitForFunction((before) => window.manifestReads > before, reads),
    );
    await pressCancel(page);
    await expectCancelled(page);
  } finally {
    close();
  }
});

test('cancelling part way through a model file is a cancellation', async ({
  page,
}) => {
  const close = await holdBody(page, '**/vendor/ort-wasm-simd-threaded.wasm');
  try {
    await page.goto('/');
    // Half of the 14.8 MB runtime has arrived, so its body is being read.
    await startHeldDownload(page, () =>
      expect
        .poll(() => page.locator('#detector-progress').evaluate((el) => el.value))
        .toBeGreaterThan(20),
    );
    await pressCancel(page);
    await expectCancelled(page);
  } finally {
    close();
  }
});

for (const { step, ...hold } of [
  {
    step: 'a file that does not match is being checked',
    owner: 'SubtleCrypto',
    method: 'digest',
    outcome: 'wrong-digest',
  },
  {
    step: 'the first file is being stored',
    owner: 'Cache',
    method: 'put',
  },
  {
    step: 'the last item is being stored',
    owner: 'Cache',
    method: 'put',
    match: 'manifest.json',
  },
  {
    step: 'storage is running out',
    owner: 'Cache',
    method: 'put',
    outcome: 'quota',
  },
]) {
  test(`cancelling while ${step} is a cancellation`, async ({ page }) => {
    const held = await holdMethod(page, hold);
    await page.goto('/');
    await startHeldDownload(page, held);
    await pressCancel(page);
    await page.evaluate(() => window.releaseHeld());
    await expectCancelled(page);
  });
}

test('a tampered file is rejected and nothing is stored', async ({ page }) => {
  await page.route('**/models/PP-OCRv6_tiny_det.onnx', async (route) => {
    const response = await route.fetch();
    const body = Buffer.from(await response.body());
    body[0] ^= 0xff;
    await route.fulfill({ response, body });
  });

  await page.goto('/');
  await openDownloadDialog(page);
  await confirmDownload(page);
  await expect(page.locator('#detector-status')).toContainText(
    'did not match the expected checksum',
    { timeout: 60_000 },
  );

  const cached = await cachedPaths(page);
  expect(cached).toEqual([]);
});

test('removing the model clears the cache and returns to not downloaded', async ({
  page,
}) => {
  await page.goto('/');
  await downloadModel(page);

  await page.getByRole('button', { name: 'Remove model' }).click();
  await expect(page.locator('#detector-status')).toContainText(
    'not downloaded',
  );
  await expect(page.locator('#detector-status')).toContainText('removed');

  const cached = await cachedPaths(page);
  expect(cached).toEqual([]);
});

test('without Cache Storage the model is only kept for the session', async ({
  page,
}) => {
  await page.addInitScript(() => {
    delete window.caches;
    if (typeof window.caches !== 'undefined') {
      Object.defineProperty(window, 'caches', {
        configurable: true,
        value: undefined,
      });
    }
  });

  await page.goto('/');
  await expect(page.locator('#detector-status')).toContainText(
    'not downloaded',
  );
  await expect(page.locator('#detector-status')).toContainText(
    'only be kept for this session',
  );

  await openDownloadDialog(page);
  await confirmDownload(page);
  await expect(page.locator('#detector-status')).toContainText('ready', {
    timeout: 60_000,
  });
  await expect(page.locator('#detector-status')).toContainText(
    'It will only be kept for this session.',
  );

  // Cache Storage really is unavailable in this page.
  expect(await page.evaluate(() => typeof caches)).toBe('undefined');

  // A same-origin page that still has Cache Storage sees nothing persisted.
  const probe = await page.context().newPage();
  await probe.goto('/vendor/manifest.json');
  const cacheNames = await probe.evaluate(async () => caches.keys());
  await probe.close();
  expect(cacheNames).toEqual([]);

  // The in-memory model is lost on reload, so nothing was persisted.
  await page.reload();
  await expect(page.locator('#detector-status')).toContainText(
    'not downloaded',
  );
});

test('a storage quota failure reports it and leaves no cache behind', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Cache.prototype.put = function put() {
      throw new DOMException(
        'The quota has been exceeded.',
        'QuotaExceededError',
      );
    };
  });

  await page.goto('/');
  await openDownloadDialog(page);
  await confirmDownload(page);
  await expect(page.locator('#detector-status')).toContainText(
    'There is not enough browser storage',
    { timeout: 60_000 },
  );

  // The failed download deleted the cache it had opened.
  expect(await page.evaluate((name) => caches.has(name), CACHE_NAME)).toBe(
    false,
  );

  // The stored model status is still not-downloaded.
  const status = await page.evaluate(async () => {
    const detector = await import('./detector.js');
    return detector.modelStatus();
  });
  expect(status.state).toBe('not-downloaded');
});

test('detectText finds a box for each labelled line on photo-contrast-2', async ({
  page,
}) => {
  const requests = [];
  page.on('request', (request) => requests.push(request.url()));

  await page.goto('/');
  await downloadModel(page);

  await page.setInputFiles('#file', photoContrast2);
  await expect(page.locator('#image-status')).toContainText('Loaded 1280x720');

  const result = await page.evaluate(async () => {
    const canvas = document.getElementById('interactive');
    const context = canvas.getContext('2d');
    const imageData = context.getImageData(0, 0, canvas.width, canvas.height);
    const detector = await import('./detector.js');
    return detector.detectText(imageData);
  });

  const labelled = JSON.parse(
    fs.readFileSync(photoContrast2Areas, 'utf8'),
  ).areas;
  expect(labelled.length).toBeGreaterThan(0);
  expect(result.boxes.length).toBeGreaterThan(0);
  for (const area of labelled) {
    const best = Math.max(
      ...result.boxes.map((box) => intersectionOverUnion(area, box)),
    );
    expect(
      best,
      `IoU for the labelled line at ${area.x},${area.y}`,
    ).toBeGreaterThanOrEqual(0.5);
  }

  for (const url of requests) {
    expect(new URL(url).origin).toBe('http://127.0.0.1:4173');
  }
});
