import init, { analyse_flat, render_flat_heatmap } from './pkg/framecheck_wasm.js';

const fileInput = document.getElementById('file');
const colourInput = document.getElementById('colour');
const xInput = document.getElementById('x');
const yInput = document.getElementById('y');
const widthInput = document.getElementById('width');
const heightInput = document.getElementById('height');
const runButton = document.getElementById('run');
const imageStatus = document.getElementById('image-status');
const errorBox = document.getElementById('error');
const badge = document.getElementById('status-badge');
const statusSummary = document.getElementById('status-summary');
const warningsList = document.getElementById('warnings');
const reportJson = document.getElementById('report-json');
const originalCanvas = document.getElementById('original');
const heatmapCanvas = document.getElementById('heatmap');

let imageData = null;
let wasmReady = false;

async function main() {
  try {
    await init();
    wasmReady = true;
    runButton.disabled = false;
  } catch (error) {
    showError(`Could not load the WASM module: ${messageOf(error)}`);
  }
}

fileInput.addEventListener('change', async () => {
  const file = fileInput.files?.[0];
  if (!file) {
    return;
  }
  clearError();
  try {
    const bitmap = await decodeImage(file);
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) {
      throw new Error('the browser did not provide a 2D canvas context');
    }
    context.drawImage(bitmap, 0, 0);
    const pixels = context.getImageData(0, 0, bitmap.width, bitmap.height);
    imageData = {
      width: bitmap.width,
      height: bitmap.height,
      rgba: pixels.data,
    };
    xInput.value = '0';
    yInput.value = '0';
    widthInput.value = String(bitmap.width);
    heightInput.value = String(bitmap.height);
    imageStatus.textContent = `Loaded ${bitmap.width}x${bitmap.height} (${file.name})`;
    clearResult();
    drawOriginal();
    bitmap.close?.();
  } catch (error) {
    imageData = null;
    imageStatus.textContent = 'No image loaded.';
    showError(`Could not decode the image: ${messageOf(error)}`);
  }
});

for (const input of [xInput, yInput, widthInput, heightInput]) {
  input.addEventListener('input', () => {
    if (imageData) {
      drawOriginal();
    }
  });
}

runButton.addEventListener('click', () => {
  clearError();
  if (!wasmReady) {
    showError('The WASM module is still loading. Try again in a moment.');
    return;
  }
  if (!imageData) {
    showError('Choose an image first.');
    return;
  }

  let request;
  try {
    request = buildRequest();
  } catch (error) {
    showError(messageOf(error));
    return;
  }

  const requestJson = JSON.stringify(request);
  try {
    const reportText = analyse_flat(
      imageData.rgba,
      imageData.width,
      imageData.height,
      requestJson,
    );
    const report = JSON.parse(reportText);
    renderReport(report);
    drawOriginal();

    const heatmap = render_flat_heatmap(
      imageData.rgba,
      imageData.width,
      imageData.height,
      requestJson,
    );
    try {
      drawHeatmap(heatmap);
    } finally {
      heatmap.free?.();
    }
  } catch (error) {
    clearResult();
    showError(messageOf(error));
  }
});

async function decodeImage(file) {
  try {
    return await createImageBitmap(file, { colorSpaceConversion: 'none' });
  } catch {
    return await createImageBitmap(file);
  }
}

function buildRequest() {
  return {
    areas: [
      {
        x: integerValue(xInput, 'Area x'),
        y: integerValue(yInput, 'Area y'),
        width: integerValue(widthInput, 'Area width'),
        height: integerValue(heightInput, 'Area height'),
        colour: colourInput.value.trim(),
      },
    ],
  };
}

function integerValue(input, label) {
  const value = input.valueAsNumber;
  if (!Number.isInteger(value) || value < 0) {
    throw new Error(`${label} must be a non-negative integer.`);
  }
  return value;
}

function renderReport(report) {
  const status = report.status;
  badge.textContent = status.toUpperCase();
  badge.className = `badge ${status}`;

  const area = report.areas[0];
  setText('text-share', `${(area.text_share * 100).toFixed(2)}%`);
  setText('reliability', area.reliability);
  setText('median-ratio', `${area.median_ratio.toFixed(2)}:1`);
  setText('worst-ratio', `${area.worst_ratio.toFixed(2)}:1`);
  setText('failing-pct', `${area.failing_pct.toFixed(2)}%`);
  statusSummary.textContent =
    `Area 1: ${area.status}, median ${area.median_ratio.toFixed(2)}:1, ` +
    `${area.failing_pct.toFixed(2)}% failing.`;

  warningsList.replaceChildren(
    ...report.warnings.map((warning) => {
      const item = document.createElement('li');
      item.textContent = warning;
      return item;
    }),
  );
  reportJson.textContent = JSON.stringify(report, null, 2);
}

function drawOriginal() {
  if (!imageData) {
    return;
  }
  originalCanvas.width = imageData.width;
  originalCanvas.height = imageData.height;
  const context = originalCanvas.getContext('2d');
  if (!context) {
    return;
  }
  context.putImageData(
    new ImageData(
      new Uint8ClampedArray(imageData.rgba),
      imageData.width,
      imageData.height,
    ),
    0,
    0,
  );

  const x = xInput.valueAsNumber;
  const y = yInput.valueAsNumber;
  const width = widthInput.valueAsNumber;
  const height = heightInput.valueAsNumber;
  if (
    Number.isFinite(x) &&
    Number.isFinite(y) &&
    Number.isFinite(width) &&
    Number.isFinite(height) &&
    width > 0 &&
    height > 0
  ) {
    const lineWidth = Math.max(
      2,
      Math.round(Math.min(imageData.width, imageData.height) / 200),
    );
    context.lineWidth = lineWidth;
    context.strokeStyle = '#ffcc00';
    context.strokeRect(
      x + lineWidth / 2,
      y + lineWidth / 2,
      Math.max(0, width - lineWidth),
      Math.max(0, height - lineWidth),
    );
  }
}

function drawHeatmap(heatmap) {
  heatmapCanvas.width = heatmap.width;
  heatmapCanvas.height = heatmap.height;
  const context = heatmapCanvas.getContext('2d');
  if (!context) {
    return;
  }
  context.putImageData(
    new ImageData(
      new Uint8ClampedArray(heatmap.rgba),
      heatmap.width,
      heatmap.height,
    ),
    0,
    0,
  );
}

function clearResult() {
  badge.textContent = 'Not run';
  badge.className = 'badge';
  statusSummary.textContent = '';
  for (const id of [
    'text-share',
    'reliability',
    'median-ratio',
    'worst-ratio',
    'failing-pct',
  ]) {
    setText(id, '—');
  }
  warningsList.replaceChildren();
  reportJson.textContent = '';
  const context = heatmapCanvas.getContext('2d');
  if (context) {
    context.clearRect(0, 0, heatmapCanvas.width, heatmapCanvas.height);
  }
}

function setText(id, value) {
  const element = document.getElementById(id);
  if (element) {
    element.textContent = value;
  }
}

function showError(message) {
  errorBox.textContent = message;
  errorBox.hidden = false;
}

function clearError() {
  errorBox.textContent = '';
  errorBox.hidden = true;
}

function messageOf(error) {
  return error instanceof Error ? error.message : String(error);
}

main();
