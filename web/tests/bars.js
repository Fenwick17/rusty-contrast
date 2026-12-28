// Test-only image of black bars on white: a typed black is 21:1, a pass.

import { expect } from '@playwright/test';

import { useStubEstimate } from './estimate-stub.js';

const NONE = { colour: null, confidence: 'none', score: 0, runner_up: 0, candidates: [] };

/** Black bars in three rows on white, as a file for the picker. */
export async function barsFile(page, name = 'bars.png') {
  const url = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 400;
    canvas.height = 300;
    const context = canvas.getContext('2d');
    context.fillStyle = '#ffffff';
    context.fillRect(0, 0, 400, 300);
    context.fillStyle = '#000000';
    for (const y of [30, 130, 230]) {
      for (let x = 40; x < 360; x += 30) {
        context.fillRect(x, y, 6, 30);
      }
    }
    return canvas.toDataURL('image/png');
  });
  return { name, mimeType: 'image/png', buffer: Buffer.from(url.split(',')[1], 'base64') };
}

/** Load the bars. Checks and image loads can be held back or broken later. */
export async function loadBars(page) {
  await useStubEstimate(page, NONE);
  await page.addInitScript(() => {
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...rest) {
      const delay = message?.method === 'analyseFlat' ? (window.__delay ?? 0) : 0;
      if (delay === 0) {
        post.call(this, message, ...rest);
      } else {
        setTimeout(() => post.call(this, message, ...rest), delay);
      }
    };
    // Every text the two polite regions are given, in order, and the alert's.
    window.__said = [];
    window.__alerts = [];
    document.addEventListener('DOMContentLoaded', () => {
      const alert = document.getElementById('error');
      new MutationObserver(() => {
        if (alert.textContent !== '') {
          window.__alerts.push(alert.textContent);
        }
      }).observe(alert, { childList: true, characterData: true, subtree: true });
      for (const id of ['status', 'area-announcements']) {
        const region = document.getElementById(id);
        new MutationObserver(() => {
          if (region.getAttribute('aria-live') !== 'off') {
            window.__said.push(region.textContent.replace(/\s+/g, ' ').trim());
          }
        }).observe(region, { childList: true, characterData: true, subtree: true });
      }
    });
  });
  await page.goto('/');
  await page.setInputFiles('#file', await barsFile(page));
  await expect(page.getByRole('button', { name: 'Add area' }).first()).toBeEnabled();
}
