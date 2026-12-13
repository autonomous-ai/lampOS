import test from 'node:test';
import assert from 'node:assert/strict';
import { arms, talk, markers, route, report } from './report.mjs';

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

test('a tool call, missing marker, crossed switch or unverified still never proves the answer', () => {
  const post = { arm: 'claude', at: 100, status: 200, first_ms: 130 };
  const voice = { at: 250, status: 200 };
  assert.equal(route('claude', [post], [voice]).actual, 'claude');
  assert.equal(route('claude', [post], []).actual, 'unknown');
  assert.equal(route('claude', [], [{ at: 120, status: 1 }]).fallback, true);
  assert.equal(route('claude', [], [{ at: 120, status: 1 }]).actual, 'unknown');
  assert.equal(route('codex', [post], [voice]).mismatch, true);
  assert.equal(route('claude', [post], [voice], true).actual, 'unknown');
  assert.equal(route('claude', [{ ...post, still: true }], [voice], true).actual, 'claude');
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

test('four matched blocks keep both bookends, misses, fallback and first-switch failures', () => {
  const blocks = [],
    plays = [],
    scored = [],
    requests = [],
    voice = [];
  for (const [block, arm] of arms.entries()) {
    const t = 1800000000 + block * 1000;
    blocks.push({
      block,
      arm,
      leg: 'talk',
      switch_ms: 20,
      check_ms: t * 1000 - 5000,
      start_ms: t * 1000,
      end_ms: (t + 995) * 1000,
    });
    const check = block === 2 ? 'claude' : arm;
    const reply = arm === 'autonomous' ? 503 : 200;
    requests.push({ at: t * 1000 - 2000, status: reply, arm: check, first_ms: null });
    voice.push({ at: t * 1000 - 1500, status: reply });
    for (const [i, id] of talk.entries()) {
      const start = t + i * 60;
      plays.push({ block, id, start, last: 3500, end: start + 4 });
      const answer = block === 2 && i === 0 ? null : 2000;
      scored.push({ block, id, answer_ms: answer, sound_ms: answer, words_to_chat_ms: 700 });
      if (answer === null) continue;
      const status = arm === 'autonomous' || (block === 1 && i === 0) ? 503 : 200;
      requests.push({
        at: start * 1000 + 4500,
        status,
        arm,
        first_ms: status === 200 ? 450 : null,
      });
      voice.push({ at: start * 1000 + 5000, status });
    }
  }
  const out = report(blocks, plays, scored, requests, voice);
  assert.equal(out.rows.length, 60);
  assert.deepEqual(
    out.blocks.map((b) => b.check_verified),
    [true, true, false, true],
  );
  assert.deepEqual(
    out.blocks.map((b) => b.verified.answer.n),
    [15, 14, 14, 15],
  );
  assert.deepEqual(
    out.blocks.map((b) => b.first_play_verified),
    [true, false, false, true],
  );
  assert.deepEqual(
    out.blocks.map((b) => b.first_reply_verified),
    [true, false, true, true],
  );
  assert.equal(out.blocks[1].assigned.answer.n, 15);
  assert.equal(out.blocks[1].fallback_played, 1);
  assert.equal(out.blocks[2].missed, 1);
  assert(out.blocks.every((b) => b.complete));
});

test('a later POST, event or marker cannot identify earlier playout even within one clip window', () => {
  const t = 1800000000000;
  const b = {
    block: 2,
    arm: 'claude',
    leg: 'talk',
    switch_ms: 5,
    check_ms: t - 500,
    start_ms: t,
    end_ms: t + 14000,
  };
  const p = { block: 2, id: 'A0', start: t / 1000, end: t / 1000 + 2, last: 1800 };
  const score = { block: 2, id: 'A0', answer_ms: 700, sound_ms: 450 };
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
