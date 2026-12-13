import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { itinerary, restart, reserve } from './itinerary.mjs';
import { guard } from './guard.mjs';
import { prompts } from './extras.mjs';
import { sha } from './clips.mjs';

const ids = Array.from({ length: 100 }, (_, i) => 'kit' + i);
test('seals cover every synthetic prompt and exactly 42 clips', () => {
  const pins = JSON.parse(readFileSync(new URL('./extra-seal.json', import.meta.url)));
  assert.equal(Object.keys(pins).length, 42);
  assert.deepEqual(Object.keys(pins), Object.keys(prompts));
  for (const [k, v] of Object.entries(pins)) {
    assert.equal(v.text, sha(prompts[k]));
    assert.match(v.audio, /^[a-f0-9]{64}$/);
  }
});
test('only the agreed absolute end is valid in long mode', () => {
  const end = 1797203700;
  assert.throws(() => guard(end - 20000, end + 1, true));
  assert.throws(() => guard(end - 30000, end, true));
});
test('reject an infeasible late start before the first group', async () => {
  await assert.rejects(
    itinerary({ left: () => 175 * 60000 - 1 }, ids),
    /too late for mandatory legs/,
  );
});
for (const minutes of [310, 285, 195, 180, 175])
  for (const pace of [35000, 55000, 85000, 95000])
    test('one session, full legs and bounded loop at ' + pace + '/' + minutes, async () => {
      let left = minutes * 60000;
      const log = [],
        silences = [];
      let resets = 0;
      await itinerary(
        {
          left: () => left,
          play: async (c) => {
            assert.equal(c.epoch, resets + 1);
            log.push(c);
            left -= pace;
          },
          flush: async () => {
            left -= 5000;
          },
          restart: async () => {
            resets++;
            left -= 180000;
          },
          silence: async (ms) => {
            silences.push([ms, log.length]);
            left -= ms;
          },
        },
        ids,
      );
      assert.equal(resets, 1);
      assert(left > reserve);
      assert.deepEqual(
        silences.map(([ms]) => ms),
        [6, 20, 60].map((m) => m * 60000),
      );
      for (const [ms, n] of silences) assert.equal(log[n].leg, 'silence-' + ms / 60000);
      const group = (k) => log.filter((c) => c.leg === k).map((c) => c.id);
      assert.deepEqual(
        group('teach'),
        ids.slice(0, 10).map((_, i) => 'tell' + i),
      );
      assert.deepEqual(group('change'), ['correct', 'forget']);
      assert.equal(group('interrupt').length, 10);
      assert.deepEqual(group('recall-before'), group('recall-after'));
      assert.equal(group('recall-before').length, 10);
      group('loop').forEach((id, i) => assert.equal(id, ids[i % 100]));
      if (minutes <= 195)
        assert(
          log.findIndex((p) => p.leg === 'loop') > log.findIndex((p) => p.leg === 'silence-60'),
        );
      assert(group('loop').length >= (minutes === 310 ? (pace === 95000 ? 80 : 90) : 1));
    });
for (const mode of ['ok', 'timeout', 'wrong', 'preexisting', 'abort'])
  test('holder restart ' + mode, async (t) => {
    const dir = mkdtempSync(join(tmpdir(), 'checkpoint-test-'));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const ready = join(dir, 'restart-ready.json');
    if (mode === 'preexisting') writeFileSync(ready, '{}');
    let now = 0;
    const call = restart(
      dir,
      () => {
        if (mode === 'abort') throw Error('abort');
      },
      () => now,
      async () => {
        now += 100000;
        const { nonce } = JSON.parse(readFileSync(join(dir, 'restart-request.json')));
        assert.match(nonce, /^[a-f0-9]{32}$/);
        if (mode !== 'timeout')
          writeFileSync(
            ready,
            JSON.stringify({ nonce: mode === 'wrong' ? 'wrong' : nonce, ready: true }),
          );
      },
    );
    if (mode === 'ok') await call;
    else await assert.rejects(call);
  });
