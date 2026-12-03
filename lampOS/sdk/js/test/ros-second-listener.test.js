// A listener that joins a topic another listener already holds: a latest topic gives it the kept value first, as it gave the first one
// (the Reviewer's HOLD on #9545, item 1); an event topic replays nothing old.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { Timeout } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

async function start(t) {
  const fake = await FakeLamp.start();
  const ros = await fake.connectRos();
  t.after(async () => { await ros.close(); await fake.stop(); });
  return { fake, ros };
}
const subscribed = async (fake) => {
  for (let i = 0; i < 300 && ![...fake.ros.sessions.values()].some((x) => x.subs.size > 0); i += 1) await sleep(10);
};

test('two listeners on one latest topic both get the kept value first', async (t) => {
  const { ros } = await start(t);
  const a = await ros.listen('room/presence', { timeout: 1000 });
  const first = (await a.next()).value;
  assert.deepEqual(first, { someone: true, nobody_s: 0, by: 'face' });
  const b = await ros.listen('room/presence', { timeout: 1000 });
  assert.deepEqual((await b.next()).value, first, 'the second listener gets the kept value too');
  await a.return(); await b.return();
});

test('a second listener on a latest topic then gets what comes, once, in order', async (t) => {
  const { fake, ros } = await start(t);
  const a = await ros.listen('room/presence', { timeout: 1000 });
  await a.next();
  const b = await ros.listen('room/presence', { timeout: 1000 });
  await b.next();
  fake.ros.publish('room/presence', { someone: false, nobody_s: 5, by: 'face' });
  assert.deepEqual((await a.next()).value.nobody_s, 5);
  assert.deepEqual((await b.next()).value.nobody_s, 5);
  await assert.rejects(b.next(), Timeout, 'nothing else: the kept value is not given twice');
});

test('a second listener on an event topic gets no old event', async (t) => {
  const { fake, ros } = await start(t);
  const a = await ros.listen('voice/heard', { timeout: 300 });
  await subscribed(fake);
  fake.ros.publish('voice/heard', { text: 'old' });
  assert.deepEqual((await a.next()).value, { text: 'old' });
  const b = await ros.listen('voice/heard', { timeout: 300 });
  await assert.rejects(b.next(), Timeout, 'an old event is not replayed');
  fake.ros.publish('voice/heard', { text: 'new' });
  assert.deepEqual((await a.next()).value, { text: 'new' });
  await a.return();
});

test('a latest topic that goes and comes back empty gives a new listener nothing old (the Reviewer\'s second HOLD on #9545)', async (t) => {
  const { fake, ros } = await start(t);
  const until = async (check, what) => { for (let i = 0; i < 300 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };
  fake.ros.addTopic('demo/reborn', 'json', 'latest', { generation: 'old' });
  const a = await ros.listen('demo/reborn', { timeout: 300 });
  assert.deepEqual((await a.next()).value, { generation: 'old' });
  fake.ros.expire('demo/reborn');
  await until(() => !ros.topics().some((x) => x.topic === 'demo/reborn'), 'gone');
  fake.ros.addTopic('demo/reborn', 'json', 'latest');
  await until(() => [...fake.ros.sessions.values()].some((s) => [...s.subs.values()].includes('demo/reborn')), 'subscribed again');
  assert.equal(fake.ros.channels.get('demo/reborn').kept, null);
  const b = await ros.listen('demo/reborn', { timeout: 300 });
  await assert.rejects(b.next(), Timeout, 'the old generation\'s value is not given');
  fake.ros.publish('demo/reborn', { generation: 'new' });
  assert.deepEqual((await b.next()).value, { generation: 'new' });
  assert.deepEqual((await a.next()).value, { generation: 'new' }, 'the first listener follows the topic back');
  const c = await ros.listen('demo/reborn', { timeout: 300 });
  assert.deepEqual((await c.next()).value, { generation: 'new' }, 'the new generation\'s kept value is given');
  await a.return(); await b.return(); await c.return();
});
