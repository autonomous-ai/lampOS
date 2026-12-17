import {test} from 'node:test';
import assert from 'node:assert/strict';
import {cameraGate} from '../../src/capture.ts';

test('no camera is requested during a microphone prompt, even after leaving Live and a late grant', async () => {
  let starts = 0;
  const camera = cameraGate(() => starts++, () => {});
  let answer!: () => void;
  const question = new Promise<void>(resolve => { answer = resolve; });
  const pending = camera.microphone(() => question);
  camera.enable(true);
  assert.equal(starts, 0);
  camera.enable(false);
  answer();
  await pending;
  assert.equal(starts, 0);
});

test('a new mic question immediately stops the camera and resumes only after the last answer', async () => {
  const events: string[] = [];
  const camera = cameraGate(() => events.push('start'), () => events.push('stop'));
  camera.enable(true);
  let answer!: () => void;
  const question = new Promise<void>(resolve => { answer = resolve; });
  const pending = camera.microphone(() => question);
  assert.deepEqual(events, ['start','stop']);
  await assert.rejects(camera.microphone(async () => { throw Error('denied'); }));
  assert.equal(events.at(-1), 'stop');
  answer();
  await pending;
  assert.equal(events.at(-1), 'start');
  assert.equal(events.filter(e => e === 'start').length, 2);
});
