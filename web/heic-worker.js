// Reads one HEIC photo off the main thread, then is ended by the page. The
// photo stays on this device: the only requests are for the reader itself, from
// this app's own origin, the first time a HEIC photo is chosen.

self.addEventListener('message', async ({ data: file }) => {
  let reader;
  try {
    reader = await import('./pkg-heic/contrasty_heic.js');
    await reader.default();
  } catch {
    self.postMessage({ error: 'could not load the HEIC reader' });
    return;
  }
  try {
    const photo = reader.decode_heic(new Uint8Array(await file.arrayBuffer()));
    const { width, height } = photo;
    const pixels = new Uint8ClampedArray(photo.take_rgba().buffer);
    const bitmap = await createImageBitmap(new ImageData(pixels, width, height), {
      colorSpaceConversion: 'none',
    });
    self.postMessage({ bitmap }, [bitmap]);
  } catch (error) {
    self.postMessage({
      error: error instanceof Error ? error.message : String(error),
    });
  }
});
