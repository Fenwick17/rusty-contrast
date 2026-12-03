import init, { analyse_flat } from './pkg/framecheck_wasm.js';
import {
  DEFAULT_COLOUR,
  clampArea,
  colourForPicker,
  moveArea,
  nextAreaId,
  normaliseColour,
  resizeArea,
} from './state.js';
import { createCanvasController, renderScene } from './canvas.js';
import {
  renderAreaResult,
  renderOverall,
  renderReportJson,
} from './results.js';

const ANALYSIS_DEBOUNCE_MS = 150;

const fileInput = document.getElementById('file');
const imageStatus = document.getElementById('image-status');
const largeTextInput = document.getElementById('large-text');
const addAreaButton = document.getElementById('add-area');
const textToleranceInput = document.getElementById('text-tolerance');
const edgeRadiusInput = document.getElementById('edge-radius');
const maxFailingInput = document.getElementById('max-failing-pct');
const maxTextShareInput = document.getElementById('max-text-share');

const previewFigure = document.getElementById('preview-figure');
const interactiveCanvas = document.getElementById('interactive');
const heatmapCanvas = document.getElementById('heatmap');
const showHeatmapInput = document.getElementById('show-heatmap');
const heatmapOpacityInput = document.getElementById('heatmap-opacity');
const heatmapOpacityValue = document.getElementById('heatmap-opacity-value');

const areaList = document.getElementById('area-list');
const areasEmpty = document.getElementById('areas-empty');

const resultsPanel = document.getElementById('results-panel');
const statusBadge = document.getElementById('status-badge');
const statusSummary = document.getElementById('status-summary');
const errorBox = document.getElementById('error');
const staleNote = document.getElementById('stale-note');
const warningsList = document.getElementById('warnings');
const reportJson = document.getElementById('report-json');

const state = {
  image: null,
  areas: [],
  selectedId: null,
  nextId: 1,
  preview: null,
  report: null,
  heatmap: null,
  stale: false,
  error: null,
  dragging: false,
  lastRequestJson: null,
  settingsInitialised: false,
  wasmReady: false,
};

let analysisTimer = null;

const controller = createCanvasController({
  canvas: interactiveCanvas,
  getImage: () => state.image,
  getAreas: () => state.areas,
  getSelectedId: () => state.selectedId,
  onSelect: (id) => {
    state.selectedId = id;
  },
  onPreview: (rect) => {
    state.preview = rect;
  },
  onUpdateArea: (area) => {
    state.areas = state.areas.map((current) =>
      current.id === area.id ? area : current,
    );
  },
  onAddArea: (rect) => {
    addArea(rect);
  },
  onCommit: () => {
    scheduleAnalysis({ immediate: true });
  },
  onInteractionChange: (active) => {
    state.dragging = active;
    if (active && analysisTimer !== null) {
      clearTimeout(analysisTimer);
      analysisTimer = null;
    }
  },
  requestRender: () => render(),
});

function messageOf(error) {
  return error instanceof Error ? error.message : String(error);
}

async function decodeImage(file) {
  try {
    return await createImageBitmap(file, { colorSpaceConversion: 'none' });
  } catch {
    return await createImageBitmap(file);
  }
}

function areaById(id) {
  return state.areas.find((area) => area.id === id) ?? null;
}

function statusForArea(_area, index) {
  const areaReport = state.report?.areas?.[index];
  return areaReport?.status ?? 'unknown';
}

function render({ skipInput } = {}) {
  renderScene(interactiveCanvas, {
    image: state.image,
    areas: state.areas,
    selectedId: state.selectedId,
    preview: state.preview,
    statusForArea,
    heatmapCanvas: state.heatmap ? heatmapCanvas : null,
    showHeatmap: showHeatmapInput.checked,
    opacity: heatmapOpacityInput.valueAsNumber,
  });

  const active = document.activeElement;
  const defaultSkip = areaList.contains(active) ? active : null;
  syncList(skipInput === undefined ? defaultSkip : skipInput);

  renderOverall(
    { badge: statusBadge, summary: statusSummary, warnings: warningsList },
    { report: state.report, areaCount: state.areas.length, stale: state.stale },
  );
  renderReportJson(reportJson, state.report);

  resultsPanel.classList.toggle('stale', state.stale);
  staleNote.hidden = !state.stale;
  if (state.error) {
    errorBox.textContent = state.error;
    errorBox.hidden = false;
  } else {
    errorBox.textContent = '';
    errorBox.hidden = true;
  }
}

function rebuildList() {
  areaList.replaceChildren();
  areasEmpty.hidden = state.areas.length > 0;
  areaList.hidden = state.areas.length === 0;

  state.areas.forEach((area, index) => {
    const item = document.createElement('li');
    item.className = 'area-item';
    item.dataset.areaId = String(area.id);

    const header = document.createElement('div');
    header.className = 'area-header';

    const select = document.createElement('button');
    select.type = 'button';
    select.className = 'area-select';
    select.dataset.action = 'select';
    select.setAttribute('aria-pressed', 'false');
    select.textContent = `Area ${index + 1}`;

    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'area-delete';
    remove.dataset.action = 'delete';
    remove.setAttribute('aria-label', `Delete Area ${index + 1}`);
    remove.textContent = 'Delete';

    header.append(select, remove);

    const controls = document.createElement('div');
    controls.className = 'area-controls';

    const numberFields = [
      ['x', 'x', '0'],
      ['y', 'y', '0'],
      ['width', 'w', '1'],
      ['height', 'h', '1'],
    ];
    for (const [field, label, min] of numberFields) {
      const wrap = document.createElement('div');
      wrap.className = 'mini-field';
      const labelElement = document.createElement('label');
      labelElement.htmlFor = `area-${area.id}-${field}`;
      labelElement.textContent = label;
      const input = document.createElement('input');
      input.type = 'number';
      input.id = `area-${area.id}-${field}`;
      input.min = min;
      input.step = '1';
      input.dataset.field = field;
      input.setAttribute('aria-label', `Area ${index + 1} ${field} (px)`);
      wrap.append(labelElement, input);
      controls.append(wrap);
    }

    const colourWrap = document.createElement('div');
    colourWrap.className = 'colour-field';
    const colourLabel = document.createElement('label');
    colourLabel.htmlFor = `area-${area.id}-colour`;
    colourLabel.textContent = 'Colour';
    const colourInput = document.createElement('input');
    colourInput.type = 'text';
    colourInput.id = `area-${area.id}-colour`;
    colourInput.dataset.field = 'colour';
    colourInput.spellcheck = false;
    colourInput.autocomplete = 'off';
    colourInput.setAttribute('aria-label', `Area ${index + 1} text colour (hex)`);
    colourInput.setAttribute('aria-describedby', 'colour-help');
    const picker = document.createElement('input');
    picker.type = 'color';
    picker.id = `area-${area.id}-colour-picker`;
    picker.dataset.field = 'colour-picker';
    picker.setAttribute('aria-label', `Area ${index + 1} text colour picker`);
    colourWrap.append(colourLabel, colourInput, picker);
    controls.append(colourWrap);

    const result = document.createElement('div');
    result.className = 'area-result';
    result.dataset.role = 'result';

    item.append(header, controls, result);
    areaList.append(item);
  });
}

function syncList(skipInput) {
  state.areas.forEach((area, index) => {
    const item = areaList.querySelector(`li[data-area-id="${area.id}"]`);
    if (!item) {
      return;
    }
    item.classList.toggle('selected', area.id === state.selectedId);
    const select = item.querySelector('.area-select');
    if (select) {
      select.setAttribute('aria-pressed', String(area.id === state.selectedId));
    }

    for (const field of ['x', 'y', 'width', 'height']) {
      const input = item.querySelector(`[data-field="${field}"]`);
      if (input && input !== skipInput) {
        input.value = String(area[field]);
      }
    }

    const colourInput = item.querySelector('[data-field="colour"]');
    if (colourInput && colourInput !== skipInput) {
      colourInput.value = area.colour;
      colourInput.removeAttribute('aria-invalid');
    }
    const picker = item.querySelector('[data-field="colour-picker"]');
    if (picker && picker !== skipInput) {
      picker.value = colourForPicker(area.colour);
    }

    const result = item.querySelector('[data-role="result"]');
    if (result) {
      result.classList.toggle('stale', state.stale);
      renderAreaResult(result, { report: state.report, index });
    }
  });
}

function addArea(rect) {
  const image = state.image;
  if (!image) {
    return null;
  }
  const area = clampArea(
    {
      id: state.nextId,
      colour: DEFAULT_COLOUR,
      ...rect,
    },
    image.width,
    image.height,
  );
  state.nextId = nextAreaId([...state.areas, area]);
  state.areas = [...state.areas, area];
  state.selectedId = area.id;
  rebuildList();
  return area.id;
}

function deleteArea(id) {
  state.areas = state.areas.filter((area) => area.id !== id);
  if (state.selectedId === id) {
    state.selectedId = state.areas[0]?.id ?? null;
  }
  rebuildList();
  render();
  scheduleAnalysis();
}

function updateArea(nextArea) {
  state.areas = state.areas.map((area) => (area.id === nextArea.id ? nextArea : area));
}

function buildRequest() {
  const request = {
    areas: state.areas.map((area) => ({
      x: area.x,
      y: area.y,
      width: area.width,
      height: area.height,
      colour: area.colour,
    })),
    threshold: largeTextInput.checked ? 3.0 : 4.5,
  };

  const integerOption = (input, key) => {
    const value = input.valueAsNumber;
    if (Number.isFinite(value)) {
      request[key] = Math.round(value);
    }
  };
  const numberOption = (input, key) => {
    const value = input.valueAsNumber;
    if (Number.isFinite(value)) {
      request[key] = value;
    }
  };

  integerOption(textToleranceInput, 'text_tolerance');
  integerOption(edgeRadiusInput, 'edge_radius');
  numberOption(maxFailingInput, 'max_failing_pct');
  numberOption(maxTextShareInput, 'max_text_share');
  return request;
}

function scheduleAnalysis({ immediate = false } = {}) {
  if (state.dragging || !state.image) {
    return;
  }
  if (analysisTimer !== null) {
    clearTimeout(analysisTimer);
  }
  analysisTimer = setTimeout(
    () => {
      analysisTimer = null;
      runAnalysis();
    },
    immediate ? 0 : ANALYSIS_DEBOUNCE_MS,
  );
}

function clearHeatmap() {
  const width = state.image?.width ?? 1;
  const height = state.image?.height ?? 1;
  heatmapCanvas.width = width;
  heatmapCanvas.height = height;
  const context = heatmapCanvas.getContext('2d');
  if (context) {
    context.clearRect(0, 0, width, height);
  }
}

function applySettingsDefaults(report) {
  if (state.settingsInitialised) {
    return;
  }
  state.settingsInitialised = true;
  const settings = report.settings ?? {};
  if (textToleranceInput.value === '' && settings.text_tolerance !== undefined) {
    textToleranceInput.value = String(settings.text_tolerance);
  }
  if (edgeRadiusInput.value === '' && settings.edge_radius !== undefined) {
    edgeRadiusInput.value = String(settings.edge_radius);
  }
  if (maxFailingInput.value === '' && settings.max_failing_pct !== undefined) {
    maxFailingInput.value = String(settings.max_failing_pct);
  }
}

function runAnalysis() {
  if (!state.wasmReady || !state.image) {
    return;
  }
  if (state.areas.length === 0) {
    state.report = null;
    state.heatmap = null;
    state.stale = false;
    state.error = null;
    state.lastRequestJson = null;
    clearHeatmap();
    render();
    return;
  }

  const requestJson = JSON.stringify(buildRequest());
  if (requestJson === state.lastRequestJson) {
    return;
  }
  state.lastRequestJson = requestJson;

  try {
    const output = analyse_flat(
      state.image.rgba,
      state.image.width,
      state.image.height,
      requestJson,
    );
    try {
      const report = JSON.parse(output.report_json);
      const pixels = output.take_heatmap_rgba();
      const imageData = new ImageData(
        new Uint8ClampedArray(pixels),
        output.width,
        output.height,
      );
      state.report = report;
      state.heatmap = imageData;
      state.stale = false;
      state.error = null;
      heatmapCanvas.width = output.width;
      heatmapCanvas.height = output.height;
      const context = heatmapCanvas.getContext('2d');
      if (context) {
        context.putImageData(imageData, 0, 0);
      }
      applySettingsDefaults(report);
    } finally {
      output.free?.();
    }
  } catch (error) {
    state.error = messageOf(error);
    state.stale = state.report !== null;
  }
  render();
}

function handleKeydown(event) {
  if (state.selectedId === null || !state.image) {
    return;
  }
  if (event.defaultPrevented || event.ctrlKey || event.metaKey) {
    return;
  }

  const target = event.target;
  const editing = target.closest?.(
    'input, textarea, select, summary, [contenteditable="true"]',
  );
  if (editing) {
    return;
  }
  const button = target.closest?.('button');
  if (button && !button.classList.contains('area-select')) {
    return;
  }

  const area = areaById(state.selectedId);
  if (!area) {
    return;
  }
  const step = event.shiftKey ? 10 : 1;
  const moves = {
    ArrowLeft: [-step, 0],
    ArrowRight: [step, 0],
    ArrowUp: [0, -step],
    ArrowDown: [0, step],
  };
  const resizeHandles = {
    ArrowLeft: 'w',
    ArrowRight: 'e',
    ArrowUp: 'n',
    ArrowDown: 's',
  };

  if (event.key === 'Delete') {
    event.preventDefault();
    deleteArea(area.id);
    return;
  }

  const move = moves[event.key];
  if (!move) {
    return;
  }
  event.preventDefault();
  const next = event.altKey
    ? resizeArea(
        area,
        resizeHandles[event.key],
        move[0],
        move[1],
        state.image.width,
        state.image.height,
      )
    : moveArea(area, move[0], move[1], state.image.width, state.image.height);
  updateArea(next);
  render();
  scheduleAnalysis();
}

function handleAreaInput(event, commit) {
  const target = event.target;
  const field = target.dataset?.field;
  if (!field) {
    return;
  }
  const item = target.closest('li[data-area-id]');
  if (!item) {
    return;
  }
  const area = areaById(Number(item.dataset.areaId));
  if (!area) {
    return;
  }

  if (field === 'colour' || field === 'colour-picker') {
    const colour = normaliseColour(target.value);
    if (!colour) {
      target.setAttribute('aria-invalid', 'true');
      if (commit) {
        render({ skipInput: null });
      }
      return;
    }
    target.removeAttribute('aria-invalid');
    updateArea({ ...area, colour });
    render({ skipInput: target });
    scheduleAnalysis();
    return;
  }

  const value = target.valueAsNumber;
  if (!Number.isFinite(value)) {
    if (commit) {
      render({ skipInput: null });
    }
    return;
  }
  const minimum = field === 'width' || field === 'height' ? 1 : 0;
  const next = clampArea(
    { ...area, [field]: Math.max(minimum, Math.round(value)) },
    state.image.width,
    state.image.height,
  );
  updateArea(next);
  render({ skipInput: commit ? null : target });
  scheduleAnalysis();
}

fileInput.addEventListener('change', async () => {
  const file = fileInput.files?.[0];
  if (!file) {
    return;
  }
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
    state.image = {
      width: bitmap.width,
      height: bitmap.height,
      rgba: pixels.data,
      canvas,
    };
    state.areas = [];
    state.selectedId = null;
    state.nextId = 1;
    state.preview = null;
    state.report = null;
    state.heatmap = null;
    state.stale = false;
    state.error = null;
    state.lastRequestJson = null;
    clearHeatmap();
    previewFigure.hidden = false;
    rebuildList();
    render();
    addAreaButton.disabled = !state.wasmReady;
    imageStatus.textContent = `Loaded ${bitmap.width}x${bitmap.height} (${file.name})`;
    bitmap.close?.();
  } catch (error) {
    imageStatus.textContent = state.image
      ? `Loaded ${state.image.width}x${state.image.height}`
      : 'No image loaded.';
    state.error = `Could not decode the image: ${messageOf(error)}`;
    state.stale = state.report !== null;
    render();
  }
});

addAreaButton.addEventListener('click', () => {
  if (!state.image) {
    return;
  }
  addArea({ x: 0, y: 0, width: state.image.width, height: state.image.height });
  render();
  scheduleAnalysis();
});

areaList.addEventListener('click', (event) => {
  const button = event.target.closest('button[data-action]');
  if (!button) {
    return;
  }
  const item = button.closest('li[data-area-id]');
  if (!item) {
    return;
  }
  const id = Number(item.dataset.areaId);
  if (button.dataset.action === 'select') {
    state.selectedId = id;
    render();
  } else if (button.dataset.action === 'delete') {
    deleteArea(id);
  }
});

areaList.addEventListener('input', (event) => handleAreaInput(event, false));
areaList.addEventListener('change', (event) => handleAreaInput(event, true));

for (const input of [
  largeTextInput,
  textToleranceInput,
  edgeRadiusInput,
  maxFailingInput,
  maxTextShareInput,
]) {
  input.addEventListener('input', () => scheduleAnalysis());
  input.addEventListener('change', () => scheduleAnalysis());
}

showHeatmapInput.addEventListener('change', () => render());
heatmapOpacityInput.addEventListener('input', () => {
  heatmapOpacityValue.textContent = `${Math.round(heatmapOpacityInput.valueAsNumber * 100)}%`;
  render();
});
heatmapOpacityValue.textContent = `${Math.round(heatmapOpacityInput.valueAsNumber * 100)}%`;

document.addEventListener('keydown', handleKeydown);

async function main() {
  try {
    await init();
    state.wasmReady = true;
    addAreaButton.disabled = !state.image;
  } catch (error) {
    state.error = `Could not load the WASM module: ${messageOf(error)}`;
    render();
  }
}

rebuildList();
render();
main();