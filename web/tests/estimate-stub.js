// Test-only stub of the colour estimate.
//
// Every other request still goes to the real worker. `window.__estimate` is the
// answer to each estimate until a test sets another one.

export const THIN_LOW = {
  colour: '#282828',
  confidence: 'low',
  score: 0,
  runner_up: 0,
  candidates: [
    { colour: '#282828', score: 0 },
    { colour: '#646464', score: 0 },
  ],
  reason: 'very_thin_text',
};

/** Answer estimates with `estimate`. Call it before the page loads. */
export async function useStubEstimate(page, estimate) {
  await page.addInitScript((first) => {
    window.__estimate = first;
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...rest) {
      if (/^estimate(Text|Area)Colour$/.test(message?.method)) {
        const data = { id: message.id, result: window.__estimate };
        setTimeout(() =>
          this.dispatchEvent(new MessageEvent('message', { data })),
        );
        return;
      }
      post.call(this, message, ...rest);
    };
  }, estimate);
}

/** Change the answer to the next estimates. */
export async function setStubEstimate(page, estimate) {
  await page.evaluate((next) => {
    window.__estimate = next;
  }, estimate);
}
