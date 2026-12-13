import test from 'node:test';
import assert from 'node:assert/strict';
import { fallback } from './fallback.mjs';
const ids = Array.from({ length: 10 }, (_, i) => i);
const t = 1800000000;
const raw = JSON.stringify({
  phase: 'paired',
  blocks: ['autonomous', 'claude'].map((arm, i) => ({
    block: i + 1,
    arm,
    ids,
    start_ms: (t + 20 * i - 20) * 1000,
    end_ms: (t + 20 * i) * 1000,
  })),
  plays: [1, 2].flatMap((block) => ids.map((id) => ({ block, id }))),
});
function run(n, k, v, extra = {}, resumes = []) {
  const log = Array.from({ length: n }, (_, i) => ({
    time: t + i,
    engine: 'claude',
    chat: true,
    done_ms: 800,
    first_ms: null,
    resume: false,
    ...(i < k
      ? { status: 200, chars: 9 }
      : { status: 503, chars: 0, kind: 'fail', reason: 'timeout' }),
    ...extra,
  }));
  for (const [i, success] of resumes.entries())
    log.push({ ...log[success ? 0 : n - 1], time: t + n + i, resume: true });
  log.push({ ...log[0], time: t + 20 }, { ...log[0], time: t - 1 });
  const voice = Array.from({ length: n + resumes.length }, (_, i) => ({
    at: (t + i) * 1000,
    status: i < v ? 200 : 503,
  }));
  voice.push({ at: (t + 20) * 1000, status: 200 });
  return fallback(raw, log.map((x) => JSON.stringify(x)).join('\n'), voice);
}
test('strict window, 80 percent, minimum five and one-marker tolerance', () => {
  for (const [n, k, v, ok] of [
    [4, 4, 4, false],
    [5, 4, 4, true],
    [5, 3, 3, false],
    [5, 4, 2, false],
    [7, 7, 7, true],
    [8, 7, 7, true],
    [9, 7, 7, false],
    [10, 8, 7, true],
    [10, 8, 9, true],
    [10, 8, 6, false],
    [10, 8, 10, false],
    [12, 11, 11, true],
  ]) {
    const r = run(n, k, v);
    assert.deepEqual(
      [r.questions, r.answered, r.voice_answered, r.voice_fallback, r.resumes, r.eligible],
      [n, k, v, n - v, 0, ok],
    );
  }
});
test('missing resume or inconsistent engine fails closed', () => {
  assert.throws(() => run(10, 9, 9, { resume: undefined }));
  assert.throws(() => run(10, 9, 9, { engine: null }));
});
test('through-2 counts result requests only for marker agreement', () => {
  const r = run(14, 14, 16, {}, [true, true]);
  assert.deepEqual(
    [
      r.questions,
      r.answered,
      r.resumes,
      r.resumes_answered,
      r.request_successes,
      r.voice_answered,
      r.eligible,
    ],
    [14, 14, 2, 2, 16, 16, true],
  );
  assert.equal(run(14, 14, 14, {}, [true, true]).eligible, false);
  assert.equal(run(5, 3, 5, {}, [true, true]).eligible, false);
  const mixed = run(5, 4, 5, {}, [true, false]);
  assert.equal(mixed.request_successes, 5);
  assert.equal(mixed.voice_fallback, 2);
  assert(mixed.eligible);
});
