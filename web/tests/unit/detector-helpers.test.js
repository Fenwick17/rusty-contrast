import test from 'node:test';
import assert from 'node:assert/strict';

import {
  DetectorError,
  formatDownloadSize,
  formatMegabytes,
  manifestTotalBytes,
  mapDownloadError,
  progressMilestone,
  progressPercent,
  supportDecision,
  validateManifest,
} from '../../detector-helpers.js';

const SHA = 'a'.repeat(64);
const BASE = 'https://example.test';

function manifest(overrides = {}) {
  return {
    version: 1,
    files: [
      { role: 'runtime-main', url: '/vendor/main.mjs', bytes: 10, sha256: SHA },
      { role: 'runtime-loader', url: '/vendor/loader.mjs', bytes: 20, sha256: SHA },
      { role: 'runtime-wasm', url: '/vendor/runtime.wasm', bytes: 30, sha256: SHA },
      { role: 'model', url: '/models/model.onnx', bytes: 40, sha256: SHA },
    ],
    totalBytes: 100,
    ...overrides,
  };
}

test('progressPercent floors and clamps', () => {
  assert.equal(progressPercent(0, 100), 0);
  assert.equal(progressPercent(25, 100), 25);
  assert.equal(progressPercent(50, 100), 50);
  assert.equal(progressPercent(75, 100), 75);
  assert.equal(progressPercent(100, 100), 100);
  assert.equal(progressPercent(150, 100), 100);
  // 1 / 3 = 33.33 percent, floored to 33.
  assert.equal(progressPercent(1, 3), 33);
  // 2 / 3 = 66.66 percent, floored to 66.
  assert.equal(progressPercent(2, 3), 66);
  assert.equal(progressPercent(0, 0), 0);
  assert.equal(progressPercent(5, 0), 0);
  assert.equal(progressPercent(-1, 100), 0);
  assert.equal(progressPercent(50, -100), 0);
  assert.equal(progressPercent(Number.NaN, 100), 0);
});

test('progressMilestone reports 0, 25, 50, 75 and 100', () => {
  assert.equal(progressMilestone(0), 0);
  assert.equal(progressMilestone(12), 0);
  assert.equal(progressMilestone(25), 25);
  assert.equal(progressMilestone(49), 25);
  assert.equal(progressMilestone(50), 50);
  assert.equal(progressMilestone(74), 50);
  assert.equal(progressMilestone(75), 75);
  assert.equal(progressMilestone(99), 75);
  assert.equal(progressMilestone(100), 100);
  assert.equal(progressMilestone(-5), 0);
  assert.equal(progressMilestone(Number.NaN), 0);
});

test('formatMegabytes uses decimal megabytes with one decimal place', () => {
  assert.equal(formatMegabytes(16_707_905), '16.7');
  assert.equal(formatMegabytes(3_962_807), '4.0');
  assert.equal(formatMegabytes(1_000_000), '1.0');
  assert.equal(formatMegabytes(999_999), '1.0');
  assert.equal(formatMegabytes(0), '0.0');
  assert.equal(formatMegabytes(-5), '0.0');
});

test('formatDownloadSize states the raw total and the compressed estimate', () => {
  assert.equal(
    formatDownloadSize(16_707_905),
    'up to 16.7 MB (usually about 4 MB with compression)',
  );
});

test('manifestTotalBytes sums the file sizes', () => {
  assert.equal(manifestTotalBytes({ files: [{ bytes: 10 }, { bytes: 20 }] }), 30);
  assert.equal(manifestTotalBytes({ files: [] }), 0);
  assert.equal(manifestTotalBytes(null), 0);
  assert.equal(manifestTotalBytes({ files: [{ bytes: -1 }, { bytes: 5 }] }), 5);
});

test('validateManifest accepts a complete manifest', () => {
  const result = validateManifest(manifest(), BASE);
  assert.equal(result.ok, true);
  assert.equal(result.manifest.totalBytes, 100);
});

test('validateManifest only accepts same-origin relative URLs', () => {
  function withModelUrl(url) {
    const value = manifest();
    value.files = value.files.map((file) =>
      file.role === 'model' ? { ...file, url } : file,
    );
    return value;
  }

  assert.equal(validateManifest(withModelUrl('/models/a.onnx'), BASE).ok, true);
  for (const url of [
    '//evil.example/a.wasm',
    '/\\evil.example/a',
    'https://evil.example/a',
    'http://localhost/a',
    '../a',
    '',
  ]) {
    assert.equal(
      validateManifest(withModelUrl(url), BASE).ok,
      false,
      `expected ${JSON.stringify(url)} to be rejected`,
    );
  }
  assert.equal(validateManifest(withModelUrl(42), BASE).ok, false);
});

test('validateManifest rejects malformed manifests', () => {
  assert.equal(validateManifest(null, BASE).ok, false);
  assert.equal(validateManifest([], BASE).ok, false);
  assert.equal(validateManifest({ files: [] }, BASE).ok, false);
  assert.equal(
    validateManifest(manifest({ files: [{ role: 'model', url: 'model.onnx', bytes: 1, sha256: SHA }] }), BASE).ok,
    false,
  );
  assert.equal(
    validateManifest(manifest({ files: [{ role: 'model', url: '/m', bytes: 0, sha256: SHA }] }), BASE).ok,
    false,
  );
  assert.equal(
    validateManifest(manifest({ files: [{ role: 'model', url: '/m', bytes: 1, sha256: 'xyz' }] }), BASE).ok,
    false,
  );
  assert.equal(
    validateManifest(manifest({ files: [{ url: '/m', bytes: 1, sha256: SHA }] }), BASE).ok,
    false,
  );
  assert.equal(validateManifest(manifest({ totalBytes: 99 }), BASE).ok, false);
});

test('validateManifest requires each role exactly once', () => {
  const missing = manifest();
  missing.files = missing.files.filter((file) => file.role !== 'model');
  missing.totalBytes = 60;
  const missingResult = validateManifest(missing, BASE);
  assert.equal(missingResult.ok, false);
  assert.match(missingResult.error, /model/);

  const repeated = manifest();
  repeated.files.push({ ...repeated.files[0] });
  repeated.totalBytes = 110;
  const repeatedResult = validateManifest(repeated, BASE);
  assert.equal(repeatedResult.ok, false);
  assert.match(repeatedResult.error, /repeats/);
});

test('supportDecision explains each unsupported feature', () => {
  const all = { wasm: true, simd: true, worker: true, cacheStorage: true };
  assert.deepEqual(supportDecision(all), {
    supported: true,
    sessionOnly: false,
    reason: null,
  });

  const noWasm = supportDecision({ ...all, wasm: false });
  assert.equal(noWasm.supported, false);
  assert.match(noWasm.reason, /WebAssembly/);

  const noSimd = supportDecision({ ...all, simd: false });
  assert.equal(noSimd.supported, false);
  assert.match(noSimd.reason, /SIMD/);

  const noWorker = supportDecision({ ...all, worker: false });
  assert.equal(noWorker.supported, false);
  assert.match(noWorker.reason, /Worker/);

  const noCache = supportDecision({ ...all, cacheStorage: false });
  assert.equal(noCache.supported, true);
  assert.equal(noCache.sessionOnly, true);
  assert.match(noCache.reason, /session/);
});

test('mapDownloadError turns known failures into plain language', () => {
  assert.match(
    mapDownloadError(new DetectorError('network', 'ignored')),
    /Check your connection/,
  );
  assert.match(
    mapDownloadError(new DetectorError('hash', 'ignored')),
    /did not match the expected checksum, so nothing was stored/,
  );
  assert.match(
    mapDownloadError(new DetectorError('quota', 'ignored')),
    /not enough browser storage/,
  );
  assert.match(
    mapDownloadError(new DetectorError('aborted', 'ignored')),
    /Download cancelled. Nothing was stored/,
  );
  assert.equal(
    mapDownloadError(new DetectorError('http', 'The server returned 500.')),
    'The server returned 500.',
  );
  assert.match(
    mapDownloadError({ name: 'AbortError' }),
    /Download cancelled/,
  );
  assert.match(
    mapDownloadError({ name: 'QuotaExceededError' }),
    /not enough browser storage/,
  );
  assert.equal(mapDownloadError(new Error('boom')), 'boom');
  assert.equal(mapDownloadError('plain'), 'plain');
});
