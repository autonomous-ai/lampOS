import test from 'node:test';
import assert from 'node:assert/strict';
import { compare } from './compare.mjs';
test('compare matched cases, both direct bookends and missing or fallback replies', () => {
  const rows = Array.from({ length: 10 }, (_, id) => ({
    id,
    assigned: 'direct',
    verified: true,
    answer_ms: 1200,
    sound_ms: 900,
  }));
  const before = { phase: 'before', rows, complete: true };
  const after = { ...before, phase: 'after' };
  const a = rows.map((r) => ({
    ...r,
    assigned: 'autonomous',
    answer_ms: r.id === 3 ? null : 1300,
  }));
  const c = rows.map((r) => ({ ...r, assigned: 'claude', verified: r.id !== 6, answer_ms: 1600 }));
  const paired = { phase: 'paired', complete: false, rows: [...a, ...c] };
  const got = compare(paired, before, after);
  assert.equal(got.claude_minus_autonomous.answer.n, 9);
  assert.equal(got.claude_minus_autonomous.verified_answer.n, 8);
  assert.equal(got.claude_minus_autonomous.verified_answer.median_ms, 300);
  assert.equal(got.after.autonomous_minus_direct.answer.median_ms, 100);
  assert.equal(got.before.autonomous_minus_direct.sound.n, 10);
  assert.throws(() => compare(paired, after));
  paired.rows = [...a, ...c.reverse()];
  assert.throws(() => compare(paired));
});
