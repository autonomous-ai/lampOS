// A link that drops AFTER the lamp has taken a move must not play it a second time: only a move the lamp has not taken is sent again.
// The lamp here is the SDK's fake, left to finish a move when the test says (autoDone: false), with its connections dropped as a lost Wi-Fi does.
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fitted, lampMove, made } from '../src/lamp/motion.ts';
import { TODAY } from '../src/lamp/body.ts';

const sdk = await import(new URL('../../sdk/js/src/index.js', import.meta.url).href);
const { FakeLamp } = await import(new URL('../../sdk/js/src/testing.js', import.meta.url).href);

let fake: any, folder: string, served: any, base: string;
const draft = { parts: [{ keys: [{ at: 1, pitch: 6 }, { at: 2, pitch: -4 }] }, { hold: 0.5 }] };
const file = () => lampMove(fitted(made(draft as never).motion!, TODAY).motion, 'drop');
const post = (body: unknown) => fetch(`${base}/api/play`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

before(async () => {
  fake = await FakeLamp.start({ code: '12345678', grants: ['body'], autoDone: false });
  folder = mkdtempSync(join(tmpdir(), 'school-drop-'));
  await sdk.Lamp.pair(fake.code, fake.host, { pin: fake.pin, port: fake.port, name: 'lamp-school', keyring: new sdk.Keyring(folder) });
  process.env.LAMP_SCHOOL_LAMP = folder;
  const { serve } = await import('../server/index.ts');
  served = await serve({ port: 0, agent: () => () => ({ done: Promise.resolve(), stop() {} }) });
  base = `http://127.0.0.1:${served.port}`;
});
after(async () => {
  await served?.close();
  await fake?.stop();
  delete process.env.LAMP_SCHOOL_LAMP;
  rmSync(folder, { recursive: true, force: true });
});

test('the link drops after the lamp took the move: the page has its ok and the move is not sent again', async () => {
  const answer = await post(file());
  assert.equal(answer.status, 200, await answer.clone().text());
  assert.equal(fake.asked('move').length, 1, 'the lamp took it once');
  fake.drop();                       // the link is gone with the move taken and not finished
  await wait(600);
  assert.equal(fake.asked('move').length, 1, 'no second play of a move the lamp had taken');
});

test('the next move after a drop is sent, on a new link', async () => {
  const answer = await post(file());
  assert.equal(answer.status, 200, await answer.clone().text());
  assert.equal(fake.asked('move').length, 2);
});
