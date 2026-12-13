import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const read = (file) =>
  readFile(new URL(`../../${file}`, import.meta.url), 'utf8');

/** Every module `file` imports statically, at any depth. */
async function importsOf(file, found = new Set()) {
  const source = await read(file);
  for (const [, name] of source.matchAll(/^(?:import|export|\}) .*?from '\.\/(.+?)';$/gm)) {
    if (!found.has(name)) {
      found.add(name);
      await importsOf(name, found);
    }
  }
  return found;
}

test('index.html preloads exactly the modules main.js imports', async () => {
  const html = await read('index.html');
  const preloaded = [
    ...html.matchAll(/<link rel="modulepreload" href="\.\/(.+?)" \/>/g),
  ].map(([, name]) => name);
  assert.deepEqual(preloaded.sort(), [...(await importsOf('main.js'))].sort());
});

test('the page does not import the WASM bindings', async () => {
  for (const name of await importsOf('main.js')) {
    assert.ok(!name.startsWith('pkg/'), name);
  }
});
