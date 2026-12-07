// The room stream's bridge (examples/twin/worldbridge.js): lines out of a Unix socket, a quiet retry, nothing from half a line.
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { test } from 'node:test';
import { createScreenFeed, createWorldBridge } from '../examples/twin/worldbridge.js';

const harness = () => {
  const sockets = []; const timers = []; const sent = [];
  const connect = (path) => { const s = new EventEmitter(); s.path = path; s.destroy = () => { s.destroyed = true; }; sockets.push(s); return s; };
  const bridge = createWorldBridge({ path: '/d/world-stream.sock', send: (l) => sent.push(l), connect, later: (fn, ms) => { timers.push({ fn, ms }); return timers.length; } });
  return { sockets, timers, sent, bridge };
};

test('whole lines go on, a half line waits for its end', () => {
  const { sockets, sent, bridge } = harness();
  assert.equal(sockets[0].path, '/d/world-stream.sock');
  sockets[0].emit('data', '{"v":1}\n{"v":');
  assert.deepEqual(sent, ['{"v":1}']);
  sockets[0].emit('data', '1,"t":2}\n\n');
  assert.deepEqual(sent, ['{"v":1}', '{"v":1,"t":2}'], 'an empty line is not a frame');
  assert.equal(bridge.newest(), '{"v":1,"t":2}');
});

test('a line that never ends is dropped, the link stays', () => {
  const { sockets, sent } = harness();
  sockets[0].emit('data', 'x'.repeat(70_000));
  sockets[0].emit('data', '{"v":1}\n');
  assert.deepEqual(sent, ['{"v":1}']);
});

test('no socket is no noise: it errors, closes, and is tried again every two seconds until stopped', () => {
  const { sockets, timers, bridge } = harness();
  sockets[0].emit('error', new Error('ENOENT'));
  sockets[0].emit('close');
  assert.equal(timers[0].ms, 2000);
  timers[0].fn();
  assert.equal(sockets.length, 2);
  sockets[1].emit('close');
  bridge.stop();
  timers[1].fn();
  assert.equal(sockets.length, 2, 'stopped means no new try');
  assert.ok(sockets[1].destroyed);
});

test('the wall camera: a JPEG goes on with its length, nothing else does, and "screen off" is a length of 0', () => {
  const wrote = []; const sockets = [];
  const connect = () => { const s = new EventEmitter(); s.writableLength = 0; s.write = (b) => wrote.push(Buffer.from(b)); s.destroy = () => {}; sockets.push(s); return s; };
  const feed = createScreenFeed({ path: '/d/screen-feed.sock', connect, later: () => 1 });
  const jpeg = Buffer.from([0xff, 0xd8, 1, 2, 3]);
  assert.equal(feed.send(jpeg), false, 'nobody listens yet: dropped, not queued');
  assert.equal(feed.clear(), false);
  sockets[0].emit('connect');
  assert.equal(feed.send(jpeg), true);
  assert.deepEqual([...wrote[0]], [0, 0, 0, 5, 0xff, 0xd8, 1, 2, 3]);
  assert.equal(feed.send(Buffer.from('not a jpeg')), false);
  const big = Buffer.alloc(400 * 1024, 0); big[0] = 0xff; big[1] = 0xd8; // a JPEG's start, so the size cap is what refuses it
  assert.equal(feed.send(big), false, 'too big');
  assert.equal(feed.clear(), true);
  assert.deepEqual([...wrote[1]], [0, 0, 0, 0]);
  sockets[0].emit('close');
  assert.equal(feed.send(jpeg), false, 'a closed socket drops it');
});
