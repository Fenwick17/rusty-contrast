// Runs PP-OCRv6 tiny detection off the main thread.
//
// The main thread sends the cached runtime and model bytes once, then sends
// the prepared NCHW input for each run. onnxruntime-web is loaded from object
// URLs built from those bytes, so nothing is fetched from a third party and
// the image never leaves the device.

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
  for (const role of ['runtime-main', 'runtime-loader', 'runtime-wasm', 'model']) {
    if (!byRole.get(role)) {
      throw new Error(`The ${role} file was not provided to the detection worker.`);
    }
  }
  const mainUrl = URL.createObjectURL(
    new Blob([byRole.get('runtime-main')], { type: 'text/javascript' }),
  );
  const loaderUrl = URL.createObjectURL(
    new Blob([byRole.get('runtime-loader')], { type: 'text/javascript' }),
  );
  const wasmUrl = URL.createObjectURL(
    new Blob([byRole.get('runtime-wasm')], { type: 'application/wasm' }),
  );
  ort = await import(mainUrl);
  ort.env.wasm.numThreads = 1;
  ort.env.wasm.proxy = false;
  ort.env.wasm.wasmPaths = { mjs: loaderUrl, wasm: wasmUrl };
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
