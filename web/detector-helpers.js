// Pure helpers for the local text detection model.
//
// This module has no DOM, Worker, Cache Storage or WebAssembly dependencies, so
// `node --test` can import it directly. The browser-facing code lives in
// `detector.js` and `detector-worker.js`.

/**
 * The versioned Cache Storage cache that holds the model and its runtime.
 *
 * Keep this name although the app is now called Contrasty. Renaming it would
 * make everyone download the 16.7 MB again and leave the old copy on their
 * device, where the page's remove button could no longer reach it.
 */
export const DETECTOR_CACHE_NAME = 'framecheck-detector-v1';

/** The manifest URL, relative to the app origin. */
export const MANIFEST_URL = '/vendor/manifest.json';

/** The longer image side is capped at this many pixels before detection. */
export const DETECTOR_INPUT_CAP = 960;

/**
 * The documented compressed estimate for the whole download.
 *
 * `docs/DETECTOR-EVAL.md` measured 3,962,807 bytes with brotli for the runtime
 * and the model. The UI cannot know the transfer size the server will actually
 * negotiate, so it says "usually about 4 MB" rather than claiming a number.
 */
export const COMPRESSED_ESTIMATE_BYTES = 4_000_000;

/** A user-readable error with a machine-readable kind. */
export class DetectorError extends Error {
  constructor(kind, message) {
    super(message);
    this.name = 'DetectorError';
    this.kind = kind;
  }
}

/**
 * The whole-number percentage of `total` that `received` represents.
 *
 * Values are clamped to 0..100 and floored, so a partial byte never shows 100%.
 * A non-positive or non-finite total returns 0.
 */
export function progressPercent(received, total) {
  const totalValue = Number(total);
  const receivedValue = Number(received);
  if (!Number.isFinite(totalValue) || totalValue <= 0) {
    return 0;
  }
  if (!Number.isFinite(receivedValue) || receivedValue <= 0) {
    return 0;
  }
  return Math.min(100, Math.floor((receivedValue / totalValue) * 100));
}

/**
 * The nearest 25 percent milestone at or below `percent`.
 *
 * The status live region is only rewritten at 0, 25, 50, 75 and 100 percent so
 * a progress tick does not announce on every chunk.
 */
export function progressMilestone(percent) {
  const value = Number(percent);
  if (!Number.isFinite(value) || value <= 0) {
    return 0;
  }
  return Math.min(100, Math.floor(value / 25) * 25);
}

/** Format a byte count as decimal megabytes with one decimal place. */
export function formatMegabytes(bytes) {
  const value = Number(bytes);
  if (!Number.isFinite(value) || value <= 0) {
    return '0.0';
  }
  return (value / 1_000_000).toFixed(1);
}

/** The honest download size sentence shown in the dialog and the status. */
export function formatDownloadSize(totalBytes) {
  const compressed = Math.round(COMPRESSED_ESTIMATE_BYTES / 1_000_000);
  return (
    `up to ${formatMegabytes(totalBytes)} MB ` +
    `(usually about ${compressed} MB with compression)`
  );
}

/** The sum of the manifest's per-file byte counts. */
export function manifestTotalBytes(manifest) {
  if (!manifest || !Array.isArray(manifest.files)) {
    return 0;
  }
  return manifest.files.reduce((sum, file) => {
    const bytes = Number(file?.bytes);
    return Number.isFinite(bytes) && bytes > 0 ? sum + bytes : sum;
  }, 0);
}

/**
 * Whether `url` is a safe, origin-relative URL.
 *
 * A leading `/` alone is not enough: `//evil.example/a` is protocol-relative
 * and would be fetched cross-origin. Absolute URLs (anything with a scheme),
 * backslashes and non-strings are rejected before resolution.
 */
function isOriginRelativeUrl(url) {
  return (
    typeof url === 'string' &&
    url.startsWith('/') &&
    !url.startsWith('//') &&
    !url.includes('\\') &&
    !/^[a-z][a-z0-9+.-]*:/i.test(url)
  );
}

/**
 * Validate a manifest read from `/vendor/manifest.json`.
 *
 * Returns `{ ok: true, manifest }` or `{ ok: false, error }`. The four roles
 * the worker needs must each appear exactly once, every URL must be
 * origin-relative and resolve against `base` to that same origin, every size
 * must be a positive integer, every checksum must be 64 lowercase hex
 * characters, and `totalBytes` must equal the sum.
 */
export function validateManifest(value, base) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    return { ok: false, error: 'The model manifest is missing or not an object.' };
  }
  if (!Array.isArray(value.files) || value.files.length === 0) {
    return { ok: false, error: 'The model manifest has no files.' };
  }
  let baseOrigin;
  try {
    baseOrigin = new URL(base).origin;
  } catch {
    return { ok: false, error: 'The model manifest base origin is invalid.' };
  }
  const roles = new Set();
  for (const file of value.files) {
    if (!file || typeof file !== 'object' || Array.isArray(file)) {
      return { ok: false, error: 'A model manifest entry is not an object.' };
    }
    if (!isOriginRelativeUrl(file.url)) {
      return { ok: false, error: 'A model manifest entry has an invalid URL.' };
    }
    let resolved;
    try {
      resolved = new URL(file.url, baseOrigin);
    } catch {
      return { ok: false, error: 'A model manifest entry has an invalid URL.' };
    }
    if (resolved.origin !== baseOrigin) {
      return { ok: false, error: 'A model manifest entry has an invalid URL.' };
    }
    if (!Number.isInteger(file.bytes) || file.bytes <= 0) {
      return { ok: false, error: 'A model manifest entry has an invalid size.' };
    }
    if (typeof file.sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(file.sha256)) {
      return { ok: false, error: 'A model manifest entry has an invalid checksum.' };
    }
    if (typeof file.role !== 'string' || file.role.length === 0) {
      return { ok: false, error: 'A model manifest entry has no role.' };
    }
    if (roles.has(file.role)) {
      return { ok: false, error: `The model manifest repeats the ${file.role} file.` };
    }
    roles.add(file.role);
  }
  for (const role of ['runtime-main', 'runtime-loader', 'runtime-wasm', 'model']) {
    if (!roles.has(role)) {
      return { ok: false, error: `The model manifest is missing the ${role} file.` };
    }
  }
  const total = manifestTotalBytes(value);
  if (value.totalBytes !== total) {
    return {
      ok: false,
      error: 'The model manifest total does not match the sum of its files.',
    };
  }
  return { ok: true, manifest: value };
}

/**
 * Decide whether the browser can run the detector.
 *
 * `features` is `{ wasm, simd, worker, cacheStorage }`. Without Cache Storage
 * the model can still run, but it is only held for the session.
 */
export function supportDecision(features) {
  const { wasm, simd, worker, cacheStorage } = features ?? {};
  if (!wasm) {
    return {
      supported: false,
      sessionOnly: false,
      reason:
        'This browser does not support WebAssembly, which the text detection model needs.',
    };
  }
  if (!simd) {
    return {
      supported: false,
      sessionOnly: false,
      reason:
        'This browser does not support WebAssembly SIMD, which the text detection model needs.',
    };
  }
  if (!worker) {
    return {
      supported: false,
      sessionOnly: false,
      reason:
        'This browser does not support module Web Workers, which keep detection off the page.',
    };
  }
  if (!cacheStorage) {
    return {
      supported: true,
      sessionOnly: true,
      reason:
        'This browser cannot store the model, so it will only be kept for this session.',
    };
  }
  return { supported: true, sessionOnly: false, reason: null };
}

/**
 * Turn a download or detection failure into a user-readable message.
 *
 * The known kinds are mapped to plain language; anything unexpected keeps its
 * own message so it is not hidden.
 */
export function mapDownloadError(error) {
  const kind = error?.kind;
  switch (kind) {
    case 'network':
      return 'Could not download the text detection model. Check your connection and try again.';
    case 'hash':
      return 'The downloaded file did not match the expected checksum, so nothing was stored. Try again.';
    case 'quota':
      return 'There is not enough browser storage for the text detection model. Free some space or remove other site data, then try again.';
    case 'aborted':
      return 'Download cancelled. Nothing was stored.';
    case 'missing':
      return 'The model files are missing from browser storage. Download the model again.';
    case 'not-ready':
      return 'Download the text detection model before detecting text.';
    case 'worker':
      return 'The text detection worker failed. Try again.';
    case 'http':
    case 'unsupported':
    case 'input':
    case 'canvas':
      return error.message;
    default:
      break;
  }
  if (error?.name === 'AbortError') {
    return 'Download cancelled. Nothing was stored.';
  }
  if (error?.name === 'QuotaExceededError') {
    return 'There is not enough browser storage for the text detection model. Free some space or remove other site data, then try again.';
  }
  return error instanceof Error ? error.message : String(error);
}
