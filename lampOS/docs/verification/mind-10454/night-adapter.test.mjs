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

import { report } from './report.mjs';
const stopped = {
  time: 1800000000.2, engine: 'claude', chat: true, status: 499,
  chars: 0, first_ms: null, interrupt_ms: 71,
};
test('interrupted window cannot earn credit, steal the following receipt or cross segments', () => {
  const start = 1800000000000;
  const group = [{ ...blocks[0], block: 1, arm: 'claude', ids: ['story0', 'cut0'] }];
  const success = JSON.parse(sample.trim().split('\n')[0]);
  const raw = [{ ...success, time: stopped.time + 2 }, stopped, { ...stopped, time: stopped.time - 1 }]
    .map((x) => JSON.stringify(x)).join('\n');
  const { posts } = nightAdapter(raw, 'claude', group);
  assert.deepEqual(posts.map((x) => x.status), [499, 200]);
  const plays = group[0].ids.map((id, i) => ({
    block: 1, id, start: String(1800000000.15 + i * 2), end: String(1800000000.55 + i * 2),
    last: 300, target_request: i + 1, completed: true,
  }));
  const scored = plays.map(({ id, block, target_request }) =>
    ({ id, block, request: target_request, answer_ms: 900, sound_ms: 890 }));
  const { rows } = report(group, plays, scored, posts, [{ at: start + 3000, status: 200 }]);
  assert.equal(rows[0].interrupted, true);
  assert.equal(rows[0].verified, false);
  assert.equal(rows[0].actual, 'unknown');
  assert.equal(rows[1].verified, true);
});
test('contradictory interruption evidence fails closed', () => {
  for (const change of [{ time: null }, { engine: null }, { chat: false }, { chars: 1 },
    { first_ms: 1 }, { interrupt_ms: 0 }, { interrupt_ms: null }, { calls: 1 },
    { reason: 'warming' }, { kind: 'fail' }, { done_ms: -1 }, { resume: 1 }]) {
    assert.throws(() => nightAdapter(JSON.stringify({ ...stopped, ...change }), 'claude', blocks));
  }
});

test('partial 499s keep first-piece evidence without proving playback or taking the next turn', () => {
  const base = 1800000000;
  const partial = [
    { ...stopped, time: base + 1, chars: 573, first_ms: 2194.6, interrupt_ms: 70.6, done_ms: 4423.7 },
    { ...stopped, time: base + 7, chars: 840, first_ms: 1085.4, interrupt_ms: 36.7, done_ms: 3839 },
  ];
  const ok = JSON.parse(sample.trim().split('\n')[0]);
  const raw = [stopped, ...partial, { ...ok, time: base + 13 }].map((r) => JSON.stringify(r)).join('\n');
  const group = [1, 7, 13].map((s, i) => ({
    block: i + 1, ids: ['x' + i], arm: 'claude', start_ms: (base + s) * 1000, end_ms: (base + s + 6) * 1000,
  }));
  const { posts } = nightAdapter(raw, 'claude', group);
  assert.deepEqual(posts.map((p) => p.first_ms), [2194.6, 1085.4, 704.3]);
  const plays = group.map(({ ids, block, start_ms }) => ({
    block, id: ids[0], target_request: block, start: String(start_ms / 1000),
    end: String(start_ms / 1000 + 0.5), last: 400, completed: block === 3,
  }));
  const scored = plays.map(({ block, id }) => ({ block, id, request: block, answer_ms: 2600, sound_ms: 2400 }));
  const markers = group.map((b) => ({ at: b.start_ms + 2500, status: 200 }));
  const { rows } = report(group, plays, scored, posts, markers);
  assert.deepEqual(rows.map((r) => r.verified), [false, false, true]);
  assert.deepEqual(rows.map((r) => r.completed), [false, false, true]);
  for (const change of [{ chars: -1 }, { chars: 1.5 }, { first_ms: null }, { first_ms: -1 },
    { done_ms: null }, { done_ms: 100 }, { calls: 1 }]) {
    assert.throws(() => nightAdapter(JSON.stringify({ ...partial[0], ...change }), 'claude', group));
  }
});
