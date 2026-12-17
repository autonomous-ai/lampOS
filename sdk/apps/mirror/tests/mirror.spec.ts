// Mirror against the fake bridge (dev/fake_bridge.py): the lamp moves, the camera shows, topics update, a service
// answers, a publish comes back, captions come, Listen plays, and the page comes back after the bridge was gone.

import { expect, test, type Page } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const SHOTS = process.env.MIRROR_SHOTS || join(homedir(), 'lamp-tools', 'lamp-sdk', 'viewer-shots');
mkdirSync(SHOTS, { recursive: true });

/** Whatever the page says went wrong: an error thrown, or one written to the console. */
function watchErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}

test('Mirror shows the lamp live: pose, camera, topics, a service call, publish, captions and sound', async ({ page }) => {
  const errors = watchErrors(page);
  await page.goto('/');
  await expect(page).toHaveTitle(/^Mirror/);
  await expect(page.locator('#lamp-name')).toHaveText('Lamp');
  await expect(page.locator('#address')).toHaveValue(/^127\.0\.0\.1:\d+$/);
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await expect(page.locator('#sim-speech')).toBeHidden();
  await expect(page.locator('#panels')).toBeVisible();
  await expect(page.locator('#stage')).toHaveAttribute('data-room', 'ready', { timeout: 30000 });
  await expect(page.locator('#link-state')).toHaveText('Lamp');
  await expect(page.locator('#link-state')).toHaveAttribute('title', /^127\.0\.0\.1:\d+$/);
  await expect(page.locator('#address')).toBeHidden();

  // The lamp: its model comes, and it moves as the joints say
  expect(await page.evaluate(() => window.mirror!.ready)).toBe(true);
  await expect(page.locator('#lamp-note')).toContainText('live', { timeout: 15_000 });
  const before = await page.evaluate(() => window.mirror!.drawn());
  const first = await page.locator('#lamp-pane').screenshot({ path: join(SHOTS, 'lamp-1.png') });
  await page.waitForTimeout(1500);
  const after = await page.evaluate(() => window.mirror!.drawn());
  const second = await page.locator('#lamp-pane').screenshot({ path: join(SHOTS, 'lamp-2.png') });
  expect(first.equals(second), 'the two pictures of the lamp are the same').toBe(false);
  const moved = Math.max(...before.map((degrees, i) => Math.abs(degrees - after[i])));
  expect(moved, `the drawn lamp moved ${moved.toFixed(1)} degrees at most`).toBeGreaterThan(2);
  await page.click('#fold-topics summary');
  await page.click('#fold-publish summary');
  await expect(page.locator('#joints dd').first()).toHaveText(/^-?\d+\.\d°$/);
  await expect(page.locator('#light-chip')).toContainText('·');

  // The camera
  await expect.poll(() => page.locator('#camera').evaluate((image: HTMLImageElement) => image.naturalWidth), { timeout: 10_000 }).toBeGreaterThan(0);
  await expect(page.locator('#camera-note')).toContainText('Hz');
  await expect(page.locator('#camera-note')).toContainText(/captured \d+\.\d s ago/);
  await expect(page.locator('#camera')).toHaveAttribute('data-stale', 'false');
  await page.locator('#camera-pane').screenshot({ path: join(SHOTS, 'camera.png') });

  // Topics: a value that updates, a rate, one opened, the filter
  // (a row is read while it is open: the topics list itself reads nothing)
  await expect(page.locator('.topic[data-topic="ears/level"] .preview')).toHaveText('open to read');
  await page.locator('.topic[data-topic="ears/level"] .topic-head').click();
  const level = page.locator('.topic[data-topic="ears/level"] .preview');
  await expect(level).toContainText('level_db');
  const was = await level.textContent();
  await expect.poll(() => level.textContent(), { timeout: 5000 }).not.toBe(was);
  await expect(page.locator('.topic[data-topic="body/joint_states"] .rate')).toContainText('Hz');
  await page.locator('.topic[data-topic="light/state"] .topic-head').click();
  await expect(page.locator('.topic[data-topic="light/state"] pre.json')).toContainText('"colour"');
  await page.locator('.topic[data-topic="camera/jpeg"] .topic-head').click();
  await expect(page.locator('.topic[data-topic="camera/jpeg"] pre.json')).toContainText('characters)');
  await page.locator('.topic[data-topic="camera/jpeg"] .topic-head').click();
  await expect(page.locator('.topic[data-topic="camera/jpeg"] pre.json')).toBeHidden();
  await page.fill('#filter', 'voice/');
  await expect(page.locator('.topic:not([hidden])')).toHaveCount(4);
  await page.fill('#filter', '');
  await expect(page.locator('.topic:not([hidden])')).toHaveCount(await page.locator('.topic').count());

  // A service call, and its reply
  await page.selectOption('#call-service', 'dev/echo');
  await page.fill('#call-body', '{"hello": "mirror", "n": 7}');
  await page.click('#call button[type="submit"]');
  await expect(page.locator('#call-note')).toContainText('replied in');
  await expect(page.locator('#call-reply')).toContainText('"hello": "mirror"');
  await expect(page.locator('#call-reply')).toContainText('"n": 7');

  // Publish: the bridge puts it on the bus, and it comes back as a topic
  await page.fill('#publish-topic', 'mirror/test');
  await page.fill('#publish-body', '{"x": 42}');
  await page.click('#publish button[type="submit"]');
  await expect(page.locator('#publish-note')).toContainText('sent on mirror/test');
  await expect(page.locator('#publish-note')).toHaveAttribute('data-bad', 'false');
  await page.locator('.topic[data-topic="mirror/test"] .topic-head').click({ timeout: 5000 });
  await expect(page.locator('.topic[data-topic="mirror/test"] .preview')).toContainText('{"x":42}', { timeout: 5000 });

  // Captions and the voice's state
  await expect(page.locator('#captions li.heard').first()).toBeVisible({ timeout: 15_000 });
  await expect(page.locator('#said-lines li.said').first()).toBeVisible({ timeout: 15_000 });
  await expect(page.locator('#voice-state')).toContainText('voice:');

  // Listen: the microphone's blocks are played
  await page.click('#menu');
  await page.selectOption('#audio-topic', 'mic1/audio');
  await expect(page.locator('#audio-topic')).toHaveValue('mic1/audio');
  await page.click('#menu');
  await expect.poll(() => page.evaluate(() => window.mirror!.soundBlocks()), { timeout: 5000 }).toBeGreaterThan(20);
  await expect(page.locator('#audio-note')).toContainText('16 kHz · mono');

  await page.evaluate(() => window.scrollTo(0, 0));
  await page.screenshot({ path: join(SHOTS, 'mirror-1280.png') });
  await page.screenshot({ path: join(SHOTS, 'mirror-1280-full.png'), fullPage: true });
  await page.setViewportSize({ width: 900, height: 820 });
  await page.waitForTimeout(800);
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.screenshot({ path: join(SHOTS, 'mirror-900.png') });
  const across = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(across, 'the page is wider than the window at 900 px').toBeLessThanOrEqual(0);
  await page.screenshot({ path: join(SHOTS, 'mirror-900-full.png'), fullPage: true });
  expect(errors).toEqual([]);
});

test('Mirror reads a held pose and light exactly, says when the bridge is gone, and comes back by itself', async ({ page }) => {
  const port = 8796;
  // (a pose in lamp-school's degrees from standing; the fake turns it into what the body publishes, radians from each
  // servo's middle, and Mirror must read the same degrees back)
  const start = (): ChildProcess => spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--pose', '12,-5,-30,-12,10', '--light', 'red,5'],
    { stdio: 'ignore' });
  let bridge = start();
  try {
    await page.goto(`/?lamp=127.0.0.1:${port}`);
    await expect(page.locator('#address')).toHaveValue(`127.0.0.1:${port}`);
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
    await expect(page.locator('#joints dd')).toHaveText(['12.0°', '-5.0°', '-30.0°', '-12.0°', '10.0°'], { timeout: 10_000 });
    await expect(page.locator('#light-chip')).toContainText('red · 5');
    expect(await page.evaluate(() => window.mirror!.ready)).toBe(true);
    await expect.poll(async () => {
      const drawn = await page.evaluate(() => window.mirror!.drawn());
      return Math.max(...drawn.map((degrees, i) => Math.abs(degrees - [12, -5, -30, -12, 10][i])));
    }, { timeout: 5000 }).toBeLessThan(0.2);
    await page.locator('#lamp-pane').screenshot({ path: join(SHOTS, 'lamp-held-12,-5,-30,-12,10-red.png') });
    await page.click('#fold-topics summary');
    await expect(page.locator('.topic[data-topic="ears/level"]')).toHaveCount(1);
    await page.locator('.topic[data-topic="ears/level"] .topic-head').click();     // (open: read, and read again after)
    await expect(page.locator('.topic[data-topic="ears/level"] .preview')).toContainText('level_db');
    bridge.kill('SIGTERM');
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'closed', { timeout: 10_000 });
    await expect(page.locator('#link-state')).toContainText('reconnecting…');
    await expect(page.locator('.topic[data-topic="ears/level"]')).toHaveClass(/gone/);
    await page.screenshot({ path: join(SHOTS, 'mirror-disconnected.png') });
    bridge = start();
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
    await expect(page.locator('.topic[data-topic="ears/level"]')).not.toHaveClass(/gone/);
    const level = page.locator('.topic[data-topic="ears/level"] .preview');
    const was = await level.textContent();
    await expect.poll(() => level.textContent(), { timeout: 5000 }).not.toBe(was);
  } finally {
    bridge.kill('SIGTERM');
  }
});

async function simulator(page: Page) {
  // Keep the live dev bridge's messages, changing just its greeting to the kit simulator's.
  await page.routeWebSocket('**/*', (socket) => {
    const server = socket.connectToServer();
    server.onMessage((data) => {
      if (typeof data === 'string') {
        const message = JSON.parse(data);
        if (message.op === 'serverInfo') {
          socket.send(JSON.stringify({ ...message, name: 'simulated lamp-bridge' }));
          return;
        }
      }
      socket.send(data);
    });
  });
}

test('only the simulator offers to read its latest words aloud', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, 'speechSynthesis', {
      value: {
        cancel() {},
        speak(line: SpeechSynthesisUtterance) { document.body.dataset.spoken = line.text; },
      },
    });
  });
  await simulator(page);
  await page.goto('/');
  await expect.poll(() => page.evaluate(() => window.mirror?.link.info?.name), { timeout: 30_000 }).toBe('simulated lamp-bridge');
  const words = page.locator('#sim-speech p');
  await expect(words).toBeVisible();
  await expect(page.locator('#sim-speech code')).toContainText('pai say');
  await expect(page.locator('#captions .heard').first()).toHaveText(/^Heard: .+/, {timeout:20000});
  await expect(page.locator('#said-lines .said').first()).toHaveText(/^Said: .+/, {timeout:20000});
  await expect(page.locator('#sound-pane')).not.toContainText('voice/');
  await expect(page.locator('#read-aloud')).toHaveCount(0);
  await expect(page.locator('body')).toHaveAttribute('data-spoken', /.+/, { timeout: 20000 });
  await expect(words).toHaveText(/.+/);
  for (const width of [1440,1024]) {
    await page.setViewportSize({ width, height: 900 });
    expect(await page.locator('#sim-speech').evaluate(box => {
      const bounds = box.getBoundingClientRect();
      const line = box.querySelector('p')!.getBoundingClientRect();
      return line.top >= bounds.top && line.top + 18 <= bounds.bottom;
    })).toBe(true);
  }
});

test('the morning room fills the window between floating tools on one connection', async ({ page }) => {
  const errors = watchErrors(page);
  await simulator(page);
  let connections = 0;
  page.on('websocket', () => connections++);
  await page.goto('/');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  expect(await page.evaluate(() => window.mirror!.ready)).toBe(true);
  const stage = page.locator('#stage');
  await expect(stage).toHaveAttribute('data-environment', 'daylight', { timeout: 30000 });
  await expect(page.locator('#moment, #places, #chips, #goals')).toHaveCount(0);
  // Sample the wall left of the framed print during the stage's draw frame, before WebGL clears the buffer.
  const wall = () => stage.evaluate((canvas: HTMLCanvasElement) => new Promise<number>(resolve => {
    requestAnimationFrame(() => {
      const sample = document.createElement('canvas').getContext('2d')!;
      sample.drawImage(canvas, canvas.width * 0.55, canvas.height * 0.20, 8, 8, 0, 0, 1, 1);
      const [r, g, b] = sample.getImageData(0, 0, 1, 1).data;
      resolve((r + g + b) / 3);
    });
  }));
  for (const size of [{ width: 1280, height: 860 }, { width: 375, height: 740 }]) {
    await page.setViewportSize(size);
    expect(await stage.boundingBox()).toEqual({ x: 0, y: 0, ...size });
    const daylight = await wall();
    expect(daylight).toBeGreaterThan(90);
    const panels = page.locator('#panels');
    await expect(panels).toBeVisible();
    expect(await panels.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
    if (size.width > 760) {
      const left = await page.locator('#side').boundingBox();
      const right = await page.locator('#messages').boundingBox();
      expect(left!.x + left!.width).toBeLessThan(size.width / 3);
      expect(right!.x).toBeGreaterThan(size.width * 2 / 3);
      await expect(page.locator('#fold-publish summary')).toBeInViewport();
      await expect(page.locator('#publish')).toBeHidden();
      await expect(page.locator('#topics')).toBeHidden();
    }
    await page.keyboard.press('t');
    await expect(panels).toBeHidden();
    expect(await stage.boundingBox()).toEqual({ x: 0, y: 0, ...size });
    await page.keyboard.press('t');
  }
  expect(connections).toBe(1);
  expect(errors).toEqual([]);
});

test('panes remember a drag, a fold and a close, with a way back from the menu', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  // The first rows stay still as camera frames and live captions arrive.
  const from = (await page.locator('#fold-camera summary').boundingBox())!;
  const to = (await page.locator('#fold-learn summary').boundingBox())!;
  await page.mouse.move(from.x+25,from.y+16);
  await page.mouse.down();
  await page.mouse.move(to.x+30,to.y+4,{steps:5});
  await page.mouse.up();
  await expect(page.locator('#side #fold-camera + #fold-learn')).toHaveCount(1);
  await page.click('#fold-topics summary');
  await expect(page.locator('#panels .dismiss')).toHaveCount(0);
  await page.click('#menu');
  await expect(page.locator('#panel-menu .pane-switch')).toHaveCount(10);
  await page.getByRole('checkbox',{name:'See',exact:true}).uncheck();
  await page.reload();
  await expect(page.locator('#side #fold-camera + #fold-learn')).toHaveCount(1);
  await expect(page.locator('#fold-camera')).toBeHidden();
  await expect(page.locator('#topics')).toBeVisible();
  await page.click('#menu');
  await page.getByRole('checkbox',{name:'See',exact:true}).check();
  await expect(page.locator('#camera')).toBeVisible({timeout:20000});
});

test('F enters full screen, T hides the interface and text inputs keep their keys', async ({page}) => {
  await page.goto('/');
  await page.click('#menu');
  await expect(page.locator('#address')).toBeHidden();
  await page.click('#switch-robot summary');
  await page.focus('#address');
  await page.keyboard.press('f');
  await expect(page.locator('#fullscreen')).toHaveAttribute('aria-pressed','false');
  await page.click('#menu');
  await page.keyboard.press('f');
  await expect(page.locator('#fullscreen')).toHaveAttribute('aria-pressed','true');
  await page.keyboard.press('t');
  await expect(page.locator('#bar')).toBeHidden();
  await page.keyboard.press('t');
  await page.click('#fullscreen');
  await expect(page.locator('#fullscreen')).toHaveAttribute('aria-pressed','false');
});

test('device controls live only in the header and persist in the clean view', async ({page}) => {
  await simulator(page);
  await page.goto('/');
  await expect(page.locator('#sim-speech')).toBeVisible({timeout:30000});
  await expect(page.locator('[data-device]')).toHaveCount(3);
  await expect(page.locator('#panels [data-device], #listen, #read-aloud, #fold-sim')).toHaveCount(0);
  await page.keyboard.press('t');
  await expect(page.locator('#panels')).toBeHidden();
  const icon = page.locator('#devices [data-device=speaker]');
  await expect(page.locator('#record')).toBeVisible();
  await expect(page.locator('#devices button[data-device]:visible')).toHaveCount(1);
  await expect(icon).toHaveAttribute('aria-pressed','true');
  await icon.click();
  await expect(icon).toHaveAttribute('aria-pressed','false');
  await page.keyboard.press('t');
  await expect(page.locator('#camera-frame')).toBeVisible();
  await expect(page.locator('#audio-topic')).toBeDisabled();
  await page.reload();
  await expect(icon).toHaveAttribute('aria-pressed','false');
  await icon.click();
  await expect(icon).toHaveAttribute('aria-pressed','true');
  await expect(page.locator('#camera-frame')).toBeVisible();
  await expect(page.locator('#audio-topic')).toBeEnabled();
});

test('Change room opens a gallery and Escape dismisses only the gallery', async ({page}) => {
  await page.goto('/');
  for (const width of [1440,375]) {
    await page.setViewportSize({width,height:820});
    await page.getByRole('button',{name:/Change room/}).click();
    // On a phone the room cards fill several screens. Check both ends by keyboard.
    await expect(page.locator('#gallery #home-room')).toBeInViewport();
    await page.keyboard.press('End');
    await expect(page.locator('#gallery .soon')).toBeInViewport();
    await page.keyboard.press('Home');
    await expect(page.locator('#gallery #home-room')).toBeInViewport();
    await expect(page.locator('#gallery #home-room img')).toHaveJSProperty('complete',true);
    await page.keyboard.press('Escape');
    await expect(page.locator('#gallery')).toBeHidden();
    await expect(page.locator('#panels')).toBeVisible();
    await expect(page.locator('#room')).toBeFocused();
    await page.click('#room');
    await page.click('#gallery #home-room');
    await expect(page.locator('#gallery')).toBeHidden();
  }
});

test('old hidden placeholders become defaults once and Reset layout restores both columns', async ({page}) => {
  await page.addInitScript(() => localStorage.setItem('mirror.layout.1',JSON.stringify([
    {id:'camera',side:0,closed:false,folded:true},
    {id:'lamp',side:1,closed:false,folded:false},
    {id:'customize',side:1,closed:true,folded:true},
    {id:'learn',side:1,closed:true,folded:true},
  ])));
  await page.goto('/');
  await expect(page.locator('#side > #fold-camera:not([open])')).toBeVisible();
  await expect(page.locator('#side > #fold-learn[open] + #fold-customize:not([open])')).toBeVisible();
  await page.click('#menu');
  await page.getByRole('checkbox',{name:'Learn',exact:true}).uncheck();
  await page.reload();
  await expect(page.locator('#fold-learn')).toBeHidden();
  await page.click('#menu');
  await page.getByRole('button',{name:'Reset layout'}).click();
  await expect(page.locator('#messages > #fold-camera[open] + #fold-sound[open] + #fold-say[open] + #fold-lamp:not([open]) + #fold-touch:not([open]) + #fold-feel:not([open]) + #fold-topics:not([open]) + #fold-publish:not([open])')).toBeVisible();
  await expect(page.locator('#side > #fold-learn[open] + #fold-customize:not([open])')).toBeVisible();
});

test('the previous default layout migrates once and later choices stick', async ({page}) => {
  await page.addInitScript(() => {
    const old = ['learn','camera','sound','lamp','customize','topics','publish'];
    localStorage.setItem('mirror.layout.2', JSON.stringify(old.map((id, i) =>
      ({id, side: Number(i >= 3), closed: false, folded: i >= 5}))));
  });
  await page.goto('/');
  await expect(page.locator('#side > details')).toHaveCount(2);
  await expect(page.locator('#messages > details')).toHaveCount(8);
  await expect(page.locator('#side > #fold-learn[open] + #fold-customize:not([open])')).toBeVisible();
  await expect(page.locator('#messages > #fold-camera[open] + #fold-sound[open] + #fold-say[open] + #fold-lamp:not([open])')).toBeVisible();
  await page.click('#fold-customize summary');
  await expect(page.locator('#display-name')).toBeVisible();
  await page.reload();
  await expect(page.locator('#display-name')).toBeVisible();
});

test('keyboard pane moves skip hidden neighbours and keep focus through clean view', async ({page}) => {
  await page.goto('/');
  await page.click('#menu');
  await page.getByRole('checkbox', {name:'Hear', exact:true}).uncheck();
  await page.keyboard.press('Escape');
  const heading = page.locator('#fold-camera summary');
  await heading.focus();
  await page.keyboard.press('Alt+ArrowDown');
  await expect(page.locator('#fold-say + #fold-camera')).toHaveCount(1);
  await expect(page.getByRole('status').filter({hasText:'See, right column, 2 of 7'})).toBeAttached();
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(page.locator('#pane-status')).toHaveText('See, left column, 3 of 3');
  await page.keyboard.press('Alt+ArrowUp');
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(page.locator('#pane-status')).toHaveText('See, left column, 2 of 3');
  await expect(heading).toBeFocused();
  await page.keyboard.press('t');
  await expect(page.locator('[data-device=speaker]')).toBeFocused();
  await page.keyboard.press('t');
  await expect(heading).toBeFocused();
  await page.reload();
  await expect(page.locator('#side #fold-camera + #fold-customize')).toHaveCount(1);
  await page.click('#menu');
  await page.getByRole('checkbox', {name:'Hear', exact:true}).press('Space');
  await expect(page.locator('#fold-sound summary')).toBeFocused();
});

test('Escape inside the tour dismisses only the tour', async ({page}) => {
  await page.goto('/');
  await page.locator('#learn-tour .tour-skip').press('Escape');
  await expect(page.locator('#learn-tour')).toBeHidden();
  await expect(page.locator('#panels')).toBeVisible();
});
