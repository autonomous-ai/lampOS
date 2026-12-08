import assert from 'node:assert/strict';
import { readFileSync, realpathSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const arms = ['off', 'on'];
const ranks = (xs) => {
  const values = xs.toSorted((a, b) => a - b);
  return {
    n: values.length,
    p50: values[Math.ceil(values.length * 0.5) - 1] ?? null,
    p90: values[Math.ceil(values.length * 0.9) - 1] ?? null,
  };
};
const factKey = (r) => JSON.stringify([r.play, r.request, r.verdict_seq]);

// Actual playback receipts supply the executed arm. A planned switch or a
// missing receipt cannot establish which executable/configuration ran.
export function paired(order, plays, room, facts = { rows: [] }) {
  assert.equal(room.scorer, '5657c4f81');
  assert.equal(room.segment, 's0');
  assert.equal(room.played, plays.length);
  assert.equal(room.played + room.unplayed, order.length);
  const executions = new Map();
  const planned = new Map();
  const byClip = new Map();
  for (const r of order) {
    assert(Number.isSafeInteger(r.attempt) && r.attempt > 0 && !planned.has(r.attempt));
    assert(arms.includes(r.arm) && typeof r.clip === 'string' && /^\d+$/.test(r.clip));
    assert(typeof r.direct_rule === 'boolean' && Number.isSafeInteger(r.s0_play));
    const pair = byClip.get(r.clip) ?? {};
    assert(!pair[r.arm]);
    assert(
      Object.values(pair).every(
        (other) => other.s0_play === r.s0_play && other.direct_rule === r.direct_rule,
      ),
    );
    pair[r.arm] = r;
    planned.set(r.attempt, r);
    byClip.set(r.clip, pair);
  }
  assert([...byClip.values()].every((pair) => pair.off && pair.on));
  for (const p of plays) {
    assert(planned.has(p.attempt));
    assert.equal(planned.get(p.attempt).clip, p.clip);
    assert(p.arm == null || arms.includes(p.arm));
    assert(!executions.has(p.attempt));
    executions.set(p.attempt, p);
  }
  const byPlay = new Map(),
    cuts = new Map(),
    seen = new Set();
  for (const f of facts.rows) {
    assert(!cuts.has(factKey(f)));
    assert(['expected', 'contradicted', 'unresolved'].includes(f.whole_emitted));
    cuts.set(factKey(f), f);
  }
  let outside = 0;
  for (const v of room.answered) {
    assert(typeof v.reason === 'string' && /^[a-z][a-z0-9_]{0,63}$/.test(v.reason));
    assert(typeof v.boot === 'string' && Number.isSafeInteger(v.verdict_seq));
    const identity = JSON.stringify([v.boot, v.verdict_seq]);
    assert(!seen.has(identity));
    seen.add(identity);
    if (v.play == null) {
      outside++;
      continue;
    }
    assert(executions.has(v.play) && typeof v.clip === 'string');
    assert.equal(executions.get(v.play).clip, v.clip);
    if (!byPlay.has(v.play)) byPlay.set(v.play, []);
    byPlay.get(v.play).push(v);
  }
  const results = order.map((r) => {
    const p = executions.get(r.attempt),
      replies = byPlay.get(r.attempt) ?? [];
    const v = replies.length === 1 ? replies[0] : null;
    const outcome =
      p == null
        ? 'unplayed'
        : replies.length === 0
          ? 'no_answered_verdict'
          : replies.length > 1
            ? 'multiple_verdicts'
            : v.reason;
    const armVerified = p?.arm === r.arm;
    let ms = null,
      acoustic_basis = null,
      direct = false,
      fact = 'unresolved';
    if (outcome === 'measured') {
      assert.equal(typeof v.direct, 'boolean');
      assert(Number.isSafeInteger(v.room_first_answer_us) && Number.isSafeInteger(v.room_last_input_us));
      acoustic_basis = v.acoustic_basis ?? 'full_window';
      assert(['full_window', 'continuous_prefix', 'complete_answer_prefix'].includes(acoustic_basis));
      ms = (v.room_first_answer_us - v.room_last_input_us) / 1000;
      direct = Boolean(
        r.direct_rule &&
        v.direct === true &&
        v.cohort === 'question' &&
        v.receipt === 'complete_question',
      );
      if (cuts.has(factKey(v))) {
        assert(direct);
        const quality = cuts.get(factKey(v));
        if (quality.boot != null) assert.equal(quality.boot, v.boot);
        fact = quality.whole_emitted;
        cuts.delete(factKey(v));
      }
    }
    return {
      attempt: r.attempt,
      clip: r.clip,
      planned_arm: r.arm,
      actual_arm: p?.arm ?? null,
      played: !!p,
      arm_verified: armVerified,
      answered_verdicts: replies.length,
      outcome,
      acoustic_basis,
      ms,
      direct,
      fact,
    };
  });
  assert.equal(cuts.size, 0, 'quality evidence did not match a unique strict acoustic row');
  const at = new Map(results.map((r) => [r.attempt, r]));
  const groups = {
    word_attributed: (r) => r.ms != null,
    complete_direct: (r) => r.direct,
    corroborated_content: (r) => r.direct && r.fact === 'expected',
  };
  const comparison = {};
  for (const [group, accepts] of Object.entries(groups)) {
    const summary = {};
    for (const arm of arms) {
      const rr = results.filter((r) => r.planned_arm === arm);
      const qualified = rr.filter((r) => r.arm_verified && accepts(r));
      summary[arm] = {
        scheduled: rr.length,
        played: rr.filter((r) => r.played).length,
        arm_verified: rr.filter((r) => r.arm_verified).length,
        with_answered_verdict: rr.filter((r) => r.answered_verdicts).length,
        acoustic_ms: ranks(qualified.map((r) => r.ms)),
        by_acoustic_basis: Object.fromEntries(
          ['full_window', 'continuous_prefix', 'complete_answer_prefix'].map(
            (basis) => [basis, qualified.filter((r) => r.acoustic_basis === basis).length],
          ),
        ),
        overlapping: qualified.filter((r) => r.ms < 0).length,
        within_1500: qualified.filter((r) => r.ms <= 1500).length,
        within_1495: qualified.filter((r) => r.ms <= 1495).length,
        within_1505: qualified.filter((r) => r.ms <= 1505).length,
      };
    }
    const matched = [];
    let lost = 0,
      gained = 0,
      bothObserved = 0;
    for (const pair of byClip.values()) {
      const [off, on] = arms.map((arm) => at.get(pair[arm].attempt));
      if (!off.arm_verified || !on.arm_verified) continue;
      bothObserved++;
      if (accepts(off) && accepts(on)) matched.push({ clip: off.clip, off: off.ms, on: on.ms });
      else if (accepts(off)) lost++;
      else if (accepts(on)) gained++;
    }
    comparison[group] = {
      ...summary,
      verified_both_arms: bothObserved,
      off_only_qualified: lost,
      on_only_qualified: gained,
      matched_off_ms: ranks(matched.map((x) => x.off)),
      matched_on_ms: ranks(matched.map((x) => x.on)),
      paired_saving_ms: ranks(matched.map((x) => x.off - x.on)),
    };
  }
  return { outside_play_verdicts: outside, comparison, attempts: results };
}
if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  const args = process.argv.slice(2).map((f) => JSON.parse(readFileSync(f, 'utf8')));
  assert(args.length === 3 || args.length === 4);
  console.log(JSON.stringify(paired(...args), null, 2));
}
