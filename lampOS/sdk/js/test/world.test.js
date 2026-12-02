// The room drawn from a MuJoCo body's frames (examples/twin/world.js): what a frame means, what changes, and a socket that retries quietly.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as THREE from '../examples/twin/vendor/three/three.module.min.js';
import { connectWorld, coverFit, createWorld, diffRoom, parseFrame, facing, mirrorFeed, startWallCamera, turnToward, walkPose, toScene } from '../examples/twin/world.js';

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

test('a point in the lamp-base frame is drawn where the lamp\'s front is: in front is +x of the scene, the lamp\'s right is +z', () => {
  assert.deepEqual(toScene({ x: 0.55, y: 0, z: 1.6, yaw: 199 }), { x: 1.6, y: 0, z: 0.55, yaw: -199 });
  assert.equal(toScene({}).x, 0);
});

test('the browser camera on the wall: asked for once, drawn and sent as JPEGs, and Stop gives the camera back and puts the plain wall back', async () => {
  const stopped = []; const drawn = []; const sent = []; let timers = 0; const calls = [];
  const stream = { getTracks: () => [{ stop: () => stopped.push('track') }] };
  const doc = { createElement: (tag) => (tag === 'video' ? { play: async () => {} } : { getContext: () => ({ drawImage: () => calls.push('draw') }), toBlob: (cb) => cb(Buffer.from('jpeg')) }) };
  const room = { show: (c) => drawn.push(c), hideScreen: () => drawn.push('plain') };
  const asked = [];
  const wall = await startWallCamera({ mediaDevices: { getUserMedia: async (o) => { asked.push(o); return stream; } }, room, send: (b) => sent.push(b), document: doc, later: () => { timers++; return 1; } });
  assert.equal(asked.length, 1); assert.equal(asked[0].audio, false);
  assert.equal(calls.length, 1); assert.equal(sent.length, 1); assert.equal(timers, 1, 'the next picture is scheduled');
  wall.stop();
  assert.deepEqual(stopped, ['track']); assert.equal(drawn.at(-1), 'plain');
});

test('a source that arrives upside down is flipped across y on the wall (not across x), and an ordinary one is not', () => {
  const v = (t, at) => at * t.repeat.y + t.offset.y;
  const t = mirrorFeed(new THREE.Texture(), true);
  assert.equal(v(t, 0), 1); assert.equal(v(t, 1), 0); assert.equal(v(t, 0.25), 0.75);
  assert.equal(t.repeat.x, 1); assert.equal(t.offset.x, 0, 'x is left alone: a flip across x as well is a half turn');
  mirrorFeed(t, false);
  assert.equal(v(t, 0), 0); assert.equal(v(t, 1), 1);
});

test('the wall camera sends a picture every 200 ms for as long as it is on: 25 pictures in 5 s, then none after Stop', async () => {
  const sent = []; const queue = [];
  const stream = { getTracks: () => [{ stop() {} }] };
  const doc = { createElement: (tag) => (tag === 'video' ? { play: async () => {} } : { getContext: () => ({ drawImage() {} }), toBlob: (cb) => cb(Buffer.from('jpeg')) }) };
  const room = { show() {}, hideScreen() {} };
  const wall = await startWallCamera({ mediaDevices: { getUserMedia: async () => stream }, room, send: (b) => sent.push(b), document: doc, every: 200, later: (fn) => { queue.push(fn); return queue.length; } });
  for (let ms = 200; ms <= 5000; ms += 200) queue.shift()();   // the page's clock: one tick every 200 ms
  assert.equal(sent.length, 26, 'the first picture at once, then one for each 200 ms of 5 s');
  wall.stop();
  while (queue.length) queue.shift()();
  assert.equal(sent.length, 26, 'nothing after Stop');
});

test('the stand-in walks while it moves and stands still when it stops, and faces the way it goes', () => {
  const still = walkPose(1.3, 0); const walking = walkPose(Math.PI / 2, 0.8);
  assert.deepEqual([still.legL, still.legR, still.armL, still.armR, still.bob, still.lean], [0, -0, -0, 0, 0, 0].map((v) => v), 'no swing at rest');
  assert.ok(walking.legL > 0.4 && walking.legR < -0.4, 'legs swing against each other');
  assert.ok(Math.sign(walking.armL) !== Math.sign(walking.legL), 'an arm swings against its leg');
  assert.ok(walkPose(0, 5).lean <= 0.06 + 1e-9, 'the swing is capped at a walking pace');
  assert.ok(Math.abs(facing({ dx: 1, dz: 0 }, null, 90)) < 1e-9, 'going +x faces +x');
  assert.ok(Math.abs(facing({ dx: 0, dz: 1 }, null, 90) - -Math.PI / 2) < 1e-9, 'going +z turns a quarter');
  assert.equal(facing({ dx: 0, dz: 0 }, 0.7, 90), 0.7, 'standing keeps the way it faced');
  assert.ok(Math.abs(facing({ dx: 0, dz: 0 }, null, 180) - Math.PI) < 1e-9, 'never moved: the stream yaw');
  assert.ok(Math.abs(turnToward(3, -3, 1) - (-3 + 2 * Math.PI)) < 1e-9, 'a turn takes the short way round');
});

test('the wall picture covers the whole wall: aspect kept, the overflow cropped evenly, no band', () => {
  const wall = 6 / 3; // a 2:1 wall
  const wide = coverFit(new THREE.Texture(), 16 / 4, wall); // 4:1 picture: the sides are cropped
  assert.deepEqual([wide.repeat.x, wide.repeat.y, wide.offset.x, wide.offset.y], [0.5, 1, 0.25, 0]);
  const tall = coverFit(new THREE.Texture(), 1, wall); // square picture: the top and bottom are cropped
  assert.deepEqual([tall.repeat.x, tall.repeat.y, tall.offset.x, tall.offset.y], [1, 0.5, 0, 0.25]);
  const same = coverFit(new THREE.Texture(), 2, wall);
  assert.deepEqual([same.repeat.x, same.repeat.y, same.offset.x, same.offset.y], [1, 1, 0, 0]);
  for (const t of [wide, tall, same]) assert.ok(t.repeat.x <= 1 && Math.abs(t.repeat.y) <= 1 && t.offset.x >= 0 && t.offset.x + t.repeat.x <= 1 + 1e-9, 'every wall pixel is inside the picture');
  const flipped = coverFit(new THREE.Texture(), 1, wall, true); // the upside-down source: still centred
  assert.deepEqual([flipped.repeat.y, flipped.offset.y], [-0.5, 0.75]);
  assert.ok(Math.min(flipped.offset.y, flipped.offset.y + flipped.repeat.y) >= 0 && Math.max(flipped.offset.y, flipped.offset.y + flipped.repeat.y) <= 1);
  assert.equal(coverFit(new THREE.Texture(), 0, wall).repeat.x, 1, 'a picture with no size changes nothing');
});

test('the stand-in person is not drawn unless asked for', () => {
  const frame = { v: 1, t: 1, person: { x: 0.6, z: 0.9, yaw: 200, height: 1.7 }, objects: [] };
  const without = createWorld({ THREE, scene: new THREE.Scene() });
  without.apply(frame);
  assert.equal(without.standIn, false);
  assert.equal(without.group.children.length, createWorld({ THREE, scene: new THREE.Scene() }).group.children.length, 'nothing was added');
  const withIt = createWorld({ THREE, scene: new THREE.Scene(), standIn: true });
  const before = withIt.group.children.length; withIt.apply(frame);
  assert.equal(withIt.group.children.length, before + 1, 'the person is drawn when asked for');
});

test('a video that will not play gives the camera back: the tracks are stopped and the error is told', async () => {
  const stopped = [];
  const stream = { getTracks: () => [{ stop: () => stopped.push('track') }] };
  const doc = { createElement: (tag) => (tag === 'video' ? { play: async () => { throw new Error('autoplay refused'); } } : {}) };
  await assert.rejects(startWallCamera({ mediaDevices: { getUserMedia: async () => stream }, room: {}, send: () => {}, document: doc }), /autoplay refused/);
  assert.deepEqual(stopped, ['track']);
});
