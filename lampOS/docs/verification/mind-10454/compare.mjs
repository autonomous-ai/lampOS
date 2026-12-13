// Local only. Report matching positions, never subtract two unpaired medians.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { stats } from './scorer.mjs';
import { times } from './report.mjs';

function difference(rows, other) {
  assert.equal(rows.length, other.length);
  for (const [i, r] of rows.entries())
    assert(r.id === other[i].id && r.category === other[i].category);
  function delta(key, verified) {
    const diffs = [];
    for (const [i, r] of rows.entries()) {
      const o = other[i];
      if (verified && (!r.verified || !o.verified)) continue;
      if (Number.isFinite(r[key]) && Number.isFinite(o[key])) diffs.push(r[key] - o[key]);
    }
    return stats(diffs);
  }
  return {
    cases: rows.length,
    answer: delta('answer_ms', false),
    sound: delta('sound_ms', false),
    verified_answer: delta('answer_ms', true),
    verified_sound: delta('sound_ms', true),
  };
}

export function compare(paired, before, after, subset = false) {
  assert(
    paired.phase === 'paired' &&
      paired.rows.length > 0 &&
      paired.rows.length <= 200 &&
      (subset || paired.rows.length % 20 === 0),
  );
  const a = paired.rows.filter((r) => r.assigned === 'autonomous');
  const c = paired.rows.filter((r) => r.assigned === 'claude');
  assert(
    a.length + c.length === paired.rows.length && new Set(a.map((r) => r.id)).size === a.length,
  );
  const summary = {
    complete: paired.complete && paired.rows.length === 200,
    autonomous: times(a),
    claude: times(c),
    claude_minus_autonomous: difference(c, a),
  };
  for (const [phase, control] of [
    ['before', before],
    ['after', after],
  ]) {
    if (!control) continue;
    assert(
      control.phase === phase &&
        control.complete &&
        control.rows.length === 10 &&
        control.rows.every((r) => r.assigned === 'direct'),
    );
    summary[phase] = {
      direct: times(control.rows),
      autonomous: times(a.slice(0, 10)),
      autonomous_minus_direct: difference(a.slice(0, 10), control.rows),
    };
  }
  return summary;
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    assert(process.argv.length >= 3 && process.argv.length <= 5);
    const data = process.argv.slice(2).map((f) => JSON.parse(readFileSync(f, 'utf8')));
    console.log(JSON.stringify(compare(...data), null, 2));
  } catch {
    console.error('Expected matching report.json files in paired, before, after order.');
    process.exitCode = 1;
  }
}
