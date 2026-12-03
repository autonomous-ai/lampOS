// A lamp beside the page: with LAMP_SCHOOL_LAMP set, a move the page plays (POST /api/play) and a try the lamp makes in a chat are played on
// that lamp through the SDK, and a kept move is written as the lamp's own file where LAMP_SCHOOL_EXPORTS is set. The lamp here is the SDK's fake.
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { CLIPS, fitted, lampMove, made } from '../src/lamp/motion.ts';
import { TODAY } from '../src/lamp/body.ts';
import type { Health } from '../src/lamp/wire.ts';

const sdk = await import(new URL('../../sdk/js/src/index.js', import.meta.url).href);
const { FakeLamp } = await import(new URL('../../sdk/js/src/testing.js', import.meta.url).href);

let fake: any, folder: string, exportsDir: string, served: any, base: string;
const draft = { parts: [{ keys: [{ at: 1, pitch: 6 }, { at: 2, pitch: -4 }] }, { hold: 0.5 }] };

before(async () => {
  fake = await FakeLamp.start({ code: '12345678', grants: ['body', 'light'] });
  folder = mkdtempSync(join(tmpdir(), 'school-lamp-'));
  exportsDir = mkdtempSync(join(tmpdir(), 'school-exports-'));
  await sdk.Lamp.pair(fake.code, fake.host, { pin: fake.pin, port: fake.port, name: 'lamp-school', keyring: new sdk.Keyring(folder) });
  process.env.LAMP_SCHOOL_LAMP = folder;
  process.env.LAMP_SCHOOL_EXPORTS = exportsDir;
  const { serve } = await import('../server/index.ts');
  served = await serve({ port: 0, agent: () => () => ({ done: Promise.resolve(), stop() {} }) });
  base = `http://127.0.0.1:${served.port}`;
});
after(async () => {
  await served?.close();
  await fake?.stop();
  delete process.env.LAMP_SCHOOL_LAMP;
  delete process.env.LAMP_SCHOOL_EXPORTS;
  rmSync(folder, { recursive: true, force: true });
  rmSync(exportsDir, { recursive: true, force: true });
});

const post = (path: string, body: unknown) => fetch(base + path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });

test('health says a lamp is beside the page', async () => {
  const health = (await (await fetch(`${base}/api/health`)).json()) as Health;
  assert.equal(health.lamp, true);
});

test('a move the page plays reaches the lamp with the same frames', async () => {
  const { motion } = made(draft as never);
  assert.ok(motion);
  const file = lampMove(fitted(motion, TODAY).motion, 'peek');
  const answer = await post('/api/play', file);
  assert.equal(answer.status, 200, await answer.clone().text());
  const asked = fake.asked('move');
  assert.equal(asked.length, 1);
  assert.equal(asked[0].step_ms, file.step_ms);
  assert.deepEqual(asked[0].frames, file.frames);
});

test('a move the lamp\'s checks would refuse is said, and nothing is sent', async () => {
  const before = fake.asked('move').length;
  const answer = await post('/api/play', { name: 'bad', step_ms: 40, frames: [[0, 0, 0, 0, 0], [9000, 0, 0, 0, 0]] });
  assert.equal(answer.status, 409);
  assert.match(((await answer.json()) as { error: string }).error, /./);
  assert.equal(fake.asked('move').length, before);
  assert.equal((await post('/api/play', 'nope')).status, 400);
});

test('a lamp\'s own gesture is played under a name the lamp takes', async () => {
  const clip = CLIPS.nod ?? Object.values(CLIPS)[0];
  assert.ok(clip);
  const file = lampMove({ fps: clip.hz, frames: clip.frames, light: [], sounds: [] } as never, 'nod');
  assert.match(file.name, /^[a-z0-9_-]{1,32}$/);
});

test('a kept move is written as the lamp\'s own file under the exports', async () => {
  const { keepFile } = await import('../server/lamp.ts');
  const { motion } = made(draft as never);
  const file = lampMove(fitted(motion!, TODAY).motion, 'big_peek');
  const at = keepFile(file);
  assert.ok(at);
  assert.deepEqual(readdirSync(exportsDir), ['big_peek.json']);
  assert.deepEqual(JSON.parse(readFileSync(at!, 'utf8')), file);
  assert.equal(keepFile({ ...file, name: '../escape' }), null, 'no path is made of a name');
});

test('two moves in a row both reach the lamp, one after the other', async () => {
  const { motion } = made(draft as never);
  const file = lampMove(fitted(motion!, TODAY).motion, 'twice');
  const before = fake.asked('move').length;
  const [one, two] = await Promise.all([post('/api/play', file), post('/api/play', file)]);
  assert.equal(one.status, 200);
  assert.equal(two.status, 200);
  for (let i = 0; i < 40 && fake.asked('move').length < before + 2; i += 1) await new Promise((r) => setTimeout(r, 25));
  assert.equal(fake.asked('move').length, before + 2);
});
