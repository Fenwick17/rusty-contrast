import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  testMatch: '**/*.spec.js',
  timeout: 180_000,
  expect: {
    // Checks run in a worker, with a lightly optimised build here: a large one
    // can take seconds on a busy machine. This is only the longest wait, not
    // what is expected.
    timeout: 60_000,
  },
  use: {
    baseURL: 'http://127.0.0.1:4173',
    headless: true,
  },
  webServer: {
    command: 'node serve.mjs',
    env: {
      PORT: '4173',
    },
    port: 4173,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});
