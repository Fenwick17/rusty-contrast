// Thin text diagnosis (docs/THIN-TEXT-DIAGNOSIS.md). Measurements only.
//
// Usage, from the repository root after `cargo web` has built web/pkg:
//   node tools/detector-eval/node/thin_text.mjs <job.json> <out folder>
//
// Runs the shipped model in Chromium the way the page does: a plain canvas
// resize, the app's own WASM for the input and the boxes, and onnxruntime-web on
// one thread. The job is { "images": [{ "name", "path", "areas": [[x,y,w,h]], "truth" }],
// "runs": [{ "name", "long", "tile", "overlap" }], "repeats", "dump" }. "long" is the
// longer side the model sees (larger than the image means enlarging). With "tile"
// the resized picture is cut into overlapping squares and the maps are joined by
// their maximum. "dump" stores the maps and the pictures, or with "maps" only the
// maps. Each run has a new page, so its memory is its own. The images
// are served to the page from this computer and go nowhere else.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';

const web = path.resolve('web');
const { chromium } = createRequire(path.join(web, 'package.json'))('playwright');
const [jobPath, out] = process.argv.slice(2);
const job = JSON.parse(fs.readFileSync(jobPath, 'utf8'));
fs.mkdirSync(out, { recursive: true });
const port = 20000 + (process.pid % 20000);
const origin = `http://127.0.0.1:${port}`;
const server = spawn('node', ['serve.mjs'], { cwd: web, env: { ...process.env, PORT: port } });
await new Promise((done) => server.stdout.once('data', done));
const browser = await chromium.launch();

async function open(memory) {
  const page = await browser.newPage();
  await page.route('**/local/**', (route) => {
    const name = new URL(route.request().url()).pathname.split('/').pop();
    if (name === 'page.html') {
      return route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>x</title>' });
    }
    return route.fulfill({ path: job.images[Number(name)].path, contentType: 'application/octet-stream' });
  });
  await page.goto(`${origin}/local/page.html`);
  await page.evaluate(async (memory) => {
    // Remember the runtime's memory, to read its size after a run.
    window.memories = [];
    if (memory) {
      const Original = WebAssembly.Memory;
      WebAssembly.Memory = function (options) {
        const made = new Original(options);
        window.memories.push(made);
        return made;
      };
      WebAssembly.Memory.prototype = Original.prototype;
      const instantiate = WebAssembly.instantiate;
      WebAssembly.instantiate = async (...args) => {
        const made = await instantiate.apply(WebAssembly, args);
        const exports = (made.instance ?? made).exports;
        window.memories.push(...Object.values(exports).filter((e) => e instanceof Original));
        return made;
      };
    }
    const ort = await import('/vendor/ort.wasm.min.mjs');
    ort.env.wasm.numThreads = 1;
    ort.env.wasm.proxy = false;
    ort.env.wasm.wasmPaths = '/vendor/';
    const model = await (await fetch('/models/PP-OCRv6_tiny_det.onnx')).arrayBuffer();
    window.session = await ort.InferenceSession.create(new Uint8Array(model), {
      executionProviders: ['wasm'],
    });
    window.ort = ort;
    window.core = await import('/pkg/contrasty_wasm.js');
    await window.core.default();
    window.load = async (index) =>
      createImageBitmap(await (await fetch(`/local/${index}`)).blob());
    window.base64 = async (view) => {
      const blob = new Blob([view]);
      return new Promise((done) => {
        const reader = new FileReader();
        reader.onload = () => done(reader.result.split(',')[1]);
        reader.readAsDataURL(blob);
      });
    };
  }, memory);
  return page;
}

/** One image with one run; executed in the page. */
async function measure({ index, run, repeats, dump }) {
  const bitmap = await window.load(index);
  const { width, height } = bitmap;
  let size;
  if (run.long <= Math.max(width, height)) {
    size = Array.from(window.core.detector_input_size(width, height, run.long));
  } else {
    const scale = run.long / Math.max(width, height);
    size = [width, height].map((side) => Math.max(1, Math.round((side * scale) / 32)) * 32);
  }
  const [fullWidth, fullHeight] = size;
  const started = performance.now();
  const canvas = document.createElement('canvas');
  canvas.width = fullWidth;
  canvas.height = fullHeight;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  context.drawImage(bitmap, 0, 0, fullWidth, fullHeight);
  const starts = (length) => {
    if (!run.tile || length <= run.tile) return [0];
    const count = Math.ceil((length - run.overlap) / (run.tile - run.overlap));
    return Array.from({ length: count }, (_, i) =>
      Math.round((i * (length - run.tile)) / (count - 1)),
    );
  };
  const tiles = starts(fullHeight).flatMap((y) => starts(fullWidth).map((x) => [x, y]));
  const map = new Float32Array(fullWidth * fullHeight);
  const times = [];
  for (let repeat = 0; repeat < repeats; repeat += 1) {
    let time = 0;
    for (const [x0, y0] of tiles) {
      const w = run.tile ? Math.min(run.tile, fullWidth) : fullWidth;
      const h = run.tile ? Math.min(run.tile, fullHeight) : fullHeight;
      const pixels = context.getImageData(x0, y0, w, h).data;
      const input = window.core.prepare_detector_input(new Uint8Array(pixels.buffer), w, h);
      const tensor = new window.ort.Tensor('float32', input, [1, 3, h, w]);
      const before = performance.now();
      const output = await window.session.run({ [window.session.inputNames[0]]: tensor });
      time += performance.now() - before;
      const part = output[window.session.outputNames[0]].data;
      for (let y = 0; y < h; y += 1) {
        for (let x = 0; x < w; x += 1) {
          const at = (y0 + y) * fullWidth + x0 + x;
          map[at] = Math.max(map[at], part[y * w + x]);
        }
      }
    }
    times.push(time);
  }
  const boxes = JSON.parse(
    window.core.detector_boxes(map, fullWidth, fullHeight, width, height),
  ).boxes;
  const result = {
    size: [width, height],
    input: [fullWidth, fullHeight],
    tiles: tiles.length,
    times,
    total: performance.now() - started,
    memory: Math.max(0, ...window.memories.map((memory) => memory.buffer.byteLength)),
    boxes,
  };
  if (dump) {
    result.map = await window.base64(map);
    if (dump !== 'maps') result.seen = await window.base64(context.getImageData(0, 0, fullWidth, fullHeight).data);
  }
  return result;
}

/** The page's colour estimate for each given box, and the decoded picture. */
async function estimate({ index, areas, truth, dump }) {
  const bitmap = await window.load(index);
  const canvas = document.createElement('canvas');
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  context.drawImage(bitmap, 0, 0);
  const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
  const estimates = (areas ?? []).map((area) => ({
    area,
    ...JSON.parse(
      window.core.estimate_text_colour(new Uint8Array(data.buffer), bitmap.width, bitmap.height, ...area),
    ),
  }));
  // With the true colour given as an estimate, the check says why it is not trusted.
  for (const found of truth ? estimates : []) {
    const [x, y, w, h] = found.area;
    const request = { areas: [{ x, y, width: w, height: h, colour: truth, estimated: true }] };
    const output = window.core.analyse_flat(
      new Uint8Array(data.buffer), bitmap.width, bitmap.height, JSON.stringify(request),
    );
    const report = JSON.parse(output.report_json);
    const { status, reason } = (report.areas ?? report.results)[0];
    Object.assign(found, { status, reason });
    output.free();
  }
  return { estimates, picture: dump && dump !== 'maps' ? await window.base64(data) : undefined };
}

const results = [];
try {
  const first = await open(false);
  const estimates = [];
  for (const [index, image] of job.images.entries()) {
    const found = await first.evaluate(estimate, { index, areas: image.areas, truth: image.truth, dump: job.dump });
    if (found.picture) {
      fs.writeFileSync(path.join(out, `${image.name}.rgba`), Buffer.from(found.picture, 'base64'));
    }
    estimates.push({ image: image.name, estimates: found.estimates });
  }
  fs.writeFileSync(path.join(out, 'estimates.json'), JSON.stringify(estimates, null, 1));
  await first.close();
  for (const run of job.runs) {
    const page = await open(true);
    for (const [index, image] of job.images.entries()) {
      const { map, seen, ...found } = await page.evaluate(measure, {
        index, run, repeats: job.repeats ?? 1, dump: job.dump,
      });
      if (map) {
        const base = path.join(out, `${image.name}-${run.name}`);
        fs.writeFileSync(`${base}.f32`, Buffer.from(map, 'base64'));
        if (seen) fs.writeFileSync(`${base}.rgba`, Buffer.from(seen, 'base64'));
      }
      results.push({ image: image.name, run: run.name, ...found });
    }
    await page.close();
    fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify(results, null, 1));
  }
} finally {
  await browser.close();
  server.kill();
}
console.log(`${results.length} results in ${out}`);
