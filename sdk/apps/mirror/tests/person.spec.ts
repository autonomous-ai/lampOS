import { expect, test } from '@playwright/test';

test('the morning person loads only for a requested moment', async ({ page }) => {
  const errors: string[] = [];
  const assets: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('request', request => {
    const path = new URL(request.url()).pathname;
    if (/person\.(js|glb)$|basis_transcoder/.test(path)) assets.push(path);
  });
  await page.goto('/');
  const canvas = page.locator('#stage');
  await expect(canvas).toHaveAttribute('data-room', 'ready', { timeout: 30000 });
  expect(assets).toEqual([]);
  await page.goto('/?person=type');
  await expect(canvas).toHaveAttribute('data-person', 'type', { timeout: 60000 });
  await page.keyboard.press('t');
  await canvas.screenshot();
  expect(assets.filter(path => path.endsWith('.glb'))).toEqual(['/person.glb']);
  expect(errors).toEqual([]);
});

test('a party of different people loads lazily and runs without errors', async ({ page }) => {
  const errors: string[] = [];
  const glbs = new Set<string>();
  page.on('pageerror', error => errors.push(error.message));
  page.on('request', request => {
    const path = new URL(request.url()).pathname;
    if (path.endsWith('.glb') && /person|people/.test(path)) glbs.add(path);
  });
  await page.goto('/?people=party');
  await expect(page.locator('#stage')).toHaveAttribute('data-person', 'party', { timeout: 60000 });
  // Each look downloads once, however many clones wear it.
  await expect.poll(() => glbs.size, { timeout: 60000 }).toBe(5);
  expect([...glbs].sort()).toEqual(['/people/ana.glb', '/people/ben.glb', '/people/elder.glb', '/people/kim.glb', '/person.glb']);
  expect(errors).toEqual([]);
});

test('on a simulator the robot sees the room through its head camera, and stops in the Live room', async ({ page }) => {
  const sent: string[] = [];
  // The dev bridge, greeted as the kit simulator; note what the page advertises to publish.
  await page.routeWebSocket('**/*', socket => {
    const server = socket.connectToServer();
    socket.onMessage(data => {
      if (typeof data === 'string') {
        const message = JSON.parse(data);
        if (message.op === 'advertise') for (const channel of message.channels) sent.push(channel.topic);
      }
      server.send(data);
    });
    server.onMessage(data => {
      if (typeof data === 'string') {
        const message = JSON.parse(data);
        if (message.op === 'serverInfo') { socket.send(JSON.stringify({ ...message, name: 'simulated lamp-bridge' })); return; }
      }
      socket.send(data);
    });
  });
  await page.goto('/');
  const canvas = page.locator('#stage');
  await expect(canvas).toHaveAttribute('data-head-camera', 'on', { timeout: 60000 });
  await expect.poll(async () => Number(await canvas.getAttribute('data-head-frames')), { timeout: 30000 }).toBeGreaterThan(2);
  expect(sent).toContain('sim/camera');
  expect(sent).toContain('camera/jpeg');
  // Live: this computer's webcam takes over, and the head camera gives its turn back.
  await page.evaluate(() => {
    document.body.dataset.place = 'live';
    window.dispatchEvent(new CustomEvent('mirror:place', { detail: { id: 'live' } }));
  });
  await expect(canvas).toHaveAttribute('data-head-camera', 'off');
  const frames = Number(await canvas.getAttribute('data-head-frames'));
  await page.waitForTimeout(1500);
  expect(Number(await canvas.getAttribute('data-head-frames'))).toBe(frames);
});

// A local tool publishing on the bridge, as pai sim does: sim/stage with the scene's people.
async function stagePublisher(port: number) {
  const socket = new WebSocket(`ws://127.0.0.1:${port}/`, ['foxglove.websocket.v1']);
  await new Promise<void>((resolve, reject) => { socket.onopen = () => resolve(); socket.onerror = () => reject(Error('no bridge')); });
  socket.send(JSON.stringify({ op: 'advertise', channels: [{ id: 7, topic: 'sim/stage', encoding: 'json', schemaName: 'json' }] }));
  return {
    publish(stage: object) {
      const body = new TextEncoder().encode(JSON.stringify(stage));
      const frame = new Uint8Array(5 + body.length);
      frame[0] = 0x01;
      new DataView(frame.buffer).setUint32(1, 7, true);
      frame.set(body, 5);
      socket.send(frame);
    },
    close() { socket.close(); },
  };
}

test('the simulator\'s people appear in the room by themselves, speak and leave', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.routeWebSocket('**/*', socket => {
    const server = socket.connectToServer();
    server.onMessage(data => {
      if (typeof data === 'string' && JSON.parse(data).op === 'serverInfo') {
        socket.send(JSON.stringify({ ...JSON.parse(data), name: 'simulated lamp-bridge' }));
        return;
      }
      socket.send(data);
    });
  });
  const tool = await stagePublisher(Number(process.env.MIRROR_TEST_PORT) || 8797);
  const ana = { id: 'ana', name: 'Ana', at: [0.9, 1.1, 200], pose: 'stand', colour: '#b5653f' };
  const ben = { id: 'ben', name: 'Ben', at: [1.5, 0.9, 230], pose: 'drink', colour: '#46607a' };
  try {
    tool.publish({ scene: 'party', playing: false, people: [ana, ben], lines: [] });
    await page.goto('/');
    const canvas = page.locator('#stage');
    await expect(canvas).toHaveAttribute('data-stage-people', '2', { timeout: 60000 });
    tool.publish({ scene: 'party', playing: false, people: [ana, { ...ben, speaking: true, look: 'ana' }], lines: ['Ben says: Cheers, everyone!'] });
    tool.publish({ scene: 'party', playing: false, people: [ben], lines: [] });
    await expect(canvas).toHaveAttribute('data-stage-people', '1', { timeout: 30000 });
    expect(errors).toEqual([]);
  } finally {
    tool.close();
  }
});
