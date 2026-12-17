import { expect, test } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { savedLamp } from './saved-lamp.ts';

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
  savedLamp(home);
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

    await expect(page.locator('#devices button[data-device]:visible')).toHaveCount(1);
    await expect(page.locator('[data-device=speaker]')).toBeVisible();
    await page.click('#room');
    await expect(page.locator('#live-room .live-badge')).toBeVisible();
    expect(await body.getAttribute('data-asked')).toBeNull();
    await page.click('#live-room');
    await expect(page.locator('#devices .live-badge')).toBeVisible();
    await expect(page.locator('#stage')).toHaveAttribute('data-place', 'live');
    await expect(body).toHaveAttribute('data-asked', 'mic camera ');
    await expect(page.locator('#camera')).toHaveAttribute('src', /^data:image/, {timeout:15000});
    await expect(page.locator('#camera-simulated')).toBeHidden();
    await page.keyboard.press('t');
    await expect(page.locator('#devices .live-badge')).toBeVisible();
    await expect(page.locator('#devices button[data-device]:visible')).toHaveCount(3);
    expect(await body.getAttribute('data-stopped')).toBeNull();
    await page.keyboard.press('t');
    await page.click('#room');
    await page.click('#home-room');
    await expect(page.locator('#devices .live-badge')).toBeHidden();
    await expect(body).toHaveAttribute('data-stopped', /^(camera mic|mic camera) $/);
    await expect(page.locator('#camera-simulated')).toBeVisible({timeout:10000});
    await expect(page.locator('#devices button[data-device]:visible')).toHaveCount(1);
    await page.click('#room');
    await page.click('#live-room');
    await page.click('#camera-toggle');
    await page.click('[data-device=mic]');
    await page.click('#room');
    await page.click('#home-room');
    await expect(page.locator('#camera-simulated')).toBeVisible({timeout:10000});
    await page.click('#room');
    await page.click('#live-room');
    await expect(body).toHaveAttribute('data-asked', 'mic camera mic camera ');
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
    await expect(page.locator('#devices button[data-device]:visible')).toHaveCount(1);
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

test('leaving Live cancels capture before a delayed scene reply, even with a late mic grant', async ({page}) => {
  const home = mkdtempSync(join(tmpdir(), 'mirror-late-'));
  savedLamp(home);
  const env = {...process.env, XDG_CONFIG_HOME: home, XDG_STATE_HOME: home, PYTHONPATH: resolve('../../python/src')};
  const sim = spawn('.venv/bin/python', ['-m','pai','sim','--json','--port','0','--mirror','dist'],
    {env, stdio: ['ignore','pipe','inherit']});
  const lines = createInterface({input:sim.stdout});
  try {
    const first = await lines[Symbol.asyncIterator]().next();
    if (first.done) throw Error('Simulator stopped before reporting its address');
    await page.addInitScript(() => {
      Object.defineProperty(navigator, 'mediaDevices', {value: {
        async getUserMedia({audio}: MediaStreamConstraints) {
          const stats = document.body.dataset;
          stats.asked = (stats.asked ?? '') + (audio ? 'mic' : 'camera');
          if (!audio) throw Error('Unexpected camera request');
          await new Promise<void>(resolve => window.addEventListener('grant-mic', () => resolve(), {once:true}));
          return {getTracks: () => [{stop: () => { stats.stopped = 'mic'; }}]};
        },
      }});
    });
    await page.goto('http://' + JSON.parse(first.value).robot + '/');
    await page.waitForFunction(() => [...window.mirror!.link.services.values()].some(s => s.name === 'sim/scene'));
    await page.evaluate(() => {
      const link = window.mirror!.link, call = link.call.bind(link);
      link.subscribe('sim/scene', data => {
        document.body.dataset.reportedRoom = (data as {name:string}).name;
      });
      link.call = async (name, request, timeout) => {
        if (name === 'sim/scene' && (request as {scene:string}).scene === 'home-office-morning') {
          document.body.dataset.scene = 'waiting';
          await new Promise<void>(resolve => window.addEventListener('release-scene', () => resolve(), {once:true}));
          const response = await call(name,request,timeout);
          document.body.dataset.scene = 'answered';
          return response;
        }
        return call(name,request,timeout);
      };
    });
    const body = page.locator('body');
    await page.click('#room');
    await page.click('[data-room="meeting-room"]');
    await expect(body).toHaveAttribute('data-reported-room','meeting-room');
    await page.click('#room');
    await page.click('#live-room');
    await expect(body).toHaveAttribute('data-asked','mic');
    await page.click('#room');
    await page.click('#home-room');
    await expect(body).toHaveAttribute('data-scene','waiting');
    await page.evaluate(() => window.dispatchEvent(new Event('grant-mic')));
    await expect(body).toHaveAttribute('data-stopped','mic');
    await expect(body).toHaveAttribute('data-asked','mic');
    await expect(body).toHaveAttribute('data-place','home-office-morning');
    await expect(body).toHaveAttribute('data-scene','waiting');
    await page.click('#room');
    await page.click('[data-room="kitchen-counter"]');
    await expect(body).toHaveAttribute('data-place','kitchen-counter');
    await page.evaluate(() => window.dispatchEvent(new Event('release-scene')));
    await expect(body).toHaveAttribute('data-scene','answered');
    await expect(body).toHaveAttribute('data-reported-room','kitchen-counter');
    await expect(body).toHaveAttribute('data-place','kitchen-counter');
    await expect(body).toHaveAttribute('data-asked','mic');
  } finally {
    lines.close();
    if (sim.exitCode === null && sim.signalCode === null) {
      const exited = once(sim,'exit');
      sim.kill('SIGINT');
      await exited;
    }
    rmSync(home,{recursive:true,force:true});
  }
});
