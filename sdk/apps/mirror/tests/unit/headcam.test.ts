import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Object3D, Vector3 } from 'three';
import { CameraTurn, HEAD_FRAME, HeadCamera, cameraMessage, flipRows } from '../../src/headcam.ts';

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
  const want = main.slice(main.indexOf('function syncHeadCamera'), main.indexOf("link.subscribe('sim/camera/source'"));
  for (const gate of ["!simSpeech.hidden", "devices.camera", "dataset.place !== 'live'", "link.state.phase === 'open'"])
    assert.ok(want.includes(gate), gate);
});

// The kit simulator's camera (sim_senses.py Camera): one owner, frames only from it, the turn taken back 3 s after
// the last claim or frame, every change announced on sim/camera/source.
class FakeSimulator {
  now = 0;
  owner: string | null = null;
  ownerId = '';
  deadline = 0;
  delivered: string[] = [];
  tabs = new Map<string, CameraTurn>();
  announce(message: unknown) { for (const turn of this.tabs.values()) turn.source(message); }
  publisher(tab: string) {
    return (topic: string, message: unknown) => {
      const m = message as { on?: boolean; id?: string };
      if (topic === 'sim/camera') {
        if (m.on === false) { if (this.owner === tab) this.release(); }
        else if (m.on === true && m.id) { this.owner = tab; this.ownerId = m.id; this.deadline = this.now + 3; this.announce({ source: 'webcam', id: m.id }); }
      } else if (topic === 'camera/jpeg' && this.owner === tab) {
        this.deadline = this.now + 3;
        this.delivered.push(tab);
      }
      return true;
    };
  }
  release() { this.owner = null; this.ownerId = ''; this.announce({ source: 'test-card', id: '' }); }
  advance(seconds: number) { this.now += seconds; if (this.owner && this.now >= this.deadline) this.release(); }
}

test('the head camera claims its turn with its first frame, even after a slow load', () => {
  const sim = new FakeSimulator();
  let n = 0;
  const a = new CameraTurn(sim.publisher('a'), () => 'a' + n++);
  sim.tabs.set('a', a);
  sim.advance(4);                       // a slow first frame: nothing claimed yet, nothing to expire
  assert.equal(sim.owner, null);
  for (let i = 0; i < 4; i++) { a.frame({}); sim.advance(.5); }
  assert.deepEqual(sim.delivered, ['a', 'a', 'a', 'a']);
});

test('a pause in rendering loses the turn, and the next frame takes it back', () => {
  const sim = new FakeSimulator();
  let n = 0;
  const a = new CameraTurn(sim.publisher('a'), () => 'a' + n++);
  sim.tabs.set('a', a);
  a.frame({});
  sim.advance(4);                       // the tab was busy: the simulator took the turn back and said so
  assert.equal(sim.owner, null);
  assert.equal(a.held, false);
  a.frame({});
  assert.equal(sim.owner, 'a');
  assert.deepEqual(sim.delivered, ['a', 'a']);
});

test('another tab keeps the camera it took; this one resumes only once it lets go', () => {
  const sim = new FakeSimulator();
  let n = 0;
  const a = new CameraTurn(sim.publisher('a'), () => 'a' + n++);
  const b = new CameraTurn(sim.publisher('b'), () => 'b' + n++);
  sim.tabs.set('a', a).set('b', b);
  a.frame({});
  b.frame({});                          // b saw a's turn and keeps quiet
  assert.ok(b.away);
  assert.equal(sim.owner, 'a');
  b.reset();                            // the person switches b's camera on there: b takes over
  b.frame({});
  assert.ok(a.away);
  a.frame({}); a.frame({});
  assert.equal(sim.owner, 'b');
  assert.deepEqual(sim.delivered, ['a', 'b']);
  b.stop();                             // b lets go
  a.frame({});
  assert.equal(sim.owner, 'a');
  a.stop();
  assert.equal(sim.owner, null);
});

test('another tab\'s head camera counts as taken too, once the simulator names the source', () => {
  const sim = new FakeSimulator();
  let n = 0;
  const a = new CameraTurn(sim.publisher('a'), () => 'a' + n++);
  const b = new CameraTurn(sim.publisher('b'), () => 'b' + n++);
  sim.tabs.set('a', a).set('b', b);
  // The simulator announcing claims by their own source, as sim_senses will: 'head'.
  sim.announce = message => {
    const m = message as { source: string; id: string };
    for (const turn of sim.tabs.values()) turn.source(m.source === 'webcam' ? { ...m, source: 'head' } : m);
  };
  b.frame({});
  for (let i = 0; i < 4; i++) a.frame({});   // a keeps quiet instead of reclaiming every frame
  assert.ok(a.away);
  assert.equal(sim.owner, 'b');
  assert.deepEqual(sim.delivered, ['b']);
});

test('an announcement that comes before the first frame still counts, then the camera comes back when freed', () => {
  // The page makes its turn before subscribing (main.ts), so even a retained announcement heard while the head
  // camera is still loading keeps this tab from taking another tab's camera.
  const main = readFileSync('src/main.ts', 'utf8');
  assert.ok(main.indexOf('const headTurn = new CameraTurn(') < main.indexOf("link.subscribe('sim/camera/source'"));
  assert.ok(!/import\('\.\/headcam\.ts'\)\.then\(\(\{[^}]*CameraTurn/.test(main), 'the turn is not made by the lazy import');
  const sent: string[] = [];
  const turn = new CameraTurn((topic, message) => { sent.push(topic + JSON.stringify(message)); return true; }, () => 'mine');
  turn.source({ source: 'webcam', id: 'other-tab' });   // retained: another tab has it
  assert.equal(turn.frame({ n: 1 }), false);             // first frame: no claim, nothing sent
  assert.ok(turn.away);
  assert.deepEqual(sent, []);
  turn.source({ source: 'test-card', id: '' });          // the other tab lets go
  assert.equal(turn.frame({ n: 2 }), true);              // the next frame claims and sends
  assert.deepEqual(sent, ['sim/camera{"on":true,"id":"mine","source":"head"}', 'camera/jpeg{"n":2}']);
});

test('a picture still encoding when the camera stops or the room changes is dropped, and never reclaims', async () => {
  // Node has no canvas: stand-ins whose JPEG bytes arrive only when the test says so.
  let release = () => {};
  const g = globalThis as Record<string, unknown>;
  const saved = [g.OffscreenCanvas, g.ImageData];
  g.ImageData = class { constructor(..._: unknown[]) {} };
  g.OffscreenCanvas = class {
    getContext() { return { putImageData() {} }; }
    async convertToBlob() {
      return { arrayBuffer: () => new Promise<ArrayBuffer>(done => { release = () => done(new Uint8Array([1, 2, 3]).buffer); }) };
    }
  };
  try {
    const sent: string[] = [];
    const turn = new CameraTurn(topic => { sent.push(topic); return true; }, () => 'mine');
    const head = new HeadCamera(frame => { turn.frame(frame); });
    const encode = (still: () => boolean, run: number) =>
      (head as unknown as { encode(still: () => boolean, run: number): Promise<void> }).encode(still, run);
    const run = () => (head as unknown as { run: number }).run;
    const wait = () => new Promise(done => setTimeout(done, 0));

    // Stopped while the bytes are read: nothing sent, the turn not taken.
    head.start();
    let pending = encode(() => true, run());
    await wait();
    turn.stop();
    head.stop();
    release();
    await pending;
    assert.deepEqual(sent, []);
    assert.equal(turn.held, false);

    // The room changed while the bytes are read: dropped too.
    head.start();
    let place = 'home-office-morning';
    const drawnIn = place;
    pending = encode(() => place === drawnIn, run());
    await wait();
    place = 'meeting-room';
    release();
    await pending;
    assert.deepEqual(sent, []);

    // Unchanged: sent, claiming first.
    pending = encode(() => true, run());
    await wait();
    release();
    await pending;
    assert.deepEqual(sent, ['sim/camera', 'camera/jpeg']);
  } finally {
    [g.OffscreenCanvas, g.ImageData] = saved;
  }
});
