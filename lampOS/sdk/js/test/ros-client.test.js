// `lampos/ros` (src/ros/): the kit's Python library as a Promise API, against the fake lamp's kit-style bridge.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

async function start(t, options) {
  const fake = await FakeLamp.start(options);
  const ros = await fake.connectRos();
  t.after(async () => { await ros.close(); await fake.stop(); });
  return { fake, ros };
}
const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 10 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };

// The protocol never confirms a subscribe: a test waits until the fake's bridge holds it before publishing.
const subscribed = (fake, n = 1) => until(() => [...fake.ros.sessions.values()].reduce((sum, x) => sum + x.subs.size, 0) >= n, 'the subscription reached the bridge');

test('topics() and services() list what the lamp has, sorted, with each topic\'s type', async (t) => {
  const { ros } = await start(t);
  const topics = ros.topics();
  assert.deepEqual(topics.find((x) => x.topic === 'light/state'), { topic: 'light/state', type: 'lamp_msgs/Light' });
  assert.deepEqual(topics.map((x) => x.topic), topics.map((x) => x.topic).sort());
  assert.ok(ros.services().includes('voice/say'));
  assert.equal(ros.serverInfo.capabilities.includes('clientPublish'), true);
});

test('latest() gives a latest topic\'s kept value, null for an event topic, UnknownTopic for no such topic', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.publish('room/presence', { people: 2 });
  assert.deepEqual(await ros.latest('room/presence'), { people: 2 });
  assert.deepEqual(await ros.latest('room/presence'), { people: 2 }, 'asked again');
  assert.equal(await ros.latest('voice/said'), null);
  await assert.rejects(ros.latest('room/presense', { timeout: 100 }), (e) => e instanceof UnknownTopic && /did you mean 'room\/presence'/.test(e.why));
  fake.ros.addTopic('demo/nothing', 'json', 'latest');
  assert.equal(await ros.latest('demo/nothing', { timeout: 200 }), null, 'a latest topic with nothing kept yet');
});

test('listen() gives the kept value first for a latest topic, then what comes, in order; close() lets go', async (t) => {
  const { fake, ros } = await start(t);
  const listener = await ros.listen('room/presence');
  const first = await listener.next();
  assert.deepEqual(first.value, { someone: true, nobody_s: 0, by: 'face' });
  fake.ros.publish('room/presence', { people: 1 });
  fake.ros.publish('room/presence', { people: 2 });
  assert.deepEqual((await listener.next()).value, { people: 1 });
  assert.deepEqual((await listener.next()).value, { people: 2 });
  listener.close();
  assert.deepEqual(await listener.next(), { done: true, value: undefined });
});

test('for await ... break ends the listening and the wire subscription', async (t) => {
  const { fake, ros } = await start(t);
  const seen = [];
  const listener = await ros.listen('voice/said');
  subscribed(fake).then(() => { fake.ros.publish('voice/said', { text: 'a' }); fake.ros.publish('voice/said', { text: 'b' }); });
  for await (const message of listener) { seen.push(message.text); if (seen.length === 2) break; }
  assert.deepEqual(seen, ['a', 'b']);
  await until(() => ![...fake.ros.sessions.values()].some((s) => s.subs.size > 0), 'the subscription is let go');
});

test('listen() with seconds ends by itself; with timeout it raises Timeout when nothing comes', async (t) => {
  const { ros } = await start(t);
  const ends = await ros.listen('voice/said', { seconds: 0.15 });
  assert.deepEqual(await ends.next(), { done: true, value: undefined });
  const quiet = await ros.listen('voice/said', { timeout: 100 });
  await assert.rejects(quiet.next(), Timeout);
  quiet.close();
});

test('a topic not there yet is waited for, and an unknown one with a timeout is UnknownTopic', async (t) => {
  const { fake, ros } = await start(t);
  await assert.rejects(ros.listen('demo/later/x', { timeout: 80 }), UnknownTopic);
  const waiting = await ros.listen('demo/later/x');
  const next = waiting.next();
  await sleep(40);
  fake.ros.addTopic('demo/later/x', 'json', 'event');
  await subscribed(fake);
  fake.ros.publish('demo/later/x', { n: 7 });
  assert.deepEqual((await next).value, { n: 7 });
  waiting.close();
});

test('listen() on a name no topic can have is a RangeError at once', async (t) => {
  const { ros } = await start(t);
  await assert.rejects(ros.listen('Bad Topic'), RangeError);
  await assert.rejects(ros.listen(5), TypeError);
});

test('subscribe() calls fn for each message in order, survives a throw, and close() stops it', async (t) => {
  const { fake, ros } = await start(t);
  const got = [];
  const originalError = console.error;
  const logged = [];
  console.error = (...a) => logged.push(a.join(' '));
  t.after(() => { console.error = originalError; });
  const sub = await ros.subscribe('voice/said', (m) => { got.push(m.text); if (m.text === 'b') throw new Error('mine'); });
  await subscribed(fake);
  for (const text of ['a', 'b', 'c']) fake.ros.publish('voice/said', { text });
  await until(() => got.length === 3, 'three messages');
  assert.deepEqual(got, ['a', 'b', 'c']);
  assert.match(logged[0], /your function for voice\/said threw/);
  await sub.close();
  fake.ros.publish('voice/said', { text: 'd' });
  await sleep(60);
  assert.equal(got.length, 3);
  await assert.rejects(ros.subscribe('voice/said', 'nope'), TypeError);
});

test('a slow reader drops the oldest, and counts them', async (t) => {
  const { fake, ros } = await start(t);
  const listener = await ros.listen('voice/said', { queueSize: 3 });
  await subscribed(fake);
  for (let i = 0; i < 10; i += 1) fake.ros.publish('voice/said', { i });
  await until(() => listener.dropped === 7, 'seven dropped');
  assert.deepEqual([(await listener.next()).value.i, (await listener.next()).value.i, (await listener.next()).value.i], [7, 8, 9]);
  listener.close();
});

test('publish() queues in order; flush() waits; the topic is on the bus; latest keeps its newest', async (t) => {
  const { fake, ros } = await start(t);
  ros.publish('demo/count', { n: 1 }, { latest: true });
  ros.publish('demo/count', { n: 2 }, { latest: true });
  await ros.flush();
  await until(() => fake.ros.heard('demo/count').length === 2, 'both heard');
  assert.deepEqual(fake.ros.heard('demo/count'), [{ n: 1 }, { n: 2 }]);
  const other = await fake.connectRos();
  t.after(() => other.close());
  assert.deepEqual(await other.latest('demo/count'), { n: 2 });
  assert.throws(() => ros.publish('demo/count', { n: 3 }), /as a latest topic/);
  assert.throws(() => ros.publish('Bad/Topic', {}), RangeError);
  assert.throws(() => ros.publish('app/x/latest', {}), /is not a topic/);
  assert.throws(() => ros.publish('app/y', 1n), TypeError);
});

test('a publish the bridge refuses comes back as a status, and is never published', async (t) => {
  const { fake, ros } = await start(t);
  ros.publish('body/joint_states', { name: [], position: [] });
  await ros.flush();
  await until(() => ros.statuses().length > 0, 'a status');
  assert.match(ros.statuses()[0].text, /a client may publish only under app\/c_\w+\/ or demo\//);
  assert.deepEqual(fake.ros.heard('body/joint_states'), []);
});

test('light/request is read as the door reads it: the flat colour and level fail the call with its words, the nested light is sent', async (t) => {
  // The Reviewer's HOLD on #9546: the fake once answered any light request, so a fake-only run passed the flat form the lamp refuses.
  const { ros } = await start(t);
  for (const [request, words] of [
    [{ colour: 'warm', level: 1, for_ms: 500 }, 'light is {on, colour, level}'],
    [{ light: { on: false, colour: 'warm' } }, 'a light is asked for with a colour and a level, and lapses by itself'],
    [{ light: { on: true, level: 2 } }, 'light.colour is one of the ten colours'],
  ]) {
    await assert.rejects(ros.call('light/request', request), (e) => e instanceof ServiceError && e.why === words);
  }
  assert.deepEqual(await ros.call('light/request', { light: { on: true, colour: 'warm', level: 1 }, for_ms: 500 }), { sent: true });
  assert.deepEqual(await ros.call('light/request', { pixels: [[255, 128, 0]] }), { sent: true });
});

test('call() returns the reply; a failure is ServiceError; an unknown service is UnknownService; a slow one Timeout', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.service('voice/say', (r) => ({ outcome: 'spoken', text: r.text }));
  fake.ros.service('body/mood', () => { throw new Error('refused: out of reach'); });
  fake.ros.service('think/fast', () => new Promise((resolve) => setTimeout(() => resolve({ answer: 'late' }), 400)));
  assert.deepEqual(await ros.call('voice/say', { text: 'Hello' }), { outcome: 'spoken', text: 'Hello' });
  assert.deepEqual(await ros.call('dev/echo', { a: 1 }), { a: 1 });
  await assert.rejects(ros.call('body/mood', { gesture: 'nod' }), (e) => e instanceof ServiceError && e.why === 'refused: out of reach');
  await assert.rejects(ros.call('voice/sai'), (e) => e instanceof UnknownService && /did you mean 'voice\/say'/.test(e.why));
  await assert.rejects(ros.call('think/fast', { prompt: 'x' }, { timeout: 80 }), Timeout);
  await assert.rejects(ros.call('voice/say', 'text'), TypeError);
  assert.deepEqual(fake.ros.calls('voice/say'), [{ text: 'Hello' }]);
});

test('calls in flight each get their own reply', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.service('dev/echo', async (r) => { await sleep(r.wait); return r; });
  const [a, b] = await Promise.all([ros.call('dev/echo', { wait: 60, n: 'a' }), ros.call('dev/echo', { wait: 5, n: 'b' })]);
  assert.equal(a.n, 'a');
  assert.equal(b.n, 'b');
});

test('when the connection ends, a call, a listener and the next call say NotConnected', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.service('think/slow', () => new Promise(() => {}));
  const hanging = ros.call('think/slow', { task: 'x' });
  const listener = await ros.listen('voice/said');
  const listening = listener.next();
  fake.drop?.();
  fake.wss.clients.forEach((ws) => ws.terminate());
  await assert.rejects(hanging, NotConnected);
  await assert.rejects(listening, NotConnected);
  assert.throws(() => ros.topics(), NotConnected);
  await assert.rejects(ros.call('dev/echo'), NotConnected);
});

test('the control protocol still works on a plain connection beside, and ros.close() ends the ros one', async (t) => {
  const { fake, ros } = await start(t, { grants: ['light', 'speak', 'bus'] });
  const plain = await fake.connect();
  await plain.say('hello');
  assert.deepEqual(fake.asked('say'), [{ text: 'hello' }]);
  await ros.close();
  assert.throws(() => ros.topics(), NotConnected);
});
