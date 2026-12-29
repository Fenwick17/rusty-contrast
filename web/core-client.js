// The page's side of `core-worker.js`: one promise per request.
//
// The worker answers in order. It starts on first use, so a visitor who never
// chooses an image does not download the WASM module.

// Long enough that a quick check never flashes a message.
const BUSY_DELAY_MS = 500;

let worker = null;
let nextId = 1;
let busyTimer = null;
let onBusy = null;
const pending = new Map();

/** Call `listener(true)` when requests take a while, `listener(false)` after. */
export function onCoreBusy(listener) {
  onBusy = listener;
}

function settle(id) {
  const request = pending.get(id);
  pending.delete(id);
  if (pending.size === 0) {
    clearTimeout(busyTimer);
    busyTimer = null;
    onBusy?.(false);
  }
  return request;
}

function stop(message) {
  worker?.terminate();
  worker = null;
  for (const id of [...pending.keys()]) {
    settle(id).reject(Object.assign(new Error(message), { workerStopped: true }));
  }
}

function ensureWorker() {
  if (worker) {
    return worker;
  }
  worker = new Worker(new URL('./core-worker.js', import.meta.url), {
    type: 'module',
  });
  worker.addEventListener('message', ({ data: { id, result, error } }) => {
    const request = settle(id);
    if (error === undefined) {
      request?.resolve(result);
    } else {
      request?.reject(new Error(error));
    }
  });
  worker.addEventListener('error', (event) => {
    stop(event.message || 'the checking worker could not start');
  });
  return worker;
}

/**
 * Run one method of `core-worker.js`. Typed arrays are moved to the worker, not
 * copied, so the caller must not use them afterwards.
 */
export function callCore(method, ...args) {
  return new Promise((resolve, reject) => {
    const target = ensureWorker();
    const id = nextId;
    nextId += 1;
    pending.set(id, { resolve, reject });
    busyTimer ??= setTimeout(() => onBusy?.(true), BUSY_DELAY_MS);
    try {
      target.postMessage(
        { id, method, args },
        args.filter(ArrayBuffer.isView).map((view) => view.buffer),
      );
    } catch (error) {
      // There was no room for the copy, so the worker never answers this one.
      settle(id);
      reject(error);
    }
  });
}

/** Load the WASM module. A failed load can be tried again. */
export async function startCore() {
  try {
    await callCore('ready');
  } catch (error) {
    stop(error.message);
    throw error;
  }
}
