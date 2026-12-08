import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const corpus = JSON.parse(readFileSync(new URL('streams.json', import.meta.url), 'utf8'));
const cases = new Map(corpus.requests.map((r) => [r.id, r]));
const rows = readFileSync(process.argv[2], 'utf8').split('\n')
  .filter((line) => line.startsWith('PHRASE ')).map((line) => JSON.parse(line.slice(7)));
const profiles = new Set(rows.map((r) => r.profile));
const cells = new Set();
for (const r of rows) {
  assert(cases.has(r.id) && [500, 1000].includes(r.early_ms));
  const key = JSON.stringify([r.id, r.profile, r.early_ms]);
  assert(!cells.has(key), 'duplicate replay cell');
  cells.add(key);
  for (const arm of [r.off, r.on]) assert.equal(arm.tools, 0);
}
assert(profiles.size > 0, 'no eligible profiles');
assert.equal(rows.length, cases.size * profiles.size * 2, 'missing replay cells');

function quantiles(values) {
  const sorted = values.toSorted((a, b) => a - b);
  return [0.5, 0.9].map((q) => sorted[Math.ceil(q * sorted.length) - 1] ?? null);
}

const result = [];
for (const arrival of [500, 1000]) {
  for (const control of [false, true]) {
    const group = rows.filter((r) => r.early_ms === arrival && cases.get(r.id).control === control);
    const paired = group.filter((r) => Number.isFinite(r.speech_ms)
      && Number.isFinite(r.off.packet_ms) && Number.isFinite(r.on.packet_ms));
    const gains = paired.map((r) => r.off.packet_ms - r.on.packet_ms);
    result.push({
      arrival_ms: arrival, cohort: control ? 'late_qualifiers' : 's0_questions',
      cases: new Set(group.map((r) => r.id)).size, profiles: profiles.size,
      scheduled: group.length, paired: paired.length,
      four_p50_p90_ms: quantiles(paired.map((r) => r.off.packet_ms)),
      three_p50_p90_ms: quantiles(paired.map((r) => r.on.packet_ms)),
      paired_gain_p50_p90_ms: quantiles(gains),
      earlier: gains.filter((g) => g > 0).length,
      later: gains.filter((g) => g < 0).length,
      changed_phrasing: paired.filter((r) => JSON.stringify(r.off.pieces) !== JSON.stringify(r.on.pieces)).length,
      early_dispatches: paired.filter((r) => r.on.early_chats > 0).length,
      extra_final_dispatches: paired.filter((r) => r.on.chats > 1).length,
      three_within_1500_ms: paired.filter((r) => r.on.packet_ms <= 1500).length,
    });
  }
}
console.log(JSON.stringify(result, null, 2));
