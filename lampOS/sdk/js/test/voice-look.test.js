// The shade's voice look: the microphone and the lamp's speech are kept apart (examples/twin/voice-look.js).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createVoiceLook } from '../examples/twin/voice-look.js';

test('a muted microphone stays struck through while the lamp speaks, and after', () => {
  const v = createVoiceLook();
  v.setCapture('muted');
  v.setPlaying(true);
  assert.deepEqual(v.look(), { mark: 'muted', rings: true, dim: false });
  v.setPlaying(false);
  assert.deepEqual(v.look(), { mark: 'muted', rings: false, dim: false });
});

test('a denied microphone is shown while speaking; a listening one dims while speaking and comes back', () => {
  const v = createVoiceLook();
  v.setCapture('denied');
  v.setPlaying(true);
  assert.equal(v.look().mark, 'denied');
  v.setCapture('listening');
  assert.deepEqual(v.look(), { mark: 'listening', rings: true, dim: true });
  v.setPlaying(false);
  assert.deepEqual(v.look(), { mark: 'listening', rings: false, dim: false });
});

test('off ends the speech look too, and an unknown state is off', () => {
  const v = createVoiceLook();
  v.setCapture('listening');
  v.setPlaying(true);
  v.setCapture('off');
  assert.deepEqual(v.look(), { mark: 'off', rings: false, dim: false });
  v.setCapture('nonsense');
  assert.equal(v.look().mark, 'off');
});
