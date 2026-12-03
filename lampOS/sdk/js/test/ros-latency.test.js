// The latency probe (src/ros/latency.js, examples/ros-latency.js): against the fake door the table has its shape, each measure its boundaries and
// min <= median <= max; the numbers themselves are not asserted (a real lamp's are the point).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { format, measure } from '../src/ros/latency.js';
import { FakeLamp } from '../src/testing.js';

test('measure() gives each measure of the five, from its own boundary, and format() prints them', async (t) => {
  const fake = await FakeLamp.start({ ros: { streams: { 'body/joint_states': 50, 'room/presence': 20 } } });
  t.after(() => fake.stop());
  fake.ros.service('light/request', () => ({}));
  const { Keyring } = await import('../src/keys.js');
  const { Lamp } = await import('../src/client.js');
  const { mkdtempSync, rmSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const folder = mkdtempSync(join(tmpdir(), 'lampos-latency-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const keyring = new Keyring(folder);
  await Lamp.pair(fake.code, fake.host, { pin: fake.pin, port: fake.port, keyring });
  const result = await measure({ connect: { keyring }, runs: 3, seconds: 0.4, rateRuns: 2 });
  const names = result.rows.map((r) => r.name);
  for (const name of ['connect: open to ok', 'connect: ros to ok', 'connect: ok to serverInfo', 'first message: room/presence', 'first message: body/joint_states',
    'rate: room/presence', 'rate: body/joint_states', 'largest gap: body/joint_states', 'call: body/gaze', 'call: light/request', 'publish to read: demo/ping']) {
    assert.ok(names.includes(name), `${name} in ${names}`);
  }
  assert.ok(!names.includes('call: voice/say'), 'voice/say only with speak');
  for (const r of result.rows) {
    assert.ok(r.boundary.length > 10, r.name);
    assert.ok(['ms', 'Hz'].includes(r.unit), r.name);
    assert.equal(r.n + r.missed >= 2, true, `${r.name} ran`);
    if (r.n) assert.ok(r.min <= r.median && r.median <= r.max, r.name);
  }
  const info = result.rows.find((r) => r.name === 'connect: ok to serverInfo');
  assert.equal(info.n, 3, 'a serverInfo time for every connection');
  const rate = result.rows.find((r) => r.name === 'rate: body/joint_states');
  assert.ok(rate.median > 20 && rate.median < 80, `about 50 Hz: ${rate.median}`);
  assert.equal(fake.ros.calls('voice/say').length, 0, 'nothing audible');
  const text = format(result);
  assert.match(text, /^measure +min +median +max +unit +runs/);
  assert.match(text, /boundaries:/);
  assert.match(text, /connect: open to ok:/);
});

test('with speak, voice/say is called too; a topic or service the lamp lacks is skipped and said', async (t) => {
  const fake = await FakeLamp.start({ ros: { services: ['voice/say'] } });
  t.after(() => fake.stop());
  const { Keyring } = await import('../src/keys.js');
  const { Lamp } = await import('../src/client.js');
  const { mkdtempSync, rmSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const folder = mkdtempSync(join(tmpdir(), 'lampos-latency-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const keyring = new Keyring(folder);
  await Lamp.pair(fake.code, fake.host, { pin: fake.pin, port: fake.port, keyring });
  const result = await measure({ connect: { keyring }, runs: 2, seconds: 0.2, rateRuns: 1, speak: true, topics: ['room/presence', 'nope/topic'] });
  assert.ok(result.rows.some((r) => r.name === 'call: voice/say'));
  assert.equal(fake.ros.calls('voice/say').length, 2);
  assert.ok(result.skipped.some((s) => /nope\/topic: not on this lamp's bus/.test(s)));
  assert.ok(result.skipped.some((s) => /body\/gaze: not a service/.test(s)));
});
