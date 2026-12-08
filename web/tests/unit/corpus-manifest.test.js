import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// The real corpus folder is the source of truth. Every image in it must have an
// entry in both manifests, otherwise the detector evaluation silently drops the
// image (corpus.toml) or the colour evaluation fails late (colours.toml).
//
// This test exists because the evaluation's own loader only enforced the
// colours.toml side: a missing corpus.toml entry became an `untagged` image
// instead of an error, so the two people images were skipped by the model
// without any test failing.

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../..',
);
const realDir = path.join(repoRoot, 'tests/corpus/real');

/** Image file names in `tests/corpus/real/`, sorted. */
function realImages() {
  return readdirSync(realDir)
    .filter((name) => /\.(png|jpe?g)$/i.test(name))
    .sort();
}

/** The `file` values of every `[[image]]` block in a corpus manifest. */
function manifestFiles(name) {
  const text = readFileSync(path.join(repoRoot, 'tests/corpus', name), 'utf8');
  return text
    .split('[[image]]')
    .slice(1)
    .map((block) => block.match(/file\s*=\s*"([^"]+)"/)?.[1])
    .filter(Boolean);
}

function missingFrom(manifest, images) {
  const listed = new Set(manifestFiles(manifest));
  return images.filter((image) => !listed.has(image));
}

test('every real image has a corpus.toml entry', () => {
  const missing = missingFrom('corpus.toml', realImages());
  assert.deepEqual(
    missing,
    [],
    `tests/corpus/real/ images with no tests/corpus/corpus.toml entry: ${missing.join(', ')}`,
  );
});

test('every real image has a colours.toml entry', () => {
  const missing = missingFrom('colours.toml', realImages());
  assert.deepEqual(
    missing,
    [],
    `tests/corpus/real/ images with no tests/corpus/colours.toml entry: ${missing.join(', ')}`,
  );
});
