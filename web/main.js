import { callCore, onCoreBusy, startCore } from './core-client.js';
import {
  HANDLES,
  UNSET_PICKER_COLOUR,
  adjustAreaForKey,
  areaName,
  canBecomeColour,
  canMeasure,
  clampArea,
  colourForPicker,
  handlePositions,
  hasColourSuggestions,
  hasTextColour,
  isTurned,
  requestArea,
  nextAreaId,
  offeredColours,
  otherPossibility,
  keyToRotation,
  normaliseColour,
  outdatedAreas,
  parseAngleInput,
  rotateHandlePosition,
  turnedBounds,
  turnedCorners,
  withAngle,
} from './state.js';
import {
  areasFileName,
  buildAreasFile,
  parseAreasFile,
} from './areas-file.js';
import { createCanvasController, renderScene } from './canvas.js';
import { FORMATS, decodeImage } from './image-file.js';
import { initMoreMenu } from './more-menu.js';
import { detectText, detectorSupport, modelStatus } from './detector.js';
import { mapDownloadError } from './detector-helpers.js';
import { initDetectorUi } from './detector-ui.js';
import {
  failureKind,
  friendlyError,
  isUnreadableSetting,
  warningsOnPage,
  withPageNumbers,
} from './errors.js';
import {
  NO_BACKGROUND_REASON,
  OUTLINE_HINT,
  foundGradient,
  gradientWords,
  mayBeOnlyShareLimited,
} from './explain.js';
import {
  GRADIENT_COLOURS_NOTE,
  GRADIENT_COLOUR_ERROR,
  GRADIENT_DIRECTIONS,
  GRADIENT_HINT,
  applyGradient,
  editGradient,
  endLabel,
  gradientErrors,
  gradientSetWords,
  isGradientHalfTyped,
  leaveGradient,
  loadedGradient,
  movedWithGradient,
  openGradient,
  swapGradient,
  usesGradient,
} from './gradient.js';
import {
  foundMessage,
  freeRect,
  mostUrgent,
  overlapFor,
  splitFound,
  stillOverlap,
} from './find-text.js';
import {
  createBadge,
  renderAreaFigures,
  renderAreaResult,
  renderGradientColours,
  renderAreaRow,
  renderOverall,
  renderReportJson,
} from './results.js';

const ANALYSIS_DEBOUNCE_MS = 150;
const ANNOUNCE_DEBOUNCE_MS = 400;
const ESTIMATE_DEBOUNCE_MS = 600;
/** How long typing must pause before a valid colour is applied. */
const COLOUR_SETTLE_MS = 600;
/** How long a result may stay after its area changed: until "Checking…" shows. */
const OUTDATED_DELAY_MS = 500;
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
const findClassicalButton = document.getElementById('find-text-classical');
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
const formatsHelp = document.getElementById('formats');
const chooseImageButton = document.getElementById('choose-image');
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

const missingText = document.getElementById('missing-text');
const addAreaPromptButton = document.getElementById('add-area-prompt');
const noRoomNote = document.getElementById('no-room');
const resultHeading = document.getElementById('result-heading');

const paletteEmpty = document.getElementById('palette-empty');
const paletteHint = document.getElementById('palette-hint');
const palettePhotoNote = document.getElementById('palette-photo-note');
const paletteSwatches = document.getElementById('palette-swatches');

const statusBadge = document.getElementById('status-badge');
const statusSummary = document.getElementById('status-summary');
const errorBox = document.getElementById('error');
const busyNote = document.getElementById('busy-note');
const statusRegion = document.getElementById('status');
const warningsList = document.getElementById('warnings');
const warningsHeading = document.getElementById('warnings-heading');
const reportJson = document.getElementById('report-json');
const announcementRegion = document.getElementById('area-announcements');

const state = {
  image: null,
  areas: [],
  selectedId: null,
  // Only the selected area is open, unless the user closed its row.
  rowClosed: false,
  nextId: 1,
  preview: null,
  report: null,
  // The area ids the report covers, in its order. Areas can be added or deleted
  // while a check runs, so a result is never matched to an area by position.
  reportIds: [],
  // The places in the report of marked text that only the text-share limit stops.
  onlyShareLimited: new Set(),
  // The request the report answers.
  reportRequest: null,
  // The areas whose result is out of date, so it is not shown.
  outdated: new Set(),
  // The areas whose colour field, or a gradient one, holds an invalid colour.
  invalidColours: new Set(),
  heatmap: false,
  error: null,
  // Why the last check failed: see `rememberFailure`. Null when it did not.
  failure: null,
  // A new area was asked for and there was no free place for it.
  noRoom: false,
  dragging: false,
  lastRequest: null,
  settingsInitialised: false,
  wasmReady: false,
  palette: null,
  paletteError: null,
  searched: false,
  findTextRunning: false,
};

const moreMenu = initMoreMenu();
let detectorUi = null;
let findTextController = null;
let findTextRunId = 0;
let loadRunId = 0;
let loadController = null;
let analysisRunning = false;
let loadFailure = null;
let renderFrame = null;

let analysisTimer = null;
let outdatedTimer = null;
// The area row that holds the focus for "Measurement details" until they return.
let measurementsFocus = null;
// True while the check that is due or running was caused only by automatic steps.
let automaticCheck = false;
// True when an automatic step lost the result and this has not been said yet.
let notRunUnsaid = false;
let announceTimer = null;
let pendingAnnouncement = null;
let pendingAnnounce = null;
let lastUserActionAt = 0;
let estimateAnnounceTimer = null;
let pendingEstimateAnnouncement = null;
let pendingEstimateAfter = null;
let handlesAreaId = null;
const estimateTimers = new Map();

/**
 * What is typed in each area's colour field and is not the area's colour yet:
 * `text`, `error` when the field says it is not valid, `said` once that has been
 * announced, `before` for the overall result then, and the `timer` that applies a
 * valid one after a pause.
 */
const colourDrafts = new Map();

/** Half of a 24 CSS px handle, and the rotate handle's distance from the edge. */
const HANDLE_HALF_PX = 12;
const ROTATE_HANDLE_GAP_PX = 24;
/** A circular arrow, drawn in the handle's text colour; the name is on the button. */
const ROTATE_ICON =
  '<svg aria-hidden="true" focusable="false" viewBox="0 0 16 16" width="14" height="14">' +
  '<path d="M13 8a5 5 0 1 1-1.6-3.7" fill="none" stroke="currentColor" stroke-width="2"/>' +
  '<path d="M13.5 1.5v4h-4z" fill="currentColor"/></svg>';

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
    updateArea(area);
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
    if (active) {
      automaticCheck = false;
    }
    if (active && analysisTimer !== null) {
      clearTimeout(analysisTimer);
      analysisTimer = null;
    }
  },
  requestRender: ({ nextFrame = false } = {}) =>
    nextFrame ? renderNextFrame() : render(),
});

function messageOf(error) {
  return error instanceof Error ? error.message : String(error);
}

let pendingLoad = null;

/** Check every colour in an areas file with the core parser. */
async function colourParserFor(text) {
  let colours = [];
  try {
    colours = JSON.parse(text)
      .areas.flatMap((area) => [area?.colour, area?.gradient?.from, area?.gradient?.to])
      .map(String);
  } catch {
    // `parseAreasFile` says what is wrong with the file.
  }
  const parsed = await callCore('parseColours', colours);
  const results = new Map(colours.map((colour, i) => [colour, parsed[i]]));
  return (colour) => results.get(String(colour)) ?? null;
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
  dropAllColourDrafts();
  state.areas = result.areas.map((area, index) =>
    loadedGradient({ id: index + 1, ...area }),
  );
  state.nextId = nextAreaId(state.areas);
  state.selectedId = state.areas[0]?.id ?? null;
  state.rowClosed = false;
  state.preview = null;
  dropReport();
  state.error = null;
  state.failure = null;
  state.lastRequest = null;
  applyLoadedSettings(result.settings);
  rebuildList();
  render();
  scheduleAnalysis({ immediate: true });
  if (state.areas.length > 0) {
    openMostUrgent(state.areas.map((area) => area.id));
  }
  const count = state.areas.length;
  announce(`Loaded ${count} area${count === 1 ? '' : 's'}`, { immediate: true });
}

function areaById(id) {
  return state.areas.find((area) => area.id === id) ?? null;
}

/**
 * Where an area is in the report, or -1 when it has no result for what it is
 * now. Everything that shows a result asks here, so an old one never shows.
 */
function reportIndexFor(area) {
  return canMeasure(area) && !state.outdated.has(area.id)
    ? state.reportIds.indexOf(area.id)
    : -1;
}

/** Forget the report and everything drawn from it. */
function dropReport() {
  state.report = null;
  state.reportIds = [];
  state.reportRequest = null;
  state.onlyShareLimited = new Set();
  state.outdated = new Set();
  state.heatmap = false;
  clearHeatmap();
}

/**
 * Find the areas whose result is out of date. One whose colour is being typed or
 * is not valid is marked at once. One that has changed is marked when no new result has come
 * after `OUTDATED_DELAY_MS`, so a quick check does not make the result flash; a
 * failed check drops the report at once.
 */
function updateOutdated({ waited = false } = {}) {
  const changed = state.report
    ? outdatedAreas({
        areas: state.areas,
        request: buildRequest(),
        ids: state.reportIds,
        checked: JSON.parse(state.reportRequest.json),
        settings: state.report.settings,
      })
    : [];
  const invalid = state.areas.filter(isGradientHalfTyped).map((area) => area.id);
  state.invalidColours = new Set(invalid);
  const typed = state.areas.filter(({ id }) => colourDrafts.has(id)).map(({ id }) => id);
  const known = changed.filter((id) => waited || state.outdated.has(id));
  state.outdated = new Set([...invalid, ...typed, ...known]);
  if (waited || known.length === changed.length) {
    clearTimeout(outdatedTimer);
    outdatedTimer = null;
  } else {
    outdatedTimer ??= setTimeout(() => {
      outdatedTimer = null;
      updateOutdated({ waited: true });
      render();
    }, OUTDATED_DELAY_MS);
  }
}

/** The settings in the order the core checks them. The page has their limits. */
const LIMITED_SETTINGS = [
  [textToleranceInput, 'text_tolerance'],
  [edgeRadiusInput, 'edge_radius'],
  [maxFailingInput, 'max_failing_pct'],
  [maxTextShareInput, 'max_text_share'],
];

/** The name of the first setting in `values` that is out of range, or null. */
function settingOutOfRange(values) {
  const found = LIMITED_SETTINGS.find(
    ([{ min, max }, key]) => values[key] < Number(min) || values[key] > Number(max),
  );
  return found ? found[0].labels[0].textContent.trim() : null;
}

/**
 * The core's message, or plain words when it is the raw one for a number that
 * does not fit its setting. The raw text goes to the console only.
 */
function plainMessage(message, values) {
  if (!isUnreadableSetting(message)) {
    return message;
  }
  console.warn(message);
  return `Not checked: ${settingOutOfRange(values) ?? 'a setting'} is out of range.`;
}

/** Keep why the check of `request` failed, with ids in place of its numbers. */
function rememberFailure(message, request) {
  const asked = JSON.parse(request.json);
  const [, ...named] = /areas? (\d+)(?: and (\d+))?/i.exec(message) ?? [];
  state.failure = {
    message: plainMessage(message, asked),
    ids: request.ids,
    kind: failureKind(message),
    // The ids of the areas the message names.
    about: named.filter(Boolean).map((number) => request.ids[number - 1]),
    asked,
    shown: null,
  };
  updateFailureMessage();
}

/**
 * Say the failure in the numbers now on the page, which change when an area is
 * deleted. A message that has replaced it on the page is left alone.
 */
function updateFailureMessage() {
  const { failure } = state;
  if (!failure || state.error !== failure.shown) {
    return;
  }
  const numbers = failure.ids.map((id) => pageNumber(id));
  if (failure.about.some((id) => !areaById(id))) {
    // A deleted area has no number. The check that follows says what is wrong now.
    return;
  }
  failure.shown = friendlyError(withPageNumbers(failure.message, numbers));
  state.error = failure.shown;
}

/** An area's number on the page, or undefined when it has been deleted. */
function pageNumber(id) {
  const index = state.areas.findIndex((area) => area.id === id);
  return index < 0 ? undefined : index + 1;
}

/** True while an area and the settings are as they were in the failed check. */
function isAsAsked(id, { asked, ids }) {
  const { areas: _, ...settings } = asked;
  const area = areaById(id);
  return (
    canMeasure(area) &&
    JSON.stringify(requestArea(area)) === JSON.stringify(asked.areas[ids.indexOf(id)]) &&
    JSON.stringify(analysisSettings()) === JSON.stringify(settings)
  );
}

/**
 * What stops the whole check, as the end of "Not checked: ...", or null. Only
 * while it is still so: once it has been put right, the result is only late.
 */
function whatStopsCheck() {
  const { failure } = state;
  if (failure?.kind === 'overlap' && stillOverlap(state.areas, failure.about)) {
    return `Areas ${failure.about.map(pageNumber).join(' and ')} overlap.`;
  }
  if (failure?.kind === 'setting') {
    const name = settingOutOfRange(buildRequest());
    return name && `${name} is out of range.`;
  }
  if (failure?.kind === 'small' && isAsAsked(failure.about[0], failure)) {
    return `Area ${pageNumber(failure.about[0])} has no background to compare.`;
  }
  return failure?.kind === 'image' ? 'the image could not be read.' : null;
}

const COLOUR_NOT_VALID = 'Not checked: the colour is not valid.';

/**
 * Why an area has no result, or null: it has one, it has no colour, or its
 * result is only late.
 */
function notCheckedReason(area) {
  if (!canMeasure(area) || reportIndexFor(area) >= 0) {
    return null;
  }
  if (state.invalidColours.has(area.id)) {
    return COLOUR_NOT_VALID;
  }
  const cause = whatStopsCheck();
  if (!cause) {
    return colourDrafts.get(area.id)?.error ? COLOUR_NOT_VALID : null;
  }
  if (['overlap', 'small'].includes(state.failure.kind)) {
    if (!state.failure.about.includes(area.id)) {
      return `Not checked while ${cause}`;
    }
    if (state.failure.kind === 'small') {
      return NO_BACKGROUND_REASON;
    }
  }
  return `Not checked: ${cause}`;
}

/** True when a gradient colour is the reason, so it describes the field too. */
function hasInvalidReason(area) {
  return state.invalidColours.has(area.id) && notCheckedReason(area) !== null;
}

/** The text of the overall result, as it is announced. */
function overallText() {
  return `${statusBadge.textContent}. ${statusSummary.textContent}`;
}

/**
 * The colour field being typed in and the overall result when that began, or
 * null. Nothing is announced meanwhile: see `finishTyping`.
 */
let typing = null;

/** Not by the focus: it has already moved when the field's change is handled. */
function isTyping() {
  return typing !== null && typing.input.isConnected;
}

/**
 * Announce what typing a colour did, once, when the field is left or its value
 * is applied: `message`, and the overall result if it is not what it was. The
 * result is said by its own live region, so it never replaces another message.
 */
function finishTyping(message = '') {
  const before = typing?.before ?? overallText();
  typing = null;
  const now = overallText();
  if (message) {
    announce(message, { immediate: true });
  }
  whenChecked(() => {
    // One that has changed since the field was left has been announced already.
    const isUnsaid = () => overallText() === now && now !== before && !isTyping();
    if (!isUnsaid()) {
      return;
    }
    statusRegion.setAttribute('aria-live', 'polite');
    // Written again once the region is live, because it was silent before.
    setTimeout(() => {
      if (isUnsaid()) {
        statusSummary.replaceChildren(statusSummary.textContent);
      }
    }, 100);
  });
}

function statusForArea(area) {
  if (!canMeasure(area)) {
    return 'unverified';
  }
  return state.report?.areas?.[reportIndexFor(area)]?.status ?? 'unknown';
}

/**
 * The report to show in the overall badge and summary.
 *
 * The core report only covers areas with a text colour or a gradient. Areas with
 * neither, or not measured yet, are shown as unverified here, so the overall
 * result never claims a pass for an area that was not measured. A measured
 * result the core could not confirm (its "unverified") is shown as
 * "unconfirmed", the same words as an estimated colour that cannot be
 * confirmed. An area that was not measured outweighs one that was.
 */
function reportForDisplay() {
  if (state.report && state.areas.some((area) => reportIndexFor(area) >= 0)) {
    const statuses = state.areas.map((area) => {
      if (!canMeasure(area)) {
        return 'unverified';
      }
      const status = statusForArea(area);
      if (status === 'unverified') {
        return 'unconfirmed';
      }
      // Not measured yet, so it must not count towards a pass.
      return status === 'unknown' ? 'unverified' : status;
    });
    let status = state.report.status === 'unverified' ? 'unconfirmed' : state.report.status;
    if (statuses.includes('fail')) {
      status = 'fail';
    } else if (statuses.includes('unverified')) {
      status = 'unverified';
    } else if (statuses.includes('unconfirmed')) {
      status = 'unconfirmed';
    } else if (
      statuses.length > 0 &&
      statuses.every((value) => value === 'pass')
    ) {
      status = 'pass';
    }
    return {
      ...state.report,
      // The warnings name areas, so they go when one of those has changed.
      warnings:
        state.outdated.size > 0
          ? []
          : warningsOnPage(state.report.warnings, state.reportIds.map(pageNumber)),
      status,
      areas: statuses.map((value) => ({ status: value })),
    };
  }
  if (
    state.areas.length > 0 &&
    state.areas.every((area) => !canMeasure(area))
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
 * technology. The heatmap itself is decorative; the failing regions in
 * each area's measurement details carry its information as text.
 */
/** The overall result in the canvas label, in the badge's words. */
const OVERALL_WORDS = {
  pass: 'pass',
  fail: 'fail',
  unverified: 'unverified',
  unconfirmed: 'can’t confirm',
};

function updateCanvasLabel() {
  if (!state.image) {
    interactiveCanvas.setAttribute('aria-label', 'No image loaded.');
    return;
  }
  const count = state.areas.length;
  const turned = state.areas.filter(isTurned).length;
  const rotated =
    turned > 0 ? `, ${turned} rotated area${turned === 1 ? '' : 's'}` : '';
  const areas = `${count} area${count === 1 ? '' : 's'}${rotated}`;
  const display = reportForDisplay();
  const overall = display
    ? ` Overall result: ${OVERALL_WORDS[display.status] ?? display.status}.`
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

/** After adding several areas, open the first that needs a colour, or the first. */
function openFirstUnset(ids) {
  const added = state.areas.filter((area) => ids.includes(area.id));
  const unset = added.find((area) => !hasTextColour(area));
  state.selectedId = (unset ?? added[0])?.id ?? state.selectedId;
  state.rowClosed = false;
}

/**
 * When the check that is due has finished, open the area among `ids` that most
 * needs attention. Nothing happens once the user has opened, closed, changed or
 * moved to an area, so the card in use never goes. The focus is not moved.
 */
function openMostUrgent(ids) {
  const { areas, selectedId } = state;
  whenChecked(() => {
    const active = document.activeElement;
    if (
      state.areas !== areas ||
      state.selectedId !== selectedId ||
      state.rowClosed ||
      state.dragging ||
      !state.report ||
      areaList.contains(active) ||
      areaBoxes.contains(active)
    ) {
      return;
    }
    const statuses = reportForDisplay().areas;
    const added = areas
      .map(({ id }, index) => ({ id, status: statuses[index].status }))
      .filter(({ id }) => ids.includes(id));
    selectArea(added[mostUrgent(added.map(({ status }) => status))].id);
  });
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
  if (pendingEstimateAnnouncement !== null || notRunUnsaid) {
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

/** Forget an estimate message about an area whose colours were just set. */
function dropEstimateAnnouncement(name) {
  if (pendingEstimateAnnouncement?.startsWith(`${name}:`)) {
    pendingEstimateAnnouncement = null;
    pendingEstimateAfter = null;
  }
}

/** Said with the estimate when an automatic step leaves no result. */
const NOT_RUN_SAID = 'Result: Not run. Waiting for a valid result.';

function scheduleEstimateAnnouncement() {
  if (estimateAnnounceTimer !== null) {
    clearTimeout(estimateAnnounceTimer);
    estimateAnnounceTimer = null;
  }
  if (pendingEstimateAnnouncement === null && !notRunUnsaid) {
    return;
  }
  const wait = Math.max(
    0,
    lastUserActionAt + ESTIMATE_ANNOUNCE_DELAY_MS - Date.now(),
  );
  estimateAnnounceTimer = setTimeout(() => {
    estimateAnnounceTimer = null;
    // While a check is due or running, its result may still come.
    const notRun = notRunUnsaid && analysisTimer === null && !analysisRunning;
    // Not the reason: the alert has already said it.
    const text = [pendingEstimateAnnouncement, notRun && NOT_RUN_SAID]
      .filter(Boolean)
      .join(' ');
    if (notRun) {
      notRunUnsaid = false;
    }
    const after = pendingEstimateAfter;
    pendingEstimateAnnouncement = null;
    pendingEstimateAfter = null;
    if (text && announcementRegion.textContent !== text) {
      announcementRegion.textContent = text;
    }
    after?.();
  }, wait);
}

/**
 * The accessible name for an area box, stating its current geometry. The
 * rotated part is left out at angle 0.
 */
function boxLabel(area, index) {
  const turned = isTurned(area) ? `, rotated ${area.angle} degrees` : '';
  return `Area ${index + 1}, x ${area.x}, y ${area.y}, ${area.width} by ${area.height}${turned}`;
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

/**
 * Announce a turn, debounced like moves and resizes because a held key
 * repeats. When the turn makes the area overlap another measured area, the
 * overlap message the analysis shows follows.
 */
function announceRotation(area) {
  const index = state.areas.findIndex((current) => current.id === area.id);
  if (index < 0) {
    return;
  }
  const pair = overlapFor(state.areas, area.id);
  const overlap = pair ? ` ${friendlyError(`areas ${pair[0]} and ${pair[1]} overlap`)}` : '';
  announce(`Area ${index + 1} rotated to ${area.angle ?? 0} degrees.${overlap}`, {
    onAnnounce: () => updateBoxLabel(area.id),
  });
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
    // A turned box turns about its centre, as the area does.
    box.style.transform = isTurned(area) ? `rotate(${area.angle}deg)` : '';
    box.tabIndex = area.id === state.selectedId ? 0 : -1;
    if (isNew || !skipLabels) {
      box.setAttribute('aria-label', boxLabel(area, index));
    }
  });
  for (const box of existing.values()) {
    box.remove();
  }
  // A turned box can reach past the image. Clip it then, so it never makes the
  // page scroll sideways; upright boxes are left exactly as before.
  areaBoxes.classList.toggle('has-turned', state.areas.some(isTurned));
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
  const turn = keyToRotation(event.key, {
    shift: event.shiftKey,
    alt: event.altKey,
    ctrl: event.ctrlKey,
    meta: event.metaKey,
  });
  if (turn !== null) {
    // The box element is kept, so focus stays on it.
    event.preventDefault();
    const turned = withAngle(area, (area.angle ?? 0) + turn);
    updateArea(turned);
    scheduleEstimate(turned.id);
    render({ skipBoxLabels: true });
    scheduleAnalysis();
    announceRotation(turned);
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

  if (
    handlesAreaId !== selected.id ||
    resizeHandles.childElementCount !== HANDLES.length + 1
  ) {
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
    // The ninth handle turns the box. Like the resize handles it is a pointer
    // target only; the keyboard turns a box with [ and ] or the angle field.
    const rotate = document.createElement('button');
    rotate.type = 'button';
    rotate.className = 'rotate-handle';
    rotate.dataset.handle = 'rotate';
    rotate.tabIndex = -1;
    rotate.setAttribute('aria-label', `Rotate Area ${index + 1}`);
    rotate.innerHTML = ROTATE_ICON;
    rotate.addEventListener('pointerdown', (event) => {
      controller.beginRotate(event);
    });
    resizeHandles.append(rotate);
    handlesAreaId = selected.id;
  }

  const positions = handlePositions(selected);
  // The rotate handle sits a fixed screen distance outside the top edge, so
  // the distance is turned into image pixels at the current display scale.
  const shown = interactiveCanvas.getBoundingClientRect();
  const scale = shown.width > 0 ? shown.width / state.image.width : 1;
  const rotateAt = rotateHandlePosition(
    selected,
    ROTATE_HANDLE_GAP_PX / scale,
    HANDLE_HALF_PX / scale,
    state.image.width,
    state.image.height,
  );
  for (const button of resizeHandles.children) {
    const position =
      button.dataset.handle === 'rotate' ? rotateAt : positions[button.dataset.handle];
    // Keep the 24 px button fully inside the stage. Without this clamp a handle
    // on the image edge would stick out and cause horizontal page overflow at
    // narrow viewports.
    button.style.left = `clamp(12px, ${(position.x / state.image.width) * 100}%, calc(100% - 12px))`;
    button.style.top = `clamp(12px, ${(position.y / state.image.height) * 100}%, calc(100% - 12px))`;
  }
}

/**
 * Compute the dominant colours once, from the pixels the core worker already
 * holds. The image is never decoded a second time.
 */
async function computePalette() {
  const image = state.image;
  if (!state.wasmReady || !image) {
    return;
  }
  try {
    const palette = await callCore('dominantColours', MAX_SWATCHES);
    if (state.image !== image) {
      return;
    }
    state.palette = palette;
    state.paletteError = null;
  } catch (error) {
    if (state.image !== image) {
      return;
    }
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
  if (area.gradientForm) {
    // The one colour field is not shown, so the swatch goes to the gradient.
    const end = area.gradientForm.last;
    updateArea(editGradient(area, end, colour, { commit: true }));
    render();
    scheduleAnalysis();
    const label = endLabel(end, area.gradientForm.direction).toLowerCase();
    announce(`Area ${index + 1} ${label} set to ${colour}`, { immediate: true });
    return;
  }
  cancelEstimate(area.id);
  dropColourDraft(area.id);
  updateArea({
    ...area,
    colour,
    colourEstimated: false,
    colourSuggested: false,
    colourCandidates: [],
    thinText: false,
  });
  render();
  scheduleAnalysis();
  announce(`Area ${index + 1} colour set to ${colour}`, { immediate: true });
}

/** The note for text so thin that blur may have changed its colour. */
const THIN_TEXT_NOTE =
  'This text is very thin, so the detected colour may be off. Check it or type your own.';

/** Beside a colour the person picked from the ones the estimate offered. */
const CHOSEN_NOTE = 'Chosen from a suggestion. Check it.';

/** Apply a low-confidence candidate the person chose, then focus the field. */
function applySuggestion(areaId, colour, { back = false, keep = null } = {}) {
  const area = areaById(areaId);
  const index = state.areas.findIndex((current) => current.id === areaId);
  if (!area || index < 0) {
    return;
  }
  cancelEstimate(areaId);
  dropColourDraft(areaId);
  updateArea({
    ...area,
    colour,
    colourEstimated: back,
    colourSuggested: !back,
    colourCandidates: keep === null ? [] : [keep],
  });
  render();
  scheduleAnalysis();
  announce(
    back
      ? `Area ${index + 1} text colour set back to ${colour}, estimated from the image. Check it.`
      : `Area ${index + 1} text colour set to ${colour} from a suggestion. Check it.`,
    { immediate: true },
  );
  const item = areaList.querySelector(`li[data-area-id="${areaId}"]`);
  item?.querySelector('[data-field="colour"]')?.focus();
}

/**
 * Swap a High estimate with the other possible colour, or back.
 *
 * The other colour becomes a chosen suggestion. Going back makes the first one
 * an estimate again, not a suggestion, so it keeps every check of an estimate.
 */
function useOtherColour(areaId) {
  const area = areaById(areaId);
  const other = area ? otherPossibility(area) : null;
  if (other === null) {
    return;
  }
  const back = area.colourSuggested === true;
  applySuggestion(areaId, other, { back, keep: area.colour });
}

/**
 * Make an estimated colour the user's, as typing the same hex does, then check
 * again. The button goes with the estimate, so focus moves to the colour field.
 */
function confirmColour(areaId) {
  const area = areaById(areaId);
  const index = state.areas.findIndex((current) => current.id === areaId);
  if (!area || index < 0 || !hasTextColour(area)) {
    return;
  }
  cancelEstimate(areaId);
  dropColourDraft(areaId);
  updateArea({
    ...area,
    colourEstimated: false,
    colourSuggested: false,
    colourCandidates: [],
    thinText: false,
    gradientForm: null,
  });
  const item = areaList.querySelector(`li[data-area-id="${areaId}"]`);
  // The field can be hidden behind the gradient fields.
  syncGradient(item, areaById(areaId));
  // Move focus before the button is removed, so it is never lost.
  item.querySelector('[data-field="colour"]').focus();
  render();
  scheduleAnalysis({ immediate: true });
  announce(`Area ${index + 1} text colour confirmed as ${area.colour}.`, {
    immediate: true,
  });
}

/**
 * Show the one estimated colour instead of the gradient that was found. Only
 * what the page shows changes: the colour stays an estimate and the check still
 * follows the gradient, which the result then says. The button goes, so focus
 * moves to the colour field.
 */
function useOneColour(areaId) {
  const area = areaById(areaId);
  if (!area) {
    return;
  }
  updateArea({ ...area, oneColour: true });
  render();
  areaList
    .querySelector(`li[data-area-id="${areaId}"] [data-field="colour"]`)
    ?.focus();
  const index = state.areas.findIndex((current) => current.id === areaId);
  announce(`Area ${index + 1} now uses one text colour.`, { immediate: true });
}

/** "Area 2", by id: moving the focus replaces the area object. */
function nameOf(areaId) {
  return areaName(state.areas.findIndex((area) => area.id === areaId));
}

/** One control of an area's gradient fields. */
function gradientField(areaId, field) {
  return areaList.querySelector(
    `li[data-area-id="${areaId}"] [data-field="gradient-${field}"]`,
  );
}

/** Focus a gradient field. Its section can be closed, and must be open first. */
function focusGradientField(areaId, field) {
  const input = gradientField(areaId, field);
  input.closest('details').open = true;
  input.focus();
}

/**
 * Show the gradient fields in place of the one colour. The area keeps its colour
 * and its result until "Use these colours". Not announced: the focus moves to
 * the start colour, which reads the group.
 */
function setGradient(areaId) {
  const area = areaById(areaId);
  if (!area || area.gradientForm) {
    return;
  }
  const found = foundGradient(area, state.report?.areas?.[reportIndexFor(area)]);
  dropColourDraft(areaId);
  updateArea(openGradient(area, found));
  render();
  focusGradientField(areaId, 'from');
}

/** Check the area against the two colours, or show which one is not valid. */
function useGradient(areaId) {
  const area = areaById(areaId);
  if (!area?.gradientForm) {
    return;
  }
  const next = applyGradient(area);
  updateArea(next);
  if (!usesGradient(next)) {
    render();
    focusGradientField(areaId, gradientErrors(next).from ? 'from' : 'to');
    return;
  }
  cancelEstimate(areaId);
  const name = nameOf(areaId);
  dropEstimateAnnouncement(name);
  // The button goes, so move the focus first.
  focusGradientField(areaId, 'from');
  render();
  scheduleAnalysis({ immediate: true });
  announce(`${name} ${gradientSetWords(next.gradient)}`, { immediate: true });
}

/** Swap the two colours. The button is in the result, which then goes. */
function swapGradientColours(areaId) {
  const area = areaById(areaId);
  if (!area?.gradientForm) {
    return;
  }
  const next = swapGradient(area);
  updateArea(next);
  focusGradientField(areaId, 'from');
  render();
  scheduleAnalysis({ immediate: true });
  announce(`${nameOf(areaId)} gradient colours swapped.`, {
    immediate: true,
  });
}

/**
 * Go back from the gradient fields to the one colour the area had, or none. The
 * check still follows a gradient that it sees, which the result then says.
 */
function stopGradient(areaId) {
  const area = areaById(areaId);
  if (!area?.gradientForm) {
    return;
  }
  const next = leaveGradient(area);
  updateArea(next);
  render();
  areaList
    .querySelector(`li[data-area-id="${areaId}"] [data-field="colour"]`)
    ?.focus();
  scheduleAnalysis({ immediate: true });
  if (movedWithGradient(area)) {
    // An estimate from before the move was for another box.
    scheduleEstimate(areaId);
  }
  announce(`${nameOf(areaId)} now uses one text colour.`, {
    immediate: true,
  });
}

/** True when an estimate is uncertain only because the text is so thin. */
function isThinText(estimate) {
  return (
    estimate?.confidence === 'low' && estimate.reason === 'very_thin_text'
  );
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
 * frame keeps and change the confidence. See `docs/DECISIONS.md`. A box is clamped to the image before this is called, so
 * an error here is unexpected; it is treated as "not estimated" rather than
 * guessing a colour.
 */
async function estimateForBox({ x, y, width, height, angle }) {
  try {
    if (isTurned({ angle })) {
      return await callCore('estimateAreaColour', { x, y, width, height, angle });
    }
    return await callCore('estimateTextColour', { x, y, width, height });
  } catch {
    return { colour: null, confidence: 'none', score: 0, runner_up: 0 };
  }
}

/** True when two areas have the same box. */
function sameBox(left, right) {
  return (
    ['x', 'y', 'width', 'height'].every((key) => left[key] === right[key]) &&
    (left.angle ?? 0) === (right.angle ?? 0)
  );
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

/** Forget what is typed in an area's colour field. True when there was something. */
function dropColourDraft(areaId) {
  clearTimeout(colourDrafts.get(areaId)?.timer);
  return colourDrafts.delete(areaId);
}

function dropAllColourDrafts() {
  for (const areaId of [...colourDrafts.keys()]) {
    dropColourDraft(areaId);
  }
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
 * offer them as suggestions, and a High one stores its other candidate; None
 * stores none. A colour the user entered is
 * never changed by the automatic run. The explicit button may replace a user
 * colour, and says so.
 *
 * The estimate takes a moment and the page stays usable, so an answer for a box
 * or colour that has changed since is dropped.
 */
async function runEstimate(areaId, { explicit = false } = {}) {
  const image = state.image;
  const before = areaById(areaId);
  if (!before || !image) {
    return;
  }
  const userColour =
    usesGradient(before) || (hasTextColour(before) && !before.colourEstimated);
  // What is typed in the colour field is the user's too, finished or not.
  if (!explicit && (userColour || colourDrafts.has(areaId))) {
    return;
  }
  const estimate = await estimateForBox(before);
  const area = areaById(areaId);
  if (
    !area ||
    (!explicit && colourDrafts.has(areaId)) ||
    state.image !== image ||
    area.colour !== before.colour ||
    area.gradient !== before.gradient ||
    usesGradient(area) !== usesGradient(before) ||
    area.colourEstimated !== before.colourEstimated
  ) {
    return;
  }
  if (!sameBox(area, before)) {
    // A moved box has its own automatic estimate on the way. That one never
    // replaces a typed colour, so a request from the button is run again.
    if (explicit) {
      runEstimate(areaId, { explicit });
    }
    return;
  }
  const name = `Area ${state.areas.indexOf(area) + 1}`;
  const high =
    estimate.confidence === 'high' && typeof estimate.colour === 'string';
  const candidates = offeredColours(estimate);
  const low = estimate.confidence === 'low' && candidates.length > 0;
  const thinText = low && isThinText(estimate);

  if (high) {
    if (dropColourDraft(areaId)) {
      render();
    }
    const nextColour = estimate.colour;
    const textColours = estimate.text_colours ?? null;
    // The button asks for a new answer, so it also takes back "use one colour".
    const oneColour = !explicit && area.oneColour === true;
    // It shows its answer too, so it closes the gradient fields.
    const closes = explicit && Boolean(area.gradientForm);
    const changed =
      closes ||
      area.colour !== nextColour ||
      JSON.stringify(area.textColours ?? null) !== JSON.stringify(textColours) ||
      (area.oneColour === true) !== oneColour ||
      area.colourEstimated !== true ||
      area.colourSuggested === true;
    if (!changed && !sameCandidates(area.colourCandidates, candidates)) {
      // Only what the page offers: the colour and its check stay as they are.
      updateArea({ ...area, colourCandidates: candidates });
      render();
    }
    if (changed) {
      updateArea({
        ...area,
        colour: nextColour,
        colourEstimated: true,
        colourSuggested: false,
        colourCandidates: candidates,
        thinText: false,
        textColours,
        oneColour,
        ...(closes ? { gradient: null, gradientForm: null } : {}),
      });
      scheduleAnalysis({ automatic: !explicit });
      render();
    }
    const typedGradient =
      closes && Boolean(area.gradientForm.from || area.gradientForm.to);
    const replaced = typedGradient
      ? GRADIENT_COLOURS
      : explicit && userColour
        ? area.colour
        : null;
    // An earlier answer may have been dropped because the box moved.
    const unsaid = unsaidColours.delete(areaId);
    if (explicit || changed || unsaid) {
      whenChecked(() =>
        announceColour(areaId, { ...before, colour: nextColour }, { explicit, replaced }),
      );
    }
    return;
  }

  // Low or None. A user colour is never changed, even by the explicit button.
  if (userColour) {
    if (explicit) {
      if (area.thinText) {
        updateArea({ ...area, thinText: false });
        render();
      }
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
    (area.thinText === true) !== thinText ||
    !sameCandidates(area.colourCandidates, nextCandidates);
  if (changed) {
    updateArea({
      ...area,
      colour: null,
      colourEstimated: false,
      colourSuggested: false,
      colourCandidates: nextCandidates,
      thinText,
    });
    scheduleAnalysis({ automatic: !explicit });
    render();
  }
  const message = thinText
    ? `${name}: ${THIN_TEXT_NOTE}`
    : `${name}: could not estimate the text colour. Set it yourself.`;
  if (explicit) {
    announce(message, { immediate: true });
  } else if (changed) {
    announceEstimate(message);
  }
}

/** What an estimate replaced, when it was the two colours of a gradient. */
const GRADIENT_COLOURS = 'the gradient colours';

/** Areas whose estimated colour was not announced because the box moved. */
const unsaidColours = new Set();

/**
 * Say which colour was estimated, or which two for a gradient. The check can
 * find a gradient that the estimate did not, so this is said after the check,
 * and no single colour is ever named beside a gradient.
 *
 * `estimated` is the box and the colour the message is about. When the box has
 * moved since, its own estimate is on the way, and that one speaks instead.
 */
function announceColour(areaId, estimated, { explicit, replaced }) {
  const area = areaById(areaId);
  const { colour } = estimated;
  if (!area?.colourEstimated || area.colour !== colour) {
    return;
  }
  if (!sameBox(area, estimated)) {
    unsaidColours.add(areaId);
    return;
  }
  const name = `Area ${state.areas.indexOf(area) + 1}`;
  const gradient = gradientWords(
    foundGradient(area, state.report?.areas?.[reportIndexFor(area)]),
  );
  let message;
  if (gradient) {
    const old = replaced === GRADIENT_COLOURS ? 'gradient colours' : 'text colour';
    message = `${replaced ? `${old} replaced, ` : ''}gradient text found, ${gradient}`;
  } else {
    message = replaced
      ? `replaced ${replaced} with estimated ${colour}`
      : `text colour estimated ${colour}`;
  }
  if (explicit) {
    announce(`${name}: ${message}.`, { immediate: true });
  } else {
    announceEstimate(`${name}: ${message}.`);
  }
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
 * Add found lines as areas, then say what happened.
 *
 * A High estimate sets the colour, marked as estimated. A Low one leaves the
 * colour unset and offers the possible colours, so an uncertain colour is never
 * measured on its own. Lines that overlap an existing area are skipped.
 *
 * A user who is on a box while the search ends keeps that box and the focus.
 */
function addFoundLines(lines, warnings = []) {
  const { selectedId, rowClosed } = state;
  const onBox = areaBoxes.contains(document.activeElement);
  const { add, skipped } = splitFound(lines, state.areas);
  const ids = [];
  let estimated = 0;
  for (const { estimate, ...box } of add) {
    const high =
      estimate.confidence === 'high' && typeof estimate.colour === 'string';
    estimated += high ? 1 : 0;
    ids.push(
      addArea({
        ...box,
        colour: high ? estimate.colour : null,
        colourEstimated: high,
        colourCandidates: offeredColours(estimate),
        thinText: isThinText(estimate),
        textColours: estimate.text_colours,
      }),
    );
  }
  if (onBox) {
    // `addArea` selects what it adds.
    state.selectedId = selectedId;
    state.rowClosed = rowClosed;
  } else if (ids.length > 0) {
    openFirstUnset(ids);
  }
  state.searched = true;
  render();
  scheduleAnalysis();
  if (ids.length > 0 && !onBox) {
    openMostUrgent(ids);
  }
  findTextModelDownload.hidden = true;
  findTextModelCancel.hidden = true;
  showFindTextModelPrompt(
    [
      foundMessage({
        estimated,
        unset: add.length - estimated,
        skipped: skipped.length,
      }),
      ...warnings,
    ].join(' '),
  );
  if (onBox) {
    return;
  }
  if (ids.length > 0) {
    resultHeading.focus();
  } else {
    findTextButton.focus();
  }
}

/**
 * Find text with the classical detector, for flat graphics. It needs no
 * download. On a photo it only reports that it does not apply.
 */
async function findTextClassical() {
  const image = state.image;
  if (!state.wasmReady || !image || state.findTextRunning) {
    return;
  }
  hideFindTextModel();
  state.findTextRunning = true;
  let detection;
  try {
    const options = {};
    const tolerance = textToleranceInput.valueAsNumber;
    if (Number.isFinite(tolerance)) {
      options.text_tolerance = Math.round(tolerance);
    }
    detection = await callCore('proposeAreas', JSON.stringify(options));
  } catch (error) {
    if (state.image === image) {
      state.error = friendlyError(plainMessage(messageOf(error), buildRequest()));
      render();
    }
    return;
  } finally {
    state.findTextRunning = false;
  }
  if (state.image !== image) {
    return;
  }
  const warnings = detection.warnings ?? [];
  if (!detection.flat_graphic) {
    showFindTextModelPrompt(
      warnings[0] ??
        'This image looks photographic; automatic suggestions only work on flat graphics with solid-colour text.',
    );
    findTextButton.focus();
    return;
  }
  addFoundLines(
    detection.proposals.map(({ x, y, width, height, colour, confidence }) => ({
      x,
      y,
      width,
      height,
      estimate: { colour, confidence, candidates: [{ colour }] },
    })),
    warnings,
  );
}

/** Find text with the local model, offering the download when it is needed. */
async function findText() {
  if (!state.wasmReady || !state.image || state.findTextRunning) {
    return;
  }
  hideFindTextModel();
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
    await detectorUi?.openDownloadDialog(findTextButton, { autoDetect: true });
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
  state.findTextRunning = true;
  findTextButton.disabled = true;
  findClassicalButton.disabled = true;
  findTextButton.setAttribute('aria-describedby', 'find-text-model-status');
  findTextModel.hidden = false;
  findTextModelDownload.hidden = true;
  findTextModelCancel.hidden = false;
  findTextModelCancel.focus();
  setFindTextModelStatus('Preparing image');
  findTextController = new AbortController();
  const { signal } = findTextController;
  let focusFindButton = false;
  try {
    const result = await detectText(image.bitmap, image.width, image.height, {
      signal,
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
    // One at a time, so cancelling stops after the current line.
    const lines = [];
    for (const box of result.boxes) {
      const clamped = clampArea({ ...box }, image.width, image.height);
      lines.push({ ...clamped, estimate: await estimateForBox(clamped) });
      signal.throwIfAborted();
    }
    // Enabled first, so it can take focus when nothing was added.
    findTextButton.disabled = false;
    addFoundLines(lines);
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
    findClassicalButton.disabled = !state.image || !state.wasmReady;
    findTextButton.removeAttribute('aria-describedby');
    findTextController = null;
    // The button is disabled while the run is in progress, so focus it only
    // after it is enabled again.
    if (focusFindButton && !areaBoxes.contains(document.activeElement)) {
      findTextButton.focus();
    }
  }
}

/** Render once before the next paint, however often this is called. */
function renderNextFrame() {
  renderFrame ??= requestAnimationFrame(() => render());
}

function render({ skipInput, skipBoxLabels = false } = {}) {
  cancelAnimationFrame(renderFrame);
  renderFrame = null;
  updateOutdated();
  updateFailureMessage();
  renderScene(interactiveCanvas, {
    image: state.image,
    areas: state.areas,
    selectedId: state.selectedId,
    preview: state.preview,
    statusForArea,
    heatmapCanvas: state.heatmap && state.outdated.size === 0 ? heatmapCanvas : null,
    showHeatmap: showHeatmapInput.checked,
    opacity: heatmapOpacityInput.valueAsNumber,
  });
  renderBoxes({ skipLabels: skipBoxLabels });
  renderHandles();
  // Also after a search that found nothing, when text is most likely missed.
  missingText.hidden = !state.searched && state.areas.length === 0;
  // The message stays until there is room again.
  state.noRoom = state.noRoom && state.areas.length > 0 && !freePlace();
  noRoomNote.textContent = state.noRoom ? NO_ROOM : '';
  noRoomNote.hidden = !state.noRoom;
  updateCanvasLabel();
  updatePaletteState();

  const active = document.activeElement;
  const defaultSkip = areaList.contains(active) ? active : null;
  const activeItem = defaultSkip?.closest('li');
  const wasHeld = activeItem?.dataset.held;
  const activeTop = active?.getBoundingClientRect().top;
  const reasons = () =>
    Array.from(areaList.querySelectorAll('.area-reason'), (each) => each.textContent).join();
  const oldReasons = activeItem ? reasons() : '';
  syncList(skipInput === undefined ? defaultSkip : skipInput);
  if (!areaList.querySelector('[data-held="true"]')) {
    document.body.style.minHeight = '';
  }
  if (activeItem?.isConnected && !active.isConnected) {
    // The focused control was part of a result that has gone.
    const row = activeItem.querySelector('.area-select');
    row.focus();
    measurementsFocus = row;
    row.addEventListener(
      'blur',
      () => {
        measurementsFocus = null;
      },
      { once: true },
    );
  }
  // Back to the same section when the result returns, unless the user has moved.
  if (measurementsFocus && measurementsFocus === document.activeElement) {
    measurementsFocus
      .closest('li')
      .querySelector('.area-measurements > summary')
      ?.focus();
  }

  const display = reportForDisplay();
  holdOverall();
  setStatusVoice(display);
  renderOverall(
    {
      badge: statusBadge,
      summary: statusSummary,
      warnings: warningsList,
      warningsHeading,
    },
    {
      report: display,
      areaCount: state.areas.length,
    },
  );
  if (
    activeItem?.isConnected &&
    active.isConnected &&
    // A hidden control has no place to keep.
    active.getClientRects().length > 0 &&
    (activeItem.dataset.held !== wasHeld || reasons() !== oldReasons)
  ) {
    // The overall result and the rows above can now take more or fewer lines.
    keepOnScreen(active, activeTop, activeItem);
  }
  releaseHeldRooms();
  renderReportJson(reportJson, state.outdated.size > 0 ? null : state.report);

  const error = state.error ?? '';
  if (errorBox.textContent !== error) {
    errorBox.textContent = error;
  }
  // The element stays in the layout so showing or clearing a message never
  // shifts the canvas. CSS hides it visually while it is empty.
  errorBox.hidden = false;
}

/**
 * Keep the overall result's height while a colour is typed, and until its result
 * is back. It can be a line shorter meanwhile, and scrolling makes up for whole
 * pixels only.
 */
function holdOverall() {
  if (colourDrafts.size > 0) {
    if (statusRegion.style.minHeight === '') {
      statusRegion.style.minHeight = `${statusRegion.getBoundingClientRect().height}px`;
    }
  } else if (!areaList.querySelector('[data-held="true"]')) {
    statusRegion.style.minHeight = '';
  }
}

/**
 * Let the overall result announce its next change, or not. A result the user's
 * own action loses is announced at once. One that an automatic step loses is
 * kept for the estimate's delayed message, so it is not said over the user. One
 * that changes while a colour is typed waits until the field is left.
 */
function setStatusVoice(display) {
  const automatic =
    automaticCheck && state.areas.length > 0 && (!display || state.outdated.size > 0);
  statusRegion.setAttribute('aria-live', automatic || isTyping() ? 'off' : 'polite');
  if (display || state.areas.length === 0) {
    notRunUnsaid = false;
  } else if (automatic && statusBadge.dataset.status !== 'none') {
    // Said when the check has ended, with the estimate that caused it.
    notRunUnsaid = true;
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
    const ratioLabel = document.createElement('span');
    ratioLabel.className = 'area-ratio-label';
    const ratio = document.createElement('span');
    ratio.className = 'area-ratio';
    // "typical" sits above the ratio, so the row is no wider at 320 px.
    const ratioGroup = document.createElement('span');
    ratioGroup.className = 'area-ratio-group';
    ratioGroup.append(ratioLabel, ratio);
    const badge = createBadge('none');
    select.append(number, crop, ratioGroup, badge);
    // Why the area failed: outside the button so its name stays short. Shown for
    // the selected area; every other area is one line, and its button still has
    // the reason as its description.
    const reason = document.createElement('p');
    reason.className = 'area-reason';
    reason.id = `area-${area.id}-reason`;
    reason.hidden = true;
    const resizeHint = document.createElement('p');
    resizeHint.className = 'area-resize-hint';
    resizeHint.hidden = true;
    const failNote = document.createElement('p');
    failNote.className = 'area-fail-note';
    failNote.id = `area-${area.id}-fail-note`;
    failNote.hidden = true;
    select.setAttribute('aria-describedby', `${reason.id} ${failNote.id}`);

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
    positionSummary.textContent = 'Position, size and angle';
    const positionFields = document.createElement('div');
    positionFields.className = 'area-position-fields';
    positionFields.setAttribute('role', 'group');
    positionFields.setAttribute('aria-label', `Area ${index + 1} position and size`);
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
    positionFields.append(createAngleField(area));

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
    // colour was chosen from a suggestion.
    const marker = document.createElement('span');
    marker.className = 'colour-estimated-marker';
    marker.dataset.role = 'colour-estimated';
    marker.id = `area-${area.id}-colour-estimated`;
    marker.textContent = area.colourSuggested
      ? CHOSEN_NOTE
      : 'Estimated from the image. Check it.';
    marker.hidden = !area.colourEstimated && !area.colourSuggested;
    colourInput.setAttribute(
      'aria-describedby',
      area.colourEstimated || area.colourSuggested
        ? `colour-help area-${area.id}-colour-estimated`
        : 'colour-help',
    );

    const gradient = document.createElement('div');
    gradient.className = 'gradient-found';
    gradient.dataset.role = 'gradient-found';
    gradient.setAttribute('role', 'group');
    gradient.setAttribute(
      'aria-label',
      `Area ${index + 1} text colours, estimated from the image`,
    );
    gradient.hidden = true;
    const gradientColours = document.createElement('p');
    gradientColours.dataset.role = 'gradient-colours';
    const gradientMarker = document.createElement('p');
    gradientMarker.className = 'colour-estimated-marker';
    gradientMarker.textContent = 'Estimated from the image. Check them.';
    gradient.append(
      gradientColours,
      gradientMarker,
      areaButton('set-gradient', 'Set gradient colours', index),
    );

    const other = document.createElement('button');
    other.type = 'button';
    other.className = 'colour-other';
    other.dataset.action = 'other-colour';
    other.hidden = true;
    const otherChip = document.createElement('span');
    otherChip.className = 'colour-suggestion-chip';
    otherChip.setAttribute('aria-hidden', 'true');
    const otherText = document.createElement('span');
    otherText.dataset.role = 'other-colour-text';
    const otherArea = document.createElement('span');
    otherArea.className = 'visually-hidden';
    otherArea.textContent = ` (Area ${index + 1})`;
    otherText.append('', otherArea);
    other.append(otherChip, otherText);

    const thinNote = document.createElement('p');
    thinNote.className = 'thin-note';
    thinNote.dataset.role = 'thin-note';
    thinNote.id = `area-${area.id}-thin-note`;
    thinNote.textContent = THIN_TEXT_NOTE;
    thinNote.hidden = true;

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

    const confirm = document.createElement('div');
    confirm.className = 'colour-confirm';
    confirm.dataset.role = 'colour-confirm';
    confirm.hidden = true;

    // Its room is always there, so the message moves nothing. The words are only
    // in it while it shows.
    const colourError = document.createElement('div');
    colourError.className = 'colour-error';
    colourError.dataset.room = COLOUR_NOT_VALID;
    const colourErrorText = document.createElement('p');
    colourErrorText.className = 'field-error';
    colourErrorText.id = `area-${area.id}-colour-error`;
    colourErrorText.dataset.role = 'colour-error';
    colourError.append(colourErrorText);
    // The error and the note about an estimate share one reserved line.
    const colourLine = document.createElement('div');
    colourLine.className = 'colour-line';
    colourLine.append(colourError, marker);

    colourWrap.append(
      colourLabel,
      colourInput,
      picker,
      confirm,
      colourLine,
      other,
      gradient,
      thinNote,
      suggestions,
    );
    controls.append(colourWrap);

    const outlined = document.createElement('label');
    outlined.className = 'outlined-field';
    const outlinedInput = document.createElement('input');
    outlinedInput.type = 'checkbox';
    outlinedInput.dataset.field = 'outlined';
    const outlinedArea = document.createElement('span');
    outlinedArea.className = 'visually-hidden';
    outlinedArea.textContent = ` (Area ${index + 1})`;
    const outlinedText = document.createElement('span');
    outlinedText.append('This text has an outline, shadow or glow', outlinedArea);
    outlined.append(outlinedInput, outlinedText);
    const outlineHint = document.createElement('p');
    outlineHint.className = 'help outline-hint';
    outlineHint.id = `area-${area.id}-outline-hint`;
    outlineHint.textContent = OUTLINE_HINT;
    outlinedInput.setAttribute('aria-describedby', outlineHint.id);
    controls.append(outlined, outlineHint);

    const estimate = document.createElement('button');
    estimate.type = 'button';
    estimate.className = 'estimate-colour';
    estimate.dataset.action = 'estimate';
    estimate.textContent = 'Estimate colour again';
    estimate.setAttribute(
      'aria-label',
      `Estimate colour again for Area ${index + 1}`,
    );
    const actions = document.createElement('div');
    actions.className = 'area-actions';
    actions.append(estimate, remove);

    const result = document.createElement('div');
    result.className = 'area-result';
    result.dataset.role = 'result';

    const figures = document.createElement('div');
    figures.className = 'area-figures';
    figures.dataset.role = 'figures';

    // Not a `data-group`: it opens for the area whose gradient is being set.
    const gradientSection = document.createElement('details');
    gradientSection.className = 'area-gradient';
    const gradientSummary = document.createElement('summary');
    gradientSummary.textContent = 'Gradient colours';
    gradientSection.append(
      gradientSummary,
      areaButton('set-gradient', 'Set gradient colours', index),
      areaButton('one-colour', 'Not a gradient: use one colour', index),
      createGradientFields(area, index),
    );

    const body = document.createElement('div');
    body.className = 'area-body';
    body.id = `area-${area.id}-details`;
    body.append(
      result,
      controls,
      figures,
      position,
      gradientSection,
      actions,
    );

    item.append(header, reason, failNote, resizeHint, body);
    areaList.append(item);
  });
}

/** A button in an area's card. Its name says which area it is for. */
function areaButton(action, label, index) {
  const button = document.createElement('button');
  button.type = 'button';
  button.dataset.action = action;
  const area = document.createElement('span');
  area.className = 'visually-hidden';
  area.textContent = ` (Area ${index + 1})`;
  button.append(label, area);
  return button;
}

/**
 * The fields for the two colours and the direction of a gradient, hidden until
 * "Set gradient colours". `syncGradientFields` fills them in and names them.
 */
function createGradientFields(area, index) {
  const id = `area-${area.id}-gradient`;
  const group = document.createElement('fieldset');
  group.className = 'gradient-typed';
  group.dataset.role = 'gradient-typed';
  group.setAttribute('aria-describedby', `${id}-hint`);
  group.hidden = true;
  const legend = document.createElement('legend');
  const legendArea = document.createElement('span');
  legendArea.className = 'visually-hidden';
  legendArea.textContent = `Area ${index + 1} `;
  legend.append(legendArea, 'Gradient text colours');
  const hint = document.createElement('p');
  hint.className = 'help';
  hint.id = `${id}-hint`;
  hint.textContent = GRADIENT_HINT;
  const marker = document.createElement('p');
  marker.className = 'colour-estimated-marker';
  marker.dataset.role = 'gradient-from-image';
  marker.id = `${id}-from-image`;
  marker.textContent = 'Read from the image. Check them.';

  const directionRow = document.createElement('div');
  directionRow.className = 'gradient-typed-field';
  const directionLabel = document.createElement('label');
  directionLabel.htmlFor = `${id}-direction`;
  directionLabel.textContent = 'Direction';
  const direction = document.createElement('select');
  direction.id = `${id}-direction`;
  direction.dataset.field = 'gradient-direction';
  direction.setAttribute('aria-label', `Area ${index + 1} gradient direction`);
  direction.append(
    ...GRADIENT_DIRECTIONS.map(({ value, label }) => new Option(label, value)),
  );
  directionRow.append(directionLabel, direction);
  const coloursNote = document.createElement('p');
  coloursNote.className = 'help';
  coloursNote.id = `${id}-colours-note`;
  coloursNote.textContent = GRADIENT_COLOURS_NOTE;
  direction.setAttribute('aria-describedby', coloursNote.id);

  const colourRows = ['from', 'to'].map((end) => {
    const row = document.createElement('div');
    row.className = 'gradient-typed-field';
    const label = document.createElement('label');
    label.htmlFor = `${id}-${end}`;
    const input = document.createElement('input');
    input.type = 'text';
    input.id = `${id}-${end}`;
    input.dataset.field = `gradient-${end}`;
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.placeholder = 'Not set';
    const picker = document.createElement('input');
    picker.type = 'color';
    picker.dataset.field = `gradient-${end}-picker`;
    const error = document.createElement('p');
    error.className = 'field-error';
    error.id = `${id}-${end}-error`;
    error.textContent = GRADIENT_COLOUR_ERROR;
    error.hidden = true;
    row.append(label, input, picker, error);
    return row;
  });

  const buttons = document.createElement('div');
  buttons.className = 'gradient-typed-buttons';
  buttons.append(
    areaButton('use-gradient', 'Use these colours', index),
    areaButton('stop-gradient', 'Not a gradient: use one colour', index),
  );
  group.append(
    legend,
    hint,
    marker,
    directionRow,
    coloursNote,
    ...colourRows,
    buttons,
  );
  return group;
}

/** Show an area's gradient, as typed, in its fields. */
function syncGradientFields(group, area, index) {
  const { direction, fromImage, applied } = area.gradientForm;
  const errors = gradientErrors(area);
  const name = `Area ${index + 1}`;
  const invalid = hasInvalidReason(area);
  const marker = group.querySelector('[data-role="gradient-from-image"]');
  marker.hidden = !fromImage;
  group.querySelector('[data-field="gradient-direction"]').value = direction;
  group.querySelector('[data-action="use-gradient"]').hidden = applied;
  for (const end of ['from', 'to']) {
    const label = endLabel(end, direction);
    const spoken = `${name} ${label.toLowerCase()}`;
    const input = group.querySelector(`[data-field="gradient-${end}"]`);
    input.labels[0].textContent = label;
    input.setAttribute('aria-label', `${spoken}, hex`);
    renderColourInput(input, area.gradientForm[end]);
    const error = document.getElementById(`${input.id}-error`);
    error.hidden = !errors[end];
    if (errors[end]) {
      input.setAttribute('aria-invalid', 'true');
    }
    const reasonId =
      invalid && !normaliseColour(area.gradientForm[end]) && `area-${area.id}-reason`;
    input.setAttribute(
      'aria-describedby',
      ['colour-help', fromImage && marker.id, errors[end] && error.id, reasonId]
        .filter(Boolean)
        .join(' '),
    );
    const picker = group.querySelector(`[data-field="gradient-${end}-picker"]`);
    const colour = normaliseColour(area.gradientForm[end]);
    renderColourInput(picker, colour ?? UNSET_PICKER_COLOUR);
    picker.classList.toggle('not-set', colour === null);
    picker.setAttribute(
      'aria-label',
      `${spoken} picker${colour === null ? ', not set' : ''}`,
    );
  }
}

const ANGLE_ERROR = 'Enter a number of degrees from -180 to 180.';

/**
 * The angle field: the main keyboard route to turn an area, and one that needs
 * no drag (WCAG 2.5.7). It is named by its label inside the area's
 * "position and size" group, and describes the [ and ] keys.
 */
function createAngleField(area) {
  const wrap = document.createElement('div');
  wrap.className = 'mini-field angle-field';
  const label = document.createElement('label');
  label.htmlFor = `area-${area.id}-angle`;
  label.textContent = 'Angle (degrees)';
  const input = document.createElement('input');
  input.type = 'number';
  input.id = `area-${area.id}-angle`;
  input.min = '-180';
  input.max = '180';
  input.step = '1';
  input.dataset.field = 'angle';
  const help = document.createElement('p');
  help.className = 'help';
  help.id = `area-${area.id}-angle-help`;
  help.textContent =
    'Or press [ and ] while the area is focused. Shift turns by 15 degrees.';
  const error = document.createElement('p');
  error.className = 'field-error';
  error.id = `area-${area.id}-angle-error`;
  error.dataset.role = 'angle-error';
  error.textContent = ANGLE_ERROR;
  error.hidden = true;
  input.setAttribute('aria-describedby', help.id);
  wrap.append(label, input, help, error);
  return wrap;
}

/**
 * Show or clear the angle field's error. While it shows, the field keeps the
 * value the user typed, and `invalidFor` records the angle it was typed over,
 * so a render does not overwrite it until the area turns some other way.
 */
function setAngleError(input, area, invalid) {
  const error = document.getElementById(`area-${area.id}-angle-error`);
  const help = `area-${area.id}-angle-help`;
  if (invalid) {
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', `${help} ${error.id}`);
    input.dataset.invalidFor = String(area.angle ?? 0);
  } else {
    input.removeAttribute('aria-invalid');
    input.setAttribute('aria-describedby', help);
    delete input.dataset.invalidFor;
  }
  error.hidden = !invalid;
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

/** Give back the room an area's card keeps. */
function clearHeldRooms(item) {
  for (const room of item.querySelectorAll(
    '.area-select, [data-role="result"], [data-role="figures"]',
  )) {
    room.style.display = '';
    room.style.minHeight = '';
  }
}

/**
 * When an area loses its result while one of its own controls has the focus,
 * leave the room the result took, so the field being edited does not move. The
 * room goes when there is a result again, or when none is coming
 * (`releaseHeldRooms`). Call the returned function after the
 * result has been rendered.
 */
function holdPlace(item, { lost, result, figures }) {
  const row = item.querySelector('.area-select');
  const justLost = lost && item.dataset.hasResult === 'true';
  item.dataset.hasResult = String(!lost);
  if (!lost) {
    delete item.dataset.held;
    clearHeldRooms(item);
  }
  if (!justLost || !item.contains(document.activeElement)) {
    return () => {};
  }
  item.dataset.held = 'true';
  // The ratio takes two lines in the row, and goes too.
  row.style.minHeight = `${row.getBoundingClientRect().height}px`;
  const top = (element) =>
    element.getBoundingClientRect().top - item.getBoundingClientRect().top;
  // What comes after each: the colour field, and the position fields.
  const places = [
    [result, item.querySelector('.area-controls')],
    [figures, item.querySelector('.area-position')],
  ].map(([room, next]) => ({ room, next, before: top(next) }));
  return () => {
    for (const { room, next, before } of places) {
      if (before - top(next) < 1) {
        continue;
      }
      // An empty one is not in the layout. Its gap counts once it is.
      room.style.display = 'block';
      const missing = Math.max(0, before - top(next));
      room.style.minHeight = `${room.getBoundingClientRect().height + missing}px`;
    }
  };
}

/** The control last kept in place, where it should be and where it came to be. */
let kept = null;

/**
 * Keep `active` where it was on the screen, at `before`: scroll by as much as it
 * moved. At the top of the page there may be nothing left to scroll. Then its
 * card, `item`, keeps the rest as room above the colour field. At the bottom a
 * page that got shorter pulls everything down. Then the page keeps its height.
 */
function keepOnScreen(active, before, item) {
  // Scrolling is in whole pixels. Aim for the first place again, so the parts of
  // a pixel do not add up. A place it could not get back to is given up.
  const again =
    kept?.active === active &&
    kept.top === before &&
    Math.abs(kept.wanted - before) < 1;
  const wanted = again ? kept.wanted : before;
  scrollBackTo(active, wanted, item);
  kept = { active, wanted, top: active.getBoundingClientRect().top };
}

function scrollBackTo(active, wanted, item) {
  const moved = () => active.getBoundingClientRect().top - wanted;
  window.scrollBy(0, moved());
  if (item?.dataset.held !== 'true' || !item.contains(active)) {
    return;
  }
  if (moved() >= 1) {
    const bottom = window.scrollY + window.innerHeight + moved();
    document.body.style.minHeight = `${Math.ceil(bottom)}px`;
    window.scrollBy(0, moved());
  }
  if (moved() > -1) {
    return;
  }
  const room = item.querySelector('[data-role="result"]');
  // An empty one is not in the layout. Its gap counts once it is.
  room.style.display = 'block';
  const missing = Math.max(0, -moved());
  room.style.minHeight = `${room.getBoundingClientRect().height + missing}px`;
}

/**
 * Let go of the room `holdPlace` keeps, once no check is running and no result
 * is coming. The control in use stays where it is, so at the top of the page some
 * room can be left, under the reason. `ended` is true right after a check.
 */
function releaseHeldRooms({ ended = false } = {}) {
  if (isCheckPending() || state.dragging) {
    return;
  }
  const active = document.activeElement;
  for (const area of state.areas) {
    const item = areaList.querySelector(`li[data-area-id="${area.id}"]`);
    // With no reason yet, a check is about to be asked for.
    if (item?.dataset.held !== 'true' || (!ended && notCheckedReason(area) === null)) {
      continue;
    }
    // Neither typing a colour nor its error moves the open card.
    if (colourDrafts.has(area.id) && isRowOpen(area.id)) {
      continue;
    }
    const before = active.getBoundingClientRect().top;
    clearHeldRooms(item);
    // A hidden control has no place to keep.
    if (active.getClientRects().length > 0) {
      keepOnScreen(active, before, item);
    }
  }
}

/** True while a check is due or running. */
function isCheckPending() {
  return analysisTimer !== null || analysisRunning;
}

/**
 * Label the room `holdPlace` keeps while a check runs, so it does not look
 * broken. The label is out of the layout, so it moves nothing, and is left out
 * where it does not fit. It is only for the eye: "Checking…" beside the Result
 * heading is announced.
 */
function labelHeldRooms() {
  const pending = isCheckPending();
  for (const area of state.areas) {
    const item = areaList.querySelector(`li[data-area-id="${area.id}"]`);
    if (!item) {
      continue;
    }
    const waiting =
      pending &&
      item.dataset.held === 'true' &&
      !colourDrafts.has(area.id) &&
      notCheckedReason(area) === null;
    for (const room of item.querySelectorAll('[data-role="result"], [data-role="figures"]')) {
      let label = room.querySelector(':scope > .area-waiting');
      if (!waiting || room.style.minHeight === '') {
        label?.remove();
        continue;
      }
      if (!label) {
        label = document.createElement('p');
        label.className = 'area-waiting';
        label.setAttribute('aria-hidden', 'true');
        label.textContent = 'Checking this area…';
        room.append(label);
      }
      const spare =
        room.getBoundingClientRect().bottom - label.getBoundingClientRect().bottom;
      if (spare < -0.5) {
        label.remove();
      }
    }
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
    const angleInput = item.querySelector('[data-field="angle"]');
    const angle = String(area.angle ?? 0);
    // An invalid entry stays, with its error, until the area turns some other
    // way; then the field shows the area's angle again.
    if (angleInput && angleInput !== skipInput && angleInput.dataset.invalidFor !== angle) {
      if (angleInput.dataset.invalidFor !== undefined) {
        setAngleError(angleInput, area, false);
      }
      angleInput.value = angle;
    }

    item.querySelector('[data-field="outlined"]').checked =
      area.outlined === true;

    const colourInput = item.querySelector('[data-field="colour"]');
    const draft = colourDrafts.get(area.id);
    if (draft) {
      // Only a rebuilt list has another text in the field.
      if (colourInput.value !== draft.text) {
        colourInput.value = draft.text;
      }
    } else if (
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
        ? CHOSEN_NOTE
        : 'Estimated from the image. Check it.';
      if (marker.textContent !== text) {
        marker.textContent = text;
      }
    }
    const thinNote = item.querySelector('[data-role="thin-note"]');
    const hasThinNote = Boolean(thinNote) && area.thinText === true;
    if (thinNote) {
      thinNote.hidden = !hasThinNote;
    }
    if (colourInput) {
      const ids = ['colour-help'];
      if ((area.colourEstimated || area.colourSuggested) && marker) {
        ids.push(marker.id);
      }
      if (hasThinNote) {
        ids.push(thinNote.id);
      }
      const error = item.querySelector('[data-role="colour-error"]');
      const message = draft?.error ? COLOUR_NOT_VALID : '';
      if (error.textContent !== message) {
        error.textContent = message;
      }
      if (message) {
        ids.push(error.id);
        colourInput.setAttribute('aria-invalid', 'true');
      } else {
        colourInput.removeAttribute('aria-invalid');
      }
      colourInput.setAttribute('aria-describedby', ids.join(' '));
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
      const group = suggestions.querySelector(
        '[data-role="colour-suggestion-buttons"]',
      );
      if (hasThinNote) {
        group.setAttribute('aria-describedby', thinNote.id);
      } else {
        group.removeAttribute('aria-describedby');
      }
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

    if (area.gradientForm) {
      syncGradientFields(
        item.querySelector('[data-role="gradient-typed"]'),
        area,
        index,
      );
    }
    syncGradient(item, area);

    const result = item.querySelector('[data-role="result"]');
    if (result) {
      const requestIndex = reportIndexFor(area);
      const figures = item.querySelector('[data-role="figures"]');
      const keepPlace = holdPlace(item, {
        lost: requestIndex < 0 && canMeasure(area),
        result,
        figures,
      });
      const held = item.dataset.held === 'true';
      const notChecked = notCheckedReason(area);
      // An open card says it under the colour field instead of under the row.
      const saidInField =
        Boolean(draft?.error) && notChecked === COLOUR_NOT_VALID && isRowOpen(area.id);
      renderAreaRow(select, {
        report: requestIndex >= 0 ? state.report : null,
        index: requestIndex,
        area,
        onlyShareLimited: state.onlyShareLimited.has(requestIndex),
        selected: area.id === state.selectedId,
        notChecked,
        saidInField,
      });
      renderAreaResult(result, {
        report: requestIndex >= 0 ? state.report : null,
        index: requestIndex,
        area,
        areaNumber: index + 1,
        // With no room held, "No result yet." stays, so nothing moves.
        notChecked: saidInField && !held ? null : notChecked,
        held,
        typing: draft !== undefined,
        confirm: item.querySelector('[data-role="colour-confirm"]'),
      });
      renderAreaFigures(figures, {
        report: requestIndex >= 0 ? state.report : null,
        index: requestIndex,
        area,
        areaNumber: index + 1,
        held: held && notChecked === null,
      });
      keepPlace();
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
  labelHeldRooms();
}

/**
 * Show the gradient fields, the two colours of a found gradient or the one
 * colour field: always one of the three. A colour the user is typing is left alone, and focus moves to
 * what replaces a focused control.
 */
function syncGradient(item, area) {
  const group = item.querySelector('[data-role="gradient-found"]');
  const field = item.querySelector('[data-field="colour"]');
  const picker = item.querySelector('[data-field="colour-picker"]');
  const typed = item.querySelector('[data-role="gradient-typed"]');
  const colourWrap = item.querySelector('.colour-field');
  const section = item.querySelector('.area-gradient');
  const setButton = section.querySelector('[data-action="set-gradient"]');
  const oneColourButton = section.querySelector('[data-action="one-colour"]');
  const otherButton = item.querySelector('[data-action="other-colour"]');
  const active = document.activeElement;
  if (area.gradientForm) {
    section.hidden = false;
    if (typed.hidden) {
      typed.hidden = false;
      section.open = true;
    }
    if (colourWrap.contains(active) || active === setButton || active === oneColourButton) {
      focusGradientField(area.id, 'from');
    }
    colourWrap.hidden = true;
    setButton.hidden = true;
    oneColourButton.hidden = true;
    return;
  }
  colourWrap.hidden = false;
  const inField = active === field || active === picker || typed.contains(active);
  const colours =
    colourDrafts.has(area.id) ||
    ((active === field || active === picker) && hasUnrenderedEdit(active))
      ? null
      : foundGradient(area, state.report?.areas?.[reportIndexFor(area)]);
  const single = [field.labels[0], field, picker, item.querySelector('.colour-error')];
  // What takes over is shown before the focus moves to it, and only then is the
  // focused control hidden.
  if (colours) {
    renderGradientColours(
      group.querySelector('[data-role="gradient-colours"]'),
      colours,
    );
    group.hidden = false;
    section.hidden = false;
    oneColourButton.hidden = false;
    if (inField || active === setButton || active === otherButton) {
      group.querySelector('[data-action="set-gradient"]').focus();
    }
    const marker = item.querySelector('[data-role="colour-estimated"]');
    // The found colours have their own "Set gradient colours" button.
    for (const element of [...single, marker, otherButton, setButton, typed]) {
      element.hidden = true;
    }
    return;
  }
  for (const element of [...single, section, setButton]) {
    element.hidden = false;
  }
  if (group.contains(active) || typed.contains(active) || active === oneColourButton) {
    field.focus();
  }
  group.hidden = true;
  oneColourButton.hidden = true;
  typed.hidden = true;
  const other = otherPossibility(area);
  if (other === null) {
    if (active === otherButton) {
      field.focus();
    }
  } else {
    otherButton.querySelector('.colour-suggestion-chip').style.backgroundColor = other;
    otherButton.querySelector('[data-role="other-colour-text"]').firstChild.data =
      `Not right? Try ${other}`;
  }
  otherButton.hidden = other === null;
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

/**
 * Draw the part of the image an area covers. It is decorative. A turned area
 * shows the pixels its turned box touches, with the turned outline on top.
 */
function drawAreaCrop(canvas, area) {
  const image = state.image;
  const turned = isTurned(area);
  const signature = [area.x, area.y, area.width, area.height]
    .concat(turned ? [area.angle] : [])
    .join();
  if (!image || canvas.dataset.signature === signature) {
    return;
  }
  canvas.dataset.signature = signature;
  const crop = turnedBounds(area, image.width, image.height);
  canvas.height = CROP_HEIGHT;
  canvas.width = Math.max(
    1,
    Math.min(CROP_MAX_WIDTH, Math.round((crop.width / crop.height) * CROP_HEIGHT)),
  );
  const context = canvas.getContext('2d');
  context?.drawImage(
    image.bitmap,
    crop.x,
    crop.y,
    crop.width,
    crop.height,
    0,
    0,
    canvas.width,
    canvas.height,
  );
  if (context && turned) {
    const scaleX = canvas.width / crop.width;
    const scaleY = canvas.height / crop.height;
    const corners = turnedCorners(area).map((corner) => ({
      x: (corner.x - crop.x) * scaleX,
      y: (corner.y - crop.y) * scaleY,
    }));
    context.beginPath();
    corners.forEach((corner, index) =>
      index === 0 ? context.moveTo(corner.x, corner.y) : context.lineTo(corner.x, corner.y),
    );
    context.closePath();
    // Two tones, as on the image, so the outline shows on any picture.
    context.lineWidth = 3;
    context.strokeStyle = '#000000';
    context.stroke();
    context.lineWidth = 1;
    context.strokeStyle = '#ffffff';
    context.stroke();
  }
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
      thinText: rect.thinText === true,
      // The two colours of a gradient. Like the suggestions, they are only for
      // the page: never sent to the analysis and never saved.
      textColours: rect.textColours ?? null,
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
  dropColourDraft(id);
  const name = `Area ${index + 1}`;
  state.areas = state.areas.filter((area) => area.id !== id);
  if (state.selectedId === id) {
    state.selectedId = state.areas[0]?.id ?? null;
    state.rowClosed = false;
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
  state.areas = state.areas.map((area) =>
    area.id === nextArea.id ? withoutOldEstimate(area, nextArea) : area,
  );
}

/**
 * The note for thin text and the estimate that a chosen suggestion can go back to
 * are about one box, so they go when the box changes.
 */
function withoutOldEstimate(area, nextArea) {
  if (sameBox(area, nextArea)) {
    return nextArea;
  }
  return {
    ...nextArea,
    ...(nextArea.thinText ? { thinText: false } : {}),
    ...(nextArea.colourSuggested ? { colourCandidates: [] } : {}),
  };
}

function buildRequest() {
  const request = {
    // Areas without a text colour or a gradient are not measured: no colour is
    // guessed for them. The report's area list is this subset, in order.
    areas: state.areas.filter(canMeasure).map(requestArea),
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

/** What waits for the check that is due or running. */
let afterCheck = [];

/** Run `callback` when no check is due or running, which can be now. */
function whenChecked(callback) {
  afterCheck.push(callback);
  runAfterCheck();
}

function runAfterCheck() {
  if (isCheckPending()) {
    return;
  }
  const waiting = afterCheck;
  afterCheck = [];
  for (const callback of waiting) {
    callback();
  }
}

/** `automatic` is true for a change the user did not ask for: an estimate. */
function scheduleAnalysis({ immediate = false, automatic = false } = {}) {
  if (state.dragging || !state.image) {
    return;
  }
  // A user action that is still waiting for its result counts for more.
  automaticCheck = automatic && (automaticCheck || !isCheckPending());
  updateOutdated();
  if (analysisTimer !== null) {
    clearTimeout(analysisTimer);
  }
  analysisTimer = setTimeout(
    async () => {
      analysisTimer = null;
      await runAnalysis();
      labelHeldRooms();
      releaseHeldRooms({ ended: true });
      runAfterCheck();
      if (notRunUnsaid) {
        scheduleEstimateAnnouncement();
      }
    },
    immediate ? 0 : ANALYSIS_DEBOUNCE_MS,
  );
  labelHeldRooms();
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

async function runAnalysis() {
  if (!state.wasmReady || !state.image) {
    return;
  }
  const request = buildRequest();
  if (request.areas.length === 0) {
    dropReport();
    state.error = null;
    state.failure = null;
    state.lastRequest = null;
    render();
    return;
  }

  const json = JSON.stringify(request);
  const ids = state.areas.filter(canMeasure).map((area) => area.id);
  if (json === state.lastRequest?.json && ids.join() === state.lastRequest.ids.join()) {
    return;
  }
  state.lastRequest = { json, ids };
  if (analysisRunning) {
    // The running check picks up the newest request when it finishes.
    return;
  }
  analysisRunning = true;
  try {
    let done = null;
    while (state.lastRequest && state.lastRequest !== done) {
      done = state.lastRequest;
      await analyse(done);
    }
  } finally {
    analysisRunning = false;
  }
}

/**
 * Which marked areas only the text-share limit stops, as their places in the
 * report. Each area it can be is checked again without the limit, and only this
 * answer is kept: the result and the report on the page stay as they are.
 */
async function findOnlyShareLimited(json, report) {
  const request = JSON.parse(json);
  const found = new Set();
  for (const [index, area] of request.areas.entries()) {
    if (!mayBeOnlyShareLimited(area, report.areas[index], report.settings)) {
      continue;
    }
    const alone = JSON.stringify({ ...request, areas: [area], max_text_share: 1 });
    try {
      const { report: again } = await callCore('analyseFlat', alone);
      if (again.areas[0].status === 'pass') {
        found.add(index);
      }
    } catch {
      // The area keeps its result; only the advice is missing.
    }
  }
  return found;
}

/** Check the areas in one request and show the result, if it is still wanted. */
async function analyse(request) {
  try {
    const { report, heatmap, width, height } = await callCore(
      'analyseFlat',
      request.json,
    );
    if (state.lastRequest !== request) {
      return;
    }
    // Before the result is shown, so the advice comes with it.
    const onlyShareLimited = await findOnlyShareLimited(request.json, report);
    if (state.lastRequest !== request) {
      return;
    }
    state.report = report;
    state.onlyShareLimited = onlyShareLimited;
    state.reportIds = request.ids;
    state.reportRequest = request;
    state.heatmap = true;
    // The per-area result carries the no-text-pixels message. The page-level
    // alert is reserved for genuine errors, so a no-text area no longer
    // writes to it and the canvas does not shift when the message appears.
    state.error = null;
    state.failure = null;
    heatmapCanvas.width = width;
    heatmapCanvas.height = height;
    heatmapCanvas
      .getContext('2d')
      ?.putImageData(
        new ImageData(new Uint8ClampedArray(heatmap.buffer), width, height),
        0,
        0,
      );
    applySettingsDefaults(report);
  } catch (error) {
    if (state.lastRequest !== request) {
      return;
    }
    state.error = null;
    rememberFailure(messageOf(error), request);
    // The old results are for areas or settings that have changed since.
    dropReport();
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

  if (field === 'outlined') {
    // `input` and `change` both fire; act once.
    if (commit) {
      updateArea({ ...area, outlined: target.checked });
      render();
      scheduleAnalysis({ immediate: true });
    }
    return;
  }

  if (field === 'colour') {
    // Leaving it is handled by `leaveColourField`.
    typeColour(target, area);
    return;
  }

  if (field === 'colour-picker') {
    // Editing the colour makes it the user's, so any pending automatic
    // estimate must not overwrite it.
    cancelEstimate(area.id);
    dropColourDraft(area.id);
    setTypedColour(area, normaliseColour(target.value), target);
    scheduleAnalysis({ immediate: commit });
    return;
  }

  if (field.startsWith('gradient-')) {
    handleGradientInput(target, area, commit);
    return;
  }

  if (field === 'angle') {
    handleAngleInput(target, area, commit);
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

/** Make `colour` the user's own. Null means "text colour not set". */
function setTypedColour(area, colour, input) {
  // Any edit makes the colour the user's, so the estimated marker goes away.
  updateArea({
    ...area,
    colour,
    colourEstimated: false,
    colourSuggested: false,
    colourCandidates: [],
    thinText: false,
  });
  render({ skipInput: input });
}

/**
 * Take one edit of the colour field. Its result is for the old colour, so it
 * goes at once. The new colour is applied after a pause or by
 * `commitColourDraft`. A text that can still become a colour is no error yet.
 */
function typeColour(input, area) {
  cancelEstimate(area.id);
  dropColourDraft(area.id);
  const text = input.value;
  const draft = { text, error: !canBecomeColour(text), said: '', timer: null };
  if (isFinishedColour(text)) {
    draft.timer = setTimeout(() => {
      if (pressing) {
        leftByPress = area.id;
      } else {
        applyColourDraft(area.id);
      }
    }, COLOUR_SETTLE_MS);
  }
  colourDrafts.set(area.id, draft);
  automaticCheck = false;
  render({ skipInput: input });
}

/** True for a valid colour, and for an empty field, which means "not set". */
function isFinishedColour(text) {
  return text.trim() === '' || normaliseColour(text) !== null;
}

/** Check the finished colour in an area's field. */
function applyColourDraft(areaId) {
  const area = areaById(areaId);
  const { text } = colourDrafts.get(areaId);
  dropColourDraft(areaId);
  const input = areaList.querySelector(
    `li[data-area-id="${areaId}"] [data-field="colour"]`,
  );
  setTypedColour(area, normaliseColour(text), input);
  scheduleAnalysis({ immediate: true });
}

/**
 * Enter was pressed in the colour field, or it was left: apply what is typed, or
 * say once that it is not valid. The text stays, so it can be corrected.
 */
function commitColourDraft(areaId) {
  const draft = colourDrafts.get(areaId);
  if (!draft || draft.said) {
    return;
  }
  if (isFinishedColour(draft.text)) {
    applyColourDraft(areaId);
    return;
  }
  draft.error = true;
  draft.said = `${nameOf(areaId)}: the colour is not valid.`;
  render();
  // Only the error is said. Once it is corrected, the overall result is said if it
  // is not what it was before the error.
  draft.before = typing?.before;
  typing = null;
  if (announcementRegion.textContent !== draft.said) {
    announce(draft.said, { immediate: true });
    return;
  }
  // The same mistake again: a live region is silent about a text it has already.
  announcementRegion.textContent = '';
  setTimeout(() => {
    if (colourDrafts.get(areaId) === draft) {
      announce(draft.said, { immediate: true });
    }
  }, 100);
}

/**
 * Apply one of the gradient fields. Before "Use these colours" only the fields
 * change. An invalid colour is reported when the field is left, because its
 * error appears after the focus has moved on.
 */
function handleGradientInput(target, area, commit) {
  if (!area.gradientForm) {
    // A field that was being edited is left because the fields are closing.
    return;
  }
  const [, field] = target.dataset.field.split('-');
  const next = editGradient(area, field, target.value, { commit });
  updateArea(next);
  render();
  if (next.gradient !== area.gradient) {
    scheduleAnalysis({ immediate: commit });
  }
  if (commit && gradientErrors(next)[field]) {
    const label = endLabel(field, next.gradientForm.direction).toLowerCase();
    finishTyping(`${nameOf(area.id)} ${label}: ${GRADIENT_COLOUR_ERROR}`);
  }
}

/**
 * Apply the angle field. A value from -180 to 180 turns the area in whole
 * degrees, and -180 shows as 180 once applied. A value out of range shows an
 * error at once; an empty or unfinished entry, such as "-", only when the
 * field is left, so typing a minus sign does not flash an error. An error never
 * changes the area.
 */
function handleAngleInput(target, area, commit) {
  const value = target.valueAsNumber;
  const parsed = parseAngleInput(value);
  if (!parsed.ok) {
    if (Number.isFinite(value) || commit) {
      setAngleError(target, area, true);
    }
    if (commit) {
      const index = state.areas.findIndex((current) => current.id === area.id);
      announce(`Area ${index + 1} angle not changed. ${ANGLE_ERROR}`, {
        immediate: true,
      });
    }
    return;
  }
  setAngleError(target, area, false);
  const next = withAngle(area, parsed.angle);
  if ((next.angle ?? 0) !== (area.angle ?? 0)) {
    updateArea(next);
    scheduleEstimate(area.id);
    render({ skipInput: commit ? null : target });
    scheduleAnalysis({ immediate: commit });
  } else if (commit) {
    render({ skipInput: null });
  }
}

/** What the status says about the image there is. */
function imageStatusText() {
  const { image } = state;
  return image
    ? `Loaded ${image.width}x${image.height} (${image.name})`
    : 'No image loaded.';
}

/**
 * Give the core worker the pixels of an image that is being loaded. The image
 * there is stays in use until `useNextImage`, so a failure changes nothing.
 */
async function sendNextImage(bitmap, loadId) {
  try {
    await callCore('readNextImage', bitmap, loadId);
  } catch (error) {
    bitmap.close();
    if (error.workerStopped && state.image) {
      // The new worker has no image yet.
      sendImage(state.image);
    }
    throw new Error(`Could not read the image: ${messageOf(error)}`);
  }
}

/**
 * Say that a HEIC photo is being opened, which can take seconds, or go back to the image there is. The
 * status is only heard until there is an image, so the line under the button
 * says it too.
 */
function showOpening(opening) {
  const message = 'Opening the HEIC photo…';
  formatsHelp.textContent = opening ? message : `${FORMATS}.`;
  if (opening) {
    imageStatus.textContent = message;
  } else {
    const loaded = imageStatusText();
    // Writing the same text again could make a screen reader repeat it.
    if (imageStatus.textContent !== loaded) {
      imageStatus.textContent = loaded;
    }
  }
}

fileInput.addEventListener('change', async () => {
  const file = fileInput.files?.[0];
  if (!file) {
    return;
  }
  loadRunId += 1;
  const runId = loadRunId;
  loadController?.abort();
  loadController = new AbortController();
  const coreStarted = prepareCore();
  try {
    const bitmap = await decodeImage(file, {
      signal: loadController.signal,
      onHeic: () => showOpening(true),
    });
    if (runId !== loadRunId) {
      // Another image was chosen while this one was being decoded.
      bitmap.close();
      return;
    }
    await coreStarted;
    const sent = state.wasmReady && runId === loadRunId;
    if (sent) {
      await sendNextImage(bitmap, runId);
    }
    if (runId !== loadRunId) {
      bitmap.close();
      if (sent) {
        callCore('dropNextImage', runId).catch(() => {});
      }
      return;
    }
    // Nothing has changed up to here, and nothing below can fail.
    if (sent) {
      callCore('useNextImage', runId).catch(() => {});
    }
    findTextRunId += 1;
    findTextController?.abort();
    cancelAllEstimates();
    dropAllColourDrafts();
    state.image?.bitmap.close();
    state.image = {
      name: file.name,
      width: bitmap.width,
      height: bitmap.height,
      bitmap,
    };
    state.areas = [];
    state.selectedId = null;
    state.nextId = 1;
    state.preview = null;
    dropReport();
    // A checker that could not load is still a problem with the new image.
    state.error = state.wasmReady ? null : loadFailure;
    state.failure = null;
    state.lastRequest = null;
    state.palette = null;
    state.paletteError = null;
    state.searched = false;
    hideFindTextModel();
    // The header controls are shown first, so the focus can move to them.
    document.body.classList.remove('no-image');
    imageStatus.classList.remove('visually-hidden');
    if (emptyState.contains(document.activeElement)) {
      fileInput.focus();
    }
    emptyState.hidden = true;
    previewFigure.style.setProperty(
      '--image-ratio',
      String(bitmap.width / bitmap.height),
    );
    previewFigure.hidden = false;
    rebuildList();
    render();
    addAreaButton.disabled = !state.wasmReady;
    findTextButton.disabled = !state.wasmReady;
    findClassicalButton.disabled = !state.wasmReady;
    updateAreasFileControls();
    imageStatus.title = file.name;
    imageStatus.textContent = imageStatusText();
    computePalette();
  } catch (error) {
    if (runId !== loadRunId) {
      return;
    }
    showOpening(false);
    // Without this, choosing the same file again would do nothing.
    fileInput.value = '';
    const message = messageOf(error);
    state.error = friendlyError(
      message.startsWith('Could not read the image')
        ? message
        : `Could not decode the image: ${message}`,
    );
    render();
  }
});

chooseImageButton.addEventListener('click', () => fileInput.click());

const NO_ROOM =
  'No free space for a new area. Delete a box or make one smaller, then try again.';

function freePlace() {
  return freeRect(state.areas, state.image.width, state.image.height);
}

/** Add a box and move the focus to it, so the arrow keys move it at once. */
function addNewArea() {
  if (!state.image) {
    return;
  }
  const place = freePlace();
  if (!place) {
    state.noRoom = true;
    render();
    noRoomNote.scrollIntoView({ block: 'nearest' });
    announce(NO_ROOM, { immediate: true });
    return;
  }
  const id = addArea(place);
  render();
  scheduleAnalysis();
  const box = areaBoxes.querySelector(`[data-area-id="${id}"]`);
  box.focus({ preventScroll: true });
  box.scrollIntoView({ block: 'nearest' });
  announce(
    `${nameOf(id)} added. Drag it over the text, or move it with the arrow keys.`,
    { immediate: true },
  );
}

addAreaButton.addEventListener('click', addNewArea);
addAreaPromptButton.addEventListener('click', addNewArea);

findTextButton.addEventListener('click', findText);
findClassicalButton.addEventListener('click', () => {
  moreMenu.close({ returnFocus: true });
  findTextClassical();
});
findTextModelDownload.addEventListener('click', () => {
  detectorUi?.openDownloadDialog(findTextModelDownload, { autoDetect: true });
});
findTextModelCancel.addEventListener('click', () => {
  findTextController?.abort();
});

saveAreasButton.addEventListener('click', () => {
  moreMenu.close({ returnFocus: true });
  saveAreas();
});

loadAreasInput.addEventListener('change', async () => {
  const file = loadAreasInput.files?.[0];
  // Reset so choosing the same file again fires another change event.
  loadAreasInput.value = '';
  if (!file) {
    return;
  }
  moreMenu.close({ returnFocus: true });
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
  const image = state.image;
  let parseColour;
  try {
    parseColour = await colourParserFor(text);
  } catch (error) {
    showLoadError(friendlyError(messageOf(error)));
    return;
  }
  if (state.image !== image) {
    return;
  }
  const result = parseAreasFile(text, {
    imageWidth: image.width,
    imageHeight: image.height,
    parseColour,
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
  // The menu with "Open areas file" has closed.
  moreMenu.focusButton();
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
  } else if (button.dataset.action === 'other-colour') {
    useOtherColour(id);
  } else if (button.dataset.action === 'confirm-colour') {
    confirmColour(id);
  } else if (button.dataset.action === 'one-colour') {
    useOneColour(id);
  } else if (button.dataset.action === 'set-gradient') {
    setGradient(id);
  } else if (button.dataset.action === 'use-gradient') {
    useGradient(id);
  } else if (button.dataset.action === 'swap-gradient') {
    swapGradientColours(id);
  } else if (button.dataset.action === 'stop-gradient') {
    stopGradient(id);
  }
});

// Pressing the mouse on a button leaves the field being edited, which can show an
// error, move the button and lose the click. The buttons read what is typed, so
// the field keeps the focus until the click.
areaList.addEventListener('mousedown', (event) => {
  if (event.target.closest('.gradient-typed-buttons button')) {
    event.preventDefault();
  }
});

// A palette swatch goes to the gradient colour that was used last.
areaList.addEventListener('focusin', (event) => {
  const [, end] =
    /^gradient-(from|to)/.exec(event.target.dataset?.field ?? '') ?? [];
  const area = areaById(Number(event.target.closest('li')?.dataset.areaId));
  if (end && area?.gradientForm) {
    updateArea({ ...area, gradientForm: { ...area.gradientForm, last: end } });
  }
});

areaList.addEventListener('input', (event) => {
  const input = event.target;
  if (
    typing?.input !== input &&
    ['colour', 'gradient-from', 'gradient-to'].includes(input.dataset.field)
  ) {
    const draft = colourDrafts.get(Number(input.closest('li').dataset.areaId));
    typing = { input, before: draft?.before ?? overallText() };
  }
  handleAreaInput(event, false);
});
areaList.addEventListener('change', (event) => {
  if (event.target.dataset?.field === 'colour') {
    leaveColourField(event.target);
    return;
  }
  handleAreaInput(event, true);
  if (typing) {
    finishTyping();
  }
});
areaList.addEventListener('keydown', (event) => {
  // The browser fires no `change` when the text is the same as at the last one.
  if (
    event.key === 'Enter' &&
    !event.isComposing &&
    event.target.dataset?.field === 'colour'
  ) {
    leaveColourField(event.target);
  }
});
areaList.addEventListener('focusout', (event) => {
  if (event.target.dataset?.field === 'colour' && event.target.isConnected) {
    leaveColourField(event.target);
  } else if (typing) {
    finishTyping();
  }
});

/** True while a mouse button, finger or pen is down. */
let pressing = false;
/** The area whose colour field was left by the press, or null. */
let leftByPress = null;

/**
 * Enter was pressed in a colour field, or it was left. When a press leaves it,
 * this waits for the release: applying the colour can move what is pressed, and
 * the click would be lost.
 */
function leaveColourField(input) {
  const areaId = Number(input.closest('li').dataset.areaId);
  if (pressing) {
    leftByPress = areaId;
  } else {
    finishColourField(areaId);
  }
}

function finishColourField(areaId) {
  if (colourDrafts.has(areaId)) {
    commitColourDraft(areaId);
  } else if (typing) {
    // Applied already. A change made as the field is left is waited for, so that
    // no result that is about to go is announced.
    scheduleAnalysis({ immediate: true });
  }
  if (typing) {
    finishTyping();
  }
}

function finishPress() {
  pressing = false;
  if (leftByPress !== null) {
    const areaId = leftByPress;
    leftByPress = null;
    finishColourField(areaId);
  }
}

document.addEventListener(
  'pointerdown',
  () => {
    pressing = true;
  },
  true,
);
for (const type of ['pointerup', 'pointercancel']) {
  // After the click, which comes in the same task.
  document.addEventListener(type, () => setTimeout(finishPress), true);
}
window.addEventListener('blur', finishPress);
// A button acts on the colour that was typed. Not a checkbox: a render now would
// undo its change.
document.addEventListener(
  'click',
  (event) => {
    if (event.target.closest?.('button')) {
      finishPress();
    }
  },
  true,
);

for (const input of [
  largeTextInput,
  textToleranceInput,
  edgeRadiusInput,
  maxFailingInput,
  maxTextShareInput,
]) {
  for (const type of ['input', 'change']) {
    input.addEventListener(type, () => {
      scheduleAnalysis();
      // A setting put back to what was checked makes the results right again.
      render();
    });
  }
}

showHeatmapInput.addEventListener('change', () => render());
heatmapOpacityInput.addEventListener('input', () => {
  heatmapOpacityValue.textContent = `${Math.round(heatmapOpacityInput.valueAsNumber * 100)}%`;
  renderNextFrame();
});
heatmapOpacityValue.textContent = `${Math.round(heatmapOpacityInput.valueAsNumber * 100)}%`;

/** Give the core worker its own copy of the image. */
async function sendImage(image) {
  try {
    await callCore('setImage', image.bitmap);
  } catch (error) {
    if (state.image === image && !state.error) {
      state.error = friendlyError(`Could not read the image: ${messageOf(error)}`);
      render();
    }
  }
}

/** Load the WASM module, then enable the controls that need it. */
async function prepareCore() {
  if (state.wasmReady) {
    return;
  }
  try {
    await startCore();
    if (state.wasmReady) {
      return;
    }
    state.wasmReady = true;
    if (state.image) {
      sendImage(state.image);
    }
    if (state.error !== null && state.error === loadFailure) {
      state.error = null;
      render();
    }
    addAreaButton.disabled = !state.image;
    findTextButton.disabled = !state.image;
    findClassicalButton.disabled = !state.image;
    updateAreasFileControls();
    computePalette();
  } catch (error) {
    loadFailure = `Could not load the WASM module: ${messageOf(error)}`;
    state.error = loadFailure;
    render();
  }
}

// The module is not needed until there is an image, so it is not downloaded
// before then. Opening the file picker or dragging a file in starts it early.
fileInput.addEventListener('click', prepareCore);
window.addEventListener('dragenter', prepareCore);

onCoreBusy((busy) => {
  busyNote.textContent = busy ? 'Checking…' : '';
});

rebuildList();
render();
updateAreasFileControls();
detectorUi = initDetectorUi({
  moreMenu,
  onDownloaded: ({ autoDetect }) => {
    if (autoDetect) {
      runModelDetection();
    }
  },
});
