// Runs the Contrasty core (WASM) off the main thread.
//
// The page sends the decoded image once, then short requests about it. The
// pixels stay in this worker, so they are read once and never copied back, and
// a long check never blocks the page. Nothing here uses the network except to
// load the WASM module from this app's own origin.

// Started together, so the WASM download does not wait for its bindings.
const wasm = fetch(new URL('./pkg/contrasty_wasm_bg.wasm', import.meta.url));
const ready = import('./pkg/contrasty_wasm.js').then(async (core) => {
  await core.default({ module_or_path: wasm });
  return core;
});
// Each request reports a failed load itself.
wasm.catch(() => {});
ready.catch(() => {});

let image = null;
// The next image, read but not in use yet, and the page's number for its load.
let next = null;

function readPixels(bitmap) {
  const { width, height } = bitmap;
  const context = new OffscreenCanvas(width, height).getContext('2d', {
    willReadFrequently: true,
  });
  if (!context) {
    throw new Error('the browser did not provide a 2D canvas context');
  }
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  return { rgba: context.getImageData(0, 0, width, height).data, width, height };
}

/** Use a decoded image in place of the one there is. */
function setImage(core, bitmap) {
  // If this one cannot be read, nothing may be measured on the last one.
  image = null;
  image = readPixels(bitmap);
}

/**
 * Read the pixels of a decoded image without using them yet. If that fails, or
 * the page no longer wants it, the image there is stays in use.
 */
function readNextImage(core, bitmap, loadId) {
  next = null;
  next = { ...readPixels(bitmap), loadId };
}

/** Use the image that was read for this load. */
function useNextImage(core, loadId) {
  if (next?.loadId === loadId) {
    image = next;
    next = null;
  }
}

/** Forget the image that was read for this load, which frees its memory. */
function dropNextImage(core, loadId) {
  if (next?.loadId === loadId) {
    next = null;
  }
}

const methods = {
  ready: () => null,

  setImage,
  readNextImage,
  useNextImage,
  dropNextImage,

  dominantColours: (core, maxColours) =>
    JSON.parse(
      core.dominant_colours(image.rgba, image.width, image.height, maxColours),
    ),

  estimateTextColour: (core, box) =>
    JSON.parse(
      core.estimate_text_colour(
        image.rgba,
        image.width,
        image.height,
        box.x,
        box.y,
        box.width,
        box.height,
      ),
    ),

  // A turned area goes as JSON with its angle; the core estimates it on an
  // upright copy. Upright areas keep the positional call above.
  estimateAreaColour: (core, area) =>
    JSON.parse(
      core.estimate_area_colour(
        image.rgba,
        image.width,
        image.height,
        JSON.stringify(area),
      ),
    ),

  proposeAreas: (core, optionsJson) =>
    JSON.parse(
      core.propose_areas(image.rgba, image.width, image.height, optionsJson),
    ),

  analyseFlat: (core, requestJson) => {
    const output = core.analyse_flat(
      image.rgba,
      image.width,
      image.height,
      requestJson,
    );
    try {
      return {
        report: JSON.parse(output.report_json),
        heatmap: output.take_heatmap_rgba(),
        width: output.width,
        height: output.height,
      };
    } finally {
      output.free();
    }
  },

  /** The normalised colours, with null for each one that is not valid. */
  parseColours: (core, colours) =>
    colours.map((colour) => {
      try {
        return core.parse_colour(colour);
      } catch {
        return null;
      }
    }),

  detectorInputSize: (core, width, height, cap) =>
    Array.from(core.detector_input_size(width, height, cap)),

  prepareDetectorInput: (core, rgba, width, height) =>
    core.prepare_detector_input(rgba, width, height),

  detectorBoxes: (core, map, mapWidth, mapHeight, width, height) =>
    JSON.parse(core.detector_boxes(map, mapWidth, mapHeight, width, height))
      .boxes,
};

const NEEDS_IMAGE = new Set([
  'dominantColours',
  'estimateTextColour',
  'estimateAreaColour',
  'proposeAreas',
  'analyseFlat',
]);

self.addEventListener('message', async ({ data: { id, method, args } }) => {
  try {
    const core = await ready;
    if (image === null && NEEDS_IMAGE.has(method)) {
      throw new Error('Could not read the image. Choose a PNG, JPEG, WebP or HEIC file and try again.');
    }
    const result = methods[method](core, ...args);
    const buffers = [result, result?.heatmap]
      .filter(ArrayBuffer.isView)
      .map((view) => view.buffer);
    self.postMessage({ id, result }, buffers);
  } catch (error) {
    self.postMessage({
      id,
      error: error instanceof Error ? error.message : String(error),
    });
  }
});
