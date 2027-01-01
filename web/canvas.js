// Canvas rendering and pointer interaction.
//
// The canvas backing store is always the image's pixel size. CSS scales the
// element, so all drawing uses image coordinates and all pointer input is
// mapped back through `canvasPointToImage`.

import {
  angleFromDrag,
  areaAtPoint,
  canvasPointToImage,
  isTurned,
  moveArea,
  rectFromPoints,
  resizeArea,
  turnedCorners,
  withAngle,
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

/**
 * Stroke an area's outline. A turned area is drawn as its unturned box turned
 * about the box centre; an upright one exactly as before.
 */
function strokeArea(context, area, dash, lineWidth) {
  if (!isTurned(area)) {
    strokeTwoTone(context, area, dash, lineWidth);
    return;
  }
  context.save();
  context.translate(area.x + area.width / 2, area.y + area.height / 2);
  context.rotate((area.angle * Math.PI) / 180);
  strokeTwoTone(
    context,
    { x: -area.width / 2, y: -area.height / 2, width: area.width, height: area.height },
    dash,
    lineWidth,
  );
  context.restore();
}

/** How strongly the failing areas cover the image. */
const HEATMAP_OPACITY = 0.6;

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
  context.drawImage(image.bitmap, 0, 0);

  if (showHeatmap && heatmapCanvas) {
    context.save();
    context.globalAlpha = HEATMAP_OPACITY;
    context.drawImage(heatmapCanvas, 0, 0);
    context.restore();
  }

  const rect = canvas.getBoundingClientRect();
  const scale = rect.width > 0 ? rect.width / image.width : 1;
  const baseLine = Math.max(1, Math.round(2 / Math.max(scale, 0.01)));
  // 15 px on screen: the smallest size of the type scale in index.html.
  const fontSize = Math.max(10, Math.round(15 / Math.max(scale, 0.01)));

  context.lineJoin = 'miter';
  context.textBaseline = 'top';
  context.font = `700 ${fontSize}px Lexend, system-ui, sans-serif`;

  areas.forEach((area, index) => {
    const status = statusForArea ? statusForArea(area, index) : 'unknown';
    const style = styleFor(status);
    const selected = area.id === selectedId;
    const lineWidth = selected ? baseLine * 2 : baseLine;

    strokeArea(context, area, style.dash, lineWidth);

    // The number sits upright inside the box's own top-left corner, which is
    // elsewhere on screen when the box is turned.
    const corner = isTurned(area) ? turnedCorners(area)[0] : area;
    const label = String(index + 1);
    const textWidth = context.measureText(label).width;
    const paddingX = Math.round(fontSize * 0.35);
    const paddingY = Math.round(fontSize * 0.2);
    const labelWidth = textWidth + paddingX * 2;
    const labelHeight = fontSize + paddingY * 2;
    const labelX = clamp(corner.x + baseLine, 0, Math.max(0, image.width - labelWidth));
    const labelY = clamp(corner.y + baseLine, 0, Math.max(0, image.height - labelHeight));
    context.fillStyle = style.colour;
    context.fillRect(labelX, labelY, labelWidth, labelHeight);
    context.fillStyle = LABEL_TEXT;
    context.fillText(label, labelX + paddingX, labelY + paddingY);
  });

  if (preview) {
    const lineWidth = Math.max(1, Math.round(2 / Math.max(scale, 0.01)));
    strokeTwoTone(context, preview, [6, 4], lineWidth);
  }

  canvas.dataset.areas = JSON.stringify(
    areas.map(({ id, x, y, width, height, colour, angle }) => ({
      id,
      x,
      y,
      width,
      height,
      colour,
      // Only a turned area lists its angle, so upright areas read as before.
      ...(isTurned({ angle }) ? { angle } : {}),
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

  /**
   * The pointer in image pixels without clamping to the image. The rotate
   * handle can sit outside the image, and clamping would bend the angle.
   */
  function freeImagePoint(event) {
    const image = getImage();
    const rect = canvas.getBoundingClientRect();
    if (!image || !(rect.width > 0) || !(rect.height > 0)) {
      return null;
    }
    return {
      x: (event.clientX - rect.left) * (image.width / rect.width),
      y: (event.clientY - rect.top) * (image.height / rect.height),
    };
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
    } else if (drag.mode === 'rotate') {
      const current = freeImagePoint(event);
      if (current) {
        const angle = angleFromDrag({
          centre: drag.centre,
          start: drag.start,
          current,
          startAngle: drag.original.angle ?? 0,
          snap: event.shiftKey,
        });
        onUpdateArea(withAngle(drag.original, angle));
      }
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
    // A mouse can report several moves per frame; only the last is drawn.
    requestRender({ nextFrame: true });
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

  /**
   * Start turning the selected area from the rotate handle. The box turns
   * about its centre in whole degrees; Shift snaps to 15-degree steps.
   */
  function beginRotate(event) {
    if (drag || !getImage()) {
      return;
    }
    const selected = getAreas().find((area) => area.id === getSelectedId());
    const point = freeImagePoint(event);
    if (!selected || !point) {
      return;
    }
    event.preventDefault();
    const target = event.currentTarget;
    target?.setPointerCapture?.(event.pointerId);
    drag = {
      mode: 'rotate',
      pointerId: event.pointerId,
      start: point,
      startClient: { x: event.clientX, y: event.clientY },
      original: { ...selected },
      centre: {
        x: selected.x + selected.width / 2,
        y: selected.y + selected.height / 2,
      },
      handle: null,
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
    beginRotate,
  };
}