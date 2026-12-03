// Canvas rendering and pointer interaction.
//
// The canvas backing store is always the image's pixel size. CSS scales the
// element, so all drawing uses image coordinates and all pointer input is
// mapped back through `canvasPointToImage`.

import {
  areaAtPoint,
  canvasPointToImage,
  handlePositions,
  hitHandle,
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

const SELECTED_COLOUR = '#0b5fff';
const LABEL_TEXT = '#ffffff';

function styleFor(status) {
  return STATUS_STYLE[status] ?? STATUS_STYLE.unknown;
}

function clamp(value, min, max) {
  return Math.min(Math.max(value, min), max);
}

/** Draw the image, optional heatmap, area boxes, handles and labels. */
export function renderScene(canvas, options) {
  const {
    image,
    areas,
    selectedId,
    preview,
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

    context.save();
    context.setLineDash(style.dash);
    context.strokeStyle = style.colour;
    context.lineWidth = lineWidth;
    context.strokeRect(
      area.x + lineWidth / 2,
      area.y + lineWidth / 2,
      Math.max(0, area.width - lineWidth),
      Math.max(0, area.height - lineWidth),
    );
    context.restore();

    const label = String(index + 1);
    const textWidth = context.measureText(label).width;
    const paddingX = Math.round(fontSize * 0.35);
    const paddingY = Math.round(fontSize * 0.2);
    const labelWidth = textWidth + paddingX * 2;
    const labelHeight = fontSize + paddingY * 2;
    const labelX = clamp(area.x + baseLine, 0, Math.max(0, image.width - labelWidth));
    const labelY = clamp(area.y + baseLine, 0, Math.max(0, image.height - labelHeight));
    context.fillStyle = selected ? SELECTED_COLOUR : style.colour;
    context.fillRect(labelX, labelY, labelWidth, labelHeight);
    context.fillStyle = LABEL_TEXT;
    context.fillText(label, labelX + paddingX, labelY + paddingY);
  });

  const selectedArea = areas.find((area) => area.id === selectedId);
  if (selectedArea) {
    const handleSize = Math.max(4, Math.round(8 / Math.max(scale, 0.01)));
    context.fillStyle = '#ffffff';
    context.strokeStyle = SELECTED_COLOUR;
    context.lineWidth = Math.max(1, Math.round(1 / Math.max(scale, 0.01)));
    for (const position of Object.values(handlePositions(selectedArea))) {
      const x = position.x - handleSize / 2;
      const y = position.y - handleSize / 2;
      context.fillRect(x, y, handleSize, handleSize);
      context.strokeRect(x, y, handleSize, handleSize);
    }
  }

  if (preview) {
    const lineWidth = Math.max(1, Math.round(2 / Math.max(scale, 0.01)));
    context.save();
    context.setLineDash([6, 4]);
    context.strokeStyle = SELECTED_COLOUR;
    context.lineWidth = lineWidth;
    context.strokeRect(
      preview.x + lineWidth / 2,
      preview.y + lineWidth / 2,
      Math.max(0, preview.width - lineWidth),
      Math.max(0, preview.height - lineWidth),
    );
    context.restore();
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

  function handleTolerance() {
    const image = getImage();
    const rect = canvas.getBoundingClientRect();
    const scale = image && rect.width > 0 ? rect.width / image.width : 1;
    return Math.max(4, 8 / Math.max(scale, 0.01));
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
    const selected = areas.find((area) => area.id === getSelectedId());
    const handle = selected ? hitHandle(selected, point, handleTolerance()) : null;
    const startClient = { x: event.clientX, y: event.clientY };

    if (handle) {
      drag = {
        mode: 'resize',
        pointerId: event.pointerId,
        start: point,
        startClient,
        original: { ...selected },
        handle,
        moved: false,
      };
    } else {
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
          moved: false,
          rect: rectFromPoints(point, point, getImage().width, getImage().height),
        };
        onPreview(drag.rect);
      }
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
    if (canvas.hasPointerCapture?.(finished.pointerId)) {
      canvas.releasePointerCapture(finished.pointerId);
    }
    onInteractionChange(false);
    onCommit();
    requestRender();
  }

  canvas.addEventListener('pointerdown', onPointerDown);
  canvas.addEventListener('pointermove', onPointerMove);
  canvas.addEventListener('pointerup', (event) => finish(event, false));
  canvas.addEventListener('pointercancel', (event) => finish(event, true));

  return {
    isDragging() {
      return drag !== null;
    },
  };
}