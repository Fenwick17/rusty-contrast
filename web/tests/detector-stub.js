// Test-only stub of `./detector.js`.
//
// Some states are hard to reach with the real model without a 16 MB download
// or a browser that lacks WebAssembly SIMD. The tests serve this module through
// `page.route` and set `window.__detectorStub` before the page loads. Nothing
// here is shipped: the production page always imports the real `detector.js`.

export const STUB_DETECTOR = `
const config = () => window.__detectorStub ?? {};

export function detectorSupport() {
  if (config().support === 'unsupported') {
    return {
      supported: false,
      sessionOnly: false,
      reason:
        'This browser does not support WebAssembly SIMD, which the text detection model needs.',
    };
  }
  return { supported: true, sessionOnly: false, reason: null };
}

let status = config().status ?? 'ready';

export async function modelStatus() {
  if (status === 'ready') {
    return {
      state: 'ready',
      bytes: 1000,
      sessionOnly: false,
      manifest: { files: [], totalBytes: 1000 },
    };
  }
  return { state: 'not-downloaded', sessionOnly: false };
}

export async function loadManifest() {
  return { files: [], totalBytes: 1000 };
}

export async function downloadModel({ onProgress } = {}) {
  onProgress?.({ received: 500, total: 1000, percent: 50 });
  onProgress?.({ received: 1000, total: 1000, percent: 100 });
  status = 'ready';
  return { state: 'ready', bytes: 1000, sessionOnly: false };
}

export async function removeModel() {
  status = 'not-downloaded';
  return modelStatus();
}

export async function detectText(source, width, height, options = {}) {
  window.__detectorStub.calls = (window.__detectorStub.calls ?? 0) + 1;
  if (Array.isArray(config().boxes)) {
    return { boxes: config().boxes, elapsedMs: 1 };
  }
  const mode = config().mode;
  if (mode === 'slow') {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        resolve({
          boxes: [{ x: 20, y: 20, width: 100, height: 30 }],
          elapsedMs: 1,
        });
      }, 5000);
      options.signal?.addEventListener('abort', () => {
        clearTimeout(timer);
        reject(
          Object.assign(new Error('Detection cancelled.'), { kind: 'aborted' }),
        );
      });
    });
  }
  if (mode === 'no-text') {
    return { boxes: [], elapsedMs: 1 };
  }
  if (mode === 'missing') {
    status = 'not-downloaded';
    throw Object.assign(
      new Error(
        'The model files are missing from browser storage. Download the model again.',
      ),
      { kind: 'missing' },
    );
  }
  if (mode === 'worker') {
    throw Object.assign(new Error('The text detection worker failed.'), {
      kind: 'worker',
    });
  }
  if (mode === 'input') {
    throw Object.assign(new Error('The image is too small to analyse.'), {
      kind: 'input',
    });
  }
  if (mode === 'boxes') {
    // Two non-overlapping halves, so Add all creates areas that the analysis
    // accepts. The real model's boxes are tested in detector.spec.js.
    const half = Math.floor(width / 2);
    return {
      boxes: [
        { x: 0, y: 0, width: half, height },
        { x: half, y: 0, width: width - half, height },
      ],
      elapsedMs: 1,
    };
  }
  return { boxes: [], elapsedMs: 1 };
}
`;

/**
 * Serve the stub and set its configuration before the page loads.
 *
 * `config` is `{ support, status, mode }`. `support` is `'ok'` (default) or
 * `'unsupported'`; `status` is `'ready'` (default) or `'not-downloaded'`;
 * `mode` is `'boxes'` (default), `'slow'`, `'no-text'`, `'missing'`,
 * `'worker'` or `'input'`.
 */
export async function useStubDetector(page, config = {}) {
  await page.addInitScript((value) => {
    window.__detectorStub = { ...value, calls: 0 };
  }, config);
  await page.route('**/detector.js', (route) =>
    route.fulfill({ contentType: 'text/javascript', body: STUB_DETECTOR }),
  );
}
