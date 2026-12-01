// The room drawn from a MuJoCo body's frames (examples/twin/world.js): what a frame means, what changes, and a socket that retries quietly.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { connectWorld, diffRoom, parseFrame, roomFraming } from '../examples/twin/world.js';

const frame = (extra = {}) => JSON.stringify({ v: 1, t: 1, person: { x: 0.6, z: 0.9, yaw: 200, height: 1.7 }, objects: [{ id: 'cup', kind: 'cylinder', size: [0.08, 0.1, 0.08], x: 0.2, y: 0, z: 0.3, yaw: 0, color: '#c0a080' }], ...extra });

test('a frame becomes a person and objects, and anything odd is left out', () => {
  const room = parseFrame(frame());
  assert.deepEqual(room.person, { x: 0.6, z: 0.9, yaw: 200, height: 1.7 });
  assert.equal(room.objects[0].id, 'cup');
  assert.equal(parseFrame(frame({ person: null })).person, null, 'no person is none');
  assert.equal(parseFrame('not json'), null);
  assert.equal(parseFrame(JSON.stringify({ v: 2 })), null, 'another version is not read');
  assert.equal(parseFrame(JSON.stringify({ v: 1, objects: [{ id: 'x', kind: 'cone' }, { kind: 'box' }, null] })).objects.length, 0);
  const far = parseFrame(frame({ person: { x: 1e9, z: NaN, yaw: 'up', height: 99 } })).person;
  assert.equal(far.x, 10); assert.equal(far.z, 0); assert.equal(far.height, 2.5);
  assert.equal(parseFrame(frame({ objects: [{ id: 'a', kind: 'box', color: 'red' }] })).objects[0].color, '#b8a58c', 'a bad colour gets the plain one');
  const many = parseFrame(frame({ objects: Array.from({ length: 100 }, (_, i) => ({ id: `o${i}`, kind: 'box' })) }));
  assert.equal(many.objects.length, 24, 'a flood of objects is cut');
});

test('a still room has no changes, a moved object only moves, a gone one is removed', () => {
  const a = parseFrame(frame());
  assert.deepEqual(diffRoom(a, parseFrame(frame())), { add: [], move: [], remove: [] });
  const moved = parseFrame(frame({ objects: [{ ...a.objects[0], x: 0.3 }] }));
  assert.deepEqual(diffRoom(a, moved).move.map((o) => o.id), ['cup']);
  assert.equal(diffRoom(a, moved).add.length, 0);
  assert.deepEqual(diffRoom(a, parseFrame(frame({ objects: [] }))).remove, ['cup']);
  assert.equal(diffRoom(null, a).add.length, 1, 'the first frame adds everything');
});

test('the socket gives the newest frames, retries slowly and quietly, and stops when told', () => {
  const sockets = []; const timers = [];
  class Fake { constructor(url) { this.url = url; sockets.push(this); } close() { this.closed = true; } }
  const got = [];
  const link = connectWorld('ws://x/world.ws', (f) => got.push(f), { WebSocketImpl: Fake, later: (fn, ms) => { timers.push({ fn, ms }); return timers.length; }, wait: [10, 20] });
  sockets[0].onmessage({ data: frame() }); sockets[0].onmessage({ data: 'junk' });
  assert.equal(got.length, 1, 'junk is dropped');
  sockets[0].onclose(); assert.equal(timers[0].ms, 10);
  timers[0].fn(); sockets[1].onclose(); assert.equal(timers[1].ms, 20, 'the wait grows');
  sockets[1].onclose(); assert.equal(timers[2].ms, 20, 'and stops growing');
  timers[2].fn(); sockets[2].onopen(); sockets[2].onclose(); assert.equal(timers[3].ms, 10, 'a good connect resets it');
  link.stop(); timers[3].fn();
  assert.equal(sockets.length, 3, 'stopped means no new socket');
});

test('the two lines mujoco_body.py really sent are read: no person, then a person at 0.55, 1.6', () => {
  const objects = '"objects":[{"id":"desk","kind":"box","size":[1.2,0.04,0.7],"x":-0.0,"y":-0.02,"z":0.1,"yaw":0.0,"color":"#8c613d"},{"id":"mug","kind":"cylinder","size":[0.08,0.1,0.08],"x":-0.3,"y":0.05,"z":0.22,"yaw":0.0,"color":"#3373b3"},{"id":"book","kind":"box","size":[0.22,0.04,0.3],"x":0.32,"y":0.02,"z":0.15,"yaw":14.9,"color":"#b33333"}]';
  const before = parseFrame(`{"v":1,"t":0,"person":null,${objects},"screen":{"on":false}}`);
  const after = parseFrame(`{"v":1,"t":1000,"person":{"x":0.55,"z":1.6,"yaw":199.0,"height":1.56},${objects},"screen":{"on":false}}`);
  assert.equal(before.person, null);
  assert.deepEqual(after.person, { x: 0.55, z: 1.6, yaw: 199, height: 1.56 });
  assert.deepEqual(after.objects.map((o) => o.id), ['desk', 'mug', 'book']);
  assert.deepEqual(diffRoom(before, after), { add: [], move: [], remove: [] }, 'the person alone arriving changes no object');
});

test('the camera is moved back and aside only when a person is in the room, and never closer than it was', () => {
  assert.equal(roomFraming({ lampAt: [0, 0.1, 0], now: 0.6, person: null }), null);
  const framing = roomFraming({ lampAt: [0, 0.1, 0], now: 0.6, person: { x: 0.55, z: 1.6, yaw: 199, height: 1.56 } });
  assert.ok(framing.distance > 0.6, 'further back');
  assert.ok(framing.target[2] > 0.5 && framing.target[2] < 1.6, 'looking between them');
  assert.ok(Math.abs(framing.away[0] * 0.55 + framing.away[2] * 1.6) < 1e-6, 'sideways to the line from the lamp to the person');
  assert.ok(framing.away[1] > 0, 'a little above');
  assert.equal(roomFraming({ lampAt: [0, 0.1, 0], now: 9, person: { x: 0.2, z: 0.3, height: 1.5 } }).distance, 9, 'never closer');
});
