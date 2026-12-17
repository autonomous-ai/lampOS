import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cameraSource } from '../../src/cameraSource.ts';
import type { Listener } from '../../src/link.ts';

test('only an acknowledged webcam stops on takeover, with no release of the new owner', () => {
  let receive!: Listener;
  const sent: unknown[] = [];
  const labels: string[] = [];
  const camera = cameraSource({
    state: { phase: 'open' },
    subscribe(topic, hear) {
      assert.equal(topic, 'sim/camera/source');
      receive = hear;
      return () => {};
    },
    publish(topic, value) {
      assert.equal(topic, 'sim/camera');
      sent.push(value);
    },
  }, label => labels.push(label));
  let stopped = 0;
  camera.start(() => { stopped++; camera.release(); });
  receive({ source: 'test-card' }, 0, 0n);
  assert.equal(stopped, 0);
  receive({ source: 'webcam', id: (sent[0] as { id: string }).id }, 0, 0n);
  receive({ source: 'webcam', id: 'another' }, 0, 0n);
  assert.equal(stopped, 1);
  assert.equal(sent.length, 1);
  assert.deepEqual(labels, ['Simulator test card', 'Webcam · this tab', 'Webcam · other tab (hidden)']);
  camera.start(() => { stopped++; });
  camera.release();
  assert.deepEqual(sent.at(-1), { on: false });
  camera.start(() => { stopped++; });
  camera.disconnected();
  assert.equal(stopped, 2);
  assert.equal(labels.at(-1), '');
});

test('a closing socket cannot interrupt Live room cleanup', () => {
  let sent = 0;
  const camera = cameraSource({
    state: { phase: 'open' },
    subscribe: () => () => {},
    publish() { if (++sent > 1) throw Error('socket closed'); },
  }, () => {});
  camera.start(() => {});
  assert.doesNotThrow(() => camera.release());
  camera.release();
  assert.equal(sent, 2);
});

test("the robot's camera is named as such, this tab's or another's, not as a hidden webcam", async () => {
  const { CameraTurn, HEAD_ID } = await import('../../src/cameraturn.ts');
  const claims: { id?: string }[] = [];
  const turn = new CameraTurn((_topic, value) => { claims.push(value as { id?: string }); return true; });
  turn.frame({ data: 'x' });
  const id = claims.find(claim => claim.id)?.id ?? '';
  assert.ok(id.startsWith(HEAD_ID) && id.length <= 64, id);
  let receive!: Listener;
  const labels: string[] = [];
  cameraSource({ state: { phase: 'open' }, subscribe(_t, hear) { receive = hear; return () => {}; }, publish() {} }, label => labels.push(label),
    other => turn.owns(other));
  receive({ source: 'webcam', id }, 0, 0n);
  receive({ source: 'webcam', id: HEAD_ID + 'another-tab' }, 0, 0n);
  receive({ source: 'webcam', id: 'someone-else' }, 0, 0n);
  assert.deepEqual(labels, ["Robot's camera", "Robot's camera · in another tab", 'Webcam · other tab (hidden)']);
});
