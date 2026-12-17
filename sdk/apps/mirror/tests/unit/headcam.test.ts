import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Object3D, Vector3 } from 'three';
import { HEAD_FRAME, HeadCamera, cameraMessage, flipRows } from '../../src/headcam.ts';

test('the head camera sends small, timely pictures as the robot camera does', () => {
  assert.deepEqual([HEAD_FRAME.width, HEAD_FRAME.height, HEAD_FRAME.everyMs], [320, 240, 500]);
  const message = cameraMessage('abc', 1_700_000_000_250);
  assert.deepEqual(message, { timestamp: { sec: 1_700_000_000, nsec: 250_000_000 }, frame_id: 'head', data: 'abc', format: 'jpeg' });
  assert.notEqual(message.frame_id, 'webcam'); // reserved for the Live room
});

test('rows read bottom-up come out top-down', () => {
  const pixels = new Uint8Array([1, 1, 1, 1, 2, 2, 2, 2]);
  assert.deepEqual([...flipRows(pixels, 1, 2)], [2, 2, 2, 2, 1, 1, 1, 1]);
});

test('the camera looks out along the mount\'s +Y', () => {
  const mount = new Object3D();
  const head = new HeadCamera(() => {});
  head.attach(mount);
  mount.updateMatrixWorld(true);
  const look = head.camera.getWorldDirection(new Vector3());
  assert.ok(look.distanceTo(new Vector3(0, 1, 0)) < 1e-6);
  assert.equal(head.active, false);
  head.start();
  assert.equal(head.active, true);
});

test('Mirror never runs the head camera in the Live room or toward a real robot', () => {
  const main = readFileSync('src/main.ts', 'utf8');
  const want = main.slice(main.indexOf('function syncHeadCamera'), main.indexOf('// Another tab took'));
  for (const gate of ["!simSpeech.hidden", "devices.camera", "dataset.place !== 'live'", "link.state.phase === 'open'"])
    assert.ok(want.includes(gate), gate);
});
