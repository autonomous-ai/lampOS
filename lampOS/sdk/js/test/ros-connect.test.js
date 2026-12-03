// connect() is ready on serverInfo and the first advertise; the services come in their own frame, which a lamp may send empty, late, or
// (a door with no service granted, before it always sent one) never.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { UnknownService } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

async function start(t, ros) {
  const fake = await FakeLamp.start({ ros });
  const begun = performance.now();
  const bus = await fake.connectRos();
  const took = performance.now() - begun;
  t.after(async () => { await bus.close(); await fake.stop(); });
  return { fake, bus, took };
}

test('the fake offers its services in an advertiseServices frame on every connection, an empty one when it has none', async (t) => {
  const { bus } = await start(t, { services: [] });
  assert.equal(bus.offered, true, 'the empty frame came');
  assert.deepEqual(bus.services(), []);
  assert.ok(bus.topics().length > 0);
});

test('an empty advertiseServices: ready at once, and a call to a service there is not fails at once', async (t) => {
  const { bus, took } = await start(t, { services: [] });
  assert.ok(took < 4000, `connect took ${took.toFixed(0)} ms (the wait for a frame that never comes ends at 5 s)`);
  const begun = performance.now();
  await assert.rejects(bus.call('voice/say', { text: 'hi' }), UnknownService);
  assert.ok(performance.now() - begun < 1500, 'no waiting for services already offered (that wait is 2 s)');
});

test('no advertiseServices at all: connect waits for it only a moment; a call waits for it a moment, then UnknownService', async (t) => {
  const { bus, took } = await start(t, { offerServices: false });
  assert.ok(took >= 240, `connect took ${took.toFixed(0)} ms: it gives the services 250 ms`);
  assert.ok(took < 4000, `connect took ${took.toFixed(0)} ms (the wait for a frame that never comes ends at 5 s)`);
  assert.deepEqual(bus.services(), []);
  assert.ok(bus.topics().length > 0);
  const begun = performance.now();
  await assert.rejects(bus.call('voice/say', { text: 'hi' }, { timeout: 300 }), UnknownService);
  const waited = performance.now() - begun;
  assert.ok(waited >= 250 && waited < 1800, `waited ${waited.toFixed(0)} ms (no more than the call's timeout)`);
});

test('services that come late: a call made before them waits and is answered', async (t) => {
  const { fake, bus } = await start(t, { offerServices: false });
  const answer = bus.call('voice/say', { text: 'hi' });
  setTimeout(() => fake.ros.offerServices(), 100);
  assert.deepEqual(await answer, { outcome: 'spoken' });
  assert.ok(bus.services().includes('voice/say'));
});

test('services sent just after the topics are there when connect() returns', async (t) => {
  const fake = await FakeLamp.start({ ros: { offerServices: false } });
  const attach = fake.ros.attach.bind(fake.ros);
  fake.ros.attach = (ws) => { attach(ws); setTimeout(() => fake.ros.offerServices(), 50); };
  const bus = await fake.connectRos();
  t.after(async () => { await bus.close(); await fake.stop(); });
  assert.ok(bus.services().includes('voice/say'), 'services() is whole at once');
});

test('a call waiting for services ends when the connection does', async (t) => {
  const { bus } = await start(t, { offerServices: false });
  const answer = bus.call('voice/say', { text: 'hi' });
  await bus.close();
  await assert.rejects(answer, (e) => e.name === 'NotConnected');
});
