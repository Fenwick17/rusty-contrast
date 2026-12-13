import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';

import { findButton, repoRoot } from './helpers.js';

// Measure the app's classical flat-graphic check on every corpus image.
//
// This is a measurement, not a pass/fail gate: it loads each image through the
// page's file input and calls the same `propose_areas` WASM entry point that
// "Search without the model" uses, then writes a Markdown table to
// `target/web-test/corpus-classification.md`. The table in
// `docs/DETECTOR-EVAL.md` is copied from that output, never hand-written.

const CORPUS_DIRS = [
  { name: 'real', dir: path.join(repoRoot, 'tests/corpus/real') },
  { name: 'synthetic', dir: path.join(repoRoot, 'tests/corpus/synthetic') },
];

function imageFiles(dir) {
  return fs
    .readdirSync(dir)
    .filter((name) => /\.(png|jpe?g)$/i.test(name))
    .sort();
}

/** Read the `file` and `tags` fields from the corpus manifest. */
function parseCorpusToml(text) {
  const entries = new Map();
  for (const block of text.split('[[image]]').slice(1)) {
    const file = block.match(/file\s*=\s*"([^"]+)"/)?.[1];
    const tagsMatch = block.match(/tags\s*=\s*\[([^\]]*)\]/);
    const tags = tagsMatch
      ? [...tagsMatch[1].matchAll(/"([^"]+)"/g)].map((match) => match[1])
      : [];
    if (file) {
      entries.set(file, tags);
    }
  }
  return entries;
}

test('the classical check classifies every corpus image', async ({ page }) => {
  test.setTimeout(180_000);
  await page.goto('/');

  const rows = [];
  let firstImage = true;
  for (const { name: corpus, dir } of CORPUS_DIRS) {
    for (const file of imageFiles(dir)) {
      await page.setInputFiles('#file', path.join(dir, file));
      await expect(page.locator('#image-status')).toContainText(file);
      if (firstImage) {
        // The find button only enables once the image and the WASM module are
        // both ready.
        await expect(
          findButton(page),
        ).toBeEnabled();
        firstImage = false;
      }

      const detection = await page.evaluate(async () => {
        const canvas = document.getElementById('interactive');
        const context = canvas.getContext('2d');
        const imageData = context.getImageData(
          0,
          0,
          canvas.width,
          canvas.height,
        );
        const wasm = await import('./pkg/framecheck_wasm.js');
        // The page runs the module in a worker, so load it here as well.
        await wasm.default();
        return JSON.parse(
          wasm.propose_areas(
            imageData.data,
            canvas.width,
            canvas.height,
            JSON.stringify({}),
          ),
        );
      });

      rows.push({
        corpus,
        file,
        kind: detection.flat_graphic ? 'flat graphic' : 'photographic',
        proposals: detection.proposals.length,
      });
    }
  }

  const table = [
    '| Image | Corpus | Classical check | Proposals |',
    '| --- | --- | --- | --- |',
    ...rows.map(
      (row) =>
        `| \`${row.file}\` | ${row.corpus} | ${row.kind} | ${row.proposals} |`,
    ),
  ].join('\n');

  const realTags = parseCorpusToml(
    fs.readFileSync(path.join(repoRoot, 'tests/corpus/corpus.toml'), 'utf8'),
  );
  const isPhoto = (row) => {
    const tags = realTags.get(row.file);
    // The manifest is the source of truth; the filename prefix covers images
    // added to the folder before they were added to the manifest.
    return tags ? tags.includes('photo') : row.file.startsWith('photo-');
  };
  const misclassified = rows.filter(
    (row) =>
      row.corpus === 'real' && isPhoto(row) && row.kind === 'flat graphic',
  );

  const report = [
    table,
    '',
    'Real photos the classical check calls a flat graphic:',
    ...(misclassified.length > 0
      ? misclassified.map((row) => `- \`${row.file}\``)
      : ['- none']),
  ].join('\n');

  fs.mkdirSync(path.join(repoRoot, 'target/web-test'), { recursive: true });
  fs.writeFileSync(
    path.join(repoRoot, 'target/web-test/corpus-classification.md'),
    `${report}\n`,
  );
  console.log(report);

  const expected = CORPUS_DIRS.reduce(
    (total, { dir }) => total + imageFiles(dir).length,
    0,
  );
  expect(rows).toHaveLength(expected);
});
