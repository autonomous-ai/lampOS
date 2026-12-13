import assert from 'node:assert/strict';
import test from 'node:test';
import { normalize } from './adapter.mjs';
import { route } from './report.mjs';

// The holder's five made-up lines from c7672303877.
const examples = `
{"time":1797160100.125,"engine":"claude","first_ms":912.4,"chars":41,"status":200,"fresh":false,"replay":false,"chat":true,"resume":false,"tools":27,"notes":1,"done_ms":1420.9}
{"time":1797160103.300,"engine":"claude","first_ms":1310.0,"chars":0,"status":200,"fresh":false,"replay":false,"chat":true,"resume":false,"tools":27,"notes":1,"calls":1,"done_ms":1311.2}
{"time":1797160104.050,"engine":"claude","first_ms":640.7,"chars":22,"status":200,"fresh":false,"replay":false,"chat":true,"resume":true,"tools":27,"done_ms":905.3}
{"time":1797160110.500,"engine":null,"first_ms":null,"chars":0,"status":503,"fresh":false,"replay":false,"chat":true,"kind":"pass","done_ms":21.8}
{"time":1797160120.700,"engine":"claude","first_ms":null,"chars":0,"status":503,"fresh":false,"replay":false,"chat":true,"resume":false,"tools":28,"kind":"fail","reason":"functions","done_ms":14.2}
`;
test('all five v5 chat shapes, absent setting, tool and fallback', () => {
  const r = normalize(examples);
  assert.equal(r.length, 5);
  assert.equal(r[0].at, 1797160100125);
  assert.deepEqual(
    r.map((q) => q.tool),
    [false, true, false, false, false],
  );
  assert.equal(r[2].resume, true);
  assert.equal(r[3].arm, 'autonomous');
  assert.equal(r[4].reason, 'functions');
  assert.equal(route('claude', [r[4]], [{ at: r[4].at + 20, status: 503 }]).actual, 'autonomous');
});
test('reject non-chat, non-final or contradictory status and malformed receipt fields', () => {
  const rows = examples
    .trim()
    .split('\n')
    .map((x) => JSON.parse(x));
  const one = (changes) => normalize(JSON.stringify({ ...rows[0], ...changes }));
  for (const change of [
    { chat: false },
    { time: null },
    { engine: null },
    { status: 503 },
    { calls: -1 },
    { chars: 0 },
    { first_ms: -1 },
    { done_ms: null },
  ]) {
    assert.throws(() => one(change));
  }
  assert.throws(() => normalize(JSON.stringify({ ...rows[4], reason: 'other' })));
  assert(!JSON.stringify(one({ extra: 'discard' })).includes('discard'));
});
