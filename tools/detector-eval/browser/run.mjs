// Measure onnxruntime-web in headless Chromium with Playwright.
//
// This is development tooling. It serves the local model files and a local raw
// RGB input over loopback HTTP, so no image data leaves the machine. It records
// the runtime and model download sizes, then times a cold inference and a set
// of warm inferences for paddle-tiny and paddle-small at the 960 px cap.
//
// Usage (from the repository root, after `cargo eval-detect` has written its
// paddle inputs):
//   cd tools/detector-eval && npm install && npx playwright install chromium
//   node browser/run.mjs
//
// Writes target/detector-eval/browser-runtime.json.

import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "../../..");
const tools = path.join(repoRoot, "tools/detector-eval");
const dist = path.join(tools, "node_modules/onnxruntime-web/dist");
const modelsDir = path.join(tools, "models");
const outputDir = path.join(repoRoot, "target/detector-eval");
const inputDir = path.join(outputDir, "paddle-input/paddle-tiny");

const MODELS = [
  { name: "paddle-tiny", file: "paddle-tiny-det.onnx" },
  { name: "paddle-small", file: "paddle-small-det.onnx" },
];
const WARM_RUNS = 5;

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".onnx": "application/octet-stream",
  ".rgb": "application/octet-stream",
  ".json": "application/json; charset=utf-8",
};

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  if (sorted.length === 0) return 0;
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[middle]
    : (sorted[middle - 1] + sorted[middle]) / 2;
}

function loadInput() {
  const manifestPath = path.join(inputDir, "manifest.json");
  if (fs.existsSync(manifestPath)) {
    const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    const entry =
      manifest.images.find((image) => image.name === "photo-contrast-1.jpg") ??
      manifest.images[0];
    const rgb = fs.readFileSync(entry.rgb);
    return {
      width: entry.width,
      height: entry.height,
      rgb,
      source: `${path.relative(repoRoot, entry.rgb)} (960 px cap)`,
    };
  }
  // Fallback: a deterministic 960x544 input so the timing can still run.
  const width = 960;
  const height = 544;
  const rgb = Buffer.alloc(width * height * 3);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const offset = (y * width + x) * 3;
      rgb[offset] = (x * 255) / width;
      rgb[offset + 1] = (y * 255) / height;
      rgb[offset + 2] = ((x + y) * 255) / (width + height);
    }
  }
  return { width, height, rgb, source: "deterministic gradient (eval inputs missing)" };
}

function serveFile(response, filePath, record, pathname) {
  const stat = fs.statSync(filePath);
  const extension = path.extname(filePath).toLowerCase();
  record(pathname, stat.size);
  response.writeHead(200, {
    "Content-Type": MIME[extension] ?? "application/octet-stream",
    "Content-Length": stat.size,
    "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Embedder-Policy": "require-corp",
  });
  fs.createReadStream(filePath).pipe(response);
}

function startServer(input, served) {
  return new Promise((resolve) => {
    const record = (pathname, bytes) => served.push({ pathname, bytes });
    const server = http.createServer((request, response) => {
      const url = new URL(request.url, "http://127.0.0.1");
      const pathname = decodeURIComponent(url.pathname);
      if (pathname === "/" || pathname === "/index.html") {
        return serveFile(response, path.join(here, "index.html"), record, pathname);
      }
      if (pathname === "/input.json") {
        const body = JSON.stringify({ width: input.width, height: input.height });
        record(pathname, Buffer.byteLength(body));
        response.writeHead(200, {
          "Content-Type": MIME[".json"],
          "Content-Length": Buffer.byteLength(body),
          "Cross-Origin-Opener-Policy": "same-origin",
          "Cross-Origin-Embedder-Policy": "require-corp",
        });
        return response.end(body);
      }
      if (pathname === "/input.rgb") {
        record(pathname, input.rgb.length);
        response.writeHead(200, {
          "Content-Type": MIME[".rgb"],
          "Content-Length": input.rgb.length,
          "Cross-Origin-Opener-Policy": "same-origin",
          "Cross-Origin-Embedder-Policy": "require-corp",
        });
        return response.end(input.rgb);
      }
      if (pathname.startsWith("/ort/")) {
        return serveFile(
          response,
          path.join(dist, pathname.slice("/ort/".length)),
          record,
          pathname,
        );
      }
      if (pathname.startsWith("/model/")) {
        return serveFile(
          response,
          path.join(modelsDir, pathname.slice("/model/".length)),
          record,
          pathname,
        );
      }
      response.writeHead(404, { "Content-Type": "text/plain" });
      response.end("not found");
    });
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      resolve({ server, base: `http://127.0.0.1:${port}` });
    });
  });
}

async function main() {
  const input = loadInput();
  const served = [];
  const { server, base } = await startServer(input, served);
  const browser = await chromium.launch({
    headless: true,
    args: ["--no-sandbox", "--disable-dev-shm-usage"],
  });
  const page = await browser.newPage();

  await page.goto(base, { waitUntil: "load" });
  await page.waitForFunction(() => window.__ready === true, null, { timeout: 120_000 });

  const results = [];
  for (const model of MODELS) {
    const modelPath = path.join(modelsDir, model.file);
    if (!fs.existsSync(modelPath)) {
      results.push({ name: model.name, error: `missing ${modelPath}` });
      continue;
    }
    const before = served.length;
    const modelUrl = `/model/${model.file}`;
    const timing = await page.evaluate(
      ([url, runs]) => window.runModel(url, runs),
      [modelUrl, WARM_RUNS],
    );
    const modelServed = served
      .slice(before)
      .filter((entry) => entry.pathname.endsWith(".onnx"));
    const modelBytes =
      modelServed.reduce((sum, entry) => sum + entry.bytes, 0) ||
      fs.statSync(modelPath).size;
    results.push({
      name: model.name,
      model_bytes: fs.statSync(modelPath).size,
      model_download_bytes: modelBytes,
      input: `${timing.width}x${timing.height}`,
      session_create_ms: timing.createMs,
      cold_ms: timing.coldMs,
      warm_ms: timing.warm,
      warm_median_ms: median(timing.warm),
    });
  }

  // The WASM glue and binary are fetched lazily on the first session, so
  // compute the runtime download after the model runs.
  const uniqueServed = (predicate) => {
    const seen = new Map();
    for (const entry of served) {
      if (predicate(entry.pathname)) seen.set(entry.pathname, entry.bytes);
    }
    return [...seen.entries()].map(([pathname, bytes]) => ({ pathname, bytes }));
  };
  const runtimeJs = uniqueServed(
    (pathname) => pathname.endsWith(".mjs") || pathname.endsWith(".js"),
  );
  const runtimeWasm = uniqueServed((pathname) => pathname.endsWith(".wasm"));
  const runtimeBytes =
    runtimeJs.reduce((sum, file) => sum + file.bytes, 0) +
    runtimeWasm.reduce((sum, file) => sum + file.bytes, 0);
  for (const result of results) {
    if (result.model_download_bytes !== undefined) {
      result.total_download_bytes = runtimeBytes + result.model_download_bytes;
    }
  }

  await browser.close();
  server.close();

  const report = {
    runtime: {
      package: "onnxruntime-web",
      version: "1.31.1",
      licence: "MIT",
      js_files: runtimeJs,
      wasm_files: runtimeWasm,
      js_bytes: runtimeJs.reduce((sum, file) => sum + file.bytes, 0),
      wasm_bytes: runtimeWasm.reduce((sum, file) => sum + file.bytes, 0),
      total_bytes: runtimeBytes,
    },
    input: { width: input.width, height: input.height, source: input.source },
    warm_runs: WARM_RUNS,
    models: results,
    note:
      "Headless Chromium via Playwright, WASM execution provider, one thread. " +
      "Cold is the first session.run after session creation; warm is the median " +
      "of the following runs. Sizes are bytes actually served over loopback, " +
      "including files fetched inside the ONNX runtime Web Worker.",
  };

  fs.mkdirSync(outputDir, { recursive: true });
  const outPath = path.join(outputDir, "browser-runtime.json");
  fs.writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`);
  console.log(JSON.stringify(report, null, 2));
  console.log(`\nwrote ${outPath}`);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
