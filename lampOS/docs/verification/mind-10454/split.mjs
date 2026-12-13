// Offline companion. Never changes the checkpoint count or decision.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compare } from './compare.mjs';

export function admissions(lines, headers) {
  const clocks = headers.filter(Boolean).map((h) => {
    assert(Number.isSafeInteger(h.at_us) && Number.isSafeInteger(h.at_unix_ms) && h.boot);
    return h.at_unix_ms - h.at_us / 1000;
  });
  assert(clocks.length && new Set(headers.filter(Boolean).map((h) => h.boot)).size === 1);
  const lo = Math.floor(Math.min(...clocks)),
    hi = Math.ceil(Math.max(...clocks)) + 1;
  assert(hi - lo <= 100);
  return lines.map((a) => {
    assert(Number.isSafeInteger(a.turn) && Number.isSafeInteger(a.at_us) && a.at_us >= 0);
    const basis = a.admission_basis;
    const task = ['schedule_reminder', 'offline_ring'].includes(basis);
    const explicit = ['task', 'person', 'system', 'app'].includes(a.origin);
    if (task && explicit) assert.equal(a.origin, 'task');
    return {
      lo: a.at_us / 1000 + lo,
      hi: a.at_us / 1000 + hi,
      kind: task || a.origin === 'task' ? 'task' : explicit ? 'other' : 'unknown',
    };
  });
}

function uncertainty(p) {
  if (p.uncertainty_ms !== undefined)
    return Number.isSafeInteger(p.uncertainty_ms) && p.uncertainty_ms >= 0
      ? p.uncertainty_ms
      : null;
  return Number.isFinite(p.rtt_ms) && p.rtt_ms >= 0 ? Math.ceil(p.rtt_ms / 2) + 2 : null;
}

export function split(collection, report, events, complete) {
  assert(
    collection.phase === 'paired' &&
      report.phase === 'paired' &&
      collection.plays.length === report.rows.length,
  );
  const all = compare(report);
  const marked = report.rows.map((r, i) => {
    const p = collection.plays[i],
      b = collection.blocks.find((x) => x.block === p.block);
    assert(r.id === p.id && r.block === p.block && b.arm === r.assigned);
    if (p.skip) return { ...r, task: null };
    const start = Number(p.start) * 1000;
    const next = collection.plays[i + 1];
    const cap = next?.start ? Number(next.start) * 1000 : Infinity;
    const stop = Math.min(Number(p.end) * 1000 + 25000, b.end_ms, cap);
    assert(start >= b.start_ms && stop > start);
    const u = uncertainty(p),
      v = Number.isFinite(cap) ? uncertainty(next) : 0;
    if (u === null || v === null) return { ...r, task: null };
    // Both the native end and a following target can bound the window.
    const outerEnd = Math.min(Number(p.end) * 1000 + 25000 + u, b.end_ms + u, cap + Math.max(u, v));
    const innerEnd = Math.min(stop - u, cap - v);
    const hits = events.filter((e) => e.kind !== 'other' && e.hi >= start - u && e.lo < outerEnd);
    const certain = hits.some((e) => e.kind === 'task' && e.lo >= start + u && e.hi < innerEnd);
    return { ...r, task: certain ? true : hits.length || !complete ? null : false };
  });
  const remove = new Set(marked.filter((r) => r.task !== false).map((r) => r.id));
  const rows = marked.filter((r) => !remove.has(r.id));
  const byArm = {};
  for (const arm of ['autonomous', 'claude']) {
    const selected = marked.filter((r) => r.assigned === arm);
    const reasons = {};
    for (const r of selected.filter(
      (r) => r.fallback && r.played && r.request_match && r.actual === 'autonomous',
    )) {
      const reason = r.adapter_reason ?? 'unknown';
      reasons[reason] = (reasons[reason] ?? 0) + 1;
    }
    byArm[arm] = {
      credited: selected.filter((r) => r.verified).length,
      taken_over: Object.values(reasons).reduce((a, b) => a + b, 0),
      reasons,
      no_timed_answer: selected.filter((r) => !r.played).length,
      unresolved: selected.filter(
        (r) =>
          r.played && !r.verified && !(r.fallback && r.request_match && r.actual === 'autonomous'),
      ).length,
      task: selected.filter((r) => r.task === true).length,
      unknown_task: selected.filter((r) => r.task === null).length,
    };
  }
  return {
    byArm,
    all,
    clean_pairs: rows.length / 2,
    without_tasks: rows.length ? compare({ ...report, rows }, undefined, undefined, true) : null,
    marks: marked.map(({ block, id, task }) => ({ block, id, task })),
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [dir, file, projection] = process.argv.slice(2);
    const read = (f) => JSON.parse(readFileSync(f, 'utf8'));
    const collection = read(join(dir, 'collection.json')),
      report = read(file);
    let events = [],
      complete = false;
    if (projection) {
      const data = read(projection);
      const headers = readFileSync(join(dir, 'bus', 'voice_turn.jsonl'), 'utf8')
        .trim()
        .split('\n')
        .map((s) => JSON.parse(s).header);
      assert(data.vid === read(join(dir, 'child.json')).vid && /^[0-9a-f]{32}$/.test(data.vid));
      events = admissions(data.rows, headers);
      complete = data.complete === true && events.length > 0;
    }
    console.log(JSON.stringify(split(collection, report, events, complete), null, 2));
  } catch {
    console.error('Check paired report, matching collection and admission coverage.');
    process.exitCode = 1;
  }
}
