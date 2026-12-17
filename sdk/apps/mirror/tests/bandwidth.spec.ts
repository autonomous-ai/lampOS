// What Mirror reads, and what it costs a lamp's network (the release-candidate run: about 143 KiB/s a tab when it read
// every topic): against the fake bridge at a real lamp's rates (body/joint_states 12.5/s, the camera 1.67/s at about
// 5 KB, ears/level 10/s, voice/privacy 92/s). The page reads only what it shows, and draws a topic at most 5 times
// a second.

import { expect, test, type Page, type WebSocket as Socket } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';

// Isolate pane traffic from the rolling encoder. Its independent media
// subscriptions get their own on/off and persistence checks in replay.spec.
test.beforeEach(async ({page}) => {
  await page.addInitScript(() => Object.defineProperty(window,'VideoEncoder',{value:undefined}));
});
async function connected(page: Page, path: string) {
  await page.goto(path);
  await page.locator('#fold-topics:not([open]) summary').click();
  await page.locator('#fold-publish:not([open]) summary').click();
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });
  await expect(page.locator('#audio-topic option')).not.toHaveCount(0);
}

/** Watches the page's WebSocket: the topics it reads (subscribed and not unsubscribed), and the bytes that came in,
    each topic's apart. */
function watchWire(page: Page) {
  const wire = {
    bytes: 0,
    byTopic: new Map<string, number>(),
    topicOf: new Map<number, string>(),       // channel id -> topic, from the bridge's advertise
    subscriptions: new Map<number, string>(), // subscription id -> topic, from the page's subscribe
    subscribes: [] as string[],
    unsubscribes: [] as string[],
    newest: new Map<string, unknown>(),
    reading(): string[] { return [...new Set(this.subscriptions.values())].sort(); },
  };
  page.on('websocket', (socket: Socket) => {
    socket.on('framesent', ({ payload }) => {
      if (typeof payload !== 'string') return;
      const op = JSON.parse(payload);
      if (op.op === 'subscribe') {
        for (const { id, channelId } of op.subscriptions) {
          const topic = wire.topicOf.get(channelId) ?? `channel ${channelId}`;
          wire.subscriptions.set(id, topic);
          wire.subscribes.push(topic);
        }
      } else if (op.op === 'unsubscribe') {
        for (const id of op.subscriptionIds) {
          wire.unsubscribes.push(wire.subscriptions.get(id) ?? `subscription ${id}`);
          wire.subscriptions.delete(id);
        }
      }
    });
    socket.on('framereceived', ({ payload }) => {
      const size = typeof payload === 'string' ? Buffer.byteLength(payload) : payload.length;
      wire.bytes += size;
      if (typeof payload === 'string') {
        const op = JSON.parse(payload);
        if (op.op === 'advertise') for (const channel of op.channels) wire.topicOf.set(channel.id, channel.topic);
        return;
      }
      if (payload[0] !== 0x01) return;
      const topic = wire.subscriptions.get(payload.readUInt32LE(1)) ?? 'unknown';
      wire.byTopic.set(topic, (wire.byTopic.get(topic) ?? 0) + size);
      try {
        wire.newest.set(topic, JSON.parse(payload.subarray(13).toString()));
      } catch {
        // (not JSON)
      }
    });
  });
  return wire;
}

const start = (port: number, ...extra: string[]): ChildProcess =>
  spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), ...extra], { stdio: 'ignore' });

test('15. A tab reads a few KB a second at a real lamp\'s rates, not every topic', async ({ page }) => {
  const port = 8786;
  const bridge = start(port, '--lamp-rates');
  const wire = watchWire(page);
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    expect(await page.evaluate(() => window.mirror!.ready)).toBe(true);
    await page.waitForTimeout(3000);
    const before = wire.bytes;
    const topicsBefore = new Map(wire.byTopic);
    await page.waitForTimeout(10_000);
    const perSecond = (wire.bytes - before) / 10;
    const byTopic = [...wire.byTopic].map(([topic, bytes]) => [topic, Math.round((bytes - (topicsBefore.get(topic) ?? 0)) / 10)] as const)
      .filter(([, bytes]) => bytes > 0).sort((a, b) => b[1] - a[1]);
    console.log(`MIRROR_BYTES_PER_SECOND ${Math.round(perSecond)} (${(perSecond / 1024).toFixed(1)} KiB/s) reading ${wire.reading().join(', ')}`);
    console.log(`MIRROR_BYTES_BY_TOPIC ${byTopic.map(([topic, bytes]) => `${topic} ${bytes}`).join('; ')}`);
    expect(perSecond, 'bytes a second, one tab').toBeLessThan(20_000);
    expect(byTopic.some(([topic]) => topic === 'voice/privacy')).toBe(false);
    expect(perSecond - (byTopic.find(([topic]) => topic === 'camera/jpeg')?.[1] ?? 0), 'bytes a second but the camera').toBeLessThan(6_000);

    // the camera's pane closed: the lamp's drawing, its light and the captions only
    await page.click('#camera-toggle');
    await page.waitForTimeout(2000);
    const closed = wire.bytes;
    await page.waitForTimeout(10_000);
    const closedPerSecond = (wire.bytes - closed) / 10;
    console.log(`MIRROR_BYTES_PER_SECOND_CAMERA_CLOSED ${Math.round(closedPerSecond)} (${(closedPerSecond / 1024).toFixed(1)} KiB/s) reading ${wire.reading().join(', ')}`);
    expect(closedPerSecond, 'bytes a second, the camera closed').toBeLessThan(6_000);
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('16. Only what the page shows is read: a row is read while open, the camera while its pane is', async ({ page }) => {
  const port = 8785;
  const bridge = start(port);
  const wire = watchWire(page);
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    await expect.poll(() => wire.reading().join(', ')).toBe(
      'body/joint_states, body/limits, camera/jpeg, ears/level, light/drawn, light/state, voice/heard, voice/said, voice/state');
    await page.click('#fold-sound summary');
    await expect.poll(() => wire.reading()).not.toContain('voice/heard');
    expect(wire.reading()).toContain('voice/said');
    await page.click('#fold-say summary');
    await expect.poll(() => wire.reading()).not.toContain('voice/said');
    await expect.poll(() => wire.reading()).not.toContain('ears/level');
    // (a closed row of a topic nothing else reads says how to read it; one read anyway shows what came)
    await expect(page.locator('.topic[data-topic="ears/level"] .preview')).toHaveText('open to read');
    await expect(page.locator('.topic[data-topic="body/joint_states"] .rate')).toContainText('Hz');

    const level = page.locator('.topic[data-topic="ears/level"]');
    await level.locator('.topic-head').click();
    await expect.poll(() => wire.reading()).toContain('ears/level');
    await expect(level.locator('.preview')).toContainText('level_db');
    await expect(level.locator('.rate')).toContainText('Hz');
    await level.locator('.topic-head').click();
    await expect.poll(() => wire.unsubscribes).toContain('ears/level');
    expect(wire.reading()).not.toContain('ears/level');
    await expect(level.locator('.preview')).toHaveText('open to read', { timeout: 5000 });

    // a topic another part reads stays read when its row closes
    const light = page.locator('.topic[data-topic="light/state"]');
    await light.locator('.topic-head').click();
    await light.locator('.topic-head').click();
    await page.waitForTimeout(300);
    expect(wire.reading()).toContain('light/state');

    // the camera, read only while its pane is open
    await page.click('#camera-toggle');
    await expect(page.locator('#camera-toggle')).toHaveAttribute('aria-pressed', 'false');
    await expect.poll(() => wire.unsubscribes).toContain('camera/jpeg');
    expect(wire.reading()).not.toContain('camera/jpeg');
    await expect(page.locator('#camera-frame')).toBeHidden();
    await expect(page.locator('#camera-note')).toContainText('closed');
    await page.click('#camera-toggle');
    await expect.poll(() => wire.reading()).toContain('camera/jpeg');
    await expect(page.locator('#camera-frame')).toBeVisible();
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('17. A shown topic is drawn at most 5 times a second, the newest each time', async ({ page }) => {
  const port = 8784;
  const bridge = start(port);
  const wire = watchWire(page);
  try {
    await connected(page, `/?lamp=127.0.0.1:${port}`);
    const row = page.locator('.topic[data-topic="voice/privacy"]');
    await row.locator('.topic-head').click();
    await expect(row.locator('.preview')).toContainText('"n":');
    // (each change of the row's line and of the camera's picture is counted for 2 s)
    await page.evaluate(() => {
      const counts = { preview: 0, camera: 0 };
      Object.assign(window, { drawn: counts });
      const preview = document.querySelector('.topic[data-topic="voice/privacy"] .preview')!;
      new MutationObserver(() => { counts.preview += 1; }).observe(preview, { childList: true, characterData: true, subtree: true });
      new MutationObserver(() => { counts.camera += 1; }).observe(document.querySelector('#camera')!, { attributes: true, attributeFilter: ['src'] });
    });
    await page.waitForTimeout(2000);
    const drawn = await page.evaluate(() => ({ ...(window as unknown as { drawn: { preview: number; camera: number } }).drawn }));
    expect(drawn.preview, 'voice/privacy at 92 a second, drawn').toBeLessThanOrEqual(11);
    expect(drawn.preview).toBeGreaterThanOrEqual(5);
    expect(drawn.camera, 'the camera, drawn').toBeLessThanOrEqual(11);
    // (the newest is what is shown: within a fifth of a second's messages of the last that came)
    const shown = Number(/"n":(\d+)/.exec((await row.locator('.preview').textContent()) ?? '')?.[1]);
    const newest = Number((wire.newest.get('voice/privacy') as { n?: number } | undefined)?.n);
    expect(newest - shown, `shown n ${shown}, newest ${newest}`).toBeLessThanOrEqual(30);
    expect(newest - shown).toBeGreaterThanOrEqual(0);
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('Tools starts open and releases camera, audio and expanded topics on Escape', async ({ page }) => {
  const wire = watchWire(page);
  await page.goto('/');
  const button = page.locator('#inspect');
  await expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open');
  await expect(button).toHaveAttribute('aria-expanded', 'true');
  await expect.poll(() => wire.reading()).toContain('camera/jpeg');
  await page.keyboard.press('t');
  await expect(page.locator('#panels')).toBeHidden();
  await expect.poll(() => wire.reading()).toEqual(['body/joint_states', 'body/limits', 'light/drawn', 'light/state']);
  await page.keyboard.press('t');
  await page.click('#fold-topics summary');
  await page.click('#fold-camera summary');
  await expect.poll(() => wire.reading()).not.toContain('camera/jpeg');
  await page.click('#fold-camera summary');
  await page.click('#fold-sound summary');
  await expect.poll(() => wire.reading()).not.toContain('voice/said');
  await page.click('#fold-sound summary');
  await page.locator('.topic[data-topic="ears/level"] .topic-head').click();
  await page.click('#menu');
  await page.selectOption('#audio-topic', 'mic1/audio');
  await page.click('#menu');
  await expect.poll(() => wire.reading()).toEqual(expect.arrayContaining(['camera/jpeg', 'ears/level', 'mic1/audio']));
  await page.keyboard.press('Escape');
  await expect(page.locator('#menu')).toBeFocused();
  await expect.poll(() => wire.reading().filter(name => ['camera/jpeg', 'ears/level', 'mic1/audio'].includes(name))).toEqual([]);
  await page.keyboard.press('t');
  await expect.poll(() => wire.reading()).toEqual(expect.arrayContaining(['camera/jpeg', 'ears/level']));
  await expect(page.locator('#audio-topic')).toHaveValue('');
  await page.click('#camera-toggle');
  await page.keyboard.press('t');
  await page.keyboard.press('t');
  await expect(page.locator('#camera-toggle')).toHaveAttribute('aria-pressed', 'false');
  await page.reload();
  await expect(page.locator('#panels')).toBeVisible();
  await expect(page.locator('#camera-toggle')).toHaveAttribute('aria-pressed', 'false');
});
