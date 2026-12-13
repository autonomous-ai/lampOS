import assert from 'node:assert/strict';
import test from 'node:test';
import { credit, table } from './credit.mjs';
test('only matching measured answers count for Claude, show each confirmed takeover', () => {
  const rows = Array.from({ length: 10 }, (_, i) => ({
    block: 2,
    assigned: 'claude',
    id: 'item-' + i,
    actual: 'claude',
    played: true,
    completed: true,
    request_match: true,
    answer_ms: 2150,
    verified: true,
  }));
  Object.assign(rows[1], {
    verified: false,
    actual: 'autonomous',
    adapter_reason: 'warming',
    fallback: true,
  });
  Object.assign(rows[3], { verified: false, actual: 'unknown', ambiguous: true });
  let counts = credit(rows);
  assert.equal(counts.claude, 8);
  assert.equal(counts.disagreements, 1);
  assert.equal(counts.claude_assigned.n, 10);
  assert.deepEqual(counts.takeover_cases, [{ block: 2, id: 'item-1', reason: 'warming' }]);
  Object.assign(rows[4], { verified: false, request_match: false });
  Object.assign(rows[5], { verified: false, played: false, answer_ms: null });
  counts = credit(rows);
  assert.equal(counts.claude, 6);
  assert.equal(counts.no_timed_answer, 1);
  assert.equal(counts.unknown, 2);
  assert.deepEqual(
    table(rows)
      .trim()
      .split('\n')
      .slice(0, 7)
      .map((r) => r.split('\t')[0]),
    ['speaker', 'claude', 'autonomous', 'claude', 'unknown', 'unknown', 'none'],
  );
});
