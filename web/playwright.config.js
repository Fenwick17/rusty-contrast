import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests',
  testMatch: '**/*.spec.js',
  timeout: 180_000,
  expect: {
    timeout: 10_000,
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
