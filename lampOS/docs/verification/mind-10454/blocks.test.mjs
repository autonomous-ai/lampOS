import assert from 'node:assert/strict';
import test from 'node:test';
import { series, plan } from './blocks.mjs';
import { ids } from './fixture.test-helper.mjs';
function rig(faults = [], left = 15000000) {
  const g = { left: () => left, uncertain: () => faults.includes('signal') };
  const events = [];
  const hit = (k) => {
    events.push(k);
    if (faults.includes(k)) throw Error(k);
  };
  let now = 1800000000000;
  const io = {
    preflight: () => hit('preflight'),
    start: () => hit('start'),
    stop: () => hit('stop'),
    restore: () => hit('restore'),
    check: (b) => hit('check' + b),
    select: (from, arm) => {
      hit(from + '-' + arm);
      return { arm, switch_ms: 1 };
    },
    play: ({ block, ids }) => {
      hit('play' + block);
      return ids.map((id) => ({ block, id }));
    },
    record: () => hit('record'),
    clock: () => ++now,
    snapshot: (s) => hit('snap' + s.blocks.length),
  };
  return { g, io, events };
}
test('matching direct controls plus 20 alternating tens, each arm sees all 100 once', async () => {
  for (const phase of ['before', 'paired', 'after']) {
    const { g, io, events } = rig();
    const result = await series(g, io, phase, ids);
    assert.equal(result.code, 0);
    assert.deepEqual(events.slice(-2), ['stop', 'restore']);
    if (phase !== 'paired') {
      assert.deepEqual(
        result.plays.map((c) => c.id),
        ids.slice(0, 10),
      );
      assert.equal(result.blocks[0].arm, 'direct');
    } else {
      assert.equal(result.plays.length, 200);
      for (const [i, b] of result.blocks.entries()) {
        assert.equal(b.arm, i % 2 ? 'claude' : 'autonomous');
        assert.deepEqual(b.ids, ids.slice(10 * Math.floor(i / 2), 10 * Math.floor(i / 2) + 10));
      }
      assert(events.indexOf('snap2') < events.indexOf('play3'));
      assert(events.indexOf('snap6') < events.indexOf('play7'));
    }
  }
  assert.throws(() => plan('other', ids));
  assert.throws(() => plan('paired', [ids[1], ...ids.slice(1)]));
});
test('independent cleanup and partial attempts, no restart after a failed block', async () => {
  for (const f of ['start', 'check1', 'claude-autonomous', 'play3', 'stop', 'restore']) {
    const { g, io, events } = rig([f]);
    const r = await series(g, io, 'paired', ids);
    assert.equal(r.code, ['start', 'stop', 'restore'].includes(f) ? 2 : 1);
    assert.deepEqual(events.slice(-2), ['stop', 'restore']);
    if (f === 'play3') assert.equal(r.plays.length, 20);
  }
  const { g, io, events } = rig([], 90000);
  assert.equal((await series(g, io, 'paired', ids)).code, 1);
  assert.deepEqual(events, []);
});
import { closeWindow } from './blocks.mjs';
test('close the last native scoring window before the next check or task', async () => {
  const { g } = rig();
  let now = 1800000005100;
  const clock = async () => now;
  const wait = async (ms) => {
    now += ms;
  };
  await closeWindow(g, clock, '1800000005.000000001', wait);
  assert(now > 1800000030000);
  await closeWindow(g, clock, '1800000005', () => assert.fail());
  await assert.rejects(closeWindow(g, clock, '1800000030', async () => {}));
  await assert.rejects(closeWindow({ ...g, left: () => 46000 }, clock, '1800000030', wait));
  await assert.rejects(closeWindow({ ...g, uncertain: () => true }, clock, '1800000030', wait));
});
