// The Reviewer's five findings on #9432, each held in Chrome against the fake bridge (dev/fake_bridge.py):
//   1. queued sound is cancelled, never played over, when the line restarts (rendered by Chrome's own OfflineAudioContext)
//   2. another stream carries nothing of the last one: not its queue, its sequence, nor its loudness
//   3. a Stop pressed while the sound is starting wins over that start, and a start that fails leaves nothing on
//   4. a publish is "sent", and a refusal from the bridge is shown beside it
//   5. an old capture is shown old, by its capture time, though it has just arrived
// and the one found on the re-read (#9432, 08f09f9be):
//   6. the person's chosen microphone is kept through a bridge restart, and said to be gone if it does not come back
// and from the team's runs on a real lamp (TEAM-9):
//   7. the ring shows the light the lamp shows: a program's glow (light/drawn) while it is current, then the person's;
//      a drawn light that is no light (null, {}, a colour there is not) is passed over; a light not said lately is
//      said not to be current, whichever it is (8: a drawn light alone, with no message)

import { expect, test, type Page } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const SHOTS = process.env.MIRROR_SHOTS || join(homedir(), 'lamp-tools', 'lamp-sdk', 'viewer-shots');
mkdirSync(SHOTS, { recursive: true });

// Listen tests assert that stopping playback releases its subscription.
// Disable the separate replay reader for these checks, as in bandwidth.spec.
async function disableReplay(page: Page) {
  await page.context().addInitScript(() => Object.defineProperty(window,'VideoEncoder',{value:undefined}));
}

async function connected(page: Page, path = '/') {
  await page.goto(path);
  // Another page in this context may already have saved both panes open.
  for (const id of ['fold-topics', 'fold-publish']) {
    const pane = page.locator('#' + id);
    if (await pane.getAttribute('open') === null) await pane.locator('summary').click();
  }
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
  await expect(page.locator('#audio-topic option')).not.toHaveCount(0);
}

test('1. Listen never sounds two blocks at once: a burst is cancelled and restarted, a steady stream is gapless', async ({ page }) => {
  await connected(page);
  const result = await page.evaluate(async () => {
    const { Player } = window.mirror!;
    const rate = 16_000, size = 320;
    const pcm = new Uint8Array(new Int16Array(size).fill(8192).buffer); // (a constant 0.25 of full scale)
    let text = '';
    for (const byte of pcm) text += String.fromCharCode(byte);
    const block = (sequence: number) => ({ audio: { sample_rate: rate, channels: 1, sample_format: 'S16LE', sequence }, pcm_b64: btoa(text) });
    const peak = (data: Float32Array) => data.reduce((most, value) => Math.max(most, Math.abs(value)), 0);

    // 100 blocks at once, as a slow network or a page in the background delivers them
    const burst = new OfflineAudioContext(1, rate * 2, rate);
    const first = new Player(() => burst);
    first.setVolume(1);
    await first.start();
    for (let i = 0; i < 100; i += 1) first.push(block(i));
    const burstOut = (await burst.startRendering()).getChannelData(0);

    // a block every 20 ms of the context's own time (quantized to its render steps of 8 ms)
    const steady = new OfflineAudioContext(1, rate * 2, rate);
    const second = new Player(() => steady);
    second.setVolume(1);
    await second.start();
    second.push(block(0));
    for (let i = 1; i < 50; i += 1) void steady.suspend(i * 0.02).then(() => { second.push(block(i)); return steady.resume(); });
    const steadyOut = (await steady.startRendering()).getChannelData(0);
    const inside = steadyOut.slice(Math.round(0.17 * rate), Math.round(1.1 * rate));
    return {
      burstPeak: peak(burstOut), cancelled: first.cancelled,
      steadyPeak: peak(steadyOut), steadyLeast: inside.reduce((least, value) => Math.min(least, value), 1),
    };
  });
  expect(result.burstPeak, 'a burst sounded blocks over each other').toBeLessThanOrEqual(0.2501);
  expect(result.burstPeak, 'a burst left nothing to hear').toBeGreaterThanOrEqual(0.2499);
  expect(result.cancelled).toBeGreaterThan(0);
  expect(result.steadyPeak).toBeLessThanOrEqual(0.2501);
  expect(result.steadyLeast, 'a steady stream had a gap').toBeGreaterThanOrEqual(0.2499);
});

test('2. Another stream carries nothing over: no false losses, no old queue, no old loudness', async ({ page }) => {
  await disableReplay(page);
  await connected(page);
  await page.click('#menu');
  await page.selectOption('#audio-topic', 'mic1/audio');
  await expect.poll(() => page.evaluate(() => window.mirror!.listening().blocks), { timeout: 10_000 }).toBeGreaterThan(10);
  expect(await page.evaluate(() => window.mirror!.listening().topic)).toBe('mic1/audio');
  // (the fake's mic2 counts its own sequence from 1000: carried over, mic1's would say about 1000 blocks were lost)
  await page.selectOption('#audio-topic', 'mic2/audio');
  await page.waitForTimeout(700);
  const second = await page.evaluate(() => window.mirror!.listening());
  expect(second.topic).toBe('mic2/audio');
  expect(second.lost).toBe(0);
  expect(second.sequence).toBeGreaterThanOrEqual(1000);
  expect(await page.evaluate(() => window.mirror!.link.reading('mic1/audio'))).toBe(false);
  // a stream that says nothing shows nothing of the one before
  await page.selectOption('#audio-topic', 'mic2/sleep_audio');
  await page.waitForTimeout(600);
  const quiet = await page.evaluate(() => window.mirror!.listening());
  expect(quiet).toMatchObject({ topic: 'mic2/sleep_audio', sequence: null, pending: 0, level: 0, lost: 0 });
  await expect(page.locator('#audio-note')).toHaveText('waiting for sound');
  await expect(page.locator('#meter i')).toHaveAttribute('style', /scaleX\(0(\.0+)?\)/);
});

test('3. A Stop pressed while the sound is starting wins; a start that fails leaves Listen off', async ({ page, context }) => {
  await disableReplay(page);
  // (the browser's start of the sound is held until the test lets it go, as a slow device or a prompt holds it)
  await page.addInitScript(() => {
    let release = () => {};
    const held = new Promise<void>((done) => { release = done; });
    Object.assign(window, { releaseResume: () => release() });
    const resume = AudioContext.prototype.resume;
    AudioContext.prototype.resume = function (this: AudioContext) { return held.then(() => resume.call(this)); };
  });
  await connected(page);
  await page.click('#menu');
  const listen = page.locator('#audio-topic');
  await listen.selectOption('mic1/audio');
  await expect(listen).toHaveAttribute('aria-busy', 'true');
  await expect(listen).toHaveValue('mic1/audio');
  await listen.selectOption('');
  await expect(listen).toHaveValue('');
  await page.evaluate(() => (window as unknown as { releaseResume: () => void }).releaseResume());
  await page.waitForTimeout(600);
  await expect(listen).toHaveValue('');
  await expect(listen).toHaveAttribute('aria-busy', 'false');
  expect(await page.evaluate(() => window.mirror!.listening().phase)).toBe('off');
  expect(await page.evaluate(() => window.mirror!.link.reading('mic1/audio'))).toBe(false);
  expect(await page.evaluate(() => window.mirror!.soundBlocks())).toBe(0);

  await page.close(); // (one page drawing WebGL in software at a time)
  const refused = await context.newPage();
  await refused.addInitScript(() => {
    AudioContext.prototype.resume = () => Promise.reject(new DOMException('the test refuses sound', 'NotAllowedError'));
  });
  await connected(refused);
  await refused.click('#menu');
  await refused.selectOption('#audio-topic', 'mic1/audio');
  await expect(refused.locator('#audio-topic')).toHaveValue('');
  await expect(refused.locator('#audio-topic')).toHaveAttribute('aria-busy', 'false');
  await expect(refused.locator('#audio-note')).toHaveText('no sound: the test refuses sound');
  expect(await refused.evaluate(() => window.mirror!.link.reading('mic1/audio'))).toBe(false);
});

test('4. A publish is "sent", and the bridge refusing it is shown beside it', async ({ page }) => {
  await connected(page);
  const note = page.locator('#publish-note');
  await page.fill('#publish-body', '{"x": 1}');
  for (let round = 0; round < 2; round += 1) {
    await page.fill('#publish-topic', 'invalid//topic');
    await page.click('#publish button[type="submit"]');
    await expect(note).toHaveText('refused by the bridge: invalid//topic: not a topic name');
    await expect(note).toHaveAttribute('data-bad', 'true');
  }
  await page.fill('#publish-topic', 'mirror/ok');
  await page.click('#publish button[type="submit"]');
  await expect(note).toContainText('sent on mirror/ok at');
  await expect(note).toHaveAttribute('data-bad', 'false');
  await page.locator('.topic[data-topic="mirror/ok"] .topic-head').click({ timeout: 5000 });
  await expect(page.locator('.topic[data-topic="mirror/ok"] .preview')).toContainText('{"x":1}', { timeout: 5000 });
  await page.waitForTimeout(500);
  await expect(note).toHaveAttribute('data-bad', 'false');
});

test('5. An old capture is shown old, though it has just arrived', async ({ page }) => {
  const port = 8794;
  const bridge: ChildProcess = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--camera-age', '3600'], { stdio: 'ignore' });
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    await expect.poll(async () => Number(await page.locator('#camera').getAttribute('data-frames')), { timeout: 15_000 }).toBeGreaterThan(2);
    await expect(page.locator('#camera-note')).toContainText('captured 1.0 h ago');
    await expect(page.locator('#camera-note')).toContainText('Hz');
    await expect(page.locator('#camera')).toHaveAttribute('data-stale', 'true');
    await expect(page.locator('#camera')).toHaveClass(/stale/);
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('6. The chosen microphone is kept through a restart of the bridge, and said to be gone while it is', async ({ page }) => {
  await disableReplay(page);
  const port = 8793;
  const start = (...extra: string[]): ChildProcess => spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), ...extra], { stdio: 'ignore' });
  const mic = page.locator('#audio-topic');
  const state = () => page.evaluate(() => window.mirror!.listening());
  const reading = (topic: string) => page.evaluate((one) => window.mirror!.link.reading(one), topic);
  let bridge = start();
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    await page.click('#menu');
    await page.selectOption('#audio-topic', 'mic1/audio');
    await page.selectOption('#audio-topic', 'mic2/audio');
    await expect.poll(async () => (await state()).sequence ?? 0, { timeout: 10_000 }).toBeGreaterThanOrEqual(1000);

    // the bridge goes and comes back with the same topics: mic2 again, not mic1
    bridge.kill('SIGTERM');
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'closed', { timeout: 10_000 });
    await expect(mic).toHaveValue('mic2/audio');
    await expect(page.locator('#audio-note')).toHaveText('waiting for the lamp');
    bridge = start();
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
    await expect(mic).toHaveValue('mic2/audio');
    await expect.poll(async () => (await state()).sequence ?? 0, { timeout: 10_000 }).toBeGreaterThanOrEqual(1000);
    expect(await state()).toMatchObject({ phase: 'on', topic: 'mic2/audio' });
    expect(await reading('mic2/audio')).toBe(true);
    expect(await reading('mic1/audio')).toBe(false);

    // the bridge comes back without mic2: it stays chosen, is said to be gone, and nothing else is played
    bridge.kill('SIGTERM');
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'closed', { timeout: 10_000 });
    bridge = start('--without', 'mic2/audio');
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
    await expect(page.locator('#audio-topic option[value="mic1/audio"]')).toHaveCount(1);
    await expect(mic).toHaveValue('mic2/audio');
    await expect(page.locator('#audio-topic option:checked')).toHaveText('mic2/audio (not advertised)');
    await expect(page.locator('#audio-note')).toHaveText('mic2/audio is not advertised: it plays when it is again');
    await page.waitForTimeout(500);
    expect(await state()).toMatchObject({ phase: 'on', topic: 'mic2/audio', sequence: null });
    expect(await reading('mic1/audio')).toBe(false);

    // and when it is advertised again, it plays again
    bridge.kill('SIGTERM');
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'closed', { timeout: 10_000 });
    bridge = start();
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
    await expect(page.locator('#audio-topic option:checked')).toHaveText('mic2/audio');
    await expect.poll(async () => (await state()).sequence ?? 0, { timeout: 10_000 }).toBeGreaterThanOrEqual(1000);
  } finally {
    bridge.kill('SIGTERM');
  }
});

/** Sends `body` on `topic` through the page's Publish box. */
async function publish(page: Page, topic: string, body: string) {
  await page.fill('#publish-topic', topic);
  await page.fill('#publish-body', body);
  await page.click('#publish button[type="submit"]');
  await expect(page.locator('#publish-note')).toContainText(`sent on ${topic}`);
}

test('7. The ring shows what the lamp draws: a glow on light/drawn while current, then the person\'s light/state', async ({ page }) => {
  const port = 8792;
  let bridge: ChildProcess = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--light', 'warm,3', '--no-drawn'], { stdio: 'ignore' });
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  // (the browser's own line for each refused reconnect, while the bridge is down on purpose, is no fault of the page;
  // nor its line for the look at the lamp's page that a connection failing before the first one takes, link.ts)
  const lookedAt = (message: { text(): string; location(): { url: string } }) =>
    message.text() === 'Failed to load resource: net::ERR_CONNECTION_REFUSED' && message.location().url === `http://127.0.0.1:${port}/`;
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('WebSocket connection to') && !lookedAt(message)) errors.push(message.text());
  });
  const chip = page.locator('#light-chip');
  const ring = () => page.evaluate(() => window.mirror!.ring());
  const warm = async () => { const [red, green, blue] = await ring(); return red > blue && green > 0.3; };
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    expect(await page.evaluate(() => window.mirror!.ready)).toBe(true);
    await expect(chip).toContainText('warm · 3');
    await expect(chip).toHaveAttribute('data-source', 'light/state');
    await expect(chip).toHaveAttribute('data-stale', 'false');
    await expect.poll(warm).toBe(true);

    // a null, an empty and a wrong drawn light: passed over, the person's light stands, nothing breaks
    for (const bad of ['null', '{}', '{"on": true, "colour": "magenta", "level": 9}']) {
      await publish(page, 'light/drawn', bad);
      await page.waitForTimeout(400);
      await expect(chip).toHaveText('warm · 3');
      await expect(chip).toHaveAttribute('data-source', 'light/state');
      await expect(chip).toHaveAttribute('data-stale', 'false');
      expect(await warm()).toBe(true);
    }

    // a program's glow: the ring draws it over the person's light, and says so on light/drawn
    const purple = '{"on": true, "colour": "purple", "level": 4}';
    await publish(page, 'light/drawn', purple);
    await expect(chip).toHaveText('purple · 4');
    await expect(chip).toHaveAttribute('data-source', 'light/drawn');
    await expect.poll(async () => { const [red, green, blue] = await ring(); return blue > red && green < 0.05; }).toBe(true);
    await page.locator('#lamp-pane').screenshot({ path: join(SHOTS, 'lamp-glow-light-drawn.png') });
    // said again once a second, as the ring says what it drew: the person's light, said every half second meanwhile,
    // does not cover it while it is current (each look comes 1 s after a drawn light, inside its 3 s life)
    for (let second = 0; second < 3; second += 1) {
      await publish(page, 'light/drawn', purple);
      await page.waitForTimeout(1000);
      await expect(chip).toHaveText('purple · 4');
      await expect(chip).toHaveAttribute('data-source', 'light/drawn');
      await expect(chip).toHaveAttribute('data-stale', 'false');
    }

    // no more said of it: after its 3 s life, the person's light again, current
    await expect(chip).toHaveText('warm · 3', { timeout: 6000 });
    await expect(chip).toHaveAttribute('data-source', 'light/state');
    await expect(chip).toHaveAttribute('data-stale', 'false');
    await expect.poll(warm).toBe(true);

    // the person's light going out of date too (the bridge gone): still shown, said not to be current
    bridge.kill('SIGTERM');
    await expect(chip).toHaveAttribute('data-stale', 'true', { timeout: 6000 });
    await expect(chip).toHaveText('warm · 3 · not current');
    await expect(chip).toHaveAttribute('data-source', 'light/state');
    // and current again when it is said again
    bridge = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--light', 'warm,3', '--no-drawn'], { stdio: 'ignore' });
    await expect(chip).toHaveAttribute('data-stale', 'false', { timeout: 30_000 });
    await expect(chip).toHaveText('warm · 3');
    expect(errors).toEqual([]);
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('8. A drawn light alone goes out of date with no message, and is said to be', async ({ page }) => {
  const port = 8791;
  const bridge: ChildProcess = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--without', 'light/state', '--no-drawn'],
    { stdio: 'ignore' });
  const chip = page.locator('#light-chip');
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    await expect(chip).toHaveText('light not heard yet');
    await publish(page, 'light/drawn', '{"on": true, "colour": "purple", "level": 4}');
    await expect(chip).toHaveText('purple · 4');
    await expect(chip).toHaveAttribute('data-source', 'light/drawn');
    await expect(chip).toHaveAttribute('data-stale', 'false');
    // (the joints and the rest go on; only the light is no longer said)
    await expect(chip).toHaveAttribute('data-stale', 'true', { timeout: 6000 });
    await expect(chip).toHaveText('purple · 4 · not current');
    await expect(chip).toHaveAttribute('data-source', 'light/drawn');
    expect(Number(await chip.evaluate((element) => getComputedStyle(element).opacity))).toBeLessThan(1);
    await expect(page.locator('#lamp-note')).toContainText('live');
  } finally {
    bridge.kill('SIGTERM');
  }
});

// A code reader's batch on the kit's integration (cae700cf), each held here:
//   9. the chosen service is kept through a reconnect; gone, none is selected and Call refuses
//  10. a lamp model that does not load stays said, whatever the joints do
//  11. a subscribe the bridge refused is not taken for a refused publish, is said in its row, and is asked again
// and the bridge's origin rule (first/kit-origin), which the fake bridge keeps too: these tests use only the page's
// own address and this machine's loopback.

test('9. The chosen service is kept through a reconnect; while it is not advertised, none is selected and Call refuses', async ({ page }) => {
  const port = (Number(process.env.MIRROR_TEST_PORT) || 8797) - 7;
  const start = (...extra: string[]): ChildProcess => spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), ...extra], { stdio: 'ignore' });
  const service = page.locator('#call-service');
  const body = page.locator('#call-body');
  const note = page.locator('#call-note');
  const reply = page.locator('#call-reply');
  const restart = async (...extra: string[]) => {
    bridge.kill('SIGTERM');
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'closed', { timeout: 10_000 });
    bridge = start(...extra);
    await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
    await expect(page.locator('#call-service option')).not.toHaveCount(0);
  };
  let bridge = start();
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    await expect(service).toHaveValue('body/mood');            // (the first offered, until one is chosen)
    await page.selectOption('#call-service', 'voice/say');
    await page.fill('#call-body', '{"text": "kept"}');

    await restart();
    await expect(service).toHaveValue('voice/say');
    await expect(body).toHaveValue('{"text": "kept"}');
    await page.click('#call button[type="submit"]');
    await expect(note).toContainText('voice/say replied in');
    await expect(reply).toContainText('"outcome": "spoken"');

    await restart('--without-service', 'voice/say');
    await expect(service).toHaveValue('');
    await expect(page.locator('#call-service option:checked')).toHaveText('voice/say (not advertised)');
    await page.click('#call button[type="submit"]');
    await expect(note).toHaveText('voice/say is not advertised now: nothing was called');
    await expect(note).toHaveAttribute('data-bad', 'true');
    await expect(reply).toContainText('"outcome": "spoken"', { timeout: 1000 });   // (the reply before, untouched)

    await restart();
    await expect(service).toHaveValue('voice/say');
    await expect(body).toHaveValue('{"text": "kept"}');
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('10. A lamp model that does not load stays said, whatever the joints do', async ({ page }) => {
  await page.route('**/lamp.glb', (route) => route.fulfill({ status: 404, body: 'gone' }));
  await connected(page);
  expect(await page.evaluate(() => window.mirror!.ready)).toBe(false);
  const note = page.locator('#lamp-note');
  await expect(note).toContainText('could not be loaded');
  await expect(page.locator('#joints dd').first()).toHaveText(/^-?\d+\.\d°$/);   // (the joints are heard meanwhile)
  await page.waitForTimeout(1500);
  await expect(note).toContainText('could not be loaded');
  await expect(note).not.toContainText('live');
  await expect(note).toHaveAttribute('data-error', 'true');
});

test('11. A refused subscribe is not taken for a refused publish, is said in its row, and is asked again until taken', async ({ page }) => {
  const port = 8789;
  const bridge: ChildProcess = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--refuse-subscribe', 'mirror/x', '--refuse-subscribe', 'air/state'],
    { stdio: 'ignore' });
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    // air/state, opened: refused twice, said in its row, then read
    const air = page.locator('.topic[data-topic="air/state"]');
    await air.locator('.topic-head').click();
    await expect(air.locator('.preview')).toContainText('refused by the bridge: air/state: the feed could not be opened');
    await expect(air.locator('.preview')).toContainText('temperature_c', { timeout: 15_000 });

    // mirror/x: the page publishes on it; the bridge then has it as a topic and refuses the page's subscribe to it
    await page.fill('#publish-topic', 'mirror/x');
    await page.fill('#publish-body', '{"x": 1}');
    await page.click('#publish button[type="submit"]');
    await expect(page.locator('#publish-note')).toContainText('sent on mirror/x');
    await page.locator('.topic[data-topic="mirror/x"] .topic-head').click({ timeout: 5000 });
    await expect(page.locator('.topic[data-topic="mirror/x"] .preview')).toContainText('refused by the bridge: mirror/x: the feed could not be opened', { timeout: 5000 });
    await page.waitForTimeout(500);
    await expect(page.locator('#publish-note')).toContainText('sent on mirror/x');
    await expect(page.locator('#publish-note')).toHaveAttribute('data-bad', 'false');
    // and once the bridge takes the subscribe, the kept value comes
    await expect(page.locator('.topic[data-topic="mirror/x"] .preview')).toContainText('{"x":1}', { timeout: 15_000 });
  } finally {
    bridge.kill('SIGTERM');
  }
});

test("12. The fake bridge, as pai-bridge, refuses a page from another origin and takes Mirror's own", async ({ page, baseURL }) => {
  // (the fake bridge the configuration starts: its address, port and all, is the tests' base URL)
  const own = new URL(baseURL!).host;
  await connected(page);
  const outcome = await page.evaluate(async () => {
    const tryOrigin = () => new Promise<string>((done) => {
      const socket = new WebSocket(`ws://${location.host}/`, ['foxglove.websocket.v1']);
      socket.onopen = () => { socket.close(); done('open'); };
      socket.onerror = () => done('refused');
    });
    return tryOrigin();
  });
  expect(outcome, "Mirror's own page").toBe('open');
  const refused = await new Promise<string>((done) => {
    const python = spawn('.venv/bin/python', ['-c', [
      'import asyncio, sys',
      'from websockets.asyncio.client import connect',
      'async def main():',
      '    try:',
      `        async with connect("ws://${own}/", subprotocols=["foxglove.websocket.v1"], origin="https://example.com"):`,
      '            print("open")',
      '    except Exception as error:',
      '        print(type(error).__name__, getattr(getattr(error, "response", None), "status_code", ""))',
      'asyncio.run(main())',
    ].join('\n')]);
    let out = '';
    python.stdout.on('data', (data) => { out += data; });
    python.on('close', () => done(out.trim()));
  });
  expect(refused).toBe('InvalidStatus 403');
});

// The Reviewer's HOLD on #9470 (680c788353), held here and in tests/unit/link.test.ts:
//  13. a refused subscription whose row is closed before its retry leaves no timer running (it spun at no delay)

test('13. A refused subscription whose row is closed before its retry leaves no timer running', async ({ page }) => {
  // (every timer the page sets is counted)
  await page.addInitScript(() => {
    const set = window.setTimeout.bind(window);
    const counted = { all: 0, zero: 0 };
    Object.assign(window, { timers: counted });
    window.setTimeout = ((handler: TimerHandler, delay?: number, ...rest: unknown[]) => {
      counted.all += 1;
      if (!delay) counted.zero += 1;
      return set(handler, delay, ...rest);
    }) as typeof window.setTimeout;
  });
  const port = 8788;
  const bridge: ChildProcess = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--refuse-subscribe', 'mic2/audio'], { stdio: 'ignore' });
  const timers = () => page.evaluate(() => ({ ...(window as unknown as { timers: { all: number; zero: number } }).timers }));
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    const row = page.locator('.topic[data-topic="mic2/audio"]');
    await row.locator('.topic-head').click();                     // (open: watched, so subscribed, and refused)
    await expect(row.locator('.preview')).toContainText('refused by the bridge: mic2/audio: the feed could not be opened');
    await row.locator('.topic-head').click();                     // (closed before its retry)
    const before = await timers();
    await page.waitForTimeout(1600);
    const after = await timers();
    expect(after.zero - before.zero, 'timers at no delay over 1.6 s').toBe(0);
    expect(after.all - before.all, 'timers over 1.6 s').toBeLessThan(5);
    expect(await page.evaluate(() => window.mirror!.link.refusalOf('mic2/audio'))).toBeNull();
    expect(await page.evaluate(() => window.mirror!.link.reading('mic2/audio'))).toBe(false);
  } finally {
    bridge.kill('SIGTERM');
  }
});

// and its HOLD at f1d26101b4:
//  14. a refusal for room that comes late (6 s after the subscribe) still has the subscription asked for again

test('14. A refusal for room that comes 6 s late still has the subscription let go and asked for again', async ({ page }) => {
  const port = 8787;
  const bridge: ChildProcess = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--late-capacity', 'air/state', '--late-by', '6'],
    { stdio: 'ignore' });
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    await page.locator('.topic[data-topic="air/state"] .topic-head').click();
    const air = page.locator('.topic[data-topic="air/state"] .preview');
    await expect(air).toContainText('refused by the bridge: 256 subscriptions are held already, the most', { timeout: 12_000 });
    await expect(air).toContainText('temperature_c', { timeout: 10_000 });
    expect(errors).toEqual([]);
  } finally {
    bridge.kill('SIGTERM');
  }
});
