import { expect, test } from '@playwright/test';

// Real Mirror link protocol with the scripted-room contract. The fake bridge
// still provides the live model and the normal topics.
test('the simulator drives the player, goals and shots through one socket', async ({ page }) => {
  const calls: object[] = [];
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  const moment = {
    name: 'desk-greeter', title: 'Desk greeter', lasts: 36, promise: 'Welcome a visitor.',
    steps: [{ at: 2, shot: 'visit' }, { at: 26, shot: 'hero' }], goals: [{ say: 'Turn to Mai' }],
  };
  let scene = 'open-office';
  let playing = false, paused = false, speed = 1;
  await page.routeWebSocket('**/*', socket => {
    const server = socket.connectToServer();
    const channels = ['sim/scene', 'sim/stage'];
    const subs = new Map<number,number>();
    function frame(channel: number, message: object) {
      if (!subs.has(channel)) return;
      const head = Buffer.alloc(13);
      head[0] = 1;
      head.writeUInt32LE(subs.get(channel)!, 1);
      socket.send(Buffer.concat([head, Buffer.from(JSON.stringify(message))]));
    }
    const file = () => ({ scene: 1, name: scene, moments: [moment] });
    const stage = () => ({
      scene, moment: playing ? moment.name : null, playing, paused, elapsed_s: playing ? 12 : 0, duration_s: 36,
      speed, shot: playing ? 'visit' : 'hero', caption: playing ? 'Mai · Hello!' : '',
      people: playing ? [{id: 'mai', at: [-0.45, -1.05, 9], pose: 'wave', speaking: true}] : [],
      goals: [{ say: 'Turn to Mai', status: playing ? 'met' : 'pending' }],
    });
    server.onMessage(data => {
      if (typeof data === 'string') {
        const op = JSON.parse(data);
        if (op.op === 'serverInfo') op.name = 'simulated lamp-bridge';
        if (op.op === 'advertise') op.channels.push(...channels.map((topic, i) => ({
          id: 8000 + i, topic, encoding: 'json', schemaName: 'json',
        })));
        if (op.op === 'advertiseServices') op.services.push(...['sim/scene','sim/play'].map((name,i) => ({ id: 9000+i, name })));
        socket.send(JSON.stringify(op));
      } else socket.send(data);
    });
    socket.onMessage(data => {
      if (typeof data === 'string') {
        const op = JSON.parse(data);
        if (op.op === 'subscribe') {
          for (const {id, channelId} of op.subscriptions) {
            if (channelId < 8000) continue;
            subs.set(channelId, id);
            frame(channelId, channelId === 8000 ? file() : stage());
          }
          op.subscriptions = op.subscriptions.filter((sub: {channelId: number}) => sub.channelId < 8000);
          server.send(JSON.stringify(op));
          return;
        }
      } else if (data[0] === 2 && data.readUInt32LE(1) >= 9000) {
        const request = JSON.parse(data.subarray(13 + data.readUInt32LE(9)).toString());
        calls.push(request);
        if (request.scene) {
          scene = request.scene;
          playing = paused = false;
          frame(8000, file());
        }
        if (request.moment) { playing = true; paused = false; }
        if (request.pause !== undefined) paused = request.pause;
        if (request.speed) speed = request.speed;
        const head = Buffer.from(data.subarray(0, 13));
        head[0] = 3;
        head.writeUInt32LE(0, 9);
        socket.send(Buffer.concat([head, Buffer.from(JSON.stringify(Object.keys(request).length ? stage() : file()))]));
        frame(8001, stage());
        return;
      }
      server.send(data);
    });
  });
  await page.goto('/?quality=low');
  await expect(page.locator('#stage')).toHaveAttribute('data-quality','low');
  await expect(page.locator('#promise')).toHaveText(moment.promise, { timeout: 30_000 });
  await expect(page.locator('#ticks i')).toHaveCount(2);
  await page.selectOption('#speed', '4');
  await page.click('#play');
  await expect(page.locator('#goals [data-status=met]')).toContainText('Turn to Mai');
  await expect(page.locator('#people')).toHaveText('People 1');
  await expect(page.locator('#elapsed')).toHaveText('0:12');
  await expect(page.locator('#play')).toHaveText('Pause');
  await page.click('#play');
  await expect(page.locator('#play')).toHaveText('Resume');
  await page.keyboard.press('Space');
  await expect(page.locator('#play')).toHaveText('Pause');
  await page.keyboard.press('r');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('[data-place=meeting-room]')).toHaveAttribute('aria-pressed','true');
  await expect(page.locator('#play')).toHaveText('Play');
  expect(calls.filter(x => Object.keys(x).length)).toEqual([
    {moment:'desk-greeter',speed:4}, {pause:true}, {pause:false}, {moment:'desk-greeter',speed:4}, {scene:'meeting-room'},
  ]);
  expect(errors).toEqual([]);
});
