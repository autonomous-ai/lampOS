// The room stream's bridge (examples/twin/worldbridge.js): lines out of a Unix socket, a quiet retry, nothing from half a line.
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { test } from 'node:test';
import { createWorldBridge } from '../examples/twin/worldbridge.js';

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
