import assert from 'node:assert/strict';
const failures = new Set([
  'warming',
  'functions',
  'unanswered',
  'limit',
  'auth',
  'timeout',
  'dead',
]);
const count = (x) => Number.isSafeInteger(x) && x >= 0;
const ms = (x) => Number.isFinite(x) && x >= 0;

export function normalize(raw, engine = 'claude') {
  assert(engine === 'claude' || engine === 'codex');
  const rows = [];
  for (const line of raw.split('\n')) {
    if (!line.trim()) continue;
    const x = JSON.parse(line);
    assert(x.chat === true && Number.isFinite(x.time) && x.time >= 1e9 && x.time < 1e10);
    assert(x.engine === null || x.engine === engine);
    assert(ms(x.done_ms) && (x.first_ms === null || ms(x.first_ms)));
    assert(count(x.calls ?? 0) && count(x.tools ?? 0) && count(x.chars));
    assert(x.resume === undefined || typeof x.resume === 'boolean');
    const tool = (x.calls ?? 0) > 0;
    if (x.status === 503) {
      assert(!tool && x.chars === 0);
      if (x.engine === null) assert(x.kind === 'pass' && x.reason == null);
      else assert(x.kind === 'fail' && failures.has(x.reason));
    } else {
      assert(x.status === 200 && x.engine === engine && x.kind == null && x.reason == null);
      assert(tool || x.chars > 0);
    }
    rows.push({
      at: x.time * 1000,
      arm: x.engine ?? 'autonomous',
      status: x.status,
      first_ms: x.first_ms,
      tool,
      resume: x.resume ?? false,
      still: false,
      reason: x.reason ?? null,
    });
  }
  return rows.sort((a, b) => a.at - b.at);
}
