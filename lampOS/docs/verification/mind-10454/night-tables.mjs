// Aggregate only closed segments. No transcript, judge data or agent session.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { sha } from './clips.mjs';
import { stats } from './scorer.mjs';

const wakes = ['50c0ed22', 'ce5bd67a'];
const legs = ['teach', 'silence-6', 'silence-20', 'silence-60', 'loop', 'change',
  'recall-before', 'recall-after', 'interrupt'];
const count = (rows, f) => rows.filter(f).length;
const taken = (r) => Number.isSafeInteger(r.target_request) && r.target_request > 0;
function totals(rows) {
  const played = rows.filter((r) => !r.skip);
  const sound = stats(played.map((r) => r.sound_ms));
  return [
    played.length, count(played, taken), count(played, (r) => r.completed),
    rows.length - played.length, sound.n, sound.median_ms, sound.p90_ms,
    count(played, (r) => r.verified), count(played, (r) => r.cut_attempt),
  ].map((n) => n === null ? '-' : Math.round(n)).join('/');
}

export function tables(parts, mapping, root = null) {
  assert(parts.length);
  const rows = [], output = ['played/taken/completed/skipped/sounds/p50ms/p90ms/verified/cutAttempts'];
  const losses = new Set();
  let blocks = 0, previousEnd = 0, interrupts = 0, timingOnly = 0;
  for (const [index, { raw, report }] of parts.entries()) {
    const c = JSON.parse(raw);
    const n = index + 1;
    assert(c.complete === true && c.segment === n && report.segment === n);
    assert(c.phase === 'long' && c.list === 'long' && c.arm === 'claude');
    assert(report.collection_sha256 === sha(raw) && c.plays.length === report.rows.length);
    assert(c.blocks.length && c.plays.length);
    for (const b of c.blocks) {
      assert(b.block === ++blocks && b.start_ms >= previousEnd && b.end_ms > b.start_ms);
      previousEnd = b.end_ms;
    }
    if (report.timing_only) timingOnly++;
    else {
      assert(Number.isSafeInteger(report.block_interruptions) && report.block_interruptions >= 0);
      interrupts += report.block_interruptions;
      for (const t of report.snapshot_session_lost_ms) {
        assert(Number.isFinite(t));
        losses.add(t);
      }
    }
    for (const [j, p] of c.plays.entries()) {
      const r = report.rows[j], m = mapping[rows.length];
      assert(p.position === rows.length + 1 && m.position === p.position && m.block === p.block);
      assert(m.skipped === Boolean(p.skip) && typeof p.completed === 'boolean');
      for (const k of ['id','position','block','epoch','leg','target_request','completed'])
        assert.equal(r[k], p[k]);
      assert([1,2].includes(r.epoch) && legs.includes(r.leg));
      assert(r.sound_ms === null || Number.isFinite(r.sound_ms));
      assert(!r.completed || (taken(r) && !p.skip));
      const cut = /^cut[0-9]$/.test(p.id);
      if (cut) {
        const prior = rows.at(-1);
        assert(m.wake_id === null && m.wake_position === p.position - 1);
        assert(prior.block === p.block && prior.id === 'story' + p.id.at(-1) && prior.cut_attempt);
      } else assert(wakes.includes(m.wake_id) && m.wake_position === p.position);
      rows.push({ ...r, skip: Boolean(p.skip), wake: m.wake_id, cut, segment: n,
        silent: p.waits?.wake === 'silent' });
    }
    output.push('S' + n + ' ' + totals(rows.slice(-c.plays.length)));
  }
  if (root) {
    assert(root.complete === true && root.code === 0 && root.closed_blocks === blocks);
    assert(root.segments === parts.length && root.plays.length === rows.length && mapping.length === rows.length);
    assert.deepEqual(root.plays, parts.flatMap(({raw}) => JSON.parse(raw).plays));
    assert.deepEqual(root.blocks, parts.flatMap(({raw}) => JSON.parse(raw).blocks));
    const pauses = root.events.filter((e) => e.kind === 'silence');
    assert.deepEqual(pauses.map((e) => e.ms), [360000,1200000,3600000]);
    assert(pauses.every((e) => typeof e.quiet === 'boolean'));
    output.push('quiet6/20/60 ' + pauses.map((e) => Number(e.quiet)).join('/'));
    output.push('restartEvents ' + count(root.events, (e) => e.kind === 'restart'));
  }
  output.push((root ? 'final ' : 'prefix ') + totals(rows));
  output.push('timingOnlySegments/block499/snapshotLosses ' + [timingOnly, interrupts, losses.size].join('/'));
  for (const epoch of [1,2]) {
    const current = rows.filter((r) => r.epoch === epoch);
    for (const leg of [...legs, 'cut']) {
      const group = current.filter((r) => (r.cut ? 'cut' : r.leg) === leg);
      if (group.length) output.push('E' + epoch + ' ' + leg + ' ' + totals(group));
    }
    for (const prefix of ['tell','ask']) {
      const mask = Array.from({length:10}, (_, i) => {
        const matches = current.filter((r) => r.id === prefix + i);
        assert(matches.length <= 1);
        const r = matches[0];
        return !r ? '-' : r.skip ? 'S' : r.completed ? 'C' : taken(r) ? 'T' : 'M';
      }).join('');
      if (mask !== '----------') output.push('E' + epoch + ' ' + prefix + ' ' + mask);
    }
    for (const id of ['correct','forget']) {
      const group = current.filter((r) => r.id === id);
      if (group.length) output.push(id + ' ' + totals(group));
    }
  }
  for (const wake of wakes) {
    const group = rows.filter((r) => r.wake === wake);
    const sets = {
      sealed: group.filter((r) => r.leg === 'loop' || r.leg.startsWith('silence-')),
      extras: group.filter((r) => r.leg !== 'loop' && !r.leg.startsWith('silence-')),
    };
    for (const [name, set] of Object.entries(sets)) {
      if (!set.length) continue;
      output.push(wake + ' ' + name + ' ' + totals(set));
      output.push(wake + ' ' + name + '-silent ' + totals(set.filter((r) => r.silent)));
    }
  }
  return output.join('\n');
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const [dir, wake, ...paths] = process.argv.slice(2);
    const final = paths.at(-1) === '--final';
    if (final) paths.pop();
    const read = (path) => readFileSync(path, 'utf8');
    const parts = paths.map((path, i) => ({
      raw: read(join(dir, 'segment-' + (i + 1), 'collection.json')),
      report: JSON.parse(read(path)),
    }));
    const map = read(wake).split('\n').filter(Boolean).map((s) => JSON.parse(s));
    console.log(tables(parts, map, final ? JSON.parse(read(join(dir, 'collection.json'))) : null));
  } catch {
    console.error('No tables. Check ordered closed segments, matching reports, wake positions and completion.');
    process.exitCode = 1;
  }
}
