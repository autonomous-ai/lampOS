import { expect, test } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

test('a head click pats the kit simulator and only Live uses local inputs', async ({ page }) => {
  test.setTimeout(240000);
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      async getUserMedia({audio}: MediaStreamConstraints) {
        const kind = audio ? 'mic' : 'camera';
        const stats = document.body.dataset;
        stats.asked = (stats.asked || '') + kind + ' ';
        // Exercise the real relay without opening hardware or sending any recording.
        const canvas = document.createElement('canvas');
        const timer = audio ? 0 : window.setInterval(() => {
          canvas.getContext('2d')!.fillRect(0, 0, canvas.width, canvas.height);
        }, 100);
        const stream = audio ? new AudioContext().createMediaStreamDestination().stream
          : canvas.captureStream(3);
        for (const track of stream.getTracks()) {
          const stop = track.stop.bind(track);
          track.stop = () => { clearInterval(timer); stats.stopped = (stats.stopped || '') + kind + ' '; stop(); };
        }
        return stream;
      },
    }});
  });
  await page.goto('/');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await expect(page.locator('#sim-room')).toHaveCount(0);
  await expect(page.locator('#live-room')).toBeHidden();
  expect(await page.locator('body').getAttribute('data-asked')).toBeNull();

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
    expect(await page.locator('body').getAttribute('data-asked')).toBeNull();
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
    change('air', 'fresh'); // The idle scene changes CO2 with elapsed time.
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

    await expect(page.locator('#devices button:visible')).toHaveCount(1);
    await expect(page.locator('[data-device=speaker]')).toBeVisible();
    await page.click('#room');
    await expect(page.locator('#live-room .live-badge')).toBeVisible();
    expect(await body.getAttribute('data-asked')).toBeNull();
    await page.click('#live-room');
    await expect(page.locator('#devices .live-badge')).toBeVisible();
    await expect(page.locator('#stage')).toHaveAttribute('data-place', 'live');
    await expect(body).toHaveAttribute('data-asked', 'camera mic ');
    await expect(page.locator('#camera')).toHaveAttribute('src', /^data:image/, {timeout:15000});
    await expect(page.locator('#camera-simulated')).toBeHidden();
    await page.keyboard.press('t');
    await expect(page.locator('#devices .live-badge')).toBeVisible();
    await expect(page.locator('#devices button:visible')).toHaveCount(3);
    expect(await body.getAttribute('data-stopped')).toBeNull();
    await page.keyboard.press('t');
    await page.click('#room');
    await page.click('#home-room');
    await expect(page.locator('#devices .live-badge')).toBeHidden();
    await expect(body).toHaveAttribute('data-stopped', /^(camera mic|mic camera) $/);
    await expect(page.locator('#camera-simulated')).toBeVisible({timeout:10000});
    await expect(page.locator('#devices button:visible')).toHaveCount(1);
    await page.click('#room');
    await page.click('#live-room');
    await page.click('#camera-toggle');
    await page.click('[data-device=mic]');
    await page.click('#room');
    await page.click('#home-room');
    await expect(page.locator('#camera-simulated')).toBeVisible({timeout:10000});
    await page.click('#room');
    await page.click('#live-room');
    await expect(body).toHaveAttribute('data-asked', 'camera mic camera mic ');
    await page.keyboard.press('t');
    await page.reload();
    await expect(body).toHaveAttribute('data-place', 'home-office-morning');
    await expect(page.locator('#camera-simulated')).toBeVisible({timeout:30000});
    expect(await body.getAttribute('data-asked')).toBeNull();
    await page.click('#room');
    await page.click('#live-room');
    await expect(page.locator('#devices .live-badge')).toBeVisible();
    expect(await body.getAttribute('data-asked')).toBeNull();
    await page.keyboard.press('t');
    const stopped = once(sim, 'exit');
    sim.kill('SIGINT');
    await stopped;
    await expect(page.locator('#devices .live-badge')).toBeHidden();
    await expect(page.locator('#devices button:visible')).toHaveCount(1);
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
