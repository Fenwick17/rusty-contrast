import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const webRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../..',
);
const manifestPath = path.join(webRoot, 'vendor/manifest.json');

const MODEL_SHA256 =
  '193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8';
const MODEL_BYTES = 1_780_590;

function sha256(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

test('the build-time manifest matches the served files', () => {
  assert.ok(
    existsSync(manifestPath),
    'web/vendor/manifest.json is missing; run `cargo web` or `cargo web-test` to generate it',
  );
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  assert.equal(manifest.version, 1);
  assert.ok(Array.isArray(manifest.files));
  assert.equal(manifest.files.length, 4);

  let total = 0;
  for (const file of manifest.files) {
    const local = path.join(webRoot, file.url.replace(/^\//, ''));
    const bytes = readFileSync(local);
    assert.equal(bytes.length, file.bytes, `${file.url} byte count`);
    assert.equal(sha256(bytes), file.sha256, `${file.url} SHA-256`);
    total += file.bytes;
  }
  assert.equal(manifest.totalBytes, total);
  // The honest raw total from docs/DETECTOR-EVAL.md.
  assert.equal(total, 16_707_905);
});

test('the committed model has the pinned size and checksum', () => {
  const model = readFileSync(
    path.join(webRoot, 'models/PP-OCRv6_tiny_det.onnx'),
  );
  assert.equal(model.length, MODEL_BYTES);
  assert.equal(sha256(model), MODEL_SHA256);
});
