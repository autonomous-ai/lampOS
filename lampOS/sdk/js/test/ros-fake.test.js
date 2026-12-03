// The fake lamp's kit-style bus bridge (src/ros/fake.js): after a paired hello and op `ros`, the connection speaks Foxglove v1. A raw
// connection stands in for the client (the JS client, T10, comes later): the SDK's own Lamp does the pairing hello, then its socket is
// taken over.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as wire from '../src/ros/wire.js';
import { FakeLamp } from '../src/testing.js';

async function rosConnection(fake) {
  const lamp = await fake.connect();
  const ws = lamp.ws;
  ws.removeAllListeners('message');
  const frames = [];
  const waiters = [];
  const take = () => { for (const w of [...waiters]) if (w.check()) { waiters.splice(waiters.indexOf(w), 1); w.resolve(); } };
  ws.on('message', (data, isBinary) => {
    frames.push(isBinary ? wire.serverBinary(data) : JSON.parse(data.toString()));
    take();
  });
  const until = (check) => (check() ? Promise.resolve() : new Promise((resolve) => waiters.push({ check, resolve })));
  const reply = new Promise((resolve) => ws.once('message', (data) => resolve(JSON.parse(data.toString()))));
  ws.send(JSON.stringify({ id: 90, op: 'ros' }));
  return { lamp, ws, frames, until, reply: await reply };
}
const sentAs = (type) => (frame) => frame.op === type;

test('op ros answers ok, then the connection tells serverInfo, the lamp\'s channels and its services', async (t) => {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  const c = await rosConnection(fake);
  assert.equal(c.reply.re, 90);
  assert.equal(c.reply.ok, true);
  assert.equal(c.reply.ros.protocol, wire.SUBPROTOCOL);
  await c.until(() => c.frames.some(sentAs('advertiseServices')));
  const info = c.frames.find(sentAs('serverInfo'));
  assert.deepEqual(info.capabilities, ['clientPublish', 'services']);
  const topics = c.frames.find(sentAs('advertise')).channels.map((ch) => ch.topic);
  for (const topic of ['body/joint_states', 'light/state', 'room/presence', 'voice/said']) assert.ok(topics.includes(topic), topic);
  assert.equal(c.frames.find(sentAs('advertise')).channels.find((ch) => ch.topic === 'light/state').lamp_kind, 'latest');
  const services = c.frames.find(sentAs('advertiseServices')).services.map((s) => s.name);
  assert.ok(services.includes('voice/say') && services.includes('dev/echo'));
});

test('ros before hello is refused', async (t) => {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  const { WebSocket } = await import('../src/ws.js');
  const raw = new WebSocket(`wss://${fake.host}:${fake.port}`, { rejectUnauthorized: false });
  await new Promise((resolve) => raw.once('message', resolve));      // welcome
  const answer = new Promise((resolve) => raw.once('message', (d) => resolve(JSON.parse(d.toString()))));
  raw.send(JSON.stringify({ id: 1, op: 'ros' }));
  const refusal = await answer;
  assert.equal(refusal.ok, false);
  assert.equal(refusal.error?.code ?? refusal.code, 'no_hello', JSON.stringify(refusal));
  raw.close();
});

test('a latest topic\'s kept value comes first on subscribe; an event topic\'s does not; later messages follow', async (t) => {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  const c = await rosConnection(fake);
  await c.until(() => c.frames.some(sentAs('advertiseServices')));
  const id = (topic) => c.frames.find(sentAs('advertise')).channels.find((ch) => ch.topic === topic).id;
  fake.ros.publish('room/presence', { people: 2 });
  c.ws.send(JSON.stringify(wire.subscribe([{ id: 1, channelId: id('room/presence') }, { id: 2, channelId: id('voice/said') }])));
  await c.until(() => c.frames.some((f) => f.kind === 'message'));
  const kept = c.frames.filter((f) => f.kind === 'message');
  assert.equal(kept.length, 1, 'only the latest topic has a kept value');
  assert.equal(kept[0].subscription, 1);
  assert.deepEqual(JSON.parse(kept[0].payload.toString()), { people: 2 });
  assert.ok(kept[0].atNs > 1_700_000_000n * 1_000_000_000n, 'the time is ns since 1970');
  fake.ros.publish('voice/said', { text: 'hi', finished: true });
  fake.ros.publish('room/presence', { people: 3 });
  await c.until(() => c.frames.filter((f) => f.kind === 'message').length === 3);
  const later = c.frames.filter((f) => f.kind === 'message').slice(1).map((f) => [f.subscription, JSON.parse(f.payload.toString())]);
  assert.deepEqual(later, [[2, { text: 'hi', finished: true }], [1, { people: 3 }]]);
  // Unsubscribed, nothing more comes.
  c.ws.send(JSON.stringify(wire.unsubscribe([1])));
  c.ws.send(JSON.stringify(wire.subscribe([{ id: 3, channelId: 9999 }])));
  await c.until(() => c.frames.some(sentAs('status')));
  assert.match(c.frames.find(sentAs('status')).message, /there is no channel 9999/);
  fake.ros.publish('room/presence', { people: 4 });
  fake.ros.publish('voice/said', { text: 'again', finished: true });
  await c.until(() => c.frames.filter((f) => f.kind === 'message').length === 4);
  assert.equal(c.frames.filter((f) => f.kind === 'message' && f.subscription === 1).length, 2, 'no message after unsubscribe');
});

test('a service call answers its reply; a thrown error and an unknown service are serviceCallFailure; the fake records the calls', async (t) => {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  fake.ros.service('voice/say', (request) => ({ outcome: 'spoken', said: request.text }));
  fake.ros.service('body/mood', () => { throw new Error('refused: out of reach'); });
  const c = await rosConnection(fake);
  await c.until(() => c.frames.some(sentAs('advertiseServices')));
  const idOf = (name) => c.frames.find(sentAs('advertiseServices')).services.find((s) => s.name === name).id;
  c.ws.send(wire.serviceCallRequest(idOf('voice/say'), 1, '{"text":"hello"}'));
  c.ws.send(wire.serviceCallRequest(idOf('body/mood'), 2, '{"gesture":"nod"}'));
  c.ws.send(wire.serviceCallRequest(777, 3, '{}'));
  await c.until(() => c.frames.filter((f) => f.kind === 'response' || f.op === 'serviceCallFailure').length === 3);
  const response = c.frames.find((f) => f.kind === 'response');
  assert.equal(response.call, 1);
  assert.deepEqual(JSON.parse(response.payload.toString()), { outcome: 'spoken', said: 'hello' });
  const failures = c.frames.filter(sentAs('serviceCallFailure'));
  assert.deepEqual(failures.map((f) => [f.callId, f.message]).sort((a, b) => a[0] - b[0]), [[2, 'refused: out of reach'], [3, 'there is no service 777']]);
  assert.deepEqual(fake.ros.calls('voice/say'), [{ text: 'hello' }]);
  assert.deepEqual(fake.ros.calls('body/mood'), [{ gesture: 'nod' }]);
});

test('a client may advertise and publish only under its own app/<id>/ or demo/; its topic is listed, kept and heard by others', async (t) => {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  const c = await rosConnection(fake);
  await c.until(() => c.frames.some(sentAs('advertiseServices')));
  c.ws.send(JSON.stringify(wire.clientAdvertise([
    { id: 1, topic: 'body/joint_states', kind: 'latest' },
    { id: 2, topic: 'voice/said' },
    { id: 3, topic: 'demo/hello/count', kind: 'latest' },
    { id: 4, topic: '../x' },
  ])));
  await c.until(() => c.frames.filter(sentAs('status')).length === 3);
  assert.match(c.frames.filter(sentAs('status'))[0].message, /^body\/joint_states: a client may publish only under app\/c_\w+\/ or demo\//);
  c.ws.send(wire.clientMessageData(3, '{"n":1}'));
  c.ws.send(wire.clientMessageData(1, '{"n":99}'));        // a channel that was refused is not advertised
  c.ws.send(wire.clientMessageData(3, 'not json'));
  await c.until(() => c.frames.filter(sentAs('status')).length === 5);
  const said = c.frames.filter(sentAs('status')).slice(3).map((f) => f.message);
  assert.equal(said.length, 2);
  assert.ok(said.some((m) => /channel 1 was not advertised/.test(m)));
  assert.ok(said.some((m) => /not JSON/.test(m)));
  assert.deepEqual(fake.ros.heard('demo/hello/count'), [{ n: 1 }]);
  assert.deepEqual(fake.ros.heard('body/joint_states'), []);
  // The topic is on the bus now: advertised to the session, kept for a later subscriber.
  const channel = c.frames.filter(sentAs('advertise')).flatMap((f) => f.channels).find((ch) => ch.topic === 'demo/hello/count');
  assert.equal(channel.lamp_kind, 'latest');
  c.ws.send(JSON.stringify(wire.subscribe([{ id: 7, channelId: channel.id }])));
  await c.until(() => c.frames.some((f) => f.kind === 'message' && f.subscription === 7));
  assert.deepEqual(JSON.parse(c.frames.find((f) => f.subscription === 7).payload.toString()), { n: 1 });
});

test('the control protocol is untouched: a plain connection still works beside a ros one', async (t) => {
  const fake = await FakeLamp.start({ grants: ['light', 'speak', 'bus'] });
  t.after(() => fake.stop());
  const c = await rosConnection(fake);
  const plain = await fake.connect();
  await plain.say('hello');
  assert.deepEqual(fake.asked('say'), [{ text: 'hello' }]);
  assert.equal(c.ws.readyState, 1);
});

test('op ros needs the bus grant: a computer paired without it is refused no_grant, and the control protocol goes on', async (t) => {
  const fake = await FakeLamp.start({ grants: ['light', 'speak'] });
  t.after(() => fake.stop());
  const lamp = await fake.connect();
  await assert.rejects(lamp.send(lamp.nextId++, 'ros', {}), (error) => error.code === 'no_grant');
  await lamp.say('still works');
  assert.deepEqual(fake.asked('say'), [{ text: 'still works' }]);
  const { connect } = await import('../src/ros/index.js');
  const second = await fake.connect();
  await assert.rejects(connect(second), (error) => error.code === 'no_grant');
});
