import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { paired } from './paired.mjs';
const load = (file) => JSON.parse(readFileSync(new URL(file, import.meta.url), 'utf8'));
const { order, receipts, room, facts } = load('fixture.json');

test('pinned room exporter recovers the inserted 200 ms paired difference', () => {
  const { comparison } = paired(order, receipts, room, facts);
  for (const g of ['word_attributed', 'complete_direct', 'corroborated_content']) {
    const n = g === 'corroborated_content' ? 3 : 5;
    assert.deepEqual(comparison[g].paired_saving_ms, { n, p50: 200, p90: 200 });
  }
  assert.deepEqual(comparison.complete_direct.matched_off_ms, { n: 5, p50: 1497, p90: 1499.25 });
  assert.deepEqual(comparison.complete_direct.matched_on_ms, { n: 5, p50: 1297, p90: 1299.25 });
});

test('an unplayed tail and unverified or different arm settings remain visible', () => {
  const actual = structuredClone(receipts.slice(0, 9));
  actual[1].arm = null;
  actual[2].arm = 'on';
  const partial = {
    ...room,
    played: 9,
    unplayed: 1,
    answered: room.answered.filter((r) => r.play !== 10),
  };
  const r = paired(order, actual, partial);
  assert.equal(r.comparison.complete_direct.verified_both_arms, 2);
  assert.equal(r.comparison.complete_direct.on.played, 4);
  assert.equal(r.attempts[9].outcome, 'unplayed');
  assert.equal(r.comparison.corroborated_content.paired_saving_ms.n, 0);
});

test('separate verdicts on one play and outside plays cannot form pairs', () => {
  const v = { ...room.answered[0], reason: 'multiple_verdicts' };
  const partial = {
    ...room,
    played: 1,
    unplayed: 9,
    answered: [
      v,
      { ...v, verdict_seq: 37 },
      { boot: v.boot, verdict_seq: 38, reason: 'outside_play_window' },
    ],
  };
  const r = paired(order, receipts.slice(0, 1), partial);
  assert.equal(r.attempts[0].outcome, 'multiple_verdicts');
  assert.equal(r.outside_play_verdicts, 1);
  assert.equal(r.comparison.word_attributed.off.with_answered_verdict, 1);
  assert.equal(r.comparison.word_attributed.off.acoustic_ms.n, 0);
  assert.throws(() => paired(order, receipts, { ...room, answered: [...room.answered, v] }));
  assert.throws(() => paired(order, receipts, room, { rows: [{ ...facts.rows[0], request: 991 }] }));
  assert.throws(() => paired(order, receipts, room, { rows: [{ ...facts.rows[0], boot: 'other' }] }));
});

test('every original question remains in the Friday denominator', () => {
  const order = load('friday-order.json');
  const r = paired(order, [], {
    segment: 's0',
    scorer: '5657c4f81',
    played: 0,
    unplayed: 74,
    answered: [],
  });
  assert.equal(r.attempts.length, 74);
  assert.equal(r.comparison.complete_direct.off.scheduled, 37);
  assert.equal(r.comparison.complete_direct.on.acoustic_ms.p50, null);
});
