// One closed segment, offline. Never open the judge file or the agent's session.
import assert from 'node:assert/strict';
import { join, resolve } from 'node:path';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { nightAdapter } from './night-adapter.mjs';
import { prepare, score, stagesOf } from './scorer.mjs';
import { endpointStages, useEndpointJoin } from './endpoint.mjs';
import { report } from './report.mjs';
import { categories, setHash, sha } from './clips.mjs';

process.umask(0o077);
try {
  const dir = resolve(process.argv[2]),
    out = resolve(process.argv[3]);
  const timing = process.argv[4] === '--timing-only';
  assert(process.argv.length === (timing ? 5 : 4));
  const raw = (name) => readFileSync(join(dir, name), 'utf8');
  const read = (name) => JSON.parse(raw(name + '.json'));
  const { phase, arm, list, blocks, plays, complete, segment } = read('collection');
  const child = read('child');
  const control = phase === 'before',
    long = list === 'long';
  assert(
    complete === true &&
      Number.isSafeInteger(segment) &&
      segment > 0 &&
      blocks.length &&
      plays.length,
  );
  assert(
    control
      ? arm === 'direct' && list === 'sealed'
      : phase === 'long' && (long ? arm === 'claude' : list === 'sealed' && arm === 'codex'),
  );
  assert(
    child.phase === phase &&
      child.arm === arm &&
      child.list === list &&
      child.from === blocks[0].start_ms,
  );
  const set = readFileSync(process.env.MIND_SET);
  assert.equal(sha(set), setHash);
  const ids = JSON.parse(set).cases.map((c) => c.id);
  let cursor = 0;
  for (const [i, b] of blocks.entries()) {
    assert(b.arm === arm && Number.isSafeInteger(b.block) && b.block > 0 && b.ids.length > 0);
    assert(
      Number.isSafeInteger(b.start_ms) && Number.isSafeInteger(b.end_ms) && b.end_ms > b.start_ms,
    );
    if (i) assert(blocks[i - 1].block + 1 === b.block && blocks[i - 1].end_ms <= b.start_ms);
    if (!long) assert(b.block <= (control ? 1 : 10) && b.ids.length <= 10);
    else
      assert(
        b.ids.length === 1 ||
          (b.ids.length === 2 &&
            /^story\d$/.test(b.ids[0]) &&
            b.ids[1] === 'cut' + b.ids[0].at(-1)),
      );
    for (const [j, id] of b.ids.entries()) {
      const p = plays[cursor++];
      assert(
        p.id === id && p.block === b.block && Number.isSafeInteger(p.position) && p.position > 0,
      );
      assert(p.leg === b.leg && p.epoch === b.epoch && [1, 2].includes(p.epoch));
      if (cursor > 1) assert(p.position === plays[cursor - 2].position + 1);
      if (!long) assert(p.position === 10 * (b.block - 1) + j + 1 && id === ids[p.position - 1]);
      const index = ids.indexOf(id);
      if (index >= 0) assert(p.category === categories[Math.floor(index / 20)]);
      else assert(long && /^(?:(?:tell|ask|story|cut)\d|correct|forget)$/.test(id));
    }
  }
  assert(cursor === plays.length);
  const stages = stagesOf(
    read('numeric-stages')
      .map((a) => JSON.stringify({ a }))
      .join('\n'),
  );
  const voice = read('voice');
  const { posts, sessionLost } =
    control || timing
      ? { posts: [], sessionLost: null }
      : nightAdapter(raw('adapter.jsonl'), arm, blocks);
  const targets = plays.filter((p) => !p.skip);
  const selected = endpointStages(
    raw('bus/voice_turn.jsonl'),
    targets.map((p) => ({ ...p, block_end_ms: blocks.find((b) => b.block === p.block).end_ms })),
    stages,
  );
  mkdirSync(out, { mode: 0o700 });
  const reader = prepare(out);
  useEndpointJoin(out);
  const timed = targets.length
    ? score(out, (name, _, ...args) => reader(name, dir, ...args), targets, selected, true)
    : [];
  let next = 0;
  const scored = plays.map((p) =>
    p.skip
      ? {
          block: p.block,
          id: p.id,
          basis: 'skipped',
          answer_ms: null,
          sound_ms: null,
          request: null,
        }
      : timed[next++],
  );
  const summary = report(blocks, plays, scored, posts, voice, [arm]);
  for (const [i, row] of summary.rows.entries()) {
    const p = plays[i];
    Object.assign(row, {
      position: p.position,
      epoch: p.epoch,
      leg: p.leg,
      wake_to_speaking_ms: p.waits?.wake_to_speaking_ms ?? null,
      cut_attempt: p.cut_attempt === true,
    });
  }
  const result = {
    phase,
    arm,
    list,
    segment,
    timing_only: timing,
    snapshot_session_lost_ms: sessionLost,
    collection_sha256: sha(raw('collection.json')),
    block_interruptions: control || timing ? null : posts.filter((p) => p.status === 499).length,
    stage_rows: stages.length,
    matched_stages: selected.length,
    ...summary,
  };
  writeFileSync(join(out, 'report.json'), JSON.stringify(result, null, 2) + '\n', { flag: 'wx' });
} catch {
  console.error('No overnight report. Check segment, set, receipts and output directory.');
  process.exitCode = 1;
}
