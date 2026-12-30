import { readFileSync } from 'node:fs';

const CONFIG = new URL('../netlify.toml', import.meta.url);

/**
 * The headers Netlify sends with every file, read from the text of
 * `netlify.toml`, so the local server cannot drift from the live site.
 *
 * It reads only the one block this project uses: `[[headers]]` for `/*`, with a
 * `[headers.values]` table of one-line strings. Anything else is an error, so a
 * header is never dropped without a word.
 */
export function parseSiteHeaders(toml) {
  const headers = {};
  let section = '';
  let path = null;
  for (const [index, raw] of toml.split('\n').entries()) {
    const line = raw.trim();
    if (line === '' || line.startsWith('#')) {
      continue;
    }
    if (/^\[{1,2}[\w.-]+\]{1,2}$/.test(line)) {
      section = line;
      continue;
    }
    if (section !== '[[headers]]' && section !== '[headers.values]') {
      continue;
    }
    const match = /^([\w-]+) = "([^"\\]*)"$/.exec(line);
    if (!match) {
      throw new Error(`netlify.toml line ${index + 1}: cannot read this header`);
    }
    const [, name, value] = match;
    if (section === '[headers.values]') {
      if (name in headers) {
        throw new Error(`netlify.toml line ${index + 1}: ${name} is set twice`);
      }
      headers[name] = value;
    } else if (name !== 'for' || value !== '/*' || path !== null) {
      throw new Error(
        `netlify.toml line ${index + 1}: only one block, for "/*", is supported`,
      );
    } else {
      path = value;
    }
  }
  if (path === null || Object.keys(headers).length === 0) {
    throw new Error('netlify.toml has no headers for "/*"');
  }
  return headers;
}

export function siteHeaders() {
  return parseSiteHeaders(readFileSync(CONFIG, 'utf8'));
}
