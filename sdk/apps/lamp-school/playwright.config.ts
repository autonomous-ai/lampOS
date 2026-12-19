import { defineConfig } from '@playwright/test';
import { setting } from './server/setting.ts';

// The page's own tests, in the Chrome on this computer (no browser is downloaded for them): `pnpm test:e2e`.
// The lamp is drawn with WebGL, which a headless Chrome draws in software with these arguments. A page already running
// at its address is the one tested: PAI_SCHOOL_PAGE_PORT gives the tests a page of their own beside it.
const page = `http://127.0.0.1:${Number(setting('PAGE_PORT')) || 5273}`;
export default defineConfig({
  testDir: 'tests/e2e',
  timeout: 90_000,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: page,
    channel: 'chrome',
    viewport: { width: 1440, height: 900 },
    launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] },
  },
  webServer: { command: 'pnpm dev:web', url: page, reuseExistingServer: true, timeout: 60_000 },
});
