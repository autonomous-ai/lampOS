#!/usr/bin/env node
// Offline, one phase or a paired prefix. Never open the private judge file.
import assert from 'node:assert/strict';
import { join, resolve } from 'node:path';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { prepare, score, stagesOf } from './scorer.mjs';
import { report } from './report.mjs';
import { arms, plan } from './blocks.mjs';
import { categories, setHash, sha } from './clips.mjs';
import { endpointStages, useEndpointJoin } from './endpoint.mjs';
import { normalize } from './adapter.mjs';
import { credit, table } from './credit.mjs';
process.umask(0o077);
try {
  const corrected = process.argv[4] === '--endpoint-join';
  const dir = resolve(process.argv[2]),
    output = resolve(process.argv[3]);
  const read = (name) => JSON.parse(readFileSync(join(dir, name), 'utf8'));
  const { phase, blocks, plays, complete, reason } = read('collection.json');
  const set = readFileSync(process.env.MIND_SET);
  assert.equal(sha(set), setHash);
  const ids = JSON.parse(set).cases.map((c) => c.id);
  const expected = plan(phase, ids);
  assert(
    blocks.length > 0 && blocks.length <= expected.length && plays.length === blocks.length * 10,
  );
  assert(typeof complete === 'boolean' && (!complete || blocks.length === expected.length));
  for (const [i, b] of blocks.entries()) {
    const e = expected[i];
    assert(b.block === e.block && b.arm === e.arm);
    assert.deepEqual(b.ids, e.ids);
    assert(
      Number.isFinite(b.switch_ms) &&
        b.switch_ms >= 0 &&
        b.check_ms < b.start_ms &&
        b.start_ms < b.end_ms,
    );
    if (i) assert(blocks[i - 1].end_ms <= b.check_ms);
    for (const [j, id] of e.ids.entries()) {
      const p = plays[10 * i + j];
      assert(
        p.id === id &&
          p.block === b.block &&
          p.category === categories[Math.floor(ids.indexOf(id) / 20)],
      );
      assert(
        typeof p.completed === 'boolean' &&
          (!p.completed || Number.isSafeInteger(p.target_request)),
      );
    }
  }
  const voice = read('voice.json');
  const stages = stagesOf(
    read('numeric-stages.json')
      .map((a) => JSON.stringify({ a }))
      .join('\n'),
  );
  const requests =
    phase === 'paired'
      ? corrected
        ? normalize(readFileSync(join(dir, 'adapter.jsonl'), 'utf8'))
        : read('requests.json')
      : [];
  for (const r of requests) {
    assert(arms.includes(r.arm) && [200, 503].includes(r.status));
    assert(r.first_ms === null || (Number.isFinite(r.first_ms) && r.first_ms >= 0));
    assert(typeof r.still === 'boolean' && typeof r.tool === 'boolean');
  }
  mkdirSync(output);
  const reader = prepare(output);
  const targets = plays.filter((p) => !p.skip);
  let selected = stages;
  if (corrected) {
    useEndpointJoin(output);
    selected = endpointStages(
      readFileSync(join(dir, 'bus', 'voice_turn.jsonl'), 'utf8'),
      targets.map((p) => ({ ...p, block_end_ms: blocks[p.block - 1].end_ms })),
      stages,
    );
  }
  const timed = targets.length
    ? score(output, (name, _, ...args) => reader(name, dir, ...args), targets, selected, corrected)
    : [];
  let j = 0;
  const scored = plays.map((p) =>
    p.skip
      ? { block: p.block, id: p.id, basis: p.skip, answer_ms: null, sound_ms: null, request: null }
      : timed[j++],
  );
  const summary = {
    phase,
    complete,
    interrupted: reason !== null,
    ...report(blocks, plays, scored, requests, voice),
  };
  if (corrected) {
    summary.stage_join = 'unique_target_endpoint';
    summary.stage_rows = stages.length;
    summary.matched_stages = selected.length;
    summary.collection_sha256 = sha(readFileSync(join(dir, 'collection.json')));
    writeFileSync(join(output, 'routes.tsv'), table(summary.rows), { flag: 'wx' });
    if (phase === 'paired') summary.credit = credit(summary.rows);
  }
  writeFileSync(join(output, 'report.json'), JSON.stringify(summary, null, 2) + '\n', {
    flag: 'wx',
  });
} catch {
  console.error('No report. Check the pinned set, readers, timing and route receipts.');
  process.exitCode = 1;
}
