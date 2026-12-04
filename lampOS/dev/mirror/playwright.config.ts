import { defineConfig } from '@playwright/test';

// Mirror's browser check (`npm run test:e2e`), against the fake bridge (dev/fake_bridge.py), which serves the built page
// (dist/: `npm run build` first) and the protocol on one port, as lamp-bridge does. It runs in the Chrome on this
// computer, as lamp-school's tests do (no browser is downloaded), and draws WebGL in software with these arguments.
// Screenshots go to MIRROR_SHOTS, by default ~/lamp-tools/lamp-sdk/viewer-shots.
const port = Number(process.env.MIRROR_TEST_PORT) || 8797;
export default defineConfig({
  testDir: 'tests',
  testMatch: '*.spec.ts',            // (tests/unit/ is Node's own: `npm test`)
  timeout: 120_000,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    channel: 'chrome',
    viewport: { width: 1280, height: 860 },
    launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] },
  },
  webServer: {
    command: `.venv/bin/python dev/fake_bridge.py --port ${port}`,
    url: `http://127.0.0.1:${port}/`,
    reuseExistingServer: true,
    timeout: 60_000,
  },
});
