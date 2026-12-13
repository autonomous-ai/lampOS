#!/usr/bin/env node
// Offline. Keep inputs immutable. Run with a new destination each time.
import assert from 'node:assert/strict';
import { join, resolve } from 'node:path';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { prepare, score, stagesOf } from './scorer.mjs';
import { report, arms } from './report.mjs';

process.umask(0o077);
try {
  const dir = resolve(process.argv[2]),
    output = resolve(process.argv[3]);
  const read = (name) => JSON.parse(readFileSync(join(dir, name), 'utf8'));
  const { blocks, plays, task, task_switch_ms, look, complete, reason } = read('collection.json');
  assert(blocks.length > 0 && blocks.length <= 7 && plays.length <= 75);
  for (const [i, b] of blocks.entries()) {
    assert(b.block === i + 1 && b.arm === arms[i % 4] && b.leg === (i < 4 ? 'talk' : 'look'));
    assert(Number.isFinite(b.switch_ms) && b.switch_ms >= 0);
    if (i) assert(blocks[i - 1].end_ms <= b.start_ms);
  }
  assert(
    ['unmeasured', 'passed', 'unproven'].includes(task) &&
      ['deferred', 'started', 'complete'].includes(look),
  );
  assert(typeof complete === 'boolean');
  const voice = read('voice.json');
  const stages = stagesOf(
    read('numeric-stages.json')
      .map((a) => JSON.stringify({ a }))
      .join('\n'),
  );
  const requests = read('requests.json');
  for (const r of requests) {
    assert(arms.includes(r.arm) && [200, 503].includes(r.status));
    assert(r.first_ms === null || (Number.isFinite(r.first_ms) && r.first_ms >= 0));
    assert(typeof r.still === 'boolean' && typeof r.tool === 'boolean');
  }
  mkdirSync(output);
  const reader = prepare(output);
  const scored = score(output, (name, _, ...args) => reader(name, dir, ...args), plays, stages);
  const data = report(blocks, plays, scored, requests, voice);
  const summary = { complete, interrupted: reason !== null, task, task_switch_ms, look, ...data };
  writeFileSync(join(output, 'report.json'), JSON.stringify(summary, null, 2) + '\n', {
    flag: 'wx',
  });
} catch {
  console.error('No report. Check the pinned readers, timing and route receipts.');
  process.exitCode = 1;
}
