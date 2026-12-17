import { expect, test } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

test('the kit simulator shows the four changes and leaves real bridges alone', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await page.click('#inspect');
  await expect(page.locator('#sim-room')).toBeHidden();

  const home = mkdtempSync(join(tmpdir(), 'mirror-room-'));
  const env = { ...process.env, XDG_CONFIG_HOME: home, XDG_STATE_HOME: home, PYTHONPATH: resolve('../../python/src') };
  const python = '.venv/bin/python';
  const sim = spawn(python, ['-m', 'pai', 'sim', '--json', '--port', '0', '--mirror', 'dist'],
    { env, stdio: ['ignore', 'pipe', 'inherit'] });
  const lines = createInterface({ input: sim.stdout });
  try {
    const first = await lines[Symbol.asyncIterator]().next();
    if (first.done) throw new Error('pai sim exited before it printed an address');
    const { robot } = JSON.parse(first.value);
    const change = (...args: string[]) => execFileSync(python, ['-m', 'pai', 'sim', ...args], { env });
    await page.goto(`http://${robot}/`);
    await page.click('#inspect');
    const room = page.locator('#sim-room');
    await expect(room).toContainText('612 ppm');
    change('people', '0');
    await expect(room).toContainText('Nobody here');
    change('people', '1');
    await expect(room).toContainText('Someone is here');
    change('touch', 'pet');
    await expect(room).toContainText('pet on the head');
    change('hear', 'clap');
    await expect(room).toContainText('Last sudden sound: -18 dBFS');
    await expect(room).toContainText('-58 dBFS');
    change('air', 'stuffy');
    await expect(room).toContainText('stuffy · CO₂ 1520 ppm');
    change('air', 'fresh');
    await expect(room).toContainText('fresh · CO₂ 612 ppm');
  } finally {
    lines.close();
    if (sim.exitCode === null && sim.signalCode === null) {
      const exited = once(sim, 'exit');
      sim.kill('SIGINT');
      await exited;
    }
    rmSync(home, { recursive: true, force: true });
  }
});
