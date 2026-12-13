import test from 'node:test';
import assert from 'node:assert/strict';
import { markers, route, report } from './report.mjs';

test('voice accepts only a fixed marker in the same invocation', () => {
  const invocation = 'b'.repeat(32);
  const raw = JSON.stringify({
    _SYSTEMD_INVOCATION_ID: invocation,
    __REALTIME_TIMESTAMP: '1800000000000100',
    MESSAGE: 'lamp-voice second: loopback chat fallback 503',
  });
  assert.deepEqual(markers(raw, invocation), [{ at: 1800000000000.1, status: 503 }]);
  assert.throws(() => markers(raw, 'a'.repeat(32)));
  assert.throws(() => markers(raw.replace('503', '503 extra'), invocation));
});

test('a tool call, missing marker, or crossed switch never proves the answer', () => {
  const post = { arm: 'claude', at: 100, status: 200, first_ms: 130 };
  const voice = { at: 250, status: 200 };
  assert.equal(route('claude', [post], [voice]).actual, 'claude');
  assert.equal(route('claude', [post], []).actual, 'unknown');
  assert.equal(route('claude', [], [{ at: 120, status: 1 }]).fallback, true);
  assert.equal(route('claude', [], [{ at: 120, status: 1 }]).actual, 'unknown');
  assert.equal(route('autonomous', [post], [voice]).mismatch, true);
  assert.equal(route('claude', [{ ...post, tool: true }], [voice]).actual, 'unknown');
  assert.equal(route('claude', [post], [{ ...voice, status: 503 }]).actual, 'unknown');
  assert.equal(route('claude', [post, post], [voice]).actual, 'unknown');
  assert.equal(
    route('claude', [post, { ...post, at: 300 }], [voice, { ...voice, at: 500 }]).actual,
    'unknown',
  );
  assert.equal(
    route(
      'claude',
      [
        { ...post, tool: true },
        { ...post, at: 300 },
      ],
      [voice, { ...voice, at: 500 }],
    ).actual,
    'claude',
  );
});

test('direct controls and missed targets keep assigned cases separate', () => {
  const b = { block: 1, arm: 'direct', ids: ['a', 'b'], start_ms: 1000, end_ms: 25000 };
  const p = { block: 1, id: 'a', start: 1, end: 3, last: 1700, target_request: 1, completed: true };
  const miss = { block: 1, id: 'b', skip: 'target_busy', completed: false };
  const scored = { block: 1, id: 'a', request: 1, answer_ms: 750, sound_ms: 450 };
  const got = report([b], [p, miss], [scored, miss], [], []);
  assert.equal(got.totals.direct.assigned.n, 2);
  assert.equal(got.totals.direct.assigned.missed, 1);
  assert.equal(got.totals.direct.verified.played, 1);
  assert.equal(route('direct', [], [{ at: 2000, status: 200 }]).actual, 'unknown');
});
test('a later POST, event or marker cannot identify earlier playout even within one clip window', () => {
  const t = 1800000000000;
  const b = {
    block: 2,
    arm: 'claude',
    ids: ['A0'],
    switch_ms: 5,
    check_ms: t - 500,
    start_ms: t,
    end_ms: t + 14000,
  };
  const p = {
    block: 2,
    id: 'A0',
    start: t / 1000,
    end: t / 1000 + 2,
    target_request: 4,
    last: 1800,
  };
  const score = { block: 2, id: 'A0', request: 4, answer_ms: 700, sound_ms: 450 };
  for (const [offset, first, marker, valid] of [
    [8000, 200, 8300, false],
    [2100, 411, 2400, false],
    [2100, 200, 2511, false],
    [2100, 200, 2510, true],
    [2100, 200, 2400, true],
  ]) {
    const got = report(
      [b],
      [p],
      [score],
      [{ at: t + offset, arm: 'claude', status: 200, first_ms: first, tool: false, still: false }],
      [{ at: t + marker, status: 200 }],
    );
    assert.equal(got.blocks[0].assigned.answer.median_ms, 700);
    assert.equal(got.rows[0].actual, valid ? 'claude' : 'unknown');
    assert.equal(got.rows[0].verified, valid);
    assert.equal(got.blocks[0].verified.answer.n, Number(valid));
    if (!valid) assert.equal(got.rows[0].agent_first_ms, null);
  }
});

test('successful tool and resume can agree at block level while the play stays unresolved', () => {
  const block = { block: 2, arm: 'claude', ids: ['last'], start_ms: 1000, end_ms: 30000 };
  const p = {
    block: 2,
    id: 'last',
    target_request: 7,
    start: 1,
    end: 3,
    last: 1800,
    completed: true,
  };
  const score = { block: 2, id: 'last', request: 7, answer_ms: 2200, sound_ms: 2200 };
  const posts = [
    { at: 3200, arm: 'claude', status: 200, tool: true, first_ms: 200, resume: false },
    { at: 4100, arm: 'claude', status: 200, tool: false, first_ms: 700, resume: true },
  ];
  for (const delay of [0, 124]) {
    const markers = [
      { at: 3400, status: 200 },
      { at: 5000 + delay, status: 200 },
    ];
    const [r] = report([block], [p], [score], posts, markers).rows;
    assert.equal(r.played, true);
    assert.equal(r.request_match, true);
    assert.equal(r.verified, delay === 0);
    assert.equal(r.actual, delay === 0 ? 'claude' : 'unknown');
    assert.equal(r.fallback, false);
  }
});
