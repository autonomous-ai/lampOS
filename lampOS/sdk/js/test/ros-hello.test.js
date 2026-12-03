// examples/ros-hello (the JavaScript twin of sdk/examples/ros-hello), against the fake lamp's bus with a body behind body/mood: a nod and a glow when
// someone is back after a minute, one goodbye with a look after a long sitting, and the quiet in between.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { run } from '../examples/ros-hello/src/app.js';
import { FakeLamp } from '../src/testing.js';

const until = async (check, what, ms = 5000) => { for (let i = 0; i < ms / 10 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };

const LIMITS = {
  joints: [
    { name: 'base_yaw', min: 1564, max: 2524, home: 2044 }, { name: 'shoulder', min: 1628, max: 3061, folded: 2048, stand: 2641 },
    { name: 'elbow', min: 1628, max: 2999, folded: 2048, stand: 2579 }, { name: 'head_roll', min: 2046, max: 2048, home: 2047 },
    { name: 'head_pitch', min: 1864, max: 2029, home: 2014 },
  ],
  speed: 300.0, acceleration: 1800.0, force: 600, heat_stop: 69, stands: true,
};
const STANDING = { name: ['base_yaw', 'shoulder', 'elbow', 'head_roll', 'head_pitch'], position: [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393], velocity: [], effort: [], commanded: [] };

// A lamp: a body that plays a gesture or a move (began, over), a clock, the voice, and the room; what the program asked of it is kept.
async function lamp(t) {
  const fake = await FakeLamp.start();
  const bus = fake.ros;
  const said = [];
  const asked = [];
  bus.addTopic('room/stood_up', 'lamp_msgs/StoodUp', 'event');
  bus.addTopic('body/gesture', 'lamp_msgs/BodyGesture', 'event');
  bus.addTopic('body/limits', 'lamp_msgs/BodyLimits', 'latest', LIMITS);
  bus.addTopic('expression/state', 'lamp_msgs/ExpressionState', 'latest', { stamp: { clock_id: 'boot-1203', at_us: 5_000_000_000, seq: 1 }, enabled: true, behaviours: ['breathing'], missing: [], warnings: [], body: true });
  bus.channels.get('body/joint_states').kept = STANDING;
  const tell = (event) => bus.publish('body/gesture', event);
  bus.service('voice/say', (request) => { said.push(request); return { outcome: 'spoken' }; });
  bus.service('body/mood', (request) => {
    asked.push(request);
    const name = request.gesture ?? request.move?.name;
    (async () => { await sleep(10); tell({ name: 'idle', state: 'began' }); tell({ name, state: 'began' }); await sleep(10); tell({ name, state: 'over' }); })();
    return { sent: true };
  });
  const ros = await fake.connectRos();
  const stop = new AbortController();
  const logged = [];
  const running = run(ros, { signal: stop.signal, goodbyeEveryS: 3600, log: (...line) => logged.push(line.join(' ')) });
  t.after(async () => { stop.abort(); await running.catch(() => {}); await ros.close(); await fake.stop(); });
  await until(() => bus.sessions.size && [...bus.sessions.values()].every((s) => s.subs.size >= 2), 'both topics subscribed');
  return {
    said, logged, fake,
    nods: () => asked.filter((r) => r.gesture === 'nod'),
    moves: () => asked.filter((r) => r.move && typeof r.move === 'object'),
    lights: () => bus.heard('light/request'),
    present: (someone, nobodyS = 0, by = 'face') => bus.publish('room/presence', { someone, nobody_s: nobodyS, by }),
    stoodUp: (sittingS, side = 'left') => bus.publish('room/stood_up', { sitting_s: sittingS, side }),
  };
}

test('back after a minute the lamp nods, as a skill, with a warm glow', async (t) => {
  const room = await lamp(t);
  room.present(false, 90);
  room.present(true);
  await until(() => room.nods().length, 'a nod');
  assert.deepEqual([room.nods()[0].source, room.nods()[0].priority], ['skill:ros-hello', 'skill']);
  await until(() => room.lights().length, 'the glow');
  assert.equal(room.lights()[0].light.colour, 'warm');
  assert.equal(room.lights()[0].light.level, 3);
  await until(() => room.logged.some((l) => /welcome back, after 90 s away/.test(l)), 'said');
});

test('back after a short while, or never away: no nod', async (t) => {
  const room = await lamp(t);
  room.present(false, 20);
  room.present(true);
  room.present(true);
  room.present(true);
  await sleep(300);
  assert.deepEqual(room.nods(), []);
});

test('one nod for one return', async (t) => {
  const room = await lamp(t);
  room.present(false, 120);
  room.present(true);
  room.present(true);
  await until(() => room.nods().length, 'a nod');
  await sleep(300);
  assert.equal(room.nods().length, 1);
});

test('someone seen only by sound is not "back": no nod', async (t) => {
  const room = await lamp(t);
  room.present(false, 120);
  room.present(true, 0, 'sound');
  await sleep(300);
  assert.deepEqual(room.nods(), []);
});

test('a long sitting ends with a look and one quiet goodbye', async (t) => {
  const room = await lamp(t);
  room.stoodUp(45 * 60, 'left');
  await until(() => room.said.length && room.moves().length, 'goodbye and look');
  assert.deepEqual(room.said, [{ text: 'See you later.', exact: true, quiet: true, expires_in_ms: 8000 }]);
  const move = room.moves()[0];
  assert.deepEqual([move.source, move.priority], ['skill:ros-hello', 'skill']);
  assert.ok(move.move.frames[1][2] < 0, 'toward the left');
});

test('the right side looks right', async (t) => {
  const room = await lamp(t);
  room.stoodUp(45 * 60, 'right');
  await until(() => room.moves().length, 'a look');
  assert.ok(room.moves()[0].move.frames[1][2] > 0);
});

test('a short sitting says nothing, and one goodbye in the hours between', async (t) => {
  const room = await lamp(t);
  room.stoodUp(10 * 60);
  await sleep(300);
  assert.deepEqual([room.said, room.moves()], [[], []]);
  room.stoodUp(45 * 60);
  await until(() => room.said.length, 'a goodbye');
  room.stoodUp(90 * 60);
  await sleep(400);
  assert.equal(room.said.length, 1);
});

test('a voice that fails is said, and the look still plays', async (t) => {
  const room = await lamp(t);
  room.fake.ros.service('voice/say', () => { throw new Error('the voice is off'); });
  room.stoodUp(45 * 60);
  await until(() => room.logged.some((l) => l.startsWith('See you later.')), 'goodbye said');
  assert.match(room.logged.find((l) => l.startsWith('See you later.')), /"outcome":"not said","why":"the voice is off"/);
  await until(() => room.moves().length, 'the look');
});

test('a refused nod is said, not thrown', async (t) => {
  const room = await lamp(t);
  room.fake.ros.service('body/mood', () => { throw new Error('refused: someone is talking to the lamp'); });
  room.present(false, 90);
  room.present(true);
  await until(() => room.logged.some((l) => /^no nod: /.test(l)), 'the refusal said');
});
