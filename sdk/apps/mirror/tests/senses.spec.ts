import { expect, test } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

test('a head click pats the kit simulator, drags and other surfaces do not', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      async getUserMedia() {
        document.body.dataset.asked = 'camera';
        throw new DOMException('Test card only', 'NotAllowedError');
      },
    }});
  });
  await page.goto('/');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await expect(page.locator('#sim-room')).toHaveCount(0);
  await expect(page.locator('body')).not.toHaveAttribute('data-asked', 'camera');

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
    await expect(page.locator('#stage')).toHaveAttribute('data-room','ready',{timeout:30000});
    await expect(page.locator('body')).toHaveAttribute('data-asked', 'camera');
    await expect(page.locator('#camera-simulated')).toHaveText('Test card');
    await expect(page.locator('#camera-toggle')).toHaveAttribute('title',/test card/);
    await expect(page.locator('#fold-sim')).toHaveCount(0);
    await page.evaluate(() => {
      for (const topic of ['controls/pet','room/presence','air/state','ears/sudden']) {
        window.mirror!.link.subscribe(topic, data => {
          const root = document.body;
          root.setAttribute('data-' + topic.split('/')[1], JSON.stringify(data));
          if (topic === 'controls/pet') root.dataset.pats = String(Number(root.dataset.pats || 0) + 1);
        });
      }
    });
    const body = page.locator('body');
    await expect(body).toHaveAttribute('data-state', /612/);
    await page.mouse.click(622, 300);
    await expect(body).toHaveAttribute('data-pats', '1', {timeout:10000});
    await page.mouse.click(775, 520);
    await page.mouse.move(622, 300);
    await page.mouse.down();
    await page.mouse.move(650, 320, {steps:4});
    await page.mouse.up();
    change('people', '0');
    await expect(body).toHaveAttribute('data-presence', /"someone":false/);
    change('people', '1');
    await expect(body).toHaveAttribute('data-presence', /"someone":true/);
    change('touch', 'pet');
    await expect(body).toHaveAttribute('data-pats', '2');
    change('hear', 'clap');
    await expect(body).toHaveAttribute('data-sudden', /"peak_db":-18/);
    change('air', 'stuffy');
    await expect(body).toHaveAttribute('data-state', /1520/);
    change('air', 'fresh');
    await expect(body).toHaveAttribute('data-state', /612/);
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
