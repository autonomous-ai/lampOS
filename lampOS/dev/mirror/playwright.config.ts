import { defineConfig } from '@playwright/test';

// Mirror's browser check (`npm run test:e2e`), against the fake bridge (dev/fake_bridge.py), which serves the built page
// (dist/: `npm run build` first) and the protocol on one port, as lamp-bridge does. Locally it uses installed Chrome;
// CI uses Playwright's pinned Chromium (`npx playwright install --with-deps chromium`). WebGL is drawn in software.
// Screenshots go to MIRROR_SHOTS, by default ~/lamp-tools/lamp-sdk/viewer-shots.
const ci = !!process.env.CI;
const port = Number(process.env.MIRROR_TEST_PORT) || 8797;
export default defineConfig({
  testDir: 'tests',
  testMatch: '*.spec.ts',            // (tests/unit/ is Node's own: `npm test`)
  timeout: 120_000,
  globalTimeout: ci ? 10 * 60_000 : undefined,
  forbidOnly: ci,
  retries: 0,
  workers: 1,
  reporter: ci ? [['list'], ['junit', { outputFile: 'test-results/browser.xml' }]] : [['list']],
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    channel: ci ? undefined : 'chrome',
    headless: true,
    trace: 'retain-on-failure',
    viewport: { width: 1280, height: 860 },
    launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist',
      '--num-raster-threads=2', '--renderer-process-limit=2'] },
  },
  webServer: {
    command: `.venv/bin/python dev/fake_bridge.py --port ${port}`,
    url: `http://127.0.0.1:${port}/`,
    reuseExistingServer: !ci,
    timeout: 60_000,
  },
});
