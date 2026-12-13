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
  plays: rows.map(({ block, id }, i) => ({
    block,
    id,
    rtt_ms: 40,
    start: 1 + i * 40,
    end: 2 + i * 40,
  })),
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

test('both sides of each uncertain edge drop the matched pair only', () => {
  for (const timing of [{ rtt_ms: 40 }, { rtt_ms: 2, uncertainty_ms: 22 }]) {
    const data = structuredClone(collection);
    Object.assign(data.plays[0], timing);
    for (const [lo, expected] of [
      [970, false],
      [990, null],
      [1010, null],
      [1030, true],
      [26970, true],
      [26990, null],
      [27010, null],
      [27030, false],
    ]) {
      const r = split(data, report, [{ lo, hi: lo + 1, kind: 'task' }], true);
      assert.equal(r.marks[0].task, expected);
      assert.equal(r.without_tasks.claude_minus_autonomous.cases, expected === false ? 10 : 9);
      assert.equal(r.all.claude_minus_autonomous.cases, 10);
    }
  }
});
test('next target uncertainty can shorten a certain window and missing timing cannot prove clean', () => {
  const data = structuredClone(collection);
  Object.assign(data.plays[1], { start: 27.04, end: 28, uncertainty_ms: 80 });
  const r = split(data, report, [{ lo: 26970, hi: 26971, kind: 'task' }], true);
  assert.equal(r.marks[0].task, null);
  assert.equal(r.marks[1].task, null);
  delete data.plays[0].rtt_ms;
  assert.equal(split(data, report, [], true).marks[0].task, null);
});
