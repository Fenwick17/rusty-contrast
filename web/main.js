import init, {
  analyse_flat,
  dominant_colours,
  estimate_text_colour,
  parse_colour,
  propose_areas,
} from './pkg/framecheck_wasm.js';
import {
  HANDLES,
  UNSET_PICKER_COLOUR,
  adjustAreaForKey,
  clampArea,
  colourForPicker,
  handlePositions,
  hasColourSuggestions,
  hasTextColour,
  nextAreaId,
  normaliseColour,
  requestIndexForArea,
} from './state.js';
import {
  areasFileName,
  buildAreasFile,
  parseAreasFile,
} from './areas-file.js';
import { createCanvasController, renderScene } from './canvas.js';
import { detectText, detectorSupport, modelStatus } from './detector.js';
import { mapDownloadError } from './detector-helpers.js';
import { initDetectorUi } from './detector-ui.js';
import { friendlyError } from './errors.js';
import {
  createBadge,
  renderAreaResult,
  renderAreaRow,
  renderOverall,
  renderReportJson,
} from './results.js';

const ANALYSIS_DEBOUNCE_MS = 150;
const ANNOUNCE_DEBOUNCE_MS = 400;
const ESTIMATE_DEBOUNCE_MS = 600;
// A pending estimate can finish just after a delete or another user action.
// Writing it immediately would replace that announcement before a screen reader
// has spoken it. A short announcement such as "Area 1 deleted. 2 areas
// remaining." takes about two seconds at a typical screen-reader rate, so the
// estimate waits two seconds after the last user action before it is written.
const ESTIMATE_ANNOUNCE_DELAY_MS = 2000;
const MAX_SWATCHES = 8;

const fileInput = document.getElementById('file');
const imageStatus = document.getElementById('image-status');
const largeTextInput = document.getElementById('large-text');
const addAreaButton = document.getElementById('add-area');
const findTextButton = document.getElementById('find-text');
const findTextModelButton = document.getElementById(
  'find-text-model-button',
);
const findTextModel = document.getElementById('find-text-model');
const findTextModelStatus = document.getElementById('find-text-model-status');
const findTextModelDownload = document.getElementById('find-text-model-download');
const findTextModelCancel = document.getElementById('find-text-model-cancel');
const saveAreasButton = document.getElementById('save-areas');
const loadAreasInput = document.getElementById('load-areas');
const loadConfirm = document.getElementById('load-confirm');
const loadConfirmHeading = document.getElementById('load-confirm-heading');
const loadConfirmText = document.getElementById('load-confirm-text');
const loadConfirmReplace = document.getElementById('load-confirm-replace');
const loadConfirmCancel = document.getElementById('load-confirm-cancel');
const stepSizeInput = document.getElementById('step-size');
const textToleranceInput = document.getElementById('text-tolerance');
const edgeRadiusInput = document.getElementById('edge-radius');
const maxFailingInput = document.getElementById('max-failing-pct');
const maxTextShareInput = document.getElementById('max-text-share');

const emptyState = document.getElementById('empty-state');
const chooseImageButton = document.getElementById('choose-image');
const fileLabel = document.getElementById('file-label');
const previewFigure = document.getElementById('preview-figure');
const interactiveCanvas = document.getElementById('interactive');
const areaBoxes = document.getElementById('area-boxes');
const resizeHandles = document.getElementById('resize-handles');
const heatmapCanvas = document.getElementById('heatmap');
const showHeatmapInput = document.getElementById('show-heatmap');
const heatmapOpacityInput = document.getElementById('heatmap-opacity');
const heatmapOpacityValue = document.getElementById('heatmap-opacity-value');

const areaList = document.getElementById('area-list');
const areasEmpty = document.getElementById('areas-empty');

const suggestionsPanel = document.getElementById('suggestions-panel');
const suggestionsHeading = document.getElementById('suggestions-heading');
const suggestionsStatus = document.getElementById('suggestions-status');
const suggestionsModelNote = document.getElementById('suggestions-model-note');
const suggestionsEstimateNote = document.getElementById(
  'suggestions-estimate-note',
);
const suggestionsClassicalNote = document.getElementById(
  'suggestions-classical-note',
);
const suggestionsWarnings = document.getElementById('suggestions-warnings');
const suggestionsActions = document.getElementById('suggestions-actions');
const addAllSuggestionsButton = document.getElementById('add-all-suggestions');
const dismissAllSuggestionsButton = document.getElementById(
  'dismiss-all-suggestions',
);
const suggestionList = document.getElementById('suggestion-list');

const paletteEmpty = document.getElementById('palette-empty');
const paletteHint = document.getElementById('palette-hint');
const palettePhotoNote = document.getElementById('palette-photo-note');
const paletteSwatches = document.getElementById('palette-swatches');

const resultsPanel = document.getElementById('results-panel');
const statusBadge = document.getElementById('status-badge');
const statusSummary = document.getElementById('status-summary');
const errorBox = document.getElementById('error');
const staleNote = document.getElementById('stale-note');
const warningsList = document.getElementById('warnings');
const warningsHeading = document.getElementById('warnings-heading');
const reportJson = document.getElementById('report-json');
const announcementRegion = document.getElementById('area-announcements');

const state = {
  image: null,
  areas: [],
  selectedId: null,
  // Only the selected area shows its details, unless the user closed the row.
  rowClosed: false,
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
  palette: null,
  paletteError: null,
  suggestions: [],
  suggestionsSource: null,
  suggestionsSearched: false,
  suggestionsMessage: '',
  suggestionsWarnings: [],
  findTextRunning: false,
};

let suggestionsSignature = null;
let detectorUi = null;
let findTextController = null;
let findTextRunId = 0;
let findTextInvoker = null;

let analysisTimer = null;
let announceTimer = null;
let pendingAnnouncement = null;
let pendingAnnounce = null;
let lastUserActionAt = 0;
let estimateAnnounceTimer = null;
let pendingEstimateAnnouncement = null;
let pendingEstimateAfter = null;
let handlesAreaId = null;
const estimateTimers = new Map();

const HANDLE_NAMES = {
  nw: 'top left',
  n: 'top',
  ne: 'top right',
  e: 'right',
  se: 'bottom right',
  s: 'bottom',
  sw: 'bottom left',
  w: 'left',
};

const controller = createCanvasController({
  canvas: interactiveCanvas,
  getImage: () => state.image,
  getAreas: () => state.areas,
  getSelectedId: () => state.selectedId,
  onSelect: (id) => {
    state.selectedId = id;
    state.rowClosed = false;
  },
  onPreview: (rect) => {
    state.preview = rect;
  },
  onUpdateArea: (area) => {
    state.areas = state.areas.map((current) =>
      current.id === area.id ? area : current,
    );
    scheduleEstimate(area.id);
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

let pendingLoad = null;

/** Validate a colour with the core parser through WASM. */
function parseColourWithCore(value) {
  try {
    return parse_colour(String(value));
  } catch {
    return null;
  }
}

/** The analysis settings that belong in the areas file. */
function analysisSettings() {
  const request = buildRequest();
  delete request.areas;
  return request;
}

/** Enable the areas file controls only when they can work. */
function updateAreasFileControls() {
  saveAreasButton.disabled = !state.image;
  loadAreasInput.disabled = !state.image || !state.wasmReady;
}

/** Show a load failure in the existing role="alert" element. */
function showLoadError(message) {
  state.error = message;
  render();
}

/** Download the current areas and settings as a small JSON file. */
function saveAreas() {
  if (!state.image) {
    return;
  }
  const file = buildAreasFile({
    imageName: state.image.name,
    imageWidth: state.image.width,
    imageHeight: state.image.height,
    areas: state.areas,
    settings: analysisSettings(),
  });
  const blob = new Blob([`${JSON.stringify(file, null, 2)}\n`], {
    type: 'application/json',
  });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = areasFileName(state.image.name);
  document.body.append(link);
  link.click();
  link.remove();
  // Revoke after the click has started the download.
  setTimeout(() => URL.revokeObjectURL(url), 0);
  const count = state.areas.length;
  announce(`Saved ${count} area${count === 1 ? '' : 's'}`, { immediate: true });
}

/** Open the confirmation dialog for a validated areas file. */
function openLoadConfirm(result) {
  const count = result.areas.length;
  const current = state.areas.length;
  loadConfirmText.textContent =
    `This file has ${count} area${count === 1 ? '' : 's'} for this image. ` +
    `Loading it will replace the ${current} area${current === 1 ? '' : 's'} ` +
    'currently on the image.';
  loadConfirm.showModal();
  loadConfirmHeading.focus();
}

/** Restore the analysis settings saved in the file. */
function applyLoadedSettings(settings) {
  largeTextInput.checked = settings.threshold === 3.0;
  const setOptional = (input, value) => {
    input.value =
      typeof value === 'number' && Number.isFinite(value) ? String(value) : '';
  };
  setOptional(textToleranceInput, settings.text_tolerance);
  setOptional(edgeRadiusInput, settings.edge_radius);
  setOptional(maxFailingInput, settings.max_failing_pct);
  setOptional(maxTextShareInput, settings.max_text_share);
}

/** Replace the current areas with a validated file and re-run the analysis. */
function applyLoadedAreas(result) {
  cancelAllEstimates();
  state.areas = result.areas.map((area, index) => ({ id: index + 1, ...area }));
  state.nextId = nextAreaId(state.areas);
  state.selectedId = state.areas[0]?.id ?? null;
  state.rowClosed = true;
  state.preview = null;
  state.report = null;
  state.heatmap = null;
  state.stale = false;
  state.error = null;
  state.lastRequestJson = null;
  applyLoadedSettings(result.settings);
  rebuildList();
  render();
  scheduleAnalysis({ immediate: true });
  const count = state.areas.length;
  announce(`Loaded ${count} area${count === 1 ? '' : 's'}`, { immediate: true });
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

function statusForArea(area, index) {
  if (!hasTextColour(area)) {
    return 'unverified';
  }
  const requestIndex = requestIndexForArea(state.areas, index);
  const areaReport =
    requestIndex >= 0 ? state.report?.areas?.[requestIndex] : null;
  return areaReport?.status ?? 'unknown';
}

/**
 * The report to show in the overall badge and summary.
 *
 * The core report only covers areas with a text colour. Areas whose colour is
 * not set are shown as unverified here, so the overall result never claims a
 * pass for an area that was not measured.
 */
function reportForDisplay() {
  if (state.report) {
    const statuses = state.areas.map((area, index) => {
      if (!hasTextColour(area)) {
        return 'unverified';
      }
      const requestIndex = requestIndexForArea(state.areas, index);
      return state.report.areas?.[requestIndex]?.status ?? 'unknown';
    });
    let status = state.report.status;
    if (statuses.includes('fail')) {
      status = 'fail';
    } else if (statuses.includes('unverified')) {
      status = 'unverified';
    } else if (
      statuses.length > 0 &&
      statuses.every((value) => value === 'pass')
    ) {
      status = 'pass';
    }
    return {
      ...state.report,
      status,
      areas: statuses.map((value) => ({ status: value })),
    };
  }
  if (
    state.areas.length > 0 &&
    state.areas.every((area) => !hasTextColour(area))
  ) {
    return {
      status: 'unverified',
      areas: state.areas.map(() => ({ status: 'unverified' })),
      warnings: [],
    };
  }
  return null;
}

/**
 * Describe the current image, area count and overall result for assistive
 * technology. The heatmap itself is decorative; the failing-regions tables
 * carry its information as text.
 */
function updateCanvasLabel() {
  if (!state.image) {
    interactiveCanvas.setAttribute('aria-label', 'No image loaded.');
    return;
  }
  const count = state.areas.length;
  const areas = `${count} area${count === 1 ? '' : 's'}`;
  const display = reportForDisplay();
  const overall = display
    ? ` Overall result: ${display.status}.`
    : ' Results have not run yet.';
  interactiveCanvas.setAttribute(
    'aria-label',
    `Image ${state.image.width} by ${state.image.height} pixels with ${areas}.${overall}`,
  );
}

function selectArea(id) {
  if (state.selectedId === id && !state.rowClosed) {
    return;
  }
  state.selectedId = id;
  state.rowClosed = false;
  render();
}

function isRowOpen(id) {
  return state.selectedId === id && !state.rowClosed;
}

/** Open an area's row, or close it when it is already open. */
function toggleRow(id) {
  if (isRowOpen(id)) {
    state.rowClosed = true;
    render();
    return;
  }
  selectArea(id);
  // Closing the row above can move this one out of view.
  areaList
    .querySelector(`li[data-area-id="${id}"] .area-select`)
    ?.scrollIntoView({ block: 'nearest' });
}

/** After adding several areas, open the first that needs a colour, if any. */
function openFirstUnset(ids) {
  const added = state.areas.filter((area) => ids.includes(area.id));
  const unset = added.find((area) => !hasTextColour(area));
  state.selectedId = (unset ?? added[0])?.id ?? state.selectedId;
  state.rowClosed = unset === undefined;
}

/** The step size in image pixels from the labelled select (1, 10 or 50). */
function currentStep() {
  const value = Number(stepSizeInput.value);
  return value === 10 || value === 50 ? value : 1;
}

/**
 * Announce a short message through the polite live region.
 *
 * Moves and resizes are debounced so holding a key announces the final
 * position once. A delete passes `immediate` so the result is not delayed.
 * Every call is a user action: it records the time so a pending automatic
 * estimate waits until this announcement has had time to be read.
 */
function announce(message, { immediate = false, onAnnounce = null } = {}) {
  lastUserActionAt = Date.now();
  if (pendingEstimateAnnouncement !== null) {
    scheduleEstimateAnnouncement();
  }
  pendingAnnouncement = message;
  pendingAnnounce = onAnnounce;
  if (announceTimer !== null) {
    clearTimeout(announceTimer);
    announceTimer = null;
  }
  if (immediate) {
    const text = pendingAnnouncement;
    const after = pendingAnnounce;
    pendingAnnouncement = null;
    pendingAnnounce = null;
    if (announcementRegion.textContent !== text) {
      announcementRegion.textContent = text;
    }
    after?.();
    return;
  }
  announceTimer = setTimeout(() => {
    announceTimer = null;
    const text = pendingAnnouncement;
    const after = pendingAnnounce;
    pendingAnnouncement = null;
    pendingAnnounce = null;
    if (text && announcementRegion.textContent !== text) {
      announcementRegion.textContent = text;
    }
    after?.();
  }, ANNOUNCE_DEBOUNCE_MS);
}

/**
 * Queue an automatic estimate announcement behind any user-action one.
 *
 * The estimate is held for `ESTIMATE_ANNOUNCE_DELAY_MS` after the last user
 * action, so a delete or other user announcement is spoken first. A later user
 * action reschedules the pending estimate, so the user action always wins.
 */
function announceEstimate(message, { onAnnounce = null } = {}) {
  pendingEstimateAnnouncement = message;
  pendingEstimateAfter = onAnnounce;
  scheduleEstimateAnnouncement();
}

function scheduleEstimateAnnouncement() {
  if (estimateAnnounceTimer !== null) {
    clearTimeout(estimateAnnounceTimer);
    estimateAnnounceTimer = null;
  }
  if (pendingEstimateAnnouncement === null) {
    return;
  }
  const wait = Math.max(
    0,
    lastUserActionAt + ESTIMATE_ANNOUNCE_DELAY_MS - Date.now(),
  );
  estimateAnnounceTimer = setTimeout(() => {
    estimateAnnounceTimer = null;
    const text = pendingEstimateAnnouncement;
    const after = pendingEstimateAfter;
    pendingEstimateAnnouncement = null;
    pendingEstimateAfter = null;
    if (text && announcementRegion.textContent !== text) {
      announcementRegion.textContent = text;
    }
    after?.();
  }, wait);
}

/** The accessible name for an area box, stating its current geometry. */
function boxLabel(area, index) {
  return `Area ${index + 1}, x ${area.x}, y ${area.y}, ${area.width} by ${area.height}`;
}

/** Write the current geometry into a box's accessible name. */
function updateBoxLabel(id) {
  const area = areaById(id);
  const index = state.areas.findIndex((current) => current.id === id);
  if (!area || index < 0) {
    return;
  }
  const box = areaBoxes.querySelector(`[data-area-id="${id}"]`);
  if (box) {
    box.setAttribute('aria-label', boxLabel(area, index));
  }
}

/**
 * Explain why an adjustment did not change the area, or return an empty string.
 *
 * A move that does not change the area is blocked by the image edge in the
 * direction of travel. A resize that does not change the area is blocked by
 * the image edge or the 1x1 minimum, depending on which edge the handle moves.
 */
function edgeMessage(previous, next, key, modifiers) {
  if (
    previous.x !== next.x ||
    previous.y !== next.y ||
    previous.width !== next.width ||
    previous.height !== next.height
  ) {
    return '';
  }
  const { shift = false, alt = false } = modifiers ?? {};
  if (!shift) {
    switch (key) {
      case 'ArrowLeft':
        return 'At the left edge.';
      case 'ArrowRight':
        return 'At the right edge.';
      case 'ArrowUp':
        return 'At the top edge.';
      case 'ArrowDown':
        return 'At the bottom edge.';
      default:
        return '';
    }
  }
  if (alt) {
    switch (key) {
      case 'ArrowLeft':
        return 'At the left edge.';
      case 'ArrowRight':
        return 'At minimum size.';
      case 'ArrowUp':
        return 'At the top edge.';
      case 'ArrowDown':
        return 'At minimum size.';
      default:
        return '';
    }
  }
  switch (key) {
    case 'ArrowLeft':
      return 'At minimum size.';
    case 'ArrowRight':
      return 'At the right edge.';
    case 'ArrowUp':
      return 'At minimum size.';
    case 'ArrowDown':
      return 'At the bottom edge.';
    default:
      return '';
  }
}

function announceAreaChange(area, edge = '') {
  const index = state.areas.findIndex((current) => current.id === area.id);
  if (index < 0) {
    return;
  }
  const name = `Area ${index + 1}`;
  const suffix = edge ? ` ${edge}` : '';
  announce(
    `${name} changed. Width ${area.width}, height ${area.height}, position x ${area.x}, y ${area.y}.${suffix}`,
    { onAnnounce: () => updateBoxLabel(area.id) },
  );
}

/** Create one focusable box over the canvas for an area. */
function createBox(area) {
  const box = document.createElement('div');
  box.className = 'area-box';
  box.dataset.areaId = String(area.id);
  box.setAttribute('role', 'group');
  box.setAttribute('aria-roledescription', 'adjustable area');
  box.setAttribute('aria-describedby', 'area-keyboard-help');
  box.addEventListener('focus', () => {
    selectArea(area.id);
    updateBoxLabel(area.id);
  });
  box.addEventListener('keydown', (event) => handleBoxKeydown(event, area.id));
  return box;
}

/**
 * Keep one absolutely positioned box per area, matching the drawn rectangle.
 *
 * Only the selected area's box is in the tab order; the others are reached by
 * selecting them in the areas list or by clicking them on the canvas.
 */
function renderBoxes({ skipLabels = false } = {}) {
  const image = state.image;
  if (!image || state.areas.length === 0) {
    areaBoxes.replaceChildren();
    areaBoxes.hidden = true;
    return;
  }
  areaBoxes.hidden = false;

  const existing = new Map(
    Array.from(areaBoxes.children).map((box) => [Number(box.dataset.areaId), box]),
  );
  state.areas.forEach((area, index) => {
    let box = existing.get(area.id);
    const isNew = !box;
    if (isNew) {
      box = createBox(area);
      areaBoxes.append(box);
    }
    existing.delete(area.id);
    box.style.left = `${(area.x / image.width) * 100}%`;
    box.style.top = `${(area.y / image.height) * 100}%`;
    box.style.width = `${(area.width / image.width) * 100}%`;
    box.style.height = `${(area.height / image.height) * 100}%`;
    box.tabIndex = area.id === state.selectedId ? 0 : -1;
    if (isNew || !skipLabels) {
      box.setAttribute('aria-label', boxLabel(area, index));
    }
  });
  for (const box of existing.values()) {
    box.remove();
  }
}

/** Handle the keys that adjust or delete the focused area box. */
function handleBoxKeydown(event, id) {
  if (event.defaultPrevented || event.metaKey) {
    return;
  }
  const target = event.target;
  if (target.closest?.('input, select, textarea, summary, [contenteditable="true"]')) {
    return;
  }
  const area = areaById(id);
  if (!area || !state.image) {
    return;
  }
  if (event.key === 'Delete' || event.key === 'Backspace') {
    event.preventDefault();
    deleteArea(id);
    return;
  }
  const adjustment = adjustAreaForKey(
    area,
    event.key,
    {
      shift: event.shiftKey,
      alt: event.altKey,
      ctrl: event.ctrlKey,
      meta: event.metaKey,
    },
    currentStep(),
    state.image.width,
    state.image.height,
  );
  if (!adjustment) {
    return;
  }
  event.preventDefault();
  updateArea(adjustment.area);
  scheduleEstimate(adjustment.area.id);
  render({ skipBoxLabels: true });
  scheduleAnalysis();
  announceAreaChange(
    adjustment.area,
    edgeMessage(area, adjustment.area, event.key, {
      shift: event.shiftKey,
      alt: event.altKey,
    }),
  );
}

/**
 * Place one 24x24 CSS px button over each resize handle of the selected area.
 * The buttons are the pointer targets; the keyboard resizes with Shift or
 * Shift+Alt plus the arrow keys on a focused area box, or with the number
 * inputs. Handles stay out of the tab order.
 */
function renderHandles() {
  const selected = state.areas.find((area) => area.id === state.selectedId);
  if (!state.image || !selected) {
    handlesAreaId = null;
    resizeHandles.replaceChildren();
    resizeHandles.hidden = true;
    return;
  }
  resizeHandles.hidden = false;

  if (handlesAreaId !== selected.id || resizeHandles.childElementCount !== HANDLES.length) {
    const index = state.areas.indexOf(selected);
    resizeHandles.replaceChildren();
    for (const handle of HANDLES) {
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'resize-handle';
      button.dataset.handle = handle;
      button.tabIndex = -1;
      button.setAttribute(
        'aria-label',
        `Resize Area ${index + 1} from the ${HANDLE_NAMES[handle]} handle`,
      );
      button.addEventListener('pointerdown', (event) => {
        controller.beginResize(event, handle);
      });
      resizeHandles.append(button);
    }
    handlesAreaId = selected.id;
  }

  const positions = handlePositions(selected);
  for (const button of resizeHandles.children) {
    const position = positions[button.dataset.handle];
    // Keep the 24 px button fully inside the stage. Without this clamp a handle
    // on the image edge would stick out and cause horizontal page overflow at
    // narrow viewports.
    button.style.left = `clamp(12px, ${(position.x / state.image.width) * 100}%, calc(100% - 12px))`;
    button.style.top = `clamp(12px, ${(position.y / state.image.height) * 100}%, calc(100% - 12px))`;
  }
}

/**
 * Compute the dominant colours once, from the RGBA buffer already stored for
 * the analysis. The image is never decoded a second time.
 */
function computePalette() {
  if (!state.wasmReady || !state.image) {
    return;
  }
  try {
    const json = dominant_colours(
      state.image.rgba,
      state.image.width,
      state.image.height,
      MAX_SWATCHES,
    );
    state.palette = JSON.parse(json);
    state.paletteError = null;
  } catch (error) {
    state.palette = null;
    state.paletteError = friendlyError(messageOf(error));
  }
  renderPalette();
}

/** Build the swatch buttons for the current palette. */
function renderPalette() {
  paletteSwatches.replaceChildren();
  const hasImage = state.image !== null;
  if (!hasImage) {
    paletteEmpty.hidden = false;
    paletteEmpty.textContent = 'Load an image to see its colours.';
    paletteSwatches.hidden = true;
    paletteHint.hidden = true;
    palettePhotoNote.hidden = true;
    return;
  }

  const palette = state.palette;
  if (!palette) {
    paletteEmpty.hidden = false;
    paletteEmpty.textContent =
      state.paletteError ?? 'Colours are not available for this image.';
    paletteSwatches.hidden = true;
    paletteHint.hidden = true;
    palettePhotoNote.hidden = true;
    return;
  }

  paletteEmpty.hidden = true;
  paletteSwatches.hidden = false;
  paletteSwatches.dataset.flatGraphic = String(palette.flat_graphic);
  paletteSwatches.dataset.topShare = String(palette.top_share);
  for (const colour of palette.colours) {
    const percent = (colour.share * 100).toFixed(1);
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'swatch';
    button.dataset.colour = colour.colour;
    button.dataset.share = String(colour.share);
    button.setAttribute(
      'aria-label',
      `Use colour ${colour.colour}, ${percent} percent of the image`,
    );

    const chip = document.createElement('span');
    chip.className = 'swatch-chip';
    chip.style.backgroundColor = colour.colour;
    chip.setAttribute('aria-hidden', 'true');

    const text = document.createElement('span');
    text.className = 'swatch-text';
    const hex = document.createElement('span');
    hex.className = 'swatch-hex';
    hex.textContent = colour.colour;
    const share = document.createElement('span');
    share.className = 'swatch-share';
    share.textContent = `${percent}%`;
    text.append(hex, share);

    button.append(chip, text);
    button.addEventListener('click', () => applySwatch(colour.colour));
    paletteSwatches.append(button);
  }
  updatePaletteState();
}

/** Update the swatches' disabled state and the visible hints without rebuilding. */
function updatePaletteState() {
  const hasSelection =
    state.selectedId !== null &&
    state.areas.some((area) => area.id === state.selectedId);
  for (const button of paletteSwatches.querySelectorAll('button.swatch')) {
    button.disabled = !hasSelection;
  }
  paletteHint.hidden = !state.image || !state.palette || hasSelection;
  palettePhotoNote.hidden =
    !state.image || !state.palette || state.palette.flat_graphic !== false;
}

/** Apply a swatch colour to the selected area and announce the change. */
function applySwatch(colour) {
  const area = areaById(state.selectedId);
  if (!area) {
    return;
  }
  const index = state.areas.findIndex((current) => current.id === area.id);
  cancelEstimate(area.id);
  updateArea({
    ...area,
    colour,
    colourEstimated: false,
    colourSuggested: false,
    colourCandidates: [],
  });
  render();
  scheduleAnalysis();
  announce(`Area ${index + 1} colour set to ${colour}`, { immediate: true });
}

/** Apply a low-confidence candidate the person chose, then focus the field. */
function applySuggestion(areaId, colour) {
  const area = areaById(areaId);
  const index = state.areas.findIndex((current) => current.id === areaId);
  if (!area || index < 0) {
    return;
  }
  cancelEstimate(areaId);
  updateArea({
    ...area,
    colour,
    colourEstimated: false,
    colourSuggested: true,
    colourCandidates: [],
  });
  render();
  scheduleAnalysis();
  announce(
    `Area ${index + 1} text colour set to ${colour} from a suggestion. Check it.`,
    { immediate: true },
  );
  const item = areaList.querySelector(`li[data-area-id="${areaId}"]`);
  item?.querySelector('[data-field="colour"]')?.focus();
}

/** True when a model suggestion carries a High-confidence colour estimate. */
function hasEstimatedColour(suggestion) {
  return (
    suggestion?.source === 'model' &&
    suggestion.estimate?.confidence === 'high' &&
    typeof suggestion.estimate.colour === 'string'
  );
}

/** True when a model suggestion has low-confidence colours to choose from. */
function hasPossibleColours(suggestion) {
  return (
    suggestion?.source === 'model' &&
    suggestion.estimate?.confidence === 'low' &&
    Array.isArray(suggestion.estimate.candidates) &&
    suggestion.estimate.candidates.length > 0
  );
}

/** The candidate hex colours from an estimate, in score order. */
function candidateColours(estimate) {
  if (!Array.isArray(estimate?.candidates)) {
    return [];
  }
  return estimate.candidates
    .map((candidate) => candidate?.colour)
    .filter((colour) => typeof colour === 'string' && colour !== '');
}

/** True when two candidate lists hold the same colours in the same order. */
function sameCandidates(left, right) {
  const a = Array.isArray(left) ? left : [];
  const b = Array.isArray(right) ? right : [];
  return a.length === b.length && a.every((value, index) => value === b[index]);
}

/**
 * Estimate the text colour for one model box.
 *
 * The full frame is passed, not a crop. The estimator's component-height cap
 * is relative to the frame height, so a crop can reject components the full
 * frame keeps and change the confidence. The equivalence test in
 * `web/tests/estimate-crop.spec.js` records the difference; see
 * `docs/DECISIONS.md`. A box is clamped to the image before this is called, so
 * an error here is unexpected; it is treated as "not estimated" rather than
 * guessing a colour.
 */
function estimateForBox(box) {
  try {
    const json = estimate_text_colour(
      state.image.rgba,
      state.image.width,
      state.image.height,
      box.x,
      box.y,
      box.width,
      box.height,
    );
    return JSON.parse(json);
  } catch {
    return { colour: null, confidence: 'none', score: 0, runner_up: 0 };
  }
}

/** Cancel a pending automatic colour estimate for one area. */
function cancelEstimate(areaId) {
  const timer = estimateTimers.get(areaId);
  if (timer !== undefined) {
    clearTimeout(timer);
    estimateTimers.delete(areaId);
  }
}

/** Cancel every pending automatic colour estimate. */
function cancelAllEstimates() {
  for (const timer of estimateTimers.values()) {
    clearTimeout(timer);
  }
  estimateTimers.clear();
}

/**
 * Schedule an automatic colour estimate for an area whose box just changed.
 *
 * The estimate runs only after the box has been unchanged for
 * `ESTIMATE_DEBOUNCE_MS`, so a drag or a burst of key presses estimates the
 * final box once. A later change cancels the pending run.
 */
function scheduleEstimate(areaId) {
  if (
    !state.image ||
    !state.wasmReady ||
    areaId === null ||
    areaId === undefined
  ) {
    return;
  }
  cancelEstimate(areaId);
  estimateTimers.set(
    areaId,
    setTimeout(() => {
      estimateTimers.delete(areaId);
      runEstimate(areaId, { explicit: false });
    }, ESTIMATE_DEBOUNCE_MS),
  );
}

/**
 * Estimate one area's text colour and apply the result.
 *
 * The same rules as a model suggestion: a High estimate sets the colour and
 * the estimated marker; Low or None leaves the colour not set (and clears an
 * old estimate). A Low estimate with candidates stores them so the page can
 * offer them as suggestions; None stores none. A colour the user entered is
 * never changed by the automatic run. The explicit button may replace a user
 * colour, and says so.
 */
function runEstimate(areaId, { explicit = false } = {}) {
  const area = areaById(areaId);
  const index = state.areas.findIndex((current) => current.id === areaId);
  if (!area || index < 0 || !state.image) {
    return;
  }
  const name = `Area ${index + 1}`;
  const userColour = hasTextColour(area) && !area.colourEstimated;
  if (!explicit && userColour) {
    return;
  }
  const estimate = estimateForBox(area);
  const high =
    estimate.confidence === 'high' && typeof estimate.colour === 'string';
  const candidates = candidateColours(estimate);
  const low = estimate.confidence === 'low' && candidates.length > 0;

  if (high) {
    const nextColour = estimate.colour;
    const changed =
      area.colour !== nextColour ||
      area.colourEstimated !== true ||
      area.colourSuggested === true ||
      (area.colourCandidates?.length ?? 0) > 0;
    if (changed) {
      updateArea({
        ...area,
        colour: nextColour,
        colourEstimated: true,
        colourSuggested: false,
        colourCandidates: [],
      });
      render();
      scheduleAnalysis();
    }
    if (explicit && userColour) {
      announce(`${name}: replaced ${area.colour} with estimated ${nextColour}.`, {
        immediate: true,
      });
    } else if (explicit) {
      announce(`${name}: text colour estimated ${nextColour}.`, {
        immediate: true,
      });
    } else if (changed) {
      announceEstimate(`${name}: text colour estimated ${nextColour}.`);
    }
    return;
  }

  // Low or None. A user colour is never changed, even by the explicit button.
  if (userColour) {
    if (explicit) {
      announce(`${name}: could not estimate the text colour. Set it yourself.`, {
        immediate: true,
      });
    }
    return;
  }

  const nextCandidates = low ? candidates : [];
  const changed =
    area.colour !== null ||
    area.colourEstimated === true ||
    area.colourSuggested === true ||
    !sameCandidates(area.colourCandidates, nextCandidates);
  if (changed) {
    updateArea({
      ...area,
      colour: null,
      colourEstimated: false,
      colourSuggested: false,
      colourCandidates: nextCandidates,
    });
    render();
    scheduleAnalysis();
  }
  if (explicit) {
    announce(`${name}: could not estimate the text colour. Set it yourself.`, {
      immediate: true,
    });
  } else if (changed) {
    announceEstimate(
      `${name}: could not estimate the text colour. Set it yourself.`,
    );
  }
}

/** The message for one detection result, shown in the polite live region. */
function messageForDetection(detection) {
  if (!detection.flat_graphic) {
    return (
      detection.warnings?.[0] ??
      'This image looks photographic; automatic suggestions only work on flat graphics with solid-colour text.'
    );
  }
  const count = detection.proposals.length;
  if (count === 0) {
    return 'No text found. This is not a pass. You can still add areas yourself.';
  }
  return `${count} suggestion${count === 1 ? '' : 's'} found.`;
}

function setFindTextModelStatus(text) {
  if (findTextModelStatus.textContent !== text) {
    findTextModelStatus.textContent = text;
  }
}

function showFindTextModelPrompt(text) {
  findTextModel.hidden = false;
  setFindTextModelStatus(text);
}

function hideFindTextModel() {
  findTextModel.hidden = true;
  findTextModelDownload.hidden = true;
  findTextModelCancel.hidden = true;
  setFindTextModelStatus('');
}

/**
 * Run the automatic suggestion pass once, on demand.
 *
 * The classical detector always runs first. On a flat graphic the result is
 * exactly the Slice 5c.1 behaviour and the model is never touched. On a photo
 * the page offers or runs the local text detection model.
 */
async function findText() {
  if (!state.wasmReady || !state.image || state.findTextRunning) {
    return;
  }
  hideFindTextModel();
  let detection;
  try {
    const options = {};
    const tolerance = textToleranceInput.valueAsNumber;
    if (Number.isFinite(tolerance)) {
      options.text_tolerance = Math.round(tolerance);
    }
    const json = propose_areas(
      state.image.rgba,
      state.image.width,
      state.image.height,
      JSON.stringify(options),
    );
    detection = JSON.parse(json);
  } catch (error) {
    state.error = friendlyError(messageOf(error));
    render();
    return;
  }

  if (detection.flat_graphic) {
    state.suggestions = detection.proposals.map((proposal, index) => ({
      ...proposal,
      id: index + 1,
      source: 'classical',
    }));
    state.suggestionsSource = 'classical';
    state.suggestionsSearched = true;
    state.suggestionsMessage = messageForDetection(detection);
    state.suggestionsWarnings = detection.warnings ?? [];
    render();
    suggestionsHeading.focus();
    return;
  }

  // A photo: keep the existing photographic warning in the suggestions panel,
  // then offer or run the local model.
  state.suggestions = [];
  state.suggestionsSource = null;
  state.suggestionsSearched = true;
  state.suggestionsMessage = messageForDetection(detection);
  state.suggestionsWarnings = detection.warnings ?? [];
  render();
  findTextInvoker = findTextButton;
  await startModelFlow();
}

/**
 * Run the text detection model on the current image, on demand.
 *
 * This is the explicit user choice: it never runs the classical detector and
 * works on any image, including one the classical check calls a flat graphic.
 */
async function findTextWithModel() {
  if (!state.wasmReady || !state.image || state.findTextRunning) {
    return;
  }
  hideFindTextModel();
  findTextInvoker = findTextModelButton;
  await startModelFlow({ explicit: true });
}

/** Offer the model download, or run it when it is already stored. */
async function startModelFlow({ explicit = false } = {}) {
  const support = detectorSupport();
  if (!support.supported) {
    showFindTextModelPrompt(
      `Text detection is not available: ${support.reason} ` +
        'You can still draw areas yourself.',
    );
    return;
  }
  let status;
  try {
    status = await modelStatus();
  } catch (error) {
    showFindTextModelPrompt(mapDownloadError(error));
    return;
  }
  if (status.state !== 'ready') {
    showFindTextModelPrompt(
      explicit
        ? 'Finding text with the text detection model needs the model. ' +
            'Download it to continue.'
        : 'This looks like a photo. Finding text on photos needs the text ' +
            'detection model.',
    );
    findTextModelDownload.hidden = false;
    return;
  }
  await runModelDetection();
}

/** Run the local model on the current image and list its boxes. */
async function runModelDetection() {
  if (state.findTextRunning || !state.image) {
    return;
  }
  const image = state.image;
  const runId = ++findTextRunId;
  const invoker = findTextInvoker ?? findTextButton;
  state.findTextRunning = true;
  findTextButton.disabled = true;
  findTextModelButton.disabled = true;
  findTextButton.setAttribute('aria-describedby', 'find-text-model-status');
  findTextModelButton.setAttribute(
    'aria-describedby',
    'find-text-model-status',
  );
  findTextModel.hidden = false;
  findTextModelDownload.hidden = true;
  findTextModelCancel.hidden = false;
  findTextModelCancel.focus();
  setFindTextModelStatus('Preparing image');
  findTextController = new AbortController();
  let focusFindButton = false;
  try {
    const result = await detectText(image.canvas, image.width, image.height, {
      signal: findTextController.signal,
      onProgress: (progress) => {
        if (progress.phase === 'prepare') {
          setFindTextModelStatus('Preparing image');
        } else if (progress.phase === 'run') {
          setFindTextModelStatus('Looking for text on this device');
        }
      },
    });
    if (state.image !== image || runId !== findTextRunId) {
      return;
    }
    const boxes = result.boxes.map((box) =>
      clampArea({ ...box }, image.width, image.height),
    );
    state.suggestions = boxes.map((box, index) => ({
      ...box,
      id: index + 1,
      source: 'model',
      estimate: estimateForBox(box),
    }));
    state.suggestionsSource = 'model';
    state.suggestionsSearched = true;
    state.suggestionsWarnings = [];
    const estimated = state.suggestions.filter(hasEstimatedColour).length;
    const possible = state.suggestions.filter(hasPossibleColours).length;
    const possibleText =
      possible > 0
        ? ` ${possible} ${
            possible === 1 ? 'has' : 'have'
          } possible colours to choose from.`
        : '';
    state.suggestionsMessage =
      boxes.length === 0
        ? 'No text found. That does not mean the image passes: add areas ' +
          'yourself where there is text.'
        : `Found ${boxes.length} possible text line${
            boxes.length === 1 ? '' : 's'
          }. ${estimated} ${
            estimated === 1 ? 'has' : 'have'
          } an estimated text colour.${possibleText}`;
    render();
    suggestionsHeading.focus();
    hideFindTextModel();
  } catch (error) {
    if (state.image !== image || runId !== findTextRunId) {
      return;
    }
    if (error?.kind === 'aborted' || error?.name === 'AbortError') {
      findTextModelCancel.hidden = true;
      setFindTextModelStatus('Detection cancelled. Nothing changed.');
      focusFindButton = true;
      return;
    }
    if (error?.kind === 'missing') {
      findTextModelDownload.hidden = false;
      findTextModelCancel.hidden = true;
      setFindTextModelStatus(
        'The model files are missing from browser storage. Download the ' +
          'model again.',
      );
      await detectorUi?.refresh();
      focusFindButton = true;
      return;
    }
    findTextModelDownload.hidden = true;
    findTextModelCancel.hidden = true;
    setFindTextModelStatus(mapDownloadError(error));
    focusFindButton = true;
  } finally {
    state.findTextRunning = false;
    findTextButton.disabled = !state.image || !state.wasmReady;
    findTextModelButton.disabled = !state.image || !state.wasmReady;
    findTextButton.removeAttribute('aria-describedby');
    findTextModelButton.removeAttribute('aria-describedby');
    findTextController = null;
    findTextInvoker = null;
    // The button is disabled while the run is in progress, so focus it only
    // after it is enabled again.
    if (focusFindButton) {
      invoker.focus();
    }
  }
}

/** Build the suggestion list, message and warnings. */
function renderSuggestions() {
  if (!state.suggestionsSearched) {
    suggestionsPanel.hidden = true;
    suggestionsModelNote.hidden = true;
    suggestionsClassicalNote.hidden = true;
    suggestionsSignature = null;
    return;
  }
  suggestionsPanel.hidden = false;

  const signature = JSON.stringify({
    suggestions: state.suggestions,
    source: state.suggestionsSource,
    message: state.suggestionsMessage,
    warnings: state.suggestionsWarnings,
  });
  if (signature === suggestionsSignature) {
    return;
  }
  suggestionsSignature = signature;

  if (suggestionsStatus.textContent !== state.suggestionsMessage) {
    suggestionsStatus.textContent = state.suggestionsMessage;
  }

  suggestionsModelNote.hidden = !(
    state.suggestionsSource === 'model' && state.suggestions.length > 0
  );
  suggestionsClassicalNote.hidden = !(
    state.suggestionsSource === 'classical' && state.suggestions.length > 0
  );
  // The extra honesty sentence is shown only when a suggestion actually shows
  // an estimated colour. Low and None show a text note instead.
  suggestionsEstimateNote.hidden = !state.suggestions.some(hasEstimatedColour);

  suggestionsWarnings.replaceChildren();
  for (const warning of state.suggestionsWarnings) {
    const paragraph = document.createElement('p');
    paragraph.className = 'help';
    paragraph.textContent = warning;
    suggestionsWarnings.append(paragraph);
  }

  const hasSuggestions = state.suggestions.length > 0;
  suggestionsActions.hidden = !hasSuggestions;
  suggestionList.hidden = !hasSuggestions;
  suggestionList.replaceChildren();

  state.suggestions.forEach((suggestion, index) => {
    const item = document.createElement('li');
    item.className = 'suggestion-item';
    item.dataset.suggestionIndex = String(index);

    const text = document.createElement('p');
    text.className = 'suggestion-text';
    const number = document.createElement('strong');
    number.textContent = `Suggestion ${index + 1}:`;
    if (suggestion.source === 'model') {
      // No probability or confidence number: it would be false precision. The
      // box is a starting point, and the permanent note says so. A High
      // estimate shows the hex as text, never colour alone. Low says the colour
      // is uncertain and None says it was not estimated.
      text.append(
        number,
        document.createTextNode(
          ` from the text detection model, x ${suggestion.x}, y ${suggestion.y}, ` +
            `${suggestion.width} by ${suggestion.height}. `,
        ),
      );
      if (hasEstimatedColour(suggestion)) {
        const chip = document.createElement('span');
        chip.className = 'suggestion-chip';
        chip.style.backgroundColor = suggestion.estimate.colour;
        chip.setAttribute('aria-hidden', 'true');
        const hex = document.createElement('span');
        hex.className = 'suggestion-hex';
        hex.textContent = suggestion.estimate.colour;
        text.append(
          document.createTextNode('Estimated text colour '),
          chip,
          hex,
          document.createTextNode('.'),
        );
      } else if (hasPossibleColours(suggestion)) {
        text.append(
          document.createTextNode(
            'Text colour uncertain. Add it as an area to choose from the possible colours.',
          ),
        );
      } else {
        text.append(document.createTextNode('Text colour not estimated.'));
      }
    } else {
      const chip = document.createElement('span');
      chip.className = 'suggestion-chip';
      chip.style.backgroundColor = suggestion.colour;
      chip.setAttribute('aria-hidden', 'true');
      const hex = document.createElement('span');
      hex.className = 'suggestion-hex';
      hex.textContent = suggestion.colour;
      const confidence = document.createElement('span');
      confidence.className = 'suggestion-confidence';
      confidence.textContent =
        suggestion.confidence === 'high'
          ? 'High confidence'
          : `Low confidence: ${suggestion.reason}`;
      text.append(
        number,
        document.createTextNode(' colour '),
        chip,
        hex,
        document.createTextNode(
          `, x ${suggestion.x}, y ${suggestion.y}, ${suggestion.width} by ${suggestion.height}, `,
        ),
        confidence,
      );
    }

    const actions = document.createElement('div');
    actions.className = 'suggestion-actions';
    const add = document.createElement('button');
    add.type = 'button';
    add.dataset.action = 'add';
    add.textContent = 'Add as area';
    add.setAttribute('aria-label', `Add Suggestion ${index + 1} as an area`);
    const dismiss = document.createElement('button');
    dismiss.type = 'button';
    dismiss.dataset.action = 'dismiss';
    dismiss.textContent = 'Dismiss';
    dismiss.setAttribute('aria-label', `Dismiss Suggestion ${index + 1}`);
    actions.append(add, dismiss);

    item.append(text, actions);
    suggestionList.append(item);
  });
}

/** Move focus to the suggestion now at `index`, or to the find button. */
function focusSuggestionOrButton(index) {
  const next =
    suggestionList.querySelector(
      `li[data-suggestion-index="${index}"] button[data-action="add"]`,
    ) ?? suggestionList.querySelector('li:last-child button[data-action="add"]');
  if (next) {
    next.focus();
  } else {
    findTextButton.focus();
  }
}

/** Replace the list, and the "Found N" message once nothing is left in it. */
function setRemainingSuggestions(suggestions) {
  state.suggestions = suggestions;
  if (suggestions.length === 0) {
    state.suggestionsMessage = 'No suggestions left.';
  }
}

/** Accept one suggestion as a normal area, then remove it from the list. */
function addSuggestion(index) {
  const suggestion = state.suggestions[index];
  if (!suggestion) {
    return;
  }
  const estimated = hasEstimatedColour(suggestion);
  const possible = hasPossibleColours(suggestion);
  const id = addArea({
    x: suggestion.x,
    y: suggestion.y,
    width: suggestion.width,
    height: suggestion.height,
    colour:
      suggestion.source === 'model'
        ? estimated
          ? suggestion.estimate.colour
          : null
        : suggestion.colour,
    colourEstimated: estimated,
    colourSuggested: false,
    colourCandidates: possible ? candidateColours(suggestion.estimate) : [],
  });
  setRemainingSuggestions(
    state.suggestions.filter((_, current) => current !== index),
  );
  render();
  scheduleAnalysis();
  if (estimated) {
    const areaIndex = state.areas.findIndex((area) => area.id === id);
    announce(
      `Area ${areaIndex + 1} added. Text colour estimated from the image. Check it.`,
      { immediate: true },
    );
  }
  focusSuggestionOrButton(index);
}

/** Remove one suggestion without adding an area. */
function dismissSuggestion(index) {
  if (!state.suggestions[index]) {
    return;
  }
  setRemainingSuggestions(
    state.suggestions.filter((_, current) => current !== index),
  );
  render();
  focusSuggestionOrButton(index);
}

/** Accept every suggestion as a normal area. */
function addAllSuggestions() {
  if (state.suggestions.length === 0) {
    return;
  }
  const count = state.suggestions.length;
  let estimated = 0;
  const added = [];
  for (const suggestion of state.suggestions) {
    const high = hasEstimatedColour(suggestion);
    const possible = hasPossibleColours(suggestion);
    if (high) {
      estimated += 1;
    }
    const id = addArea({
      x: suggestion.x,
      y: suggestion.y,
      width: suggestion.width,
      height: suggestion.height,
      colour:
        suggestion.source === 'model'
          ? high
            ? suggestion.estimate.colour
            : null
          : suggestion.colour,
      colourEstimated: high,
      colourSuggested: false,
      colourCandidates: possible ? candidateColours(suggestion.estimate) : [],
    });
    added.push(id);
  }
  openFirstUnset(added);
  setRemainingSuggestions([]);
  render();
  scheduleAnalysis();
  if (estimated > 0) {
    announce(
      `Added ${count} area${count === 1 ? '' : 's'}. ${estimated} ${
        estimated === 1 ? 'has' : 'have'
      } an estimated text colour. Check ${estimated === 1 ? 'it' : 'them'}.`,
      { immediate: true },
    );
  }
  findTextButton.focus();
}

/** Remove every suggestion without adding areas. */
function dismissAllSuggestions() {
  setRemainingSuggestions([]);
  render();
  findTextButton.focus();
}

function render({ skipInput, skipBoxLabels = false } = {}) {
  renderScene(interactiveCanvas, {
    image: state.image,
    areas: state.areas,
    selectedId: state.selectedId,
    preview: state.preview,
    suggestions: state.suggestions,
    statusForArea,
    heatmapCanvas: state.heatmap ? heatmapCanvas : null,
    showHeatmap: showHeatmapInput.checked,
    opacity: heatmapOpacityInput.valueAsNumber,
  });
  renderBoxes({ skipLabels: skipBoxLabels });
  renderHandles();
  renderSuggestions();
  updateCanvasLabel();
  updatePaletteState();

  const active = document.activeElement;
  const defaultSkip = areaList.contains(active) ? active : null;
  syncList(skipInput === undefined ? defaultSkip : skipInput);

  renderOverall(
    {
      badge: statusBadge,
      summary: statusSummary,
      warnings: warningsList,
      warningsHeading,
    },
    {
      report: reportForDisplay(),
      areaCount: state.areas.length,
      stale: state.stale,
    },
  );
  renderReportJson(reportJson, state.report);

  resultsPanel.classList.toggle('stale', state.stale);
  staleNote.hidden = !state.stale;
  const error = state.error ?? '';
  if (errorBox.textContent !== error) {
    errorBox.textContent = error;
  }
  // The element stays in the layout so showing or clearing a message never
  // shifts the canvas. CSS hides it visually while it is empty.
  errorBox.hidden = false;
}

function rebuildList() {
  areaList.replaceChildren();
  areasEmpty.hidden = state.areas.length > 0;
  areaList.hidden = state.areas.length === 0;

  state.areas.forEach((area, index) => {
    const item = document.createElement('li');
    item.className = 'area-item';
    item.dataset.areaId = String(area.id);

    const header = document.createElement('h3');
    header.className = 'area-header';

    const select = document.createElement('button');
    select.type = 'button';
    select.className = 'area-select';
    select.dataset.action = 'select';
    select.setAttribute('aria-expanded', 'false');
    select.setAttribute('aria-controls', `area-${area.id}-details`);
    const number = document.createElement('span');
    number.className = 'area-number';
    number.textContent = `Area ${index + 1}`;
    const crop = document.createElement('canvas');
    crop.className = 'area-crop';
    crop.setAttribute('aria-hidden', 'true');
    const ratio = document.createElement('span');
    ratio.className = 'area-ratio';
    const badge = createBadge('none');
    select.append(number, crop, ratio, badge);

    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'area-delete';
    remove.dataset.action = 'delete';
    remove.setAttribute('aria-label', `Delete Area ${index + 1}`);
    remove.textContent = 'Delete';

    header.append(select);

    const controls = document.createElement('div');
    controls.className = 'area-controls';
    const position = document.createElement('details');
    position.className = 'area-position';
    position.dataset.group = 'position';
    const positionSummary = document.createElement('summary');
    positionSummary.textContent = 'Position and size';
    const positionFields = document.createElement('div');
    positionFields.className = 'area-position-fields';
    position.append(positionSummary, positionFields);

    const numberFields = [
      ['x', 'Left', '0'],
      ['y', 'Top', '0'],
      ['width', 'Width', '1'],
      ['height', 'Height', '1'],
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
      positionFields.append(wrap);
    }

    const colourWrap = document.createElement('div');
    colourWrap.className = 'colour-field';
    const colourLabel = document.createElement('label');
    colourLabel.htmlFor = `area-${area.id}-colour`;
    colourLabel.textContent = 'Text colour';
    const colourInput = document.createElement('input');
    colourInput.type = 'text';
    colourInput.id = `area-${area.id}-colour`;
    colourInput.dataset.field = 'colour';
    colourInput.spellcheck = false;
    colourInput.autocomplete = 'off';
    colourInput.placeholder = 'Not set';
    colourInput.setAttribute('aria-label', `Area ${index + 1} text colour (hex)`);
    const picker = document.createElement('input');
    picker.type = 'color';
    picker.id = `area-${area.id}-colour-picker`;
    picker.dataset.field = 'colour-picker';
    picker.setAttribute('aria-label', `Area ${index + 1} text colour picker`);
    // A visible text marker, never colour alone. It is hidden for a user-set
    // colour and shown again when a loaded file restores the estimate or the
    // colour was chosen from a low-confidence suggestion.
    const marker = document.createElement('span');
    marker.className = 'colour-estimated-marker';
    marker.dataset.role = 'colour-estimated';
    marker.id = `area-${area.id}-colour-estimated`;
    marker.textContent = area.colourSuggested
      ? 'Chosen from a low-confidence suggestion. Check it.'
      : 'Estimated from the image. Check it.';
    marker.hidden = !area.colourEstimated && !area.colourSuggested;
    colourInput.setAttribute(
      'aria-describedby',
      area.colourEstimated || area.colourSuggested
        ? `colour-help area-${area.id}-colour-estimated`
        : 'colour-help',
    );

    const suggestions = document.createElement('div');
    suggestions.className = 'colour-suggestions';
    suggestions.dataset.role = 'colour-suggestions';
    suggestions.hidden = true;
    const suggestionsHeading = document.createElement('p');
    suggestionsHeading.className = 'colour-suggestions-heading';
    suggestionsHeading.id = `area-${area.id}-suggestions-heading`;
    suggestionsHeading.textContent = 'Possible text colours (low confidence)';
    const suggestionsHelp = document.createElement('p');
    suggestionsHelp.className = 'help';
    suggestionsHelp.textContent =
      'These are guesses. A guess can be the outline or the background instead of the text. Check each one against the image.';
    const suggestionsButtons = document.createElement('div');
    suggestionsButtons.className = 'colour-suggestion-buttons';
    suggestionsButtons.dataset.role = 'colour-suggestion-buttons';
    suggestionsButtons.setAttribute('role', 'group');
    suggestionsButtons.setAttribute('aria-labelledby', suggestionsHeading.id);
    suggestions.append(suggestionsHeading, suggestionsHelp, suggestionsButtons);

    colourWrap.append(colourLabel, colourInput, picker, marker, suggestions);
    controls.append(colourWrap);

    const estimate = document.createElement('button');
    estimate.type = 'button';
    estimate.className = 'estimate-colour';
    estimate.dataset.action = 'estimate';
    estimate.textContent = 'Estimate text colour';
    estimate.setAttribute(
      'aria-label',
      `Estimate text colour for Area ${index + 1}`,
    );
    const actions = document.createElement('div');
    actions.className = 'area-actions';
    actions.append(estimate, remove);

    const result = document.createElement('div');
    result.className = 'area-result';
    result.dataset.role = 'result';

    const body = document.createElement('div');
    body.className = 'area-body';
    body.id = `area-${area.id}-details`;
    body.append(controls, result, position, actions);

    item.append(header, body);
    areaList.append(item);
  });
}

/** The colour each input last showed, so a user's edit can be told apart. */
const renderedColours = new WeakMap();

/** True when the user has changed the field since it was last rendered. */
function hasUnrenderedEdit(input) {
  return input.value !== (renderedColours.get(input) ?? input.defaultValue);
}

/**
 * Show `value` in a colour field or picker. A focused input is filled too, so
 * an estimate that arrives after the user tabs in is not lost. A field's text
 * is selected, as it is when tabbing into a filled field, so typing replaces it.
 */
function renderColourInput(input, value) {
  renderedColours.set(input, value);
  input.removeAttribute('aria-invalid');
  if (input.value === value) {
    return;
  }
  input.value = value;
  if (input === document.activeElement) {
    input.select();
  }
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
      select.setAttribute('aria-expanded', String(isRowOpen(area.id)));
      select.setAttribute('aria-current', String(area.id === state.selectedId));
      drawAreaCrop(select.querySelector('.area-crop'), area);
    }
    const body = item.querySelector('.area-body');
    const rowOpened = body.hidden && isRowOpen(area.id);
    body.hidden = !isRowOpen(area.id);

    for (const field of ['x', 'y', 'width', 'height']) {
      const input = item.querySelector(`[data-field="${field}"]`);
      if (input && input !== skipInput) {
        input.value = String(area[field]);
      }
    }

    const colourInput = item.querySelector('[data-field="colour"]');
    if (
      colourInput &&
      (colourInput !== skipInput || !hasUnrenderedEdit(colourInput))
    ) {
      renderColourInput(colourInput, hasTextColour(area) ? area.colour : '');
    }
    const marker = item.querySelector('[data-role="colour-estimated"]');
    if (marker) {
      const suggested = area.colourSuggested === true;
      const estimated = area.colourEstimated === true;
      marker.hidden = !suggested && !estimated;
      const text = suggested
        ? 'Chosen from a low-confidence suggestion. Check it.'
        : 'Estimated from the image. Check it.';
      if (marker.textContent !== text) {
        marker.textContent = text;
      }
    }
    if (colourInput) {
      colourInput.setAttribute(
        'aria-describedby',
        (area.colourEstimated || area.colourSuggested) && marker
          ? `colour-help ${marker.id}`
          : 'colour-help',
      );
    }
    const suggestions = item.querySelector('[data-role="colour-suggestions"]');
    if (suggestions) {
      const colours = hasColourSuggestions(area) ? area.colourCandidates : [];
      const signature = JSON.stringify(colours);
      if (suggestions.dataset.signature !== signature) {
        suggestions.dataset.signature = signature;
        const buttons = suggestions.querySelector(
          '[data-role="colour-suggestion-buttons"]',
        );
        buttons.replaceChildren();
        colours.forEach((colour, candidateIndex) => {
          // Neutral names: the higher-scoring colour can be the outline.
          const option = candidateIndex + 1;
          const label = `Option ${option}`;
          const button = document.createElement('button');
          button.type = 'button';
          button.className = 'colour-suggestion';
          button.dataset.colour = colour;
          button.setAttribute(
            'aria-label',
            `Use ${colour} as the text colour for Area ${index + 1} (option ${option} of ${colours.length})`,
          );
          const chip = document.createElement('span');
          chip.className = 'colour-suggestion-chip';
          chip.style.backgroundColor = colour;
          chip.setAttribute('aria-hidden', 'true');
          const text = document.createElement('span');
          text.className = 'colour-suggestion-text';
          const use = document.createElement('span');
          use.className = 'colour-suggestion-use';
          use.textContent = `Use ${colour}`;
          const labelElement = document.createElement('span');
          labelElement.className = 'colour-suggestion-label';
          labelElement.textContent = label;
          text.append(use, labelElement);
          button.append(chip, text);
          button.addEventListener('click', () =>
            applySuggestion(area.id, colour),
          );
          buttons.append(button);
        });
      }
      suggestions.hidden = colours.length === 0;
    }
    const picker = item.querySelector('[data-field="colour-picker"]');
    if (picker && (picker !== skipInput || !hasUnrenderedEdit(picker))) {
      renderColourInput(
        picker,
        hasTextColour(area) ? colourForPicker(area.colour) : UNSET_PICKER_COLOUR,
      );
    }
    if (picker) {
      const unset = !hasTextColour(area);
      picker.classList.toggle('not-set', unset);
      picker.setAttribute(
        'aria-label',
        `Area ${index + 1} text colour picker${unset ? ', not set' : ''}`,
      );
    }

    const result = item.querySelector('[data-role="result"]');
    if (result) {
      result.classList.toggle('stale', state.stale);
      const requestIndex = requestIndexForArea(state.areas, index);
      renderAreaRow(select, {
        report: requestIndex >= 0 ? state.report : null,
        index: requestIndex,
        area,
      });
      renderAreaResult(result, {
        report: requestIndex >= 0 ? state.report : null,
        index: requestIndex,
        area,
        areaNumber: index + 1,
      });
    }
    // After the result, which can add a section of its own. Only when a section
    // first appears: `toggle` fires late, so restoring the state on every render
    // would close a section the user has just opened.
    for (const group of item.querySelectorAll('details[data-group]')) {
      if (rowOpened || group.dataset.restored !== 'true') {
        group.dataset.restored = 'true';
        group.open = openGroups.has(group.dataset.group);
      }
    }
  });
}

/**
 * Sections the user has opened inside an area. They stay open for every area,
 * so checking several positions in turn does not need a click for each.
 */
const openGroups = new Set();

areaList.addEventListener(
  'toggle',
  (event) => {
    const group = event.target.dataset?.group;
    // Rebuilding the list also fires this, for elements no longer in the page.
    if (!group || !event.target.isConnected) {
      return;
    }
    if (event.target.open) {
      openGroups.add(group);
    } else {
      openGroups.delete(group);
    }
  },
  // `toggle` does not bubble.
  true,
);

const CROP_HEIGHT = 80;
const CROP_MAX_WIDTH = 480;

/** Draw the part of the image an area covers. It is decorative. */
function drawAreaCrop(canvas, area) {
  const image = state.image;
  const signature = [area.x, area.y, area.width, area.height].join();
  if (!image || canvas.dataset.signature === signature) {
    return;
  }
  canvas.dataset.signature = signature;
  canvas.height = CROP_HEIGHT;
  canvas.width = Math.max(
    1,
    Math.min(CROP_MAX_WIDTH, Math.round((area.width / area.height) * CROP_HEIGHT)),
  );
  canvas
    .getContext('2d')
    ?.drawImage(
      image.canvas,
      area.x,
      area.y,
      area.width,
      area.height,
      0,
      0,
      canvas.width,
      canvas.height,
    );
}

function addArea(rect) {
  const image = state.image;
  if (!image) {
    return null;
  }
  const area = clampArea(
    {
      id: state.nextId,
      ...rect,
      // A hand-drawn or Add area box starts with no text colour; the estimator
      // fills it in after the box settles. An explicit colour (a suggestion)
      // is kept as given.
      colour: rect.colour === undefined ? null : rect.colour,
      colourEstimated: rect.colourEstimated === true,
      colourSuggested: rect.colourSuggested === true,
      colourCandidates: Array.isArray(rect.colourCandidates)
        ? rect.colourCandidates
        : [],
    },
    image.width,
    image.height,
  );
  state.nextId = nextAreaId([...state.areas, area]);
  state.areas = [...state.areas, area];
  state.selectedId = area.id;
  state.rowClosed = false;
  rebuildList();
  if (rect.colour === undefined) {
    scheduleEstimate(area.id);
  }
  return area.id;
}

function deleteArea(id) {
  const index = state.areas.findIndex((area) => area.id === id);
  if (index < 0) {
    return;
  }
  cancelEstimate(id);
  const name = `Area ${index + 1}`;
  state.areas = state.areas.filter((area) => area.id !== id);
  if (state.selectedId === id) {
    state.selectedId = state.areas[0]?.id ?? null;
    state.rowClosed = true;
  }
  rebuildList();
  render();
  scheduleAnalysis();
  const remaining = state.areas.length;
  announce(
    `${name} deleted. ${remaining} area${remaining === 1 ? '' : 's'} remaining.`,
    { immediate: true },
  );
  // A fixed rule: focus always returns to Add area, whether or not other areas
  // remain. Moving focus to another box would make the next action depend on
  // which area happened to be left.
  addAreaButton.focus();
}

function updateArea(nextArea) {
  state.areas = state.areas.map((area) => (area.id === nextArea.id ? nextArea : area));
}

function buildRequest() {
  const request = {
    // Areas without a text colour are not measured: no colour is guessed for
    // them. The report's area list is this coloured subset, in order.
    areas: state.areas.filter(hasTextColour).map((area) => ({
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
  const request = buildRequest();
  if (request.areas.length === 0) {
    state.report = null;
    state.heatmap = null;
    state.stale = false;
    state.error = null;
    state.lastRequestJson = null;
    clearHeatmap();
    render();
    return;
  }

  const requestJson = JSON.stringify(request);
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
      // The per-area result carries the no-text-pixels message. The page-level
      // alert is reserved for genuine errors, so a no-text area no longer
      // writes to it and the canvas does not shift when the message appears.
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
    state.error = friendlyError(messageOf(error));
    state.stale = state.report !== null;
  }
  render();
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
    // Editing the colour makes it the user's, so any pending automatic
    // estimate must not overwrite it.
    cancelEstimate(area.id);
    // An empty text field means "text colour not set", not an invalid value.
    if (field === 'colour' && target.value.trim() === '') {
      target.removeAttribute('aria-invalid');
      updateArea({
        ...area,
        colour: null,
        colourEstimated: false,
        colourSuggested: false,
        colourCandidates: [],
      });
      render({ skipInput: target });
      scheduleAnalysis({ immediate: commit });
      return;
    }
    const colour = normaliseColour(target.value);
    if (!colour) {
      target.setAttribute('aria-invalid', 'true');
      if (commit) {
        render({ skipInput: null });
      }
      return;
    }
    target.removeAttribute('aria-invalid');
    // Any edit makes the colour the user's, so the estimated marker goes away.
    updateArea({
      ...area,
      colour,
      colourEstimated: false,
      colourSuggested: false,
      colourCandidates: [],
    });
    render({ skipInput: target });
    scheduleAnalysis({ immediate: commit });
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
  scheduleEstimate(area.id);
  render({ skipInput: commit ? null : target });
  scheduleAnalysis({ immediate: commit });
}

fileInput.addEventListener('change', async () => {
  const file = fileInput.files?.[0];
  if (!file) {
    return;
  }
  findTextRunId += 1;
  findTextController?.abort();
  cancelAllEstimates();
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
      name: file.name,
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
    state.palette = null;
    state.paletteError = null;
    state.suggestions = [];
    state.suggestionsSource = null;
    state.suggestionsSearched = false;
    state.suggestionsMessage = '';
    state.suggestionsWarnings = [];
    hideFindTextModel();
    clearHeatmap();
    if (emptyState.contains(document.activeElement)) {
      fileInput.focus();
    }
    emptyState.hidden = true;
    document.body.classList.remove('no-image');
    fileLabel.textContent = 'Change image';
    previewFigure.style.setProperty(
      '--image-ratio',
      String(bitmap.width / bitmap.height),
    );
    previewFigure.hidden = false;
    rebuildList();
    render();
    addAreaButton.disabled = !state.wasmReady;
    findTextButton.disabled = !state.wasmReady;
    findTextModelButton.disabled = !state.wasmReady;
    updateAreasFileControls();
    imageStatus.textContent = `Loaded ${bitmap.width}x${bitmap.height} (${file.name})`;
    bitmap.close?.();
    computePalette();
  } catch (error) {
    imageStatus.textContent = state.image
      ? `Loaded ${state.image.width}x${state.image.height}`
      : 'No image loaded.';
    state.error = friendlyError(`Could not decode the image: ${messageOf(error)}`);
    state.stale = state.report !== null;
    render();
  }
});

chooseImageButton.addEventListener('click', () => fileInput.click());

addAreaButton.addEventListener('click', () => {
  if (!state.image) {
    return;
  }
  addArea({ x: 0, y: 0, width: state.image.width, height: state.image.height });
  render();
  scheduleAnalysis();
});

findTextButton.addEventListener('click', findText);
findTextModelButton.addEventListener('click', findTextWithModel);
findTextModelDownload.addEventListener('click', () => {
  detectorUi?.openDownloadDialog(findTextModelDownload, { autoDetect: true });
});
findTextModelCancel.addEventListener('click', () => {
  findTextController?.abort();
});
addAllSuggestionsButton.addEventListener('click', addAllSuggestions);
dismissAllSuggestionsButton.addEventListener('click', dismissAllSuggestions);

saveAreasButton.addEventListener('click', saveAreas);

loadAreasInput.addEventListener('change', async () => {
  const file = loadAreasInput.files?.[0];
  // Reset so choosing the same file again fires another change event.
  loadAreasInput.value = '';
  if (!file) {
    return;
  }
  if (!state.image) {
    showLoadError('Load an image before loading areas.');
    return;
  }
  let text;
  try {
    text = await file.text();
  } catch {
    showLoadError('Could not read the areas file. Try choosing it again.');
    return;
  }
  const result = parseAreasFile(text, {
    imageWidth: state.image.width,
    imageHeight: state.image.height,
    parseColour: parseColourWithCore,
  });
  if (!result.ok) {
    showLoadError(result.error);
    return;
  }
  pendingLoad = result;
  openLoadConfirm(result);
});

loadConfirmReplace.addEventListener('click', () => {
  const result = pendingLoad;
  pendingLoad = null;
  loadConfirm.close();
  if (result) {
    applyLoadedAreas(result);
  }
});

loadConfirmCancel.addEventListener('click', () => {
  pendingLoad = null;
  loadConfirm.close();
});

loadConfirm.addEventListener('close', () => {
  pendingLoad = null;
  loadAreasInput.focus();
});

suggestionList.addEventListener('click', (event) => {
  const button = event.target.closest('button[data-action]');
  if (!button) {
    return;
  }
  const item = button.closest('li[data-suggestion-index]');
  if (!item) {
    return;
  }
  const index = Number(item.dataset.suggestionIndex);
  if (button.dataset.action === 'add') {
    addSuggestion(index);
  } else if (button.dataset.action === 'dismiss') {
    dismissSuggestion(index);
  }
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
    toggleRow(id);
  } else if (button.dataset.action === 'delete') {
    deleteArea(id);
  } else if (button.dataset.action === 'estimate') {
    cancelEstimate(id);
    runEstimate(id, { explicit: true });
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

async function main() {
  try {
    await init();
    state.wasmReady = true;
    addAreaButton.disabled = !state.image;
    findTextButton.disabled = !state.image;
    findTextModelButton.disabled = !state.image;
    updateAreasFileControls();
    computePalette();
  } catch (error) {
    state.error = `Could not load the WASM module: ${messageOf(error)}`;
    render();
  }
}

rebuildList();
render();
updateAreasFileControls();
detectorUi = initDetectorUi({
  onDownloaded: ({ autoDetect }) => {
    if (autoDetect) {
      runModelDetection();
    }
  },
});
main();
