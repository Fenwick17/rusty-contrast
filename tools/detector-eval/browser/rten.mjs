// Time the minimal RTen wasm binary in headless Chromium with Playwright.
//
// This is development tooling for the Slice 5c.2-1c runtime spike. It serves
// the local wasm (which embeds the model) and one local raw RGB input over
// loopback HTTP, so no image data leaves the machine. It records the wasm
// download size (raw, gzip, brotli), then times a cold inference and a set of
// warm inferences at the 960 px cap, one thread.
//
// Prerequisites (from the repository root):
//   tools/detector-eval/download-models.sh
//   rten-convert tools/detector-eval/models/paddle-tiny-det.onnx \
//     tools/detector-eval/models/paddle-tiny-det.rten
//   cargo build --manifest-path tools/detector-eval/Cargo.toml --release \
//     -p rten-wasm --target wasm32-unknown-unknown
//   cargo eval-detect            # writes the 960 px input manifest
//
// Usage (from tools/detector-eval):
//   npm install && npx playwright install chromium
//   node browser/rten.mjs
//
// Writes target/detector-eval/rten-wasm-runtime.json.

import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "../../..");
const tools = path.join(repoRoot, "tools/detector-eval");
const wasmPath = path.join(
  tools,
  "target/wasm32-unknown-unknown/release/rten_wasm.wasm",
);
const outputDir = path.join(repoRoot, "target/detector-eval");
const inputDir = path.join(outputDir, "paddle-input/paddle-tiny");
const probRawDir = path.join(outputDir, "experiments/prob-raw");
const WARM_RUNS = 5;

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".wasm": "application/wasm",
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
  if (!fs.existsSync(manifestPath)) {
    throw new Error(
      `missing ${manifestPath}; run \`cargo eval-detect\` first so the 960 px input exists`,
    );
  }
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const entry =
    manifest.images.find((image) => image.name === "photo-contrast-1.jpg") ??
    manifest.images[0];
  return {
    name: entry.name,
    width: entry.width,
    height: entry.height,
    rgb: fs.readFileSync(entry.rgb),
  };
}

function serveFile(response, filePath, pathname) {
  const stat = fs.statSync(filePath);
  const extension = path.extname(filePath).toLowerCase();
  response.writeHead(200, {
    "Content-Type": MIME[extension] ?? "application/octet-stream",
    "Content-Length": stat.size,
    "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Embedder-Policy": "require-corp",
  });
  fs.createReadStream(filePath).pipe(response);
}

function startServer(input) {
  return new Promise((resolve) => {
    const server = http.createServer((request, response) => {
      const url = new URL(request.url, "http://127.0.0.1");
      const pathname = decodeURIComponent(url.pathname);
      if (pathname === "/" || pathname === "/index.html") {
        return serveFile(response, path.join(here, "rten.html"), pathname);
      }
      if (pathname === "/input.json") {
        const body = JSON.stringify({ width: input.width, height: input.height });
        response.writeHead(200, {
          "Content-Type": MIME[".json"],
          "Content-Length": Buffer.byteLength(body),
          "Cross-Origin-Opener-Policy": "same-origin",
          "Cross-Origin-Embedder-Policy": "require-corp",
        });
        return response.end(body);
      }
      if (pathname === "/input.rgb") {
        response.writeHead(200, {
          "Content-Type": MIME[".rgb"],
          "Content-Length": input.rgb.length,
          "Cross-Origin-Opener-Policy": "same-origin",
          "Cross-Origin-Embedder-Policy": "require-corp",
        });
        return response.end(input.rgb);
      }
      if (pathname === "/rten.wasm") {
        return serveFile(response, wasmPath, pathname);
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

/// Compare the wasm probability map with the onnxruntime raw float32 map.
function compareToOnnx(out, input) {
  const onnxPath = path.join(probRawDir, `${input.name}.f32`);
  if (!fs.existsSync(onnxPath)) {
    return { error: `missing ${onnxPath}; run the raw probability dump` };
  }
  const onnx = fs.readFileSync(onnxPath);
  if (onnx.length !== out.length * 4) {
    return { error: `onnx map is ${onnx.length} bytes, wasm map is ${out.length * 4}` };
  }
  let maxAbs = 0;
  let sum = 0;
  let over = 0;
  for (let i = 0; i < out.length; i++) {
    const reference = onnx.readFloatLE(i * 4);
    const diff = Math.abs(out[i] - reference);
    if (diff > maxAbs) maxAbs = diff;
    sum += diff;
    if (diff > 1e-4) over += 1;
  }
  return {
    max_abs_diff: maxAbs,
    mean_abs_diff: sum / out.length,
    pixels_over_1e4: over,
    pixels: out.length,
  };
}

async function main() {
  if (!fs.existsSync(wasmPath)) {
    throw new Error(
      `missing ${wasmPath}; build it with \`cargo build --manifest-path tools/detector-eval/Cargo.toml --release -p rten-wasm --target wasm32-unknown-unknown\``,
    );
  }
  const input = loadInput();
  const wasmBytes = fs.statSync(wasmPath).size;
  const wasmData = fs.readFileSync(wasmPath);
  const gzipBytes = zlib.gzipSync(wasmData, { level: 9 }).length;
  const brotliBytes = zlib.brotliCompressSync(wasmData, {
    params: {
      [zlib.constants.BROTLI_PARAM_QUALITY]: 11,
      [zlib.constants.BROTLI_PARAM_MODE]: zlib.constants.BROTLI_MODE_GENERIC,
    },
  }).length;

  const { server, base } = await startServer(input);
  const browser = await chromium.launch({
    headless: true,
    args: ["--no-sandbox", "--disable-dev-shm-usage"],
  });
  const page = await browser.newPage();
  await page.goto(base, { waitUntil: "load" });
  await page.waitForFunction(() => window.__ready === true, null, { timeout: 120_000 });

  const timing = await page.evaluate((runs) => window.runRten(runs), WARM_RUNS);
  const comparison = compareToOnnx(timing.out, input);

  await browser.close();
  server.close();

  const report = {
    runtime: {
      name: "rten (minimal wasm32-unknown-unknown binary, model embedded)",
      wasm_file: path.relative(repoRoot, wasmPath),
      wasm_bytes: wasmBytes,
      gzip_bytes: gzipBytes,
      brotli_bytes: brotliBytes,
      note: "The wasm binary includes the converted .rten model. There is no separate runtime download.",
    },
    input: {
      name: input.name,
      width: input.width,
      height: input.height,
      source: "960 px cap from cargo eval-detect",
    },
    warm_runs: WARM_RUNS,
    output: { width: timing.outWidth, height: timing.outHeight },
    init_ms: timing.initMs,
    cold_ms: timing.coldMs,
    warm_ms: timing.warm,
    warm_median_ms: median(timing.warm),
    comparison,
    note:
      "Headless Chromium via Playwright, one thread (no threads used). Cold is the first run " +
      "after init; warm is the median of the following runs. Sizes are the wasm file itself.",
  };

  fs.mkdirSync(outputDir, { recursive: true });
  const outPath = path.join(outputDir, "rten-wasm-runtime.json");
  fs.writeFileSync(outPath, `${JSON.stringify(report, null, 2)}\n`);
  console.log(JSON.stringify(report, null, 2));
  console.log(`\nwrote ${outPath}`);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
