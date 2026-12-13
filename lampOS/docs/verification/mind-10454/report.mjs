import assert from 'node:assert/strict';
import { stats } from './scorer.mjs';

import { arms } from './blocks.mjs';
import { categories } from './clips.mjs';

// Only the fixed adapter markers, never any other journal message.
export function markers(raw, invocation) {
  assert(/^[a-f0-9]{32}$/.test(invocation));
  return raw
    .split('\n')
    .filter(Boolean)
    .map((line) => {
      const r = JSON.parse(line);
      assert(r._SYSTEMD_INVOCATION_ID === invocation && /^\d{16}$/.test(r.__REALTIME_TIMESTAMP));
      const match = /^lamp-voice second: loopback chat (answered|fallback (\d{1,3}))$/.exec(
        r.MESSAGE,
      );
      assert(match);
      return {
        at: Number(r.__REALTIME_TIMESTAMP) / 1000,
        status: match[2] === undefined ? 200 : Number(match[2]),
      };
    });
}

export function times(rows) {
  return {
    n: rows.length,
    played: rows.filter((r) => r.played).length,
    completed: rows.filter((r) => r.completed).length,
    missed: rows.filter((r) => !r.played).length,
    fallback: rows.filter((r) => r.fallback).length,
    chat_first: stats(rows.map((r) => r.chat_first_ms)),
    answer: stats(rows.map((r) => r.answer_ms)),
    sound: stats(rows.map((r) => r.sound_ms)),
    words_to_chat: stats(rows.map((r) => r.words_to_chat_ms)),
    agent_first: stats(rows.map((r) => r.agent_first_ms)),
  };
}

// request timestamps and journal timestamps both refer to the lamp's wall clock.
// Require agreement on the final answering round. A tool request alone cannot
// establish who spoke. Ambiguity is never credited to the intended agent.
export function route(arm, requests, voice) {
  const unknown = { actual: 'unknown', agent_first_ms: null, still: false };
  // A refusal or timeout can precede any adapter receipt. Count it,
  // but never call the switch clean if the adapter side is missing.
  if (arm === 'direct')
    return requests.length || voice.length
      ? { ...unknown, mismatch: true }
      : { actual: 'direct', agent_first_ms: null };
  // Keep interrupted posts inside their own window even without a journal
  // marker. They establish neither a completed answer nor a takeover.
  if (requests.some((q) => q.status === 499))
    return { ...unknown, ambiguous: true, interrupted: true };
  if (!voice.length) return { ...unknown, ambiguous: requests.length > 0 };
  if (!requests.length)
    return { ...unknown, fallback: voice.some((v) => v.status !== 200), ambiguous: true };
  if (requests.some((r) => r.arm !== arm)) return { ...unknown, mismatch: true };
  const last = requests.at(-1);
  const first = requests.find((r) => Number.isFinite(r.first_ms));
  const still = requests.some((r) => r.still);
  const fallback = voice.some((v) => v.status !== 200);
  const evidence = {
    ...unknown,
    still,
    agent_first_ms: first?.first_ms ?? null,
    fallback: fallback && arm !== 'autonomous',
  };
  if (
    requests.slice(0, -1).some((r) => !r.tool || r.status !== 200) ||
    voice.length !== requests.length ||
    requests.some(
      (r, i) =>
        voice[i].at < r.at - 10 ||
        (i + 1 < requests.length && voice[i].at > requests[i + 1].at + 10) ||
        voice[i].status !== r.status,
    )
  )
    return { ...evidence, ambiguous: true };
  if (last.status === 503)
    return { ...evidence, actual: 'autonomous', fallback: arm !== 'autonomous' };
  if (arm === 'autonomous' || last.status !== 200 || last.tool || fallback) return evidence;
  return { ...evidence, actual: arm };
}

export function report(blocks, plays, scored, requests, voice, allowed = arms) {
  assert(plays.length === scored.length);
  const ordered = (arr) =>
    arr.every((r, i) => Number.isFinite(r.at) && (!i || arr[i - 1].at <= r.at));
  assert(ordered(requests) && ordered(voice));
  const rows = plays.map((p, i) => {
    const b = blocks.find((b) => b.block === p.block);
    const r = scored[i];
    assert(b && r.id === p.id && r.block === p.block && [...allowed, 'direct'].includes(b.arm));
    const common = {
      assigned: b.arm,
      category: p.category,
      completed: p.completed,
      target_request: p.target_request,
      sync_rtt_ms: p.rtt_ms ?? null,
      length_differs: p.length_differs,
    };
    if (p.skip) return { ...r, ...common, actual: 'unknown', played: false, verified: false };
    const start = Number(p.start) * 1000;
    const stop = Math.min(
      Number(p.end) * 1000 + 25000,
      b.end_ms,
      plays[i + 1]?.start ? Number(plays[i + 1].start) * 1000 : Infinity,
    );
    assert(start >= b.start_ms && stop > Number(p.end) * 1000);
    const within = (x) => x.at >= start && x.at < stop;
    const posts = requests.filter(within);
    const receipts = voice.filter(within);
    const evidence = route(b.arm, posts, receipts);
    const played = Number.isFinite(r.answer_ms);
    // The reader measures from the last voiced sample, not the WAV end.
    // A later request in the same native group cannot explain earlier audio.
    if (played) {
      const answerAt = start + p.last + r.answer_ms;
      const latest = answerAt + 10;
      if (
        !Number.isSafeInteger(p.last) ||
        p.last <= 0 ||
        answerAt < start ||
        answerAt >= stop ||
        receipts.some((v) => v.at > latest) ||
        posts.some((q) => q.at > latest || q.at + (q.first_ms ?? 0) > latest)
      ) {
        Object.assign(evidence, {
          actual: 'unknown',
          agent_first_ms: null,
          ambiguous: true,
          impossible_timing: true,
          fallback: false,
        });
      }
    }
    return {
      ...r,
      ...common,
      adapter_reason: posts.find((q) => q.reason)?.reason ?? null,
      adapter_status: posts.map((q) => q.status).join(','),
      voice_status: receipts.map((v) => v.status).join(','),
      requests: posts.length,
      markers: receipts.length,
      ...evidence,
      played,
      verified:
        played &&
        evidence.actual === b.arm &&
        r.request === p.target_request &&
        Number.isSafeInteger(r.request),
      request_match: Number.isSafeInteger(r.request) && r.request === p.target_request,
    };
  });
  const results = blocks.map((b) => {
    const subset = rows.filter((r) => r.block === b.block);
    const first = subset[0];
    const replies = subset.filter((r) => r.played);
    const expected = b.ids;
    const opening = requests.find((q) => q.at >= b.start_ms && q.at < b.end_ms);
    const complete =
      subset.length === expected.length && subset.every((r, i) => r.id === expected[i]);
    return {
      block: b.block,
      arm: b.arm,

      switch_ms: b.switch_ms,
      first_selection: opening?.arm ?? null,
      first_selection_matches: opening ? opening.arm === b.arm : null,
      first_play_verified: first?.verified ?? false,
      first_reply: replies[0]?.actual ?? null,
      first_reply_verified: replies[0]?.verified ?? false,
      complete,
      assigned: times(subset),
      verified: times(subset.filter((r) => r.verified)),
      missed: subset.length - replies.length,
      unknown: replies.filter((r) => r.actual === 'unknown').length,
      fallbacks: subset.filter((r) => r.fallback).length,
      fallback_played: replies.filter((r) => r.fallback).length,
      wrong_selection: subset.filter((r) => r.mismatch).length,
    };
  });
  const totals = {};
  for (const arm of new Set(blocks.map((b) => b.arm))) {
    const selected = rows.filter((r) => r.assigned === arm);
    totals[arm] = {
      assigned: times(selected),
      verified: times(selected.filter((r) => r.verified)),
      categories: Object.fromEntries(
        categories.map((c) => [c, times(selected.filter((r) => r.category === c))]),
      ),
    };
  }
  return { blocks: results, totals, rows };
}
