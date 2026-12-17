import { expect, test } from '@playwright/test';

test('the morning person loads only for a requested moment', async ({ page }) => {
  const errors: string[] = [];
  const entries = new Set<string>();
  const assets: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('request', request => {
    const path = new URL(request.url()).pathname;
    if (path.endsWith('/mirror.js')) entries.add(request.url());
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
  expect(entries.size).toBe(1);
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

test('on a simulator the robot sees the room through its head camera, until the camera is turned off', async ({ page }) => {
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
  await page.locator('#devices [data-device="camera"]').click();
  await expect(canvas).toHaveAttribute('data-head-camera', 'off');
  const frames = Number(await canvas.getAttribute('data-head-frames'));
  await page.waitForTimeout(1500);
  expect(Number(await canvas.getAttribute('data-head-frames'))).toBe(frames);
});
