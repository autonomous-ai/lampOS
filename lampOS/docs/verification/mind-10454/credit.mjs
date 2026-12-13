import assert from 'node:assert/strict';
import { times } from './report.mjs';

function speaker(r) {
  if (!r.played) return 'none';
  if (!r.request_match) return 'unknown';
  return r.actual;
}
function flag(r) {
  if (r.impossible_timing) return 'late';
  if (r.mismatch) return 'wrong_selection';
  if (r.ambiguous) return 'unmatched_receipts';
  if (r.played && !r.request_match) return 'request_mismatch';
  if (r.played && r.actual === 'unknown') return 'unproven';
  if (!r.played) return 'no_timed_answer';
  if (!r.completed) return 'unfinished';
  return 'ok';
}
export function credit(rows) {
  const assigned = rows.filter((r) => r.assigned === 'claude');
  const received = assigned.filter((r) => speaker(r) === 'claude' && r.verified);
  const took = assigned.filter((r) => speaker(r) === 'autonomous' && r.fallback);
  const unknown = assigned.filter((r) => speaker(r) === 'unknown');
  const none = assigned.filter((r) => !r.played);
  assert.equal(assigned.length, received.length + took.length + unknown.length + none.length);
  return {
    targets: rows.length,
    claude: received.length,
    claude_assigned: times(assigned),
    claude_verified: times(received),
    takeovers: took.length,
    takeover_cases: took.map((r) => ({
      block: r.block,
      id: r.id,
      reason: r.adapter_reason ?? 'unknown',
    })),
    unknown: unknown.length,
    no_timed_answer: none.length,
    autonomous_assigned: times(rows.filter((r) => r.assigned === 'autonomous')),
    disagreements: rows.filter((r) => r.ambiguous || r.mismatch || r.impossible_timing).length,
  };
}
export function table(rows) {
  const keys = [
    'speaker',
    'assigned',
    'block',
    'id',
    'category',
    'played',
    'completed',
    'verified',
    'flag',
    'adapter_reason',
    'adapter_status',
    'voice_status',
    'answer_ms',
    'sound_ms',
    'chat_first_ms',
    'words_to_chat_ms',
    'agent_first_ms',
    'sync_rtt_ms',
  ];
  return (
    [
      keys.join('\t'),
      ...rows.map((r) => {
        const row = { ...r, speaker: speaker(r), flag: flag(r) };
        return keys
          .map((k) => {
            const s = String(row[k] ?? '');
            assert(!/[\t\r\n]/.test(s));
            return s;
          })
          .join('\t');
      }),
    ].join('\n') + '\n'
  );
}
