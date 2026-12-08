import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { pairedBlocks } from './paired-blocks.mjs';
import { paired } from './paired.mjs';

const { order, receipts, room, facts } = JSON.parse(
  readFileSync(new URL('fixture.json', import.meta.url)),
);
function recordings() {
  return [0, 5].map((offset) => {
    const owns = (n) => offset < n && n <= offset + 5;
    const local = (v) => ({ ...v, play: v.play - offset });
    const outside = ({ boot, verdict_seq, request }) => ({
      boot,
      verdict_seq,
      request,
      reason: 'outside_play_window',
    });
    return {
      plays: receipts
        .filter((r) => owns(r.attempt))
        .map((r) => ({ ...r, local_play: r.attempt - offset })),
      room: {
        ...room,
        played: 5,
        unplayed: 0,
        answered: room.answered.map((v) => (owns(v.play) ? local(v) : outside(v))),
      },
      facts: { rows: facts.rows.filter((v) => owns(v.play)).map(local) },
    };
  });
}

test('local 1–5 numbering in both recordings preserves sound, quality and all paired statistics', () => {
  const split = recordings();
  const expected = { ...paired(order, receipts, room, facts), ambiguous_quality_rows: 0 };
  assert.deepEqual(pairedBlocks(order, split), expected);
  assert.deepEqual(pairedBlocks(order, split.toReversed()), expected);
});

test('an outside-only verdict counts once and the unplayed arm remains in the schedule', () => {
  const [off] = recordings();
  const r = pairedBlocks(order, [off]);
  assert.equal(r.outside_play_verdicts, 5);
  assert.equal(r.comparison.complete_direct.on.played, 0);
  assert.equal(r.comparison.complete_direct.on.scheduled, 5);
  assert.equal(r.comparison.complete_direct.paired_saving_ms.n, 0);
});

test('both acoustic prefix bases remain visible on individual attempts and at group level', () => {
  const split = recordings();
  split[0].room.answered[0].acoustic_basis = 'continuous_prefix';
  split[1].room.answered[5].acoustic_basis = 'complete_answer_prefix';
  const r = pairedBlocks(order, split);
  assert.equal(r.comparison.complete_direct.off.by_acoustic_basis.full_window, 4);
  assert.equal(r.comparison.complete_direct.on.by_acoustic_basis.complete_answer_prefix, 1);
  assert.equal(r.attempts[0].acoustic_basis, 'continuous_prefix');
  assert.equal(r.attempts[5].acoustic_basis, 'complete_answer_prefix');
});

test('publisher restarts cannot cross-assign an unkeyed content label', () => {
  const split = recordings();
  split[0].room.answered = split[0].room.answered.filter((v) => v.play != null);
  split[1].room.answered = split[1].room.answered.filter((v) => v.play != null);
  const row = split[1].room.answered[0],
    fact = split[1].facts.rows[0];
  Object.assign(row, { boot: 'restarted', request: 1, verdict_seq: 1 });
  Object.assign(fact, { request: 1, verdict_seq: 1 });
  const unknown = pairedBlocks(order, split);
  assert.equal(unknown.ambiguous_quality_rows, 2);
  assert.equal(unknown.attempts[0].fact, 'unresolved');
  assert.equal(unknown.attempts[5].fact, 'unresolved');
  fact.boot = row.boot;
  assert.equal(pairedBlocks(order, split).ambiguous_quality_rows, 1);
  fact.boot = 'other';
  assert.throws(() => pairedBlocks(order, split), /publisher mismatch/);
});

test('reject conflicting, multiply attributed and duplicate verdicts and receipts', () => {
  const changes = [
    (b) => {
      b[1].room.answered[0].request++;
    },
    (b) => {
      b[1].room.answered[0] = { ...b[0].room.answered[0] };
    },
    (b) => {
      b[1].plays[0].attempt = 1;
    },
    (b) => {
      b[1].plays[0].clip = '0002';
    },
    (b) => {
      b[0].room.answered.push(b[0].room.answered[0]);
    },
    (b) => {
      b[0].facts.rows.push(b[0].facts.rows[0]);
    },
    (b) => {
      b[0].facts.rows[0].verdict_seq = 10000;
    },
    (b) => {
      b[0].plays[1].local_play = 1;
    },
  ];
  for (const change of changes) {
    const b = recordings();
    change(b);
    assert.throws(() => pairedBlocks(order, b));
  }
});
