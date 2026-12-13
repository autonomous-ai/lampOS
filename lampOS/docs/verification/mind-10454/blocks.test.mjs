import assert from 'node:assert/strict';
import test from 'node:test';
import { series } from './blocks.mjs';

function rig(faults = [], left = 4200000) {
  const events = [];
  const hit = (k) => {
    events.push(k);
    if (faults.includes(k)) throw Error(k);
  };
  const g = { left: () => left, uncertain: () => faults.includes('signal') };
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
    lookReady: () => true,
    taskReady: () => true,
    task: () => {
      hit('probe');
      return 'passed';
    },
  };
  return { g, io, events };
}
test('sixty talk plays first, then task isolation and identical looks', async () => {
  const { g, io, events } = rig();
  const result = await series(g, io);
  assert.equal(result.code, 0);
  assert.equal(result.plays.length, 75);
  assert.equal(result.task, 'passed');
  assert.deepEqual(result.task_switch_ms, [1, 1]);
  assert(events.indexOf('play4') < events.indexOf('probe'));
  assert(events.indexOf('probe') < events.indexOf('play5'));
  assert.deepEqual(events.slice(-2), ['stop', 'restore']);
});
test('optional legs yield before talk and recovery budgets are touched', async () => {
  const { g, io } = rig([], 200000);
  const r = await series(g, io);
  assert.equal(r.plays.length, 60);
  assert.equal(r.look, 'deferred');
  assert.equal(r.task, 'unmeasured');
});
test('stop and restore run independently even after failed start or partial blocks', async () => {
  for (const f of ['start', 'check1', 'claude-codex', 'play3', 'stop', 'restore', 'probe']) {
    const { g, io, events } = rig([f]);
    const r = await series(g, io);
    assert.equal(r.code, ['start', 'stop', 'restore'].includes(f) ? 2 : 1);
    assert.deepEqual(events.slice(-2), ['stop', 'restore']);
    if (f === 'play3') assert.equal(r.plays.length, 30);
  }
  const { g, io, events } = rig([], 90000);
  assert.equal((await series(g, io)).code, 1);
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
