// Runs PP-OCRv6 tiny detection off the main thread.
//
// The main thread sends the cached runtime and model bytes once, then sends
// the prepared NCHW input for each run. The WASM runtime and the model are used
// from those bytes. The two small runtime scripts are loaded from this site,
// because the page's policy lets no script run from an object URL. Nothing is
// fetched from a third party and the image never leaves the device.

const RUNTIME_MAIN = new URL('./vendor/ort.wasm.min.mjs', import.meta.url).href;
const RUNTIME_LOADER = new URL(
  './vendor/ort-wasm-simd-threaded.mjs',
  import.meta.url,
).href;

let ort = null;
let session = null;
let inputName = null;
let outputName = null;

self.addEventListener('message', async (event) => {
  const message = event.data;
  if (!message || message.type !== 'run') {
    return;
  }
  try {
    if (!session) {
      await initialise(message.files);
    }
    const result = await run(message.input, message.width, message.height);
    self.postMessage({ type: 'result', ...result }, [result.map.buffer]);
  } catch (error) {
    self.postMessage({
      type: 'error',
      message: error instanceof Error ? error.message : String(error),
    });
  }
});

async function initialise(files) {
  if (!Array.isArray(files) || files.length === 0) {
    throw new Error('The model files were not provided to the detection worker.');
  }
  const byRole = new Map(files.map((file) => [file.role, file.buffer]));
  for (const role of ['runtime-wasm', 'model']) {
    if (!byRole.get(role)) {
      throw new Error(`The ${role} file was not provided to the detection worker.`);
    }
  }
  ort = await import(RUNTIME_MAIN);
  ort.env.wasm.numThreads = 1;
  ort.env.wasm.proxy = false;
  ort.env.wasm.wasmPaths = { mjs: RUNTIME_LOADER };
  ort.env.wasm.wasmBinary = byRole.get('runtime-wasm');
  session = await ort.InferenceSession.create(
    new Uint8Array(byRole.get('model')),
    { executionProviders: ['wasm'] },
  );
  inputName = session.inputNames[0];
  outputName = session.outputNames[0];
}

async function run(input, width, height) {
  const tensor = new ort.Tensor('float32', new Float32Array(input), [
    1,
    3,
    height,
    width,
  ]);
  const start = performance.now();
  const output = await session.run({ [inputName]: tensor });
  const elapsedMs = performance.now() - start;
  const map = output[outputName];
  const [, , mapHeight, mapWidth] = map.dims;
  const data = new Float32Array(map.data);
  return { map: data, mapWidth, mapHeight, elapsedMs };
}
