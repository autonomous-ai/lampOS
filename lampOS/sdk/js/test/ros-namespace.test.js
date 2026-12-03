// Programs' own topics on the fake's bus, as the door keeps them (nine's rule, 3 Dec, for #9543, points 1-11): demo/ is every bus connection's,
// app/<id>/ only its own pairing's; listed while advertised or while a latest one keeps a value; ros/Json, ids from 1000; 16 KB a message.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { Timeout, UnknownTopic } from '../src/ros/index.js';
import * as wire from '../src/ros/wire.js';
import { FakeLamp } from '../src/testing.js';
import { MOST_PROGRAM_MESSAGE_BYTES } from '../src/ros/fake.js';

async function start(t) {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  const open = [];
  t.after(async () => { for (const ros of open) await ros.close(); });
  // Each a pairing of its own: the newest the fake made is this one's (`client`, the id its app/<id>/ is named by).
  const pairing = async () => { const ros = await fake.connectRos(); open.push(ros); ros.client = [...fake.clients.keys()].at(-1); return ros; };
  return { fake, pairing };
}
const clientOf = (fake, ros) => ros.client;
const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 10 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };
const listed = (ros, topic) => ros.topics().some((x) => x.topic === topic);
const said = (ros, pattern) => ros.statuses().some((x) => pattern.test(x.text));

// A raw bus connection on a pairing of its own: every frame the fake sends it.
async function raw(fake) {
  const lamp = await fake.connect();
  const { ws } = lamp;
  ws.removeAllListeners('message');
  const frames = [];
  ws.on('message', (data, isBinary) => frames.push(isBinary ? wire.serverBinary(data) : JSON.parse(data.toString())));
  ws.send(JSON.stringify({ id: 90, op: 'ros' }));
  await until(() => frames.some((f) => f.op === 'advertiseServices'), 'the bus described');
  const channels = () => frames.filter((f) => f.op === 'advertise').flatMap((f) => f.channels);
  return { ws, frames, channels };
}

test('point 1: a second pairing reads back a demo/ topic; app/<id>/ is hidden from another pairing; nobody writes another\'s app/', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  const b = await pairing();
  const mine = `app/${clientOf(fake, a)}/count`;
  assert.notEqual(clientOf(fake, a), clientOf(fake, b));
  a.publish('demo/count', { n: 1 }, { latest: true });
  a.publish(mine, { n: 2 }, { latest: true });
  await a.flush();
  await until(() => listed(b, 'demo/count') && listed(a, mine), 'both told');
  assert.deepEqual(await b.latest('demo/count'), { n: 1 }, 'the other pairing reads demo/ back');
  assert.deepEqual(await a.latest(mine), { n: 2 }, 'its own app/<id>/ is the pairing\'s');
  assert.equal(listed(b, mine), false, 'not listed to another pairing');
  await assert.rejects(b.latest(mine, { timeout: 200 }), UnknownTopic);
  b.publish(mine, { n: 3 });
  await b.flush();
  await until(() => said(b, /^app\/c_\w+\/count: a client may publish only under app\/c_\w+\/ or demo\//), 'refused with a status');
  assert.deepEqual(fake.ros.heard(mine), [{ n: 2 }], 'another pairing\'s write never reaches the bus');
  assert.equal(b.closed, false, 'the connection stays');
});

test('point 2: listed from the advertise, before any message; an event topic goes with its last advertiser', async (t) => {
  const { fake } = await start(t);
  const a = await raw(fake);
  const b = await raw(fake);
  const reader = await raw(fake);
  a.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 1, topic: 'demo/ping' }])));
  await until(() => reader.channels().some((c) => c.topic === 'demo/ping'), 'listed to a reader before any message');
  const id = reader.channels().find((c) => c.topic === 'demo/ping').id;
  b.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 5, topic: 'demo/ping' }])));
  await sleep(50);
  a.ws.send(JSON.stringify(wire.clientUnadvertise([1])));
  await sleep(100);
  assert.equal(reader.frames.some((f) => f.op === 'unadvertise' && f.channelIds.includes(id)), false, 'still advertised by the second');
  b.ws.close();
  await until(() => reader.frames.some((f) => f.op === 'unadvertise' && f.channelIds.includes(id)), 'gone with its last advertiser');
  assert.equal(fake.ros.channels.has('demo/ping'), false);
});

test('point 2: a latest topic with a value stays after its advertiser leaves, until the value expires', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  const b = await pairing();
  a.publish('demo/mood', { word: 'calm' }, { latest: true });
  await a.flush();
  await until(() => fake.ros.heard('demo/mood').length === 1, 'heard');
  await a.close();
  await sleep(100);
  assert.equal(listed(b, 'demo/mood'), true, 'kept after its advertiser left');
  assert.deepEqual(await b.latest('demo/mood'), { word: 'calm' });
  fake.ros.expire('demo/mood');
  await until(() => !listed(b, 'demo/mood'), 'gone when the value expires');
});

test('point 2: a latest topic a lamp-side program published is listed to every pairing with nobody advertising it', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  fake.ros.addTopic('demo/weather', 'json', 'latest', { sky: 'clear' });
  await until(() => listed(a, 'demo/weather'), 'listed');
  assert.deepEqual(await a.latest('demo/weather'), { sky: 'clear' });
  const b = await pairing();
  assert.deepEqual(await b.latest('demo/weather'), { sky: 'clear' }, 'a pairing that came later');
});

test('point 3: kind as the bus declares it, else the first advertiser\'s (none: event); schemaName ros/Json, never the client\'s; json', async (t) => {
  const { fake } = await start(t);
  const a = await raw(fake);
  const b = await raw(fake);
  a.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 1, topic: 'demo/first', schemaName: 'my_pkg/Count', kind: 'latest' }, { id: 2, topic: 'demo/plain' }])));
  await until(() => b.channels().some((c) => c.topic === 'demo/plain'), 'told');
  const first = b.channels().find((c) => c.topic === 'demo/first');
  assert.equal(first.lamp_kind, 'latest');
  assert.equal(first.schemaName, 'ros/Json', 'the client\'s own schemaName is not carried');
  assert.equal(first.encoding, 'json');
  assert.equal(b.channels().find((c) => c.topic === 'demo/plain').lamp_kind, 'event', 'none said: event');
  b.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 7, topic: 'demo/first', kind: undefined }])));
  await sleep(100);
  assert.equal(fake.ros.channels.get('demo/first').kind, 'latest', 'a later advertiser does not change it');
  fake.ros.addTopic('demo/declared', 'lamp_msgs/Air', 'latest', null);
  a.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 3, topic: 'demo/declared' }])));
  await sleep(100);
  const declared = b.channels().find((c) => c.topic === 'demo/declared');
  assert.equal(declared.lamp_kind, 'latest', 'the bus\'s declared kind, not the advertiser\'s');
  assert.equal(declared.schemaName, 'lamp_msgs/Air', 'the bus\'s declared type');
});

test('point 4: a connection sees its own topics at once, app/<id>/ included', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  const mine = `app/${clientOf(fake, a)}/x`;
  a.publish(mine, { n: 1 });
  a.publish('demo/x', { n: 1 });
  await a.flush();
  await until(() => listed(a, mine) && listed(a, 'demo/x'), 'its own topics listed to it');
});

test('point 5: latest gives the kept value first, then updates; event only what comes after; subscribing before the first message works', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  const b = await pairing();
  a.publish('demo/news', { n: 0 });
  a.publish('demo/level', { n: 0 }, { latest: true });
  await a.flush();
  await until(() => listed(b, 'demo/news') && listed(b, 'demo/level'), 'listed');
  await until(() => fake.ros.heard('demo/news').length === 1, 'the old event went by');
  const news = await b.listen('demo/news', { timeout: 300 });
  const level = await b.listen('demo/level', { timeout: 1000 });
  assert.deepEqual((await level.next()).value, { n: 0 }, 'the kept value first');
  await assert.rejects(news.next(), Timeout, 'an event before the subscribe is not given');
  a.publish('demo/news', { n: 1 });
  a.publish('demo/level', { n: 1 }, { latest: true });
  assert.deepEqual((await news.next()).value, { n: 1 });
  assert.deepEqual((await level.next()).value, { n: 1 });
  // Subscribed before any message: the advertise alone lists it.
  const raw1 = await raw(fake);
  raw1.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 1, topic: 'demo/soon' }])));
  await until(() => listed(b, 'demo/soon'), 'listed before a message');
  const soon = await b.listen('demo/soon', { timeout: 1000 });
  await until(() => [...fake.ros.sessions.values()].some((s) => [...s.subs.values()].includes('demo/soon')), 'subscribed');
  raw1.ws.send(wire.clientMessageData(1, '{"first":true}'));
  assert.deepEqual((await soon.next()).value, { first: true });
});

test('point 6: no rate cap and no repeat for a reader: every message once, in order', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  const b = await pairing();
  a.publish('demo/burst', { i: -1 });
  await a.flush();
  await until(() => listed(b, 'demo/burst'), 'listed');
  const got = [];
  const sub = await b.subscribe('demo/burst', (m) => got.push(m.i));
  await until(() => [...fake.ros.sessions.values()].some((s) => [...s.subs.values()].includes('demo/burst')), 'subscribed');
  for (let i = 0; i < 50; i += 1) a.publish('demo/burst', { i });
  await a.flush();
  await until(() => got.length >= 50, 'fifty');
  await sleep(200);
  assert.deepEqual(got, [...Array(50).keys()]);
  sub.close();
});

test('point 7: a program topic\'s channel id is 1000 or more, the same in every frame to a connection', async (t) => {
  const { fake } = await start(t);
  const a = await raw(fake);
  const b = await raw(fake);
  a.ws.send(JSON.stringify(wire.clientAdvertise([{ id: 1, topic: 'demo/a' }, { id: 2, topic: 'demo/b' }])));
  await until(() => b.channels().filter((c) => c.topic.startsWith('demo/')).length === 2, 'told');
  const ids = b.channels().filter((c) => c.topic.startsWith('demo/')).map((c) => c.id);
  assert.ok(ids.every((id) => id >= 1000), String(ids));
  assert.ok(b.channels().filter((c) => !c.topic.startsWith('demo/')).every((c) => c.id < 1000), 'the lamp\'s own topics are not in that range');
  const late = await raw(fake);
  assert.deepEqual(late.channels().filter((c) => c.topic.startsWith('demo/')).map((c) => c.id).sort(), [...ids].sort());
});

test('points 8 and 11: private hides nothing and drops no kept value', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  a.publish('demo/count', { n: 4 }, { latest: true });
  await a.flush();
  await until(() => fake.ros.heard('demo/count').length === 1, 'heard');
  fake.setPrivate(true);
  const b = await pairing();
  assert.equal(listed(b, 'demo/count'), true);
  assert.deepEqual(await b.latest('demo/count'), { n: 4 });
});

test('point 9: a message on demo/ or app/<id>/ is at most 16384 bytes; larger is refused with a status, the connection stays', async (t) => {
  const { fake, pairing } = await start(t);
  const a = await pairing();
  const fits = { s: 'x'.repeat(MOST_PROGRAM_MESSAGE_BYTES - 8) };       // {"s":"..."} is 8 bytes more than its text
  assert.equal(Buffer.byteLength(JSON.stringify(fits)), MOST_PROGRAM_MESSAGE_BYTES);
  const big = { s: 'x'.repeat(MOST_PROGRAM_MESSAGE_BYTES) };
  a.publish('demo/big', fits);
  // The client says it before sending (sim-2's run of sync9: the door's refusal names no topic, so the CLI printed "sent").
  assert.throws(() => a.publish('demo/big', big), (e) => e instanceof RangeError && e.message === 'demo/big: a message of 16392 bytes: 16384 at most on demo/ and app/ topics');
  assert.throws(() => a.publish(`app/${clientOf(fake, a)}/big`, big), RangeError);
  // The fake refuses one sent anyway (a raw frame, as an older client would) in the door's own words, which name no topic.
  a.write(wire.clientMessageData(a.publishing.get('demo/big'), JSON.stringify(big)));
  a.publish('demo/big', { s: 'after' });
  await a.flush();
  await until(() => fake.ros.heard('demo/big').length === 2, 'the two that fit');
  assert.deepEqual(fake.ros.heard('demo/big').map((m) => m.s.length), [MOST_PROGRAM_MESSAGE_BYTES - 8, 5]);
  assert.deepEqual(fake.ros.heard(`app/${clientOf(fake, a)}/big`), []);
  await until(() => a.statuses().some((s) => s.text === 'a message of 16392 bytes: 16384 at most'), 'the door\'s words');
  assert.equal(a.closed, false);
});
