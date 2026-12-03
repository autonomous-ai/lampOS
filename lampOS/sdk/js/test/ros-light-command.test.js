// light/request on the fake bus is a COMMAND topic (docs/ros-door.md, "One command topic"): a client may advertise and publish it, it is not listed or
// readable, and a publish on it is the fake lamp's `light` op, refused as the op is with an error status (the connection staying), and what the
// ring then shows is on light/drawn.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { UnknownTopic } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

const CLOCK = 5_000_000_000;
const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 10 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };
const claim = (colour, level, ms, extra = {}, source = 'skill:test') => ({
  claim: { source, priority: 'skill', clock_id: 'boot-1203', until_us: CLOCK + ms * 1000 },
  light: { on: true, colour, level },
  ...extra,
});

async function start(t, options = {}) {
  const fake = await FakeLamp.start(options);
  fake.ros.addTopic('expression/state', 'lamp_msgs/ExpressionState', 'latest', { stamp: { clock_id: 'boot-1203', at_us: CLOCK } });
  const ros = await fake.connectRos();
  t.after(async () => { await ros.close(); await fake.stop(); });
  return { fake, ros };
}
const said = (ros) => ros.statuses().map((s) => s.text);

test('light/request is not a listed or readable topic, yet a client may publish on it', async (t) => {
  const { fake, ros } = await start(t);
  assert.ok(!ros.topics().some((x) => x.topic === 'light/request'));
  await assert.rejects(ros.listen('light/request', { timeout: 60 }), UnknownTopic);
  ros.publish('light/request', claim('green', 4, 5000));
  await ros.flush();
  await until(() => fake.asked('light').length === 1, 'the light op');
  assert.deepEqual(said(ros), []);
  assert.ok(!ros.topics().some((x) => x.topic === 'light/request'), 'still not listed once published');
});

test('a claim is the light op: colour, level, pattern and for_ms from the lamp\'s clock, and the ring says it on light/drawn', async (t) => {
  const { fake, ros } = await start(t);
  const drawn = await ros.listen('light/drawn');
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'orange', level: 2 }, 'the ring\'s kept light comes first');
  await until(() => [...fake.ros.sessions.values()].some((s) => s.subs.size), 'subscribed');
  ros.publish('light/request', claim('purple', 3, 5000, { pattern: 'breathe' }));
  await ros.flush();
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'purple', level: 3 });
  assert.deepEqual(fake.asked('light'), [{ colour: 'purple', level: 3, for_ms: 5000, pattern: 'breathe', id: null }].map(({ id, ...rest }) => rest));
  assert.equal(fake.lightState().shows.colour, 'purple');
  drawn.close();
});

test('for_ms is at most 30 s, and a claim already past gives the ring back to the person\'s light', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.addTopic('light/state', 'lamp_msgs/Light', 'latest', { on: true, colour: 'warm', level: 3 });
  const drawn = await ros.listen('light/drawn');
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'orange', level: 2 }, 'the ring\'s kept light comes first');
  await until(() => [...fake.ros.sessions.values()].some((s) => s.subs.size), 'subscribed');
  ros.publish('light/request', claim('red', 5, 600_000));
  await until(() => fake.asked('light').length === 1, 'asked');
  assert.equal(fake.asked('light')[0].for_ms, 30_000);
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'red', level: 5 });
  ros.publish('light/request', claim('red', 5, -1000));       // until_us in the past: given back
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'warm', level: 3 });
  assert.equal(fake.asked('light').length, 1, 'a give-back asks nothing of the ring');
  drawn.close();
});

test('an off light gives the claim back, as the door does: the ring shows the person\'s light again, never a dark ring', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.addTopic('light/state', 'lamp_msgs/Light', 'latest', { on: true, colour: 'warm', level: 3 });
  const drawn = await ros.listen('light/drawn');
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'orange', level: 2 }, 'the ring\'s kept light comes first');
  await until(() => [...fake.ros.sessions.values()].some((s) => s.subs.size), 'subscribed');
  ros.publish('light/request', claim('red', 5, 5000));
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'red', level: 5 });
  ros.publish('light/request', { ...claim('red', 5, 5000), light: { on: false, colour: 'red', level: 5 } });
  assert.deepEqual((await drawn.next()).value, { on: true, colour: 'warm', level: 3 });
  assert.equal(fake.asked('light').length, 1, 'a give-back asks nothing of the ring');
  assert.deepEqual(said(ros), []);
  drawn.close();
});

test('a private lamp refuses the claim with a status frame, and the connection stays', async (t) => {
  const { fake, ros } = await start(t);
  fake.setPrivate(true);
  ros.publish('light/request', claim('green', 4, 5000));
  await ros.flush();
  await until(() => said(ros).length === 1, 'a status');
  assert.equal(said(ros)[0], 'light/request: the lamp is private');
  assert.equal(ros.statuses()[0].level, 2);
  assert.deepEqual(fake.asked('light'), [], 'never put on the ring');
  assert.deepEqual(await ros.call('dev/echo', { still: 'here' }), { still: 'here' });
  fake.setPrivate(false);
  ros.publish('light/request', claim('green', 4, 5000));
  await ros.flush();
  await until(() => fake.asked('light').length === 1, 'taken once the lamp is not private');
  assert.equal(said(ros).length, 1, 'no second refusal');
});

test('asleep, a refusal queued for light, no light grant and a pattern under its least level are each a status', async (t) => {
  const { fake, ros } = await start(t);
  fake.state.lamp.asleep = true;
  ros.publish('light/request', claim('blue', 2, 5000));
  await until(() => said(ros).length === 1, 'asleep');
  assert.equal(said(ros)[0], 'light/request: the lamp is asleep');
  fake.state.lamp.asleep = false;
  fake.refuseNext('light', 'rate', 'too many lights too fast');
  ros.publish('light/request', claim('blue', 2, 5000));
  await until(() => said(ros).length === 2, 'rate');
  assert.equal(said(ros)[1], 'light/request: too many lights too fast');
  ros.publish('light/request', claim('blue', 1, 5000, { pattern: 'pulse' }));
  await until(() => said(ros).length === 3, 'the pattern');
  assert.match(said(ros)[2], /^light\/request: .+/);
  ros.publish('light/request', { claim: { source: 'skill:test' } });
  await until(() => said(ros).length === 4, 'a malformed claim');
  assert.match(said(ros)[3], /a claim .* and a light/);
  assert.deepEqual(fake.asked('light'), []);
  assert.deepEqual(await ros.call('dev/echo', { n: 1 }), { n: 1 });
});

test('a computer without the light grant is refused its claim as the op is', async (t) => {
  const { fake, ros } = await start(t, { grants: ['bus', 'speak'] });
  ros.publish('light/request', claim('green', 4, 5000));
  await until(() => said(ros).length === 1, 'no grant');
  assert.match(said(ros)[0], /^light\/request: .*light/);
  assert.deepEqual(fake.asked('light'), []);
});

test('ros.light() works through the command: it is taken, drawn, and given back', async (t) => {
  const { fake, ros } = await start(t);
  const glow = await ros.light('cyan', 2, { seconds: 5, wait: false });
  await until(() => fake.asked('light').length >= 1, 'asked');
  assert.equal(fake.asked('light')[0].colour, 'cyan');
  await glow.release();
  assert.deepEqual(said(ros), []);
});
