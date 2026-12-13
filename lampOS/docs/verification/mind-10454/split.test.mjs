import test from 'node:test';
import assert from 'node:assert/strict';
import { admissions, split } from './split.mjs';
const h = { boot: 'test', at_us: 1000000, at_unix_ms: 1000 };
const rows = Array.from({ length: 20 }, (_, i) => ({
  block: i < 10 ? 1 : 2,
  id: i % 10,
  assigned: i < 10 ? 'autonomous' : 'claude',
  played: true,
  verified: true,
  answer_ms: 1000,
}));
const report = { phase: 'paired', rows };
const collection = {
  phase: 'paired',
  blocks: [
    { block: 1, arm: 'autonomous', start_ms: 0, end_ms: 400000 },
    { block: 2, arm: 'claude', start_ms: 400000, end_ms: 800000 },
  ],
  plays: rows.map(({ block, id }, i) => ({ block, id, start: 1 + i * 40, end: 2 + i * 40 })),
};
test('exclude both positions for a task on either side and for uncertain boundaries', () => {
  const events = admissions(
    [
      { turn: 1, at_us: 2010000, origin: 'task' },
      { turn: 2, at_us: 442000000, admission_basis: 'offline_ring' },
      { turn: 3, at_us: 80999500, origin: 'task' },
      { turn: 4, at_us: 122000000, origin: 'person' },
    ],
    [h],
  );
  const r = split(collection, report, events, true);
  assert.equal(r.clean_pairs, 7);
  assert.equal(r.without_tasks.claude_minus_autonomous.answer.n, 7);
  assert.equal(r.all.claude_minus_autonomous.answer.n, 10);
  assert.equal(r.byArm.claude.task, 1);
  assert.equal(r.byArm.autonomous.task, 1);
  assert.equal(r.byArm.autonomous.unknown_task, 1);
  assert.equal(r.marks[2].task, null);
});
test('incomplete evidence cannot label a clean pair or grant a takeover', () => {
  const events = admissions(
    [{ turn: 1, at_us: 2010000, admission_basis: 'schedule_reminder' }],
    [h],
  );
  const r = split(collection, report, events, false);
  assert.equal(r.without_tasks, null);
  assert.equal(r.byArm.autonomous.unknown_task, 9);
  assert.equal(r.byArm.claude.credited, 10);
  assert.equal(r.byArm.claude.taken_over, 0);
  assert.throws(() => admissions([], [h, { ...h, boot: 'other' }]));
  assert.throws(() => admissions([], [h, { ...h, at_unix_ms: 2000 }]));
});
