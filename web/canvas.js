// Canvas rendering and pointer interaction.
//
// The canvas backing store is always the image's pixel size. CSS scales the
// element, so all drawing uses image coordinates and all pointer input is
// mapped back through `canvasPointToImage`.

import {
  areaAtPoint,
  canvasPointToImage,
  moveArea,
  rectFromPoints,
  resizeArea,
} from './state.js';

const STATUS_STYLE = {
  pass: { colour: '#1b6b2f', dash: [] },
  fail: { colour: '#a11b1b', dash: [8, 5] },
  unverified: { colour: '#8a6d00', dash: [2, 4] },
  unknown: { colour: '#555555', dash: [5, 5] },
};

// Two-tone outlines stay visible on any image: the dark stroke contrasts with
// light pixels and the light stroke with dark pixels, so at least one of the
// two is always at or above 3:1 (WCAG 1.4.11).
const OUTLINE_DARK = '#000000';
const OUTLINE_LIGHT = '#ffffff';
const LABEL_TEXT = '#ffffff';

// Suggestions are not areas: they use a dotted two-tone outline and an "S"
// label on a black badge so they cannot be confused with area boxes.
const SUGGESTION_DASH = [2, 4];
const SUGGESTION_LABEL_BG = '#000000';

function styleFor(status) {
  return STATUS_STYLE[status] ?? STATUS_STYLE.unknown;
}

function clamp(value, min, max) {
  return Math.min(Math.max(value, min), max);
}

/**
 * Stroke a box twice, dark then light, so its outline has two tones.
 *
 * Both strokes share the same outer edge; the wider dark stroke acts as a
 * halo around the light one.
 */
function strokeTwoTone(context, box, dash, lineWidth) {
  const stroke = (width) => {
    context.strokeRect(
      box.x + width / 2,
      box.y + width / 2,
      Math.max(0, box.width - width),
      Math.max(0, box.height - width),
    );
  };
  context.save();
  context.setLineDash(dash);
  context.strokeStyle = OUTLINE_DARK;
  context.lineWidth = lineWidth + 2;
  stroke(lineWidth + 2);
  context.strokeStyle = OUTLINE_LIGHT;
  context.lineWidth = lineWidth;
  stroke(lineWidth);
  context.restore();
}

/** Draw the image, optional heatmap, area boxes, handles and labels. */
export function renderScene(canvas, options) {
  const {
    image,
    areas,
    selectedId,
    preview,
    suggestions = [],
    statusForArea,
    heatmapCanvas,
    showHeatmap,
    opacity,
  } = options;

  if (!image) {
    canvas.dataset.areas = '[]';
    return;
  }
  if (canvas.width !== image.width || canvas.height !== image.height) {
    canvas.width = image.width;
    canvas.height = image.height;
  }
  const context = canvas.getContext('2d');
  if (!context) {
    return;
  }

  context.clearRect(0, 0, canvas.width, canvas.height);
  context.drawImage(image.canvas, 0, 0);

  if (showHeatmap && heatmapCanvas) {
    context.save();
    context.globalAlpha = clamp(opacity, 0, 1);
    context.drawImage(heatmapCanvas, 0, 0);
    context.restore();
  }

  const rect = canvas.getBoundingClientRect();
  const scale = rect.width > 0 ? rect.width / image.width : 1;
  const baseLine = Math.max(1, Math.round(2 / Math.max(scale, 0.01)));
  const fontSize = Math.max(10, Math.round(12 / Math.max(scale, 0.01)));

  context.lineJoin = 'miter';
  context.textBaseline = 'top';
  context.font = `700 ${fontSize}px system-ui, sans-serif`;

  areas.forEach((area, index) => {
    const status = statusForArea ? statusForArea(area, index) : 'unknown';
    const style = styleFor(status);
    const selected = area.id === selectedId;
    const lineWidth = selected ? baseLine * 2 : baseLine;

    strokeTwoTone(context, area, style.dash, lineWidth);

    const label = String(index + 1);
    const textWidth = context.measureText(label).width;
    const paddingX = Math.round(fontSize * 0.35);
    const paddingY = Math.round(fontSize * 0.2);
    const labelWidth = textWidth + paddingX * 2;
    const labelHeight = fontSize + paddingY * 2;
    const labelX = clamp(area.x + baseLine, 0, Math.max(0, image.width - labelWidth));
    const labelY = clamp(area.y + baseLine, 0, Math.max(0, image.height - labelHeight));
    context.fillStyle = style.colour;
    context.fillRect(labelX, labelY, labelWidth, labelHeight);
    context.fillStyle = LABEL_TEXT;
    context.fillText(label, labelX + paddingX, labelY + paddingY);
  });

  suggestions.forEach((suggestion, index) => {
    const lineWidth = Math.max(1, Math.round(2 / Math.max(scale, 0.01)));
    strokeTwoTone(context, suggestion, SUGGESTION_DASH, lineWidth);

    const label = `S${index + 1}`;
    const textWidth = context.measureText(label).width;
    const paddingX = Math.round(fontSize * 0.35);
    const paddingY = Math.round(fontSize * 0.2);
    const labelWidth = textWidth + paddingX * 2;
    const labelHeight = fontSize + paddingY * 2;
    const labelX = clamp(
      suggestion.x + baseLine,
      0,
      Math.max(0, image.width - labelWidth),
    );
    const labelY = clamp(
      suggestion.y + baseLine,
      0,
      Math.max(0, image.height - labelHeight),
    );
    context.fillStyle = SUGGESTION_LABEL_BG;
    context.fillRect(labelX, labelY, labelWidth, labelHeight);
    context.fillStyle = LABEL_TEXT;
    context.fillText(label, labelX + paddingX, labelY + paddingY);
  });

  if (preview) {
    const lineWidth = Math.max(1, Math.round(2 / Math.max(scale, 0.01)));
    strokeTwoTone(context, preview, [6, 4], lineWidth);
  }

  canvas.dataset.areas = JSON.stringify(
    areas.map(({ id, x, y, width, height, colour }) => ({
      id,
      x,
      y,
      width,
      height,
      colour,
    })),
  );
  canvas.dataset.suggestions = JSON.stringify(
    suggestions.map(({ x, y, width, height, colour }) => ({
      x,
      y,
      width,
      height,
      colour,
    })),
  );
}

/**
 * Wire pointer events on the canvas.
 *
 * Callbacks let the caller own state: `onPreview` shows an uncommitted drag,
 * `onUpdateArea` receives a moved or resized area, `onAddArea` commits a drawn
 * area, and `onCommit` runs after any pointer interaction ends.
 */
export function createCanvasController(options) {
  const {
    canvas,
    getImage,
    getAreas,
    getSelectedId,
    onSelect,
    onPreview,
    onUpdateArea,
    onAddArea,
    onCommit,
    onInteractionChange,
    requestRender,
  } = options;

  let drag = null;

  function imagePoint(event) {
    const image = getImage();
    if (!image) {
      return null;
    }
    const rect = canvas.getBoundingClientRect();
    return canvasPointToImage(
      { x: event.clientX, y: event.clientY },
      rect,
      image.width,
      image.height,
    );
  }

  function onPointerDown(event) {
    if (drag || event.button !== 0 || !getImage()) {
      return;
    }
    const point = imagePoint(event);
    if (!point) {
      return;
    }
    event.preventDefault();
    // Commit and leave any focused list input so it cannot keep showing a stale
    // value while the pointer moves the corresponding area.
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    canvas.setPointerCapture?.(event.pointerId);

    const areas = getAreas();
    const startClient = { x: event.clientX, y: event.clientY };
    const hit = areaAtPoint(areas, point);
    if (hit) {
      onSelect(hit.id);
      drag = {
        mode: 'move',
        pointerId: event.pointerId,
        start: point,
        startClient,
        original: { ...hit },
        handle: null,
        captureTarget: canvas,
        moved: false,
      };
    } else {
      drag = {
        mode: 'draw',
        pointerId: event.pointerId,
        start: point,
        startClient,
        original: null,
        handle: null,
        captureTarget: canvas,
        moved: false,
        rect: rectFromPoints(point, point, getImage().width, getImage().height),
      };
      onPreview(drag.rect);
    }
    onInteractionChange(true);
    requestRender();
  }

  function onPointerMove(event) {
    if (!drag || event.pointerId !== drag.pointerId) {
      return;
    }
    const image = getImage();
    const point = imagePoint(event);
    if (!image || !point) {
      return;
    }
    event.preventDefault();
    if (
      Math.hypot(event.clientX - drag.startClient.x, event.clientY - drag.startClient.y) >= 2
    ) {
      drag.moved = true;
    }

    if (drag.mode === 'draw') {
      drag.rect = rectFromPoints(drag.start, point, image.width, image.height);
      onPreview(drag.rect);
    } else if (drag.mode === 'move') {
      onUpdateArea(
        moveArea(
          drag.original,
          point.x - drag.start.x,
          point.y - drag.start.y,
          image.width,
          image.height,
        ),
      );
    } else {
      onUpdateArea(
        resizeArea(
          drag.original,
          drag.handle,
          point.x - drag.start.x,
          point.y - drag.start.y,
          image.width,
          image.height,
        ),
      );
    }
    requestRender();
  }

  function finish(event, cancelled) {
    if (!drag || (event && event.pointerId !== drag.pointerId)) {
      return;
    }
    if (event) {
      event.preventDefault();
    }
    const finished = drag;
    drag = null;
    if (finished.mode === 'draw') {
      onPreview(null);
      if (!cancelled && finished.moved && finished.rect) {
        onAddArea(finished.rect);
      }
    }
    const target = finished.captureTarget ?? canvas;
    if (target.hasPointerCapture?.(finished.pointerId)) {
      target.releasePointerCapture(finished.pointerId);
    }
    onInteractionChange(false);
    onCommit();
    requestRender();
  }

  /** Start resizing the selected area from a DOM handle button. */
  function beginResize(event, handle) {
    if (drag || !getImage()) {
      return;
    }
    const selected = getAreas().find((area) => area.id === getSelectedId());
    const point = imagePoint(event);
    if (!selected || !point) {
      return;
    }
    event.preventDefault();
    const target = event.currentTarget;
    target?.setPointerCapture?.(event.pointerId);
    drag = {
      mode: 'resize',
      pointerId: event.pointerId,
      start: point,
      startClient: { x: event.clientX, y: event.clientY },
      original: { ...selected },
      handle,
      captureTarget: target ?? canvas,
      moved: false,
    };
    onInteractionChange(true);
    requestRender();
  }

  canvas.addEventListener('pointerdown', onPointerDown);
  // Listen on the window so a drag that starts on a handle button keeps
  // receiving moves after the button is repositioned by the render.
  window.addEventListener('pointermove', onPointerMove);
  window.addEventListener('pointerup', (event) => finish(event, false));
  window.addEventListener('pointercancel', (event) => finish(event, true));

  return {
    isDragging() {
      return drag !== null;
    },
    beginResize,
  };
}