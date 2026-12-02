// The twin's command line (examples/twin/args.js): a flag takes no value, so it never swallows the option after it.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parse } from '../examples/twin/args.js';

test('--screen-camera is a flag: last, or before another option, it is true and the option still reads', () => {
  assert.equal(parse(['--fake', '--screen-camera'])['screen-camera'], true);
  const before = parse(['--screen-camera', '--stim-dir', '/d', '--port', '8790']);
  assert.equal(before['screen-camera'], true);
  assert.equal(before['stim-dir'], '/d');
  assert.equal(before.port, '8790');
  assert.equal(parse(['--stim-dir', '/d'])['screen-camera'], undefined, 'absent is undefined');
});

test('the older flags still take no value, and an option takes the next word', () => {
  const o = parse(['--fake', '--lan', '--camera', '--microphone', '--real', '--port', '9']);
  for (const k of ['fake', 'lan', 'camera', 'microphone', 'real']) assert.equal(o[k], true);
  assert.equal(o.port, '9');
});

test('--stand-in is a flag too', () => {
  const given = parse(['--stand-in', '--port', '8790']);
  assert.equal(given['stand-in'], true);
  assert.equal(given.port, '8790');
});
