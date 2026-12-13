import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { prepare, score, stats, stagesOf } from './scorer.mjs';

test('median and nearest-rank tail retain slow fallback and skip only missing times', () => {
  assert.deepEqual(stats([3300, null, 1900]), { n: 2, median_ms: 2600, p90_ms: 3300 });
  assert.equal(stats([]).median_ms, null);
  assert.equal(stats([10, 9, 8, 7, 6, 5, 4, 3, 2, 1]).p90_ms, 9);
});

test('stage projection drops all text, rejects a nonnumeric timing', () => {
  assert.deepEqual(stagesOf('{"a":{"turn":2,"decided_at_us":10,"text":"discard"}}'), [
    { turn: 2, decided_at_us: 10 },
  ]);
  assert.deepEqual(stagesOf('{"a":{"turn":4,"decided_at_us":null}}'), []);
  assert.throws(() => stagesOf('{"a":{"turn":1,"decided_at_us":"bad"}}'));
});

function topic(dir, name, type, cadence, events) {
  const topic = 'voice/' + name;
  const kind = name === 'timing' ? 'latest' : 'event';
  const declaration = { type: 'lamp_msgs/Voice' + type, kind, version: 1, ...cadence };
  const rows = [{ topic, declaration }];
  for (const [at_us, payload] of events) {
    const seq = rows.length;
    const header = {
      boot: 'ab'.repeat(8),
      topic,
      source: 'voice',
      enc: 'json',
      kind,
      type: declaration.type,
      at_us,
      at_unix_ms: 1800000000000 + (at_us - 30000000) / 1000,
      seq,
    };
    if (name !== 'turn')
      Object.assign(payload, {
        stamp: { at_us, clock_id: 'clock', sequence: seq },
        session_id: 'session',
        turn: payload.request,
      });
    rows.push({ header, payload_b64: Buffer.from(JSON.stringify(payload)).toString('base64') });
  }
  writeFileSync(
    join(dir, 'bus', 'voice_' + name + '.jsonl'),
    rows.map((r) => JSON.stringify(r)).join('\n') + '\n',
  );
}

test('real #9658 reader separates cue and answer, missing stage and missing reply', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'mind-test-'));
  t.after(() => rmSync(dir, { recursive: true }));
  const reader = prepare(dir);
  mkdirSync(join(dir, 'bus'));
  topic(dir, 'turn', 'Turn', {}, [
    [34400000, { request: 1, verdict: 'answered' }],
    [94400000, { request: 2, verdict: 'answered' }],
  ]);
  topic(dir, 'timing', 'Timing', { period_ms: 100, lifespan_ms: 500 }, []);
  const playout = (request, start_us) => [
    start_us - 40000,
    { request, start_us, end_us: start_us + 20000, level: 0.2 },
  ];
  topic(dir, 'playout', 'Playout', { period_ms: 20, lifespan_ms: 200 }, [
    playout(1, 35200000),
    playout(1, 36200000),
    playout(2, 95200000),
  ]);
  const plays = [0, 1, 2].map((i) => ({
    block: 1,
    id: 'A' + i,
    last: 2650,
    start: String(1800000000 + i * 60),
    end: String(1800000004 + i * 60),
  }));
  const rows = score(dir, reader, plays, [
    {
      turn: 1,
      decided_at_us: 34400100,
      words_ms: 200,
      chat_first_ms: 900,
      cue_ms: 800,
      first_answer_audio_ms: 1800,
    },
  ]);
  assert.deepEqual(
    rows.map((r) => r.sound_ms),
    [2550, 2550, null],
  );
  assert.deepEqual(
    rows.map((r) => r.answer_ms),
    [3550, null, null],
  );
  assert.deepEqual(
    rows.map((r) => r.words_to_chat_ms),
    [700, null, null],
  );
});

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fixture, ids } from './fixture.test-helper.mjs';
import { plan } from './blocks.mjs';
import { existsSync } from 'node:fs';
import { categories, sha } from './clips.mjs';

for (const phase of ['paired', 'before', 'after'])
  test('score sealed ' + phase + ' targets with native readers and route receipts', (t) => {
    const { run: dir, code, env } = fixture(t);
    const save = (file, obj) => writeFileSync(join(dir, file + '.json'), JSON.stringify(obj));
    mkdirSync(join(dir, 'bus'));
    const blocks = [],
      plays = [],
      stages = [],
      requests = [],
      voice = [],
      turns = [],
      out = [];
    for (const { block, arm, ids: talk } of plan(phase, ids)) {
      const start = 1800000000 + 1000 * (block - 1);
      blocks.push({
        block,
        arm,
        ids: talk,
        switch_ms: 40,
        check_ms: start * 1000 - 5000,
        start_ms: start * 1000,
        end_ms: (start + 900) * 1000,
      });
      function add(at, status) {
        requests.push({
          at,
          arm,
          status,
          still: false,
          tool: false,
          first_ms: status === 200 ? 430 : null,
        });
        voice.push({ at: at + 500, status });
      }
      const status = arm === 'autonomous' ? 503 : 200;
      if (phase === 'paired') add(start * 1000 + 10, status);
      for (const [i, id] of talk.entries()) {
        const n = plays.length + 1,
          at = start + 5 + i * 60,
          mono = 30000000 + (at - 1800000000) * 1000000;
        plays.push({
          id,
          block,
          last: 3000,
          target_request: n,
          completed: true,
          category: categories[Math.floor(ids.indexOf(id) / 20)],
          start: String(at),
          end: String(at + 4),
          length_differs: false,
        });
        turns.push([mono + 4400000, { request: n, verdict: 'answered' }]);
        out.push([
          mono + 5160000,
          { request: n, start_us: mono + 5200000, end_us: mono + 5220000, level: 0.1 },
        ]);
        if (phase === 'paired') add(at * 1000 + 4300, n === 19 ? 503 : status);
        stages.push({
          turn: n,
          decided_at_us: mono + 4400000,
          words_ms: 50,
          chat_first_ms: 380,
          first_answer_audio_ms: 800,
        });
      }
    }
    topic(dir, 'turn', 'Turn', {}, turns);
    topic(dir, 'timing', 'Timing', { period_ms: 100, lifespan_ms: 500 }, []);
    topic(dir, 'playout', 'Playout', { period_ms: 20, lifespan_ms: 200 }, out);
    save('collection', {
      plays,
      blocks,
      complete: true,
      phase,
      reason: null,
    });
    save('voice', voice);
    save('requests', requests);
    save('numeric-stages', stages);
    const scorePath = join(code, 'score.mjs');
    const run = (name) =>
      execFileSync(process.execPath, [scorePath, dir, join(dir, name)], { env, stdio: 'pipe' });
    run('out');
    const got = JSON.parse(readFileSync(join(dir, 'out/report.json')));
    assert.equal(got.rows.length, phase === 'paired' ? 200 : 10);
    assert.equal(got.blocks[0].assigned.answer.median_ms, 2200);
    assert.equal(got.blocks[0].assigned.words_to_chat.p90_ms, 330);
    assert.equal(got.blocks[0].assigned.chat_first.p90_ms, 380);
    assert(got.blocks.every((b) => b.first_reply_verified));
    if (phase === 'paired') {
      assert.equal(got.totals.claude.verified.n, 99);
      assert.equal(got.totals.claude.assigned.fallback, 1);
      assert.equal(got.totals.autonomous.verified.n, 100);
      assert.equal(got.totals.autonomous.categories.social.n, 20);
      save('collection', {
        phase,
        blocks: blocks.slice(0, 2),
        plays: plays.slice(0, 20),
        complete: false,
        reason: null,
      });
      run('early');
      rmSync(join(dir, 'requests.json'));
      const log =
        requests
          .slice(0, 22)
          .map((q) => {
            const pass = q.arm === 'autonomous';
            const ok = q.status === 200;
            const duration = ok ? 1000 : 30;
            return JSON.stringify({
              time: q.at / 1000,
              chat: true,
              engine: pass ? null : 'claude',
              first_ms: q.first_ms,
              done_ms: duration,
              chars: ok ? 31 : 0,
              status: q.status,
              ...(ok ? {} : pass ? { kind: 'pass' } : { kind: 'fail', reason: 'warming' }),
            });
          })
          .join('\n') + '\n';
      writeFileSync(join(dir, 'adapter.jsonl'), log);
      const checkpoint = (name) =>
        JSON.parse(
          execFileSync(process.execPath, [join(code, 'checkpoint.mjs'), dir, join(dir, name)], {
            env,
            stdio: 'pipe',
          }),
        );
      const counts = checkpoint('count');
      assert.equal(counts.claude, 9);
      assert.equal(counts.takeovers, 1);
      assert.equal(counts.takeover_cases[0].id, plays[18].id);
      assert.equal(counts.takeover_cases[0].reason, 'warming');
      assert.equal(counts.collection_sha256, sha(readFileSync(join(dir, 'collection.json'))));
      assert.equal(
        readFileSync(join(dir, 'count/routes.tsv'), 'utf8').trim().split('\n').length,
        21,
      );
      assert.deepEqual(checkpoint('repeat'), counts);
      assert(!existsSync(join(dir, 'decision.json')));
      assert.equal(JSON.parse(readFileSync(join(dir, 'early/report.json'))).rows.length, 20);
    }
    plays[0].id = plays[1].id;
    save('collection', { phase, blocks, plays, complete: true, reason: null });
    assert.throws(() => run('bad'));
  });
