import assert from 'node:assert/strict';
import test from 'node:test';
import { range } from './player.mjs';
import { talk } from './report.mjs';

test('match all 15 frozen positions and refuse a substituted file or level', () => {
  const rows = talk.map((id, i) => ({
    id,
    n: String(i + 1),
    file: 'clips/' + id + '.wav',
    level: '0.8',
  }));
  assert.deepEqual(range(rows, talk), { start: 1, end: 15 });
  for (const patch of [{ id: 'A0' }, { n: '5' }, { file: 'clips/A4.wav' }, { level: '0' }]) {
    const altered = rows.map((r, i) => (i === 2 ? { ...r, ...patch } : r));
    assert.throws(() => range(altered, talk));
  }
  assert.throws(() => range(rows.slice(0, -1), talk));
});
