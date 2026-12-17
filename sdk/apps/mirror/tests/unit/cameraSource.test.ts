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
  receive({ source: 'head', id: 'simulated' }, 0, 0n);
  assert.equal(labels.at(-1), 'The robot’s view');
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
