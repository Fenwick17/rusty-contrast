import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { siteHeaders } from './site-headers.mjs';

// `node web/serve.mjs dist` serves the built site instead of the sources.
const root = process.argv[2]
  ? resolve(process.argv[2]) + sep
  : fileURLToPath(new URL('.', import.meta.url));
const port = Number(process.env.PORT ?? 8080);

// The live site's headers. Read once: restart the server after a change.
const headers = siteHeaders();

const contentTypes = {
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.heic': 'image/heic',
  '.json': 'application/json; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.onnx': 'application/octet-stream',
  '.png': 'image/png',
  '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm',
  '.webp': 'image/webp',
  '.woff2': 'font/woff2',
};

const server = createServer(async (request, response) => {
  try {
    const url = new URL(
      request.url ?? '/',
      `http://${request.headers.host ?? 'localhost'}`,
    );
    let pathname = decodeURIComponent(url.pathname);
    if (pathname === '/') {
      pathname = '/index.html';
    }
    const filePath = resolve(root, `.${pathname}`);
    if (!filePath.startsWith(root)) {
      response.writeHead(403, {
        ...headers,
        'Content-Type': 'text/plain; charset=utf-8',
      });
      response.end('Forbidden');
      return;
    }
    const body = await readFile(filePath);
    response.writeHead(200, {
      ...headers,
      'Cache-Control': 'no-store',
      'Content-Type':
        contentTypes[extname(filePath).toLowerCase()] ??
        'application/octet-stream',
    });
    response.end(body);
  } catch {
    await sendNotFound(response);
  }
});

/** Like the live site: the 404 page, whatever the unknown path is. */
async function sendNotFound(response) {
  const body = await readFile(resolve(root, '404.html')).catch(() => 'Not found');
  response.writeHead(404, {
    ...headers,
    'Cache-Control': 'no-store',
    'Content-Type':
      typeof body === 'string'
        ? 'text/plain; charset=utf-8'
        : 'text/html; charset=utf-8',
  });
  response.end(body);
}

server.on('error', (error) => {
  console.error(`Could not start the web server on port ${port}: ${error.message}`);
  process.exitCode = 1;
});

server.listen(port, '127.0.0.1', () => {
  console.log(`Serving ${root} at http://127.0.0.1:${port}/`);
});
