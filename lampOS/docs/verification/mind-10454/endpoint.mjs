// Offline only. Never change a captured timestamp. The trace decision is
// the local endpoint. A provider verdict can follow it by hundreds of ms.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { sha } from './clips.mjs';

export function endpointStages(raw, plays, stages) {
  const records = raw
    .trim()
    .split('\n')
    .map((s) => JSON.parse(s));
  const declaration = records.shift();
  assert(
    declaration.topic === 'voice/turn' && declaration.declaration?.type === 'lamp_msgs/VoiceTurn',
  );
  let boot, seq;
  const verdicts = records.map(({ header: h, payload_b64 }) => {
    assert(
      h.topic === 'voice/turn' &&
        h.type === 'lamp_msgs/VoiceTurn' &&
        h.boot &&
        Number.isSafeInteger(h.seq),
    );
    assert(Number.isSafeInteger(h.at_us) && Number.isSafeInteger(h.at_unix_ms));
    if (boot) assert(h.boot === boot && h.seq > seq);
    boot = h.boot;
    seq = h.seq;
    const { request, verdict } = JSON.parse(Buffer.from(payload_b64, 'base64'));
    assert(Number.isSafeInteger(request) && ['answered', 'held_back'].includes(verdict));
    return { request, verdict, h };
  });
  const accepted = [];
  for (const [i, p] of plays.entries()) {
    const id = p.target_request;
    if (!Number.isSafeInteger(id) || plays.filter((x) => x.target_request === id).length !== 1)
      continue;
    const vs = verdicts.filter((v) => v.request === id);
    const ss = stages.filter((s) => s.turn === id);
    if (vs.length !== 1 || ss.length !== 1 || vs[0].verdict !== 'answered') continue;
    const { h } = vs[0],
      s = ss[0];
    if (!Number.isSafeInteger(s.first_answer_audio_ms) || !Number.isSafeInteger(s.decided_at_us))
      continue;
    const delay = h.at_us - s.decided_at_us;
    if (delay < 0) continue;
    const u = p.uncertainty_ms ?? Math.ceil(p.rtt_ms / 2) + 2;
    if (!Number.isSafeInteger(u) || u < 0) continue;
    const start = Number(p.start) * 1000 + u;
    const stop =
      Math.min(
        Number(p.end) * 1000 + 25000,
        p.block_end_ms,
        plays[i + 1] ? Number(plays[i + 1].start) * 1000 : Infinity,
      ) - u;
    if (!(h.at_unix_ms - delay / 1000 >= start && h.at_unix_ms + 1 < stop)) continue;
    accepted.push(s);
  }
  return accepted;
}

// Change only the copied reader's obsolete equality predicate. Its input
// is now prejoined by endpointStages. Keep all native acoustic checks.
export function useEndpointJoin(output) {
  const file = join(output, 'readers', 'followups-reply-9658', 'reply_time.py');
  const source = readFileSync(file, 'utf8');
  assert.equal(sha(source), '3e982e09c01af2b222ce07b08cab45899410f77944ecb7d930eaafcf33e82ead');
  const lines = source.split('\n');
  const at = lines[107].indexOf(' and abs(');
  assert(at > 0 && lines[107].endsWith('<= 2000]'));
  lines[107] = lines[107].slice(0, at) + ']';
  writeFileSync(file, lines.join('\n'));
}
