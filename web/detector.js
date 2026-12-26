// The local text detection model: support checks, download, storage and
// detection.
//
// Everything here runs on the device. The model and the onnxruntime-web files
// are served from this app's own origin and stored in Cache Storage; no image
// or anything derived from it is ever sent anywhere. The heavy inference runs
// in `detector-worker.js`, and the steps around it in `core-worker.js`, so the
// page never blocks.
//
// The pure helpers live in `detector-helpers.js` and are covered by
// `node --test`. This module needs a browser.

import { callCore } from './core-client.js';
import {
  DETECTOR_CACHE_NAME,
  DETECTOR_INPUT_CAP,
  DetectorError,
  MANIFEST_URL,
  manifestTotalBytes,
  progressPercent,
  supportDecision,
  validateManifest,
} from './detector-helpers.js';

// The exact WebAssembly SIMD probe onnxruntime-web uses. A browser that
// validates this module can run the detector's WASM build.
const SIMD_PROBE = new Uint8Array([
  0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 3, 2, 1, 0, 10, 30, 1, 28, 0,
  65, 0, 253, 15, 253, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 253,
  186, 1, 26, 11,
]);

let moduleWorkerCache = null;
let sessionManifest = null;
let sessionFiles = null;
let worker = null;
let workerHasFiles = false;

/**
 * Whether the browser can run the detector.
 *
 * Returns `{ supported, sessionOnly, reason }`. When Cache Storage is missing
 * the model can still run, but it is only held for the session.
 */
export function detectorSupport() {
  const wasm =
    typeof WebAssembly === 'object' && typeof WebAssembly.validate === 'function';
  let simd = false;
  if (wasm) {
    try {
      simd = WebAssembly.validate(SIMD_PROBE);
    } catch {
      simd = false;
    }
  }
  return supportDecision({
    wasm,
    simd,
    worker: moduleWorkerSupported(),
    cacheStorage: typeof caches !== 'undefined',
  });
}

function moduleWorkerSupported() {
  if (moduleWorkerCache !== null) {
    return moduleWorkerCache;
  }
  if (
    typeof Worker !== 'function' ||
    typeof Blob !== 'function' ||
    typeof URL?.createObjectURL !== 'function'
  ) {
    moduleWorkerCache = false;
    return moduleWorkerCache;
  }
  let url = null;
  let probe = null;
  try {
    url = URL.createObjectURL(
      new Blob(['export {};'], { type: 'text/javascript' }),
    );
    probe = new Worker(url, { type: 'module' });
    moduleWorkerCache = true;
  } catch {
    moduleWorkerCache = false;
  } finally {
    probe?.terminate();
    if (url) {
      URL.revokeObjectURL(url);
    }
  }
  return moduleWorkerCache;
}

/**
 * The stored model status.
 *
 * Returns `{ state: 'not-downloaded' }` or
 * `{ state: 'ready', bytes, sessionOnly, manifest }`. The size and manifest
 * come from the cache, so a reload does not fetch anything.
 */
export async function modelStatus() {
  if (typeof caches === 'undefined') {
    if (sessionManifest) {
      return {
        state: 'ready',
        bytes: manifestTotalBytes(sessionManifest),
        sessionOnly: true,
        manifest: sessionManifest,
      };
    }
    return { state: 'not-downloaded', sessionOnly: true };
  }
  const cache = await caches.open(DETECTOR_CACHE_NAME);
  const response = await cache.match(MANIFEST_URL);
  if (!response) {
    return { state: 'not-downloaded', sessionOnly: false };
  }
  let value;
  try {
    value = await response.json();
  } catch {
    return { state: 'not-downloaded', sessionOnly: false };
  }
  const result = validateManifest(value, location.origin);
  if (!result.ok) {
    return { state: 'not-downloaded', sessionOnly: false };
  }
  return {
    state: 'ready',
    bytes: manifestTotalBytes(result.manifest),
    sessionOnly: false,
    manifest: result.manifest,
  };
}

/** Fetch and validate the build-time manifest. */
export async function loadManifest(signal) {
  return fetchManifest(signal);
}

/**
 * Download every manifest file, verify each SHA-256, then store them.
 *
 * Nothing is stored until every file verifies. Aborting at any step, up to the
 * last write, leaves nothing stored and is reported as a cancellation, whatever
 * the interrupted step itself threw. `onProgress` receives
 * `{ received, total, percent }` against the manifest's raw sizes.
 */
export async function downloadModel(options = {}) {
  try {
    return await downloadAndStore(options);
  } catch (error) {
    throwIfAborted(options.signal, 'Download cancelled. Nothing was stored.');
    throw error;
  }
}

async function downloadAndStore({ onProgress, signal }) {
  const support = detectorSupport();
  if (!support.supported) {
    throw new DetectorError('unsupported', support.reason);
  }
  throwIfAborted(signal, 'Download cancelled. Nothing was stored.');
  const manifest = await fetchManifest(signal);
  const total = manifestTotalBytes(manifest);
  const verified = [];
  let receivedTotal = 0;
  for (const file of manifest.files) {
    throwIfAborted(signal, 'Download cancelled. Nothing was stored.');
    const response = await fetchFile(file.url, signal);
    const buffer = await readResponse(
      response,
      file.bytes,
      (received) => {
        const receivedNow = receivedTotal + received;
        onProgress?.({
          received: receivedNow,
          total,
          percent: progressPercent(receivedNow, total),
        });
      },
      signal,
    );
    const digest = await sha256Hex(buffer);
    if (digest !== file.sha256) {
      throw new DetectorError(
        'hash',
        'The downloaded file did not match the expected checksum, so nothing was stored. Try again.',
      );
    }
    verified.push({ role: file.role, url: file.url, buffer });
    receivedTotal += file.bytes;
    onProgress?.({
      received: receivedTotal,
      total,
      percent: progressPercent(receivedTotal, total),
    });
  }
  throwIfAborted(signal, 'Download cancelled. Nothing was stored.');

  if (support.sessionOnly) {
    sessionManifest = manifest;
    sessionFiles = verified;
    return { state: 'ready', bytes: total, sessionOnly: true };
  }

  const cache = await caches.open(DETECTOR_CACHE_NAME);
  try {
    for (const file of verified) {
      throwIfAborted(signal, 'Download cancelled. Nothing was stored.');
      await cache.put(
        file.url,
        new Response(file.buffer, {
          headers: { 'Content-Type': contentTypeFor(file.url) },
        }),
      );
    }
    throwIfAborted(signal, 'Download cancelled. Nothing was stored.');
    await cache.put(
      MANIFEST_URL,
      new Response(JSON.stringify(manifest), {
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    throwIfAborted(signal, 'Download cancelled. Nothing was stored.');
  } catch (error) {
    await caches.delete(DETECTOR_CACHE_NAME);
    if (error?.name === 'QuotaExceededError') {
      throw new DetectorError(
        'quota',
        'There is not enough browser storage for the text detection model. Free some space or remove other site data, then try again.',
      );
    }
    throw error;
  }
  sessionManifest = manifest;
  sessionFiles = null;
  return { state: 'ready', bytes: total, sessionOnly: false };
}

/** Delete the stored model and return the new status. */
export async function removeModel() {
  sessionManifest = null;
  sessionFiles = null;
  if (typeof caches !== 'undefined') {
    await caches.delete(DETECTOR_CACHE_NAME);
  }
  return modelStatus();
}

/**
 * Detect text lines in an image.
 *
 * `source` is the canvas or `ImageBitmap` the page already holds, with its
 * width and height in image pixels. The older `detectText(imageData, options)`
 * form still works: when `width` is omitted or is the options object, the
 * source's own width and height are used.
 *
 * The main thread resizes the source to the detector input size. The core worker
 * prepares the NCHW tensor, the detector worker returns the probability map, and
 * the core post-process turns that into boxes in original image pixels. Returns `{ boxes, elapsedMs }`.
 */
export async function detectText(source, width, height, options = {}) {
  // Backwards-compatible call: detectText(imageData, { signal, onProgress }).
  if (width && typeof width === 'object') {
    options = width;
    width = undefined;
    height = undefined;
  }
  const { signal, onProgress } = options;
  const sourceWidth = width ?? source?.width;
  const sourceHeight = height ?? source?.height;
  if (!sourceWidth || !sourceHeight) {
    throw new DetectorError('input', 'The image is too small to analyse.');
  }
  const support = detectorSupport();
  if (!support.supported) {
    throw new DetectorError('unsupported', support.reason);
  }
  const status = await modelStatus();
  if (status.state !== 'ready') {
    throw new DetectorError(
      'not-ready',
      'Download the text detection model before detecting text.',
    );
  }
  throwIfAborted(signal, 'Detection cancelled.');
  const manifest = sessionManifest ?? status.manifest;
  const [targetWidth, targetHeight] = await callCore(
    'detectorInputSize',
    sourceWidth,
    sourceHeight,
    DETECTOR_INPUT_CAP,
  );
  if (!targetWidth || !targetHeight) {
    throw new DetectorError('input', 'The image is too small to analyse.');
  }
  onProgress?.({ phase: 'prepare' });
  const rgba = await resizeToDetectorInput(source, targetWidth, targetHeight);
  const input = await callCore(
    'prepareDetectorInput',
    rgba,
    targetWidth,
    targetHeight,
  );
  throwIfAborted(signal, 'Detection cancelled.');
  const files = workerHasFiles ? null : await readStoredFiles(manifest);
  const currentWorker = ensureWorker();
  onProgress?.({ phase: 'run' });
  const result = await runInWorker(currentWorker, {
    files,
    input,
    width: targetWidth,
    height: targetHeight,
    signal,
  });
  workerHasFiles = true;
  const boxes = await callCore(
    'detectorBoxes',
    result.map,
    result.mapWidth,
    result.mapHeight,
    sourceWidth,
    sourceHeight,
  );
  return { boxes, elapsedMs: result.elapsedMs };
}

async function fetchManifest(signal) {
  let response;
  try {
    response = await fetch(MANIFEST_URL, { signal, cache: 'no-store' });
  } catch (error) {
    if (isAbort(error)) {
      throw new DetectorError('aborted', 'Download cancelled. Nothing was stored.');
    }
    throw new DetectorError(
      'network',
      'Could not download the text detection model. Check your connection and try again.',
    );
  }
  if (!response.ok) {
    throw new DetectorError(
      'http',
      `The server returned ${response.status} while downloading the model. Try again later.`,
    );
  }
  let value;
  try {
    value = await response.json();
  } catch {
    throw new DetectorError(
      'http',
      'The model manifest could not be read. Try again later.',
    );
  }
  const result = validateManifest(value, location.origin);
  if (!result.ok) {
    throw new DetectorError('http', result.error);
  }
  return result.manifest;
}

async function fetchFile(url, signal) {
  let response;
  try {
    response = await fetch(url, { signal, cache: 'no-store' });
  } catch (error) {
    if (isAbort(error)) {
      throw new DetectorError('aborted', 'Download cancelled. Nothing was stored.');
    }
    throw new DetectorError(
      'network',
      'Could not download the text detection model. Check your connection and try again.',
    );
  }
  if (!response.ok) {
    throw new DetectorError(
      'http',
      `The server returned ${response.status} while downloading ${url}. Try again later.`,
    );
  }
  return response;
}

async function readResponse(response, expectedBytes, onChunk, signal) {
  const reader = response.body?.getReader();
  if (!reader) {
    const buffer = await response.arrayBuffer();
    if (buffer.byteLength !== expectedBytes) {
      throw new DetectorError(
        'hash',
        'The downloaded file did not match the expected checksum, so nothing was stored. Try again.',
      );
    }
    onChunk(buffer.byteLength);
    return buffer;
  }
  const chunks = [];
  let received = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) {
        break;
      }
      if (signal?.aborted) {
        await reader.cancel();
        throw new DetectorError('aborted', 'Download cancelled. Nothing was stored.');
      }
      chunks.push(value);
      received += value.byteLength;
      onChunk(received);
    }
  } catch (error) {
    if (isAbort(error)) {
      throw new DetectorError('aborted', 'Download cancelled. Nothing was stored.');
    }
    throw error;
  }
  if (received !== expectedBytes) {
    throw new DetectorError(
      'hash',
      'The downloaded file did not match the expected checksum, so nothing was stored. Try again.',
    );
  }
  const buffer = new Uint8Array(received);
  let offset = 0;
  for (const chunk of chunks) {
    buffer.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return buffer.buffer;
}

async function sha256Hex(buffer) {
  const digest = await crypto.subtle.digest('SHA-256', buffer);
  return Array.from(new Uint8Array(digest), (byte) =>
    byte.toString(16).padStart(2, '0'),
  ).join('');
}

async function readStoredFiles(manifest) {
  if (sessionFiles) {
    return sessionFiles;
  }
  if (typeof caches === 'undefined') {
    throw new DetectorError(
      'missing',
      'The model files are missing from browser storage. Download the model again.',
    );
  }
  const cache = await caches.open(DETECTOR_CACHE_NAME);
  const files = [];
  for (const file of manifest.files) {
    const response = await cache.match(file.url);
    if (!response) {
      throw new DetectorError(
        'missing',
        'The model files are missing from browser storage. Download the model again.',
      );
    }
    files.push({ role: file.role, buffer: await response.arrayBuffer() });
  }
  return files;
}

async function resizeToDetectorInput(source, width, height) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) {
    throw new DetectorError(
      'canvas',
      'The browser did not provide a 2D canvas context.',
    );
  }
  // A canvas or ImageBitmap is drawn straight to the small detector canvas, so
  // a large photo is never copied into a full-size ImageData first. The older
  // ImageData path is kept for callers that still pass one.
  let bitmap = null;
  try {
    if (isImageData(source)) {
      bitmap = await createImageBitmap(source);
      context.drawImage(bitmap, 0, 0, width, height);
    } else {
      context.drawImage(source, 0, 0, width, height);
    }
  } finally {
    bitmap?.close?.();
  }
  const resized = context.getImageData(0, 0, width, height);
  return new Uint8Array(
    resized.data.buffer,
    resized.data.byteOffset,
    resized.data.byteLength,
  );
}

function isImageData(value) {
  return typeof ImageData !== 'undefined' && value instanceof ImageData;
}

function ensureWorker() {
  if (!worker) {
    worker = new Worker(new URL('./detector-worker.js', import.meta.url), {
      type: 'module',
    });
    workerHasFiles = false;
  }
  return worker;
}

function resetWorker() {
  if (worker) {
    worker.terminate();
    worker = null;
  }
  workerHasFiles = false;
}

function runInWorker(target, { files, input, width, height, signal }) {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      reject(new DetectorError('aborted', 'Detection cancelled.'));
      return;
    }
    const onAbort = () => {
      cleanup();
      resetWorker();
      reject(new DetectorError('aborted', 'Detection cancelled.'));
    };
    const onMessage = (event) => {
      const message = event.data;
      if (message?.type === 'result') {
        cleanup();
        resolve(message);
      } else if (message?.type === 'error') {
        cleanup();
        resetWorker();
        reject(
          new DetectorError(
            'worker',
            message.message || 'The text detection worker failed.',
          ),
        );
      }
    };
    const onError = (event) => {
      cleanup();
      resetWorker();
      reject(
        new DetectorError(
          'worker',
          event.message || 'The text detection worker failed.',
        ),
      );
    };
    function cleanup() {
      signal?.removeEventListener('abort', onAbort);
      target.removeEventListener('message', onMessage);
      target.removeEventListener('error', onError);
    }
    signal?.addEventListener('abort', onAbort, { once: true });
    target.addEventListener('message', onMessage);
    target.addEventListener('error', onError);
    const transfer = [input.buffer];
    if (files) {
      for (const file of files) {
        transfer.push(file.buffer);
      }
    }
    target.postMessage(
      { type: 'run', files, input: input.buffer, width, height },
      transfer,
    );
  });
}

function contentTypeFor(url) {
  if (url.endsWith('.wasm')) {
    return 'application/wasm';
  }
  if (url.endsWith('.mjs') || url.endsWith('.js')) {
    return 'text/javascript';
  }
  return 'application/octet-stream';
}

function throwIfAborted(signal, message) {
  if (signal?.aborted) {
    throw new DetectorError('aborted', message);
  }
}

function isAbort(error) {
  return error?.name === 'AbortError' || error?.kind === 'aborted';
}
