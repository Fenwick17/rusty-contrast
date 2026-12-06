// PP-OCRv6 ONNX text detection with a documented DBNet-style post-process.
//
// Usage:
//   node node/paddle_detect.mjs --model <onnx> --manifest <json> --out <json>
//
// The manifest is written by the Rust orchestrator:
//   { "images": [ { "name", "rgb", "width", "height", "orig_width", "orig_height" } ] }
// `rgb` points at a raw RGB8 file already resized so the longer side is at
// most 960 px. The output is the common detection format:
//   [ { "image", "boxes": [ { "x", "y", "width", "height", "score" } ], "time_ms" } ]
// Boxes are mapped back to original image pixels.

import fs from "node:fs";
import * as ort from "onnxruntime-node";

const DEFAULT_THRESH = 0.2;
const DEFAULT_BOX_THRESH = 0.4;
const DEFAULT_UNCLIP_RATIO = 1.4;
const MEAN = [0.485, 0.456, 0.406];
const STD = [0.229, 0.224, 0.225];

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i].replace(/^--/, "");
    args[key] = argv[i + 1];
  }
  return args;
}

function toTensor(rgb, width, height) {
  // BGR channel order, ImageNet mean/std, scale 1/255.
  const plane = width * height;
  const data = new Float32Array(3 * plane);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const source = (y * width + x) * 3;
      const target = y * width + x;
      const r = rgb[source] / 255;
      const g = rgb[source + 1] / 255;
      const b = rgb[source + 2] / 255;
      data[target] = (b - MEAN[2]) / STD[2];
      data[plane + target] = (g - MEAN[1]) / STD[1];
      data[2 * plane + target] = (r - MEAN[0]) / STD[0];
    }
  }
  return new ort.Tensor("float32", data, [1, 3, height, width]);
}

function dbPostProcess(prob, mapWidth, mapHeight, originalWidth, originalHeight, params) {
  const { thresh, boxThresh, unclipRatio } = params;
  const size = mapWidth * mapHeight;
  const binary = new Uint8Array(size);
  for (let i = 0; i < size; i++) {
    binary[i] = prob[i] > thresh ? 1 : 0;
  }
  const visited = new Uint8Array(size);
  const stack = [];
  const boxes = [];
  for (let start = 0; start < size; start++) {
    if (!binary[start] || visited[start]) continue;
    visited[start] = 1;
    stack.push(start);
    let minX = mapWidth;
    let minY = mapHeight;
    let maxX = -1;
    let maxY = -1;
    let sum = 0;
    let count = 0;
    while (stack.length > 0) {
      const index = stack.pop();
      const x = index % mapWidth;
      const y = (index / mapWidth) | 0;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
      sum += prob[index];
      count += 1;
      for (let dy = -1; dy <= 1; dy++) {
        for (let dx = -1; dx <= 1; dx++) {
          if (dx === 0 && dy === 0) continue;
          const nx = x + dx;
          const ny = y + dy;
          if (nx < 0 || ny < 0 || nx >= mapWidth || ny >= mapHeight) continue;
          const neighbour = ny * mapWidth + nx;
          if (binary[neighbour] && !visited[neighbour]) {
            visited[neighbour] = 1;
            stack.push(neighbour);
          }
        }
      }
    }
    const score = sum / count;
    if (score < boxThresh) continue;
    let x0 = minX;
    let y0 = minY;
    let x1 = maxX + 1;
    let y1 = maxY + 1;
    const width = x1 - x0;
    const height = y1 - y0;
    if (width < 2 || height < 2) continue;
    // Unclip: offset the box by area * ratio / perimeter on every side.
    const distance = (width * height * unclipRatio) / (2 * (width + height));
    x0 = Math.max(0, x0 - distance);
    y0 = Math.max(0, y0 - distance);
    x1 = Math.min(mapWidth, x1 + distance);
    y1 = Math.min(mapHeight, y1 + distance);

    const sx = originalWidth / mapWidth;
    const sy = originalHeight / mapHeight;
    const box = {
      x: x0 * sx,
      y: y0 * sy,
      width: (x1 - x0) * sx,
      height: (y1 - y0) * sy,
      score,
    };
    if (box.width < 3 || box.height < 3) continue;
    if (box.width * box.height > 0.9 * originalWidth * originalHeight) continue;
    const aspect = Math.max(box.width, box.height) / Math.min(box.width, box.height);
    if (aspect > 50) continue;
    boxes.push(box);
  }
  return boxes;
}

function mergeLines(boxes) {
  // Merge boxes that sit on the same line so the output matches the labelled
  // "one tight box per line" ground truth. Two boxes join when their vertical
  // centres are within half the taller box and their horizontal gap is at most
  // 1.5 times the taller box. This is a post-process on top of DBNet, not part
  // of the model.
  const groups = [];
  for (const box of boxes) {
    let merged = false;
    for (const group of groups) {
      const taller = Math.max(group.height, box.height);
      const centreA = group.y + group.height / 2;
      const centreB = box.y + box.height / 2;
      const verticalGap = Math.abs(centreA - centreB);
      let horizontalGap = 0;
      if (box.x > group.x + group.width) {
        horizontalGap = box.x - (group.x + group.width);
      } else if (group.x > box.x + box.width) {
        horizontalGap = group.x - (box.x + box.width);
      }
      if (verticalGap <= taller / 2 && horizontalGap <= taller * 1.5) {
        const x0 = Math.min(group.x, box.x);
        const y0 = Math.min(group.y, box.y);
        const x1 = Math.max(group.x + group.width, box.x + box.width);
        const y1 = Math.max(group.y + group.height, box.y + box.height);
        group.x = x0;
        group.y = y0;
        group.width = x1 - x0;
        group.height = y1 - y0;
        group.score = Math.max(group.score, box.score);
        merged = true;
        break;
      }
    }
    if (!merged) groups.push({ ...box });
  }
  return groups;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.model || !args.manifest || !args.out) {
    console.error(
      "usage: paddle_detect.mjs --model <onnx> --manifest <json> --out <json> " +
        "[--thresh 0.2] [--box-thresh 0.4] [--unclip-ratio 1.4] [--prob-dir <dir>]",
    );
    process.exit(2);
  }
  const params = {
    thresh: args.thresh === undefined ? DEFAULT_THRESH : Number(args.thresh),
    boxThresh:
      args["box-thresh"] === undefined ? DEFAULT_BOX_THRESH : Number(args["box-thresh"]),
    unclipRatio:
      args["unclip-ratio"] === undefined
        ? DEFAULT_UNCLIP_RATIO
        : Number(args["unclip-ratio"]),
  };
  const probDir = args["prob-dir"];
  if (probDir) fs.mkdirSync(probDir, { recursive: true });
  // Raw float32 probability maps, for an exact comparison against another
  // runtime. The 8-bit maps above are for pictures; these are for numbers.
  const probRawDir = args["prob-raw-dir"];
  if (probRawDir) fs.mkdirSync(probRawDir, { recursive: true });

  const manifest = JSON.parse(fs.readFileSync(args.manifest, "utf8"));
  const session = await ort.InferenceSession.create(args.model);
  const inputName = session.inputNames[0];
  const outputName = session.outputNames[0];
  const results = [];
  for (const image of manifest.images) {
    const rgb = fs.readFileSync(image.rgb);
    const tensor = toTensor(rgb, image.width, image.height);
    const feeds = { [inputName]: tensor };
    const start = process.hrtime.bigint();
    const output = await session.run(feeds);
    const elapsed = Number(process.hrtime.bigint() - start) / 1e6;
    const map = output[outputName];
    const [, , mapHeight, mapWidth] = map.dims;
    let prob = null;
    if (probDir) {
      const safe = image.name.replace(/[^A-Za-z0-9.-]/g, "_");
      const file = `${probDir}/${safe}.gray`;
      const bytes = Buffer.alloc(mapWidth * mapHeight);
      for (let i = 0; i < bytes.length; i++) {
        const value = Math.min(1, Math.max(0, map.data[i]));
        bytes[i] = Math.round(value * 255);
      }
      fs.writeFileSync(file, bytes);
      prob = { width: mapWidth, height: mapHeight, file };
    }
    if (probRawDir) {
      const safe = image.name.replace(/[^A-Za-z0-9.-]/g, "_");
      const file = `${probRawDir}/${safe}.f32`;
      const raw = Buffer.alloc(mapWidth * mapHeight * 4);
      for (let i = 0; i < mapWidth * mapHeight; i++) {
        raw.writeFloatLE(map.data[i], i * 4);
      }
      fs.writeFileSync(file, raw);
    }
    const boxes = mergeLines(
      dbPostProcess(map.data, mapWidth, mapHeight, image.orig_width, image.orig_height, params),
    );
    results.push({ image: image.name, boxes, time_ms: elapsed, prob });
  }
  fs.writeFileSync(args.out, JSON.stringify(results, null, 2));
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
