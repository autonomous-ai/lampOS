// Mirror and the bridge's origin check (#9502): a lamp's bridge takes a page's WebSocket only from its own page and
// from a page on this computer (loopback). A page served by a lamp (here lamp-a.localhost, which the browser reaches
// on loopback but is no loopback name to the bridge, as a lamp's address is not) opens another lamp's own Mirror
// when its address is typed, and says why it cannot read one asked for with ?lamp=; a page from this computer reads
// any lamp with ?lamp=, and a lamp that turns it down is said to, not retried in silence.

import { expect, test, type Page } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';

const start = (port: number, ...extra: string[]): ChildProcess =>
  spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), ...extra], { stdio: 'ignore' });

/** Waits until a fake bridge serves its page. */
async function up(port: number) {
  await expect.poll(async () => {
    try {
      return (await fetch(`http://127.0.0.1:${port}/`)).status;
    } catch {
      return 0;
    }
  }, { timeout: 30_000 }).toBe(200);
}

const connected = (page: Page) => expect(page.locator('#link-state')).toHaveAttribute('data-phase', 'open', { timeout: 30_000 });

/** Waits until a fake bridge says it listens (one whose page is held never answers a fetch of it). */
function listening(bridge: ChildProcess): Promise<void> {
  return new Promise((ready, failed) => {
    const timer = setTimeout(() => failed(new Error('the fake bridge never said it listens')), 30_000);
    bridge.stdout!.on('data', (data) => {
      if (String(data).includes('fake pai-bridge: http')) {
        clearTimeout(timer);
        ready();
      }
    });
  });
}

test("18. Served by a lamp, another lamp's address opens that lamp's own Mirror", async ({ page }) => {
  const [a, b] = [8783, 8782];
  const bridges = [start(a), start(b)];
  try {
    await up(a);
    await up(b);
    await page.goto(`http://lamp-a.localhost:${a}/`);
    await connected(page);
    await page.click('#menu');
    await page.click('#switch-robot summary');
    await page.fill('#address', `lamp-b.localhost:${b}`);
    await page.press('#address', 'Enter');
    await page.waitForURL(`http://lamp-b.localhost:${b}/`);
    await expect(page.locator('#address')).toHaveValue(`lamp-b.localhost:${b}`);
    await connected(page);
    await expect(page).toHaveTitle('Mirror · Lamp');
    await expect(page.locator('#link-state')).toHaveAttribute('title', `lamp-b.localhost:${b}`);
  } finally {
    for (const bridge of bridges) bridge.kill('SIGTERM');
  }
});

test("19. A lamp's page asked for another lamp says why it cannot, links that lamp's own Mirror, and tries nothing", async ({ page }) => {
  const [a, b] = [8781, 8780];
  const bridges = [start(a), start(b)];
  const sockets: string[] = [];
  page.on('websocket', (socket) => sockets.push(socket.url()));
  try {
    await up(a);
    await up(b);
    await page.goto(`http://lamp-a.localhost:${a}/?lamp=lamp-b.localhost:${b}`);
    const pill = page.locator('#link-state');
    await expect(pill).toHaveAttribute('data-phase', 'refused');
    await expect(pill.locator('b')).toHaveText('refused');
    await expect(page.locator('#server')).toHaveText(`lamp-b.localhost:${b} takes only its own page and pages on this computer, not lamp-a.localhost:${a}'s`);
    const own = page.locator('#lamp-mirror');
    await expect(own).toBeVisible();
    await expect(own).toHaveAttribute('href', `http://lamp-b.localhost:${b}/`);
    await page.waitForTimeout(2000);
    expect(sockets, 'no connection tried').toEqual([]);
    await expect(pill.locator('b')).toHaveText('refused');
    await expect(page.locator('#address')).toHaveValue(`lamp-b.localhost:${b}`);
    await own.click();
    await page.waitForURL(`http://lamp-b.localhost:${b}/`);
    await connected(page);
  } finally {
    for (const bridge of bridges) bridge.kill('SIGTERM');
  }
});

test('20. A page on this computer reads any lamp with ?lamp=, and one that turns it down says so in the header', async ({ page }) => {
  const [b, c] = [8779, 8778];
  const bridges = [start(b), start(c, '--own-origin-only')];
  try {
    await up(b);
    await up(c);
    await page.goto('/');
    await connected(page);
    await page.click('#menu');
    await page.click('#switch-robot summary');
    await page.fill('#address', `127.0.0.1:${b}`);
    await page.press('#address', 'Enter');
    await page.waitForURL(`**/?robot=127.0.0.1%3A${b}`);
    await connected(page);
    await expect(page.locator('#address')).toHaveValue(`127.0.0.1:${b}`);

    await page.click('#menu');
    await page.click('#switch-robot summary');
    await page.fill('#address', `127.0.0.1:${c}`);
    await page.press('#address', 'Enter');
    await page.waitForURL(`**/?robot=127.0.0.1%3A${c}`);
    const pill = page.locator('#link-state');
    await expect(pill).toHaveAttribute('data-phase', 'refused', { timeout: 15_000 });
    await expect(pill).toContainText('refused');
    await expect(page.locator('#server')).toHaveText(
      'the lamp turned this page down: it takes only its own page, opened at its own address or name and port, and pages on this computer');
    await expect(page.locator('#lamp-mirror')).toBeHidden();
  } finally {
    for (const bridge of bridges) bridge.kill('SIGTERM');
  }
});

test("21. A lamp whose page never answers the look holds up no retry: back, Mirror connects (Tests' HOLD on #9514)", async ({ page }) => {
  const port = 8777;
  // For its first 8 s it refuses this page's WebSocket and never answers a fetch of its page; then it is itself.
  const bridge = spawn('.venv/bin/python', ['dev/fake_bridge.py', '--port', String(port), '--hold-page', '8'], { stdio: ['ignore', 'pipe', 'ignore'] });
  const sockets: number[] = [], letGo: string[] = [];
  const start = Date.now();
  page.on('websocket', (socket) => { if (socket.url() === `ws://127.0.0.1:${port}/`) sockets.push(Date.now() - start); });
  page.on('requestfailed', (request) => { if (request.url() === `http://127.0.0.1:${port}/`) letGo.push(request.failure()?.errorText ?? ''); });
  try {
    await listening(bridge);
    await page.goto(`/?lamp=127.0.0.1:${port}`);
    await page.evaluate(() => {
      const pill = document.querySelector('#link-state')!;
      const seen: string[] = ((window as unknown as { phases: string[] }).phases = []);
      new MutationObserver(() => seen.push(pill.getAttribute('data-phase') ?? '')).observe(pill, { attributes: true, attributeFilter: ['data-phase'] });
    });
    // tried again and again while the looks at its page wait, each look let go (aborted) after 3 s
    await expect.poll(() => sockets.length, { timeout: 8_000 }).toBeGreaterThanOrEqual(2);
    await expect.poll(() => letGo.length, { timeout: 8_000 }).toBeGreaterThanOrEqual(1);
    expect(letGo.every((why) => why === 'net::ERR_ABORTED'), letGo.join(' ')).toBe(true);
    await connected(page);                                        // the lamp itself again: connected, by itself
    const phases = await page.evaluate(() => (window as unknown as { phases: string[] }).phases);
    expect(phases, 'never said to have refused: its page never answered').not.toContain('refused');
    expect(Date.now() - start).toBeLessThan(25_000);
  } finally {
    bridge.kill('SIGTERM');
  }
});

test('a robot URL uses the studio and stays subscription-only on arrival', async ({page, baseURL}) => {
  const sent: string[] = [];
  page.on('websocket', socket => socket.on('framesent', ({payload}) => {
    sent.push(typeof payload === 'string' ? JSON.parse(payload).op : 'binary');
  }));
  await page.goto('/?robot=' + new URL(baseURL!).host + '&room=kitchen-counter');
  await connected(page);
  await expect(page.locator('#stage')).toHaveAttribute('data-place','live');
  await expect(page.locator('body')).toHaveAttribute('data-place','robot');
  await expect(page.locator('#room, #moments, #replay-actions, .live-badge').filter({visible:true})).toHaveCount(0);
  await expect(page.locator('#camera')).toHaveAttribute('data-frames', /[1-9]/, {timeout:30000});
  await expect(page.locator('#lamp-pane')).toHaveAttribute('data-stale','false');
  await expect(page.locator('#meter i')).toHaveAttribute('style', /scaleX\(0\.[0-9]*[1-9]/);
  expect(sent).toContain('subscribe');
  expect(sent.filter(op => !['subscribe','unsubscribe'].includes(op))).toEqual([]);
});
