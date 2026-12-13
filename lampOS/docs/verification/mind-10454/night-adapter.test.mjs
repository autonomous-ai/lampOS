import assert from 'node:assert/strict';
import test from 'node:test';
import { nightAdapter } from './night-adapter.mjs';

// Synthetic v7.2 records from #10454 c7675955341.
const sample = `
{"time":1800000000.125,"engine":"claude","first_ms":704.3,"chars":28,"status":200,"fresh":false,"web":0,"agents":0,"unheard":1,"world_skipped":1,"compacting":0,"chat":true,"resume":false,"tools":44,"world_ms":107.8,"world_age_ms":453.2,"world_failed":0,"notes":2,"done_ms":815.6}
{"time":1800000010.125,"engine":"claude","first_ms":null,"chars":0,"status":503,"fresh":false,"web":0,"agents":0,"unheard":0,"world_skipped":0,"compacting":0,"chat":true,"resume":false,"tools":44,"kind":"fail","reason":"warming","done_ms":1.2}
`;
const blocks = [{ start_ms: 1800000000125, end_ms: 1800000010126 }];
test('v7.2 preserves handler entry, first piece and warming without crediting startup', () => {
  const raw = '{"time":1799999999,"reason":"session_lost"}\n' + sample;
  const { posts, sessionLost } = nightAdapter(raw, 'claude', blocks);
  assert.deepEqual(sessionLost, [1799999999000]);
  assert.deepEqual(posts.map((p) => [p.at, p.first_ms, p.status, p.reason, p.tool]), [
    [1800000000125, 704.3, 200, null, false],
    [1800000010125, null, 503, 'warming', false],
  ]);
  assert.equal(nightAdapter(raw, 'claude', [{ ...blocks[0], end_ms: 1800000010125 }]).posts.length, 1);
});
test('only an exact startup record bypasses chat validation', () => {
  for (const change of [{ time: null }, { chat: true }, { status: 200 }, { reason: 'other' }]) {
    const raw = JSON.stringify({ time: 1800000000, reason: 'session_lost', ...change });
    assert.throws(() => nightAdapter(raw, 'claude', blocks));
  }
});
