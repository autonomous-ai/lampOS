// Offline s0 join. room_marks.py carries the ledger-attributed voice/exchange
// offsets. A separate numeric exchange export can supply or corroborate them.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { holderEvents, clearUnboundBoot } from './holder-timeline.mjs';

const stages = [
  'last_input',
  'endpoint',
  'final_words',
  'chat_sent',
  'first_text',
  'answer_packet',
  'speaker_write',
  'heard',
];
const labels = [
  'Last input',
  'Turn end',
  'Final STT',
  'Chat sent',
  'First model words',
  'Answer packet',
  'Speaker write',
  'First answer heard',
];
const offsets = ['words_ms', 'cue_ms', 'chat_first_ms', 'first_answer_audio_ms'];
const numeric = (n) => Number.isSafeInteger(n) && n >= 0;
const key = (...values) => JSON.stringify(values);

function identifier(value) {
  if (typeof value !== 'string' || !/^[A-Za-z0-9_.:-]{1,128}$/.test(value))
    throw Error('Invalid boot or session identifier');
  return value;
}

function identity(record) {
  const request = record.request ?? record.turn;
  if (!numeric(request) || (record.turn != null && record.turn !== request))
    throw Error('Invalid request/turn identifier');
  if (record.play != null && !numeric(record.play)) throw Error('Invalid play number');
  if (record.session != null && record.session_id != null && record.session !== record.session_id)
    throw Error('Conflicting session identifiers');
  const session = record.session ?? record.session_id;
  return {
    boot: identifier(record.boot),
    play: record.play ?? null,
    request,
    session: session == null ? null : identifier(session),
  };
}

// Accept flat numeric events, JSONL, or per-session/per-play envelopes. Context
// is inherited only when it is supplied: never associate a turn by order or time.
function events(input, inherited = {}) {
  if (Array.isArray(input)) return input.flatMap((row) => events(row, inherited));
  if (!input || typeof input !== 'object') throw Error('Expected event object');
  if (input.segment != null && input.segment !== 's0') throw Error('Expected s0 segment');
  const context = { ...inherited };
  for (const field of ['boot', 'session', 'play']) {
    const value = input[field] ?? (field === 'session' ? input.session_id : null);
    if (value == null) continue;
    if (context[field] != null && context[field] !== value) throw Error('Conflicting envelope identity');
    context[field] = value;
  }
  if (Array.isArray(input.events)) return events(input.events, context);
  if (Array.isArray(input.plays)) return events(input.plays, context);
  if (input.declaration) return [];
  if (input.header?.topic === 'voice/exchange') {
    if (context.boot != null && context.boot !== input.header.boot)
      throw Error('Exchange boot mismatch');
    const body = JSON.parse(Buffer.from(input.payload_b64, 'base64').toString('utf8'));
    return [
      {
        ...context,
        boot: input.header.boot,
        request: body.request,
        kind: 'voice/exchange',
        ...Object.fromEntries(offsets.filter((k) => k in body).map((k) => [k, body[k]])),
      },
    ];
  }
  if (typeof input.kind !== 'string') throw Error('Missing event kind');
  return [{ ...input, ...context }];
}

function verifiedValue(values, name, warnings) {
  const seen = new Set(values.filter((n) => n != null));
  if ([...seen].some((n) => !numeric(n))) throw Error('Invalid timestamp or offset: ' + name);
  if (seen.size > 1) warnings.add('conflicting_' + name);
  return seen.size === 1 ? [...seen][0] : null;
}

function summarize(values) {
  if (!values.length) return { n: 0, p50: null, p90: null };
  const sorted = values.toSorted((a, b) => a - b);
  function quantile(q) {
    return sorted[Math.ceil(q * sorted.length) - 1];
  }
  return { n: sorted.length, p50: quantile(0.5), p90: quantile(0.9) };
}

function measure(row, records) {
  const warnings = new Set();
  const kind = (name) => records.filter((r) => r.kind === name);
  const at = (name) =>
    verifiedValue(
      kind(name).map((r) => r.at_us),
      name,
      warnings,
    );
  const snapshots = kind('answer_stages').filter((r) => r.from == null || r.from === 'line_end');
  const route = [...snapshots, ...kind('voice/exchange')];
  if (row.route_offsets_ms) route.push(row.route_offsets_ms);
  const elapsed = Object.fromEntries(
    offsets.map((k) => [
      k,
      verifiedValue(
        route.map((r) => r[k]),
        k,
        warnings,
      ),
    ]),
  );
  const routeEnd = at('route_line_end');
  const endpoint = verifiedValue(
    [
      ...kind('local_endpoint').map((r) => r.at_us),
      ...kind('answer_stages').map((r) => r.decided_at_us),
    ],
    'endpoint',
    warnings,
  );
  const fromEnd = (ms) => (routeEnd != null && ms != null ? routeEnd + 1000 * ms : null);
  const measured = row.reason === 'measured';
  if (row.direct != null && typeof row.direct !== 'boolean') throw Error('Invalid direct-answer flag');
  for (const label of [row.reason, row.receipt]) {
    if (label != null && (typeof label !== 'string' || !/^[a-z][a-z0-9_]{0,63}$/.test(label)))
      throw Error('Invalid outcome label');
  }
  if (measured && (!numeric(row.room_last_input_us) || !numeric(row.room_first_answer_us)))
    throw Error('Measured room row requires both acoustic marks');
  const packet = at('answer_first_audio');
  const write = at('speaker_first_write');
  const explicitWrite = at('answer_speaker_write');
  // A first write can be a wait cue. Missing cue data alone is insufficient.
  const noCue =
    route.some((r) => Object.hasOwn(r, 'cue_ms') && r.cue_ms === null) &&
    elapsed.cue_ms == null &&
    !warnings.has('conflicting_cue_ms');
  const quietMs = verifiedValue(
    kind('local_endpoint').map((r) => r.includes_silence_wait_ms),
    'detector_quiet_ms',
    warnings,
  );
  const referenceMarks = new Set(
    kind('local_endpoint')
      .map((r) => r.after_reference_ms)
      .filter((x) => x != null),
  );
  if ([...referenceMarks].some((x) => !Number.isFinite(x))) throw Error('Invalid reference timing');
  if (referenceMarks.size > 1) warnings.add('conflicting_reference_timing');
  const writeIsAnswer = noCue && packet != null && write != null && write >= packet;
  if (write != null && explicitWrite == null && !writeIsAnswer) warnings.add('unattributed_first_write');
  const send = kind('chat_sent'),
    text = kind('first_answer_text');
  const rounds = new Set([...send, ...text].map((r) => r.round).filter((n) => n != null));
  if (rounds.size > 1) warnings.add('ambiguous_chat_round');
  const exactFinal = at('final_stt_words');
  const roundedFinal = fromEnd(elapsed.words_ms);
  // Rust Duration::as_millis truncates. Two clocks claiming the same final
  // agree when the exact mark is inside the represented millisecond.
  const inconsistentFinal =
    exactFinal != null &&
    roundedFinal != null &&
    (exactFinal < roundedFinal || exactFinal - roundedFinal >= 1000);
  if (inconsistentFinal) warnings.add('conflicting_final_words');
  const raw = {
    last_input: measured ? row.room_last_input_us : null,
    endpoint,
    final_words:
      inconsistentFinal || warnings.has('conflicting_final_stt_words')
        ? null
        : (exactFinal ?? roundedFinal),
    chat_sent: rounds.size > 1 ? null : at('chat_sent'),
    first_text: rounds.size > 1 ? null : at('first_answer_text'),
    answer_packet: packet,
    speaker_write: explicitWrite ?? (writeIsAnswer ? write : null),
    heard: measured ? row.room_first_answer_us : null,
  };
  const relative = Object.fromEntries(
    stages.map((k) => [k, raw[k] != null && measured ? (raw[k] - raw.last_input) / 1000 : null]),
  );
  const total = relative.heard;
  const pieces = [];
  const downstream = ['chat_sent', 'first_text', 'answer_packet', 'speaker_write', 'heard']
    .map((k) => raw[k])
    .filter((n) => n != null);
  const reversed = downstream.some((n, i) => i > 0 && downstream[i - 1] > n);
  if (reversed) warnings.add('inconsistent_output_order');
  if (total != null && total <= 0) warnings.add('nonpositive_acoustic_gap');
  if (!reversed && total > 0) {
    let prev = 0,
      frontier = raw.last_input;
    for (let i = 1; i < stages.length; i++) {
      const time = raw[stages[i]];
      if (time == null) continue;
      const end = Math.max(frontier, Math.min(time, raw.heard));
      const ms = (end - frontier) / 1000;
      pieces.push({
        from: stages[prev],
        to: stages[i],
        unresolved: i - prev > 1,
        ms,
        share: (100 * ms) / total,
      });
      frontier = end;
      prev = i;
    }
  }
  if (measured && raw.endpoint != null && raw.endpoint < raw.last_input)
    warnings.add('decision_before_last_input');
  if (measured && raw.endpoint != null && raw.endpoint > raw.heard)
    warnings.add('heard_before_decision');
  const difference = (a, b) => (a == null || b == null ? null : b - a);
  const routeIntervals = {
    line_end_to_words: elapsed.words_ms,
    words_to_first_event: difference(elapsed.words_ms, elapsed.chat_first_ms),
    first_event_to_provider_audio: difference(elapsed.chat_first_ms, elapsed.first_answer_audio_ms),
  };
  const quality =
    row.direct === true && row.receipt === 'complete_question' && row.cohort === 'question' && measured;
  return {
    ...identity(row),
    verdict_seq: row.verdict_seq ?? null,
    reason: row.reason ?? 'trace_only',
    receipt: row.receipt ?? null,
    direct: row.direct ?? null,
    qualified: quality,
    marks_us: raw,
    relative_ms: relative,
    route_offsets_ms: elapsed,
    route_intervals_ms: routeIntervals,
    route_end_us: routeEnd,
    cue_status: warnings.has('conflicting_cue_ms')
      ? 'unknown'
      : elapsed.cue_ms != null
        ? 'present'
        : noCue
          ? 'reported_absent'
          : 'unknown',
    detector_quiet_ms: quietMs,
    reference_to_endpoint_ms: referenceMarks.size === 1 ? [...referenceMarks][0] : null,
    total_ms: total,
    parts: pieces,
    warnings: [...warnings].sort(),
  };
}

// How far this fixed cohort is from the goal. Each selected reply needs its
// own gain; no latency from another reply can be credited to it.
function targetCoverage(replies, targetMs) {
  const qualified = replies.filter((r) => r.qualified);
  const within = qualified.filter((r) => r.total_ms <= targetMs).length;
  const rank = qualified.length ? Math.ceil(qualified.length / 2) : null;
  const needed = rank === null ? null : Math.max(0, rank - within);
  const nearest = qualified
    .filter((r) => r.total_ms > targetMs)
    .sort(
      (a, b) =>
        a.total_ms - b.total_ms ||
        a.boot.localeCompare(b.boot) ||
        (a.play ?? -1) - (b.play ?? -1) ||
        a.request - b.request ||
        (a.session ?? '').localeCompare(b.session ?? ''),
    )
    .slice(0, needed ?? 0)
    .map((r) => ({ ...identity(r), verdict_seq: r.verdict_seq, total_ms: r.total_ms, needed_ms: r.total_ms - targetMs }));
  return {
    target_ms: targetMs,
    qualified: qualified.length,
    within,
    median_rank: rank,
    additional_needed: needed,
    nearest,
    overlapping: qualified.filter((r) => r.total_ms < 0).length,
  };
}

export function join(room, trace, exchange = []) {
  if (room && (room.segment !== 's0' || !Array.isArray(room.answered)))
    throw Error('Expected s0 room export');
  for (const count of [room?.played, room?.unplayed])
    if (count != null && !numeric(count)) throw Error('Invalid room play count');
  const rows = (room?.answered ?? []).map((r) => ({ ...r, ...identity(r) }));
  const verdictKeys = new Set();
  const firstByLifecycle = new Map();
  const sharedLifecycles = new Set();
  const lifecycle = (row) => key(row.boot, row.play, row.request, row.session);
  for (const row of rows) {
    const k = lifecycle(row);
    const seq = key(row.boot, row.verdict_seq);
    if (row.verdict_seq != null) {
      if (!numeric(row.verdict_seq)) throw Error('Invalid verdict sequence');
      if (verdictKeys.has(seq)) throw Error('Duplicate answered room verdict');
      verdictKeys.add(seq);
    }
    const first = firstByLifecycle.get(k);
    if (!first) {
      firstByLifecycle.set(k, row);
      continue;
    }
    // Multiple distinct bus verdicts can share the same request. The room
    // exporter retains every verdict and excludes this window from scoring.
    if (
      row.verdict_seq == null || first.verdict_seq == null ||
      row.reason === 'measured' || first.reason === 'measured'
    )
      throw Error('Duplicate answered room lifecycle without distinct unscored verdicts');
    sharedLifecycles.add(k);
  }
  const sources = [...events(trace), ...events(exchange)];
  const groups = new Map();
  const index = (row) => {
    const k = key(row.boot, row.request);
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(row);
  };
  const flags = new Map(),
    matched = new Map();
  const add = (row) => {
    index(row);
    flags.set(row, new Set());
    matched.set(row, []);
  };
  rows.forEach(add);
  const known = new Set([
    'answer_first_audio',
    'provider_first_audio',
    'local_endpoint',
    'answer_stages',
    'speaker_first_write',
    'route_line_end',
    'final_stt_words',
    'chat_sent',
    'first_answer_text',
    'answer_speaker_write',
    'voice/exchange',
  ]);
  const relevant = sources.filter((r) => known.has(r.kind));
  const keyed = relevant.filter((r) => r.boot != null && (r.request != null || r.turn != null));
  const records = keyed.map((r) => ({ ...r, ...identity(r) }));
  const compatible = (a, b) =>
    (a.play == null || b.play == null || a.play === b.play) &&
    (a.session == null || b.session == null || a.session === b.session);
  // A confirmed answer packet can expose a reply absent from the recorded bus.
  // Inventory fully identified packets before considering less specific copies.
  // A packet with neither a play nor a session cannot identify an extra reply.
  const scope = (r) => Number(r.play != null) + Number(r.session != null);
  const packets = records.filter((r) => r.kind === 'answer_first_audio' && numeric(r.at_us) && scope(r));
  for (const r of packets.toSorted((a, b) => scope(b) - scope(a))) {
    const same = groups.get(key(r.boot, r.request)) ?? [];
    if (!same.some((row) => compatible(row, r))) {
      const row = identity(r);
      rows.push(row);
      add(row);
    }
  }
  let unmatched = relevant.length - keyed.length,
    ambiguous = 0;
  const sessionsByKey = new Map();
  for (const r of records) {
    if (r.session == null) continue;
    const k = key(r.boot, r.request);
    if (!sessionsByKey.has(k)) sessionsByKey.set(k, new Set());
    sessionsByKey.get(k).add(r.session);
  }
  for (const r of records) {
    const k = key(r.boot, r.request);
    const candidates = (groups.get(k) ?? []).filter((row) => compatible(row, r));
    const [row] = candidates;
    if (!row) {
      unmatched++;
      continue;
    }
    // Demand a matching play, or an explicit matching session and unique
    // request within it. A bare turn number is never a linkage key.
    const exactPlay = row.play != null && row.play === r.play;
    const exactSession = row.session != null && row.session === r.session;
    if (
      candidates.length !== 1 ||
      (!exactPlay && !exactSession) ||
      ((row.session == null || r.session == null) && (sessionsByKey.get(k)?.size ?? 0) > 1)
    ) {
      ambiguous++;
      for (const c of candidates) flags.get(c).add('ambiguous_identity');
      continue;
    }
    matched.get(row).push(r);
  }
  const replies = rows.map((row) => {
    const shared = sharedLifecycles.has(lifecycle(row));
    if (shared) flags.get(row).add('ambiguous_identity');
    const m = shared
      ? measure({ ...row, route_offsets_ms: null }, [])
      : measure(row, matched.get(row));
    m.warnings.push(...flags.get(row));
    return m;
  });
  const keys = new Map();
  for (const r of replies)
    for (const part of r.parts) {
      const k = key(part.from, part.to);
      if (!keys.has(k)) keys.set(k, []);
      keys.get(k).push(part);
    }
  // Emit missing adjacent stages explicitly, with n=0.
  for (let i = 1; i < stages.length; i++) {
    const k = key(stages[i - 1], stages[i]);
    if (!keys.has(k)) keys.set(k, []);
  }
  const parts = [...keys]
    .map(([k, p]) => {
      const [from, to] = JSON.parse(k);
      return {
        from,
        to,
        unresolved: stages.indexOf(to) - stages.indexOf(from) > 1,
        ms: summarize(p.map((x) => x.ms)),
        share: summarize(p.map((x) => x.share)),
      };
    })
    .sort(
      (a, b) =>
        stages.indexOf(a.from) - stages.indexOf(b.from) || stages.indexOf(a.to) - stages.indexOf(b.to),
    );
  const comparable = replies.filter(
    (r) =>
      r.qualified &&
      r.parts.length &&
      !r.warnings.some(
        (w) =>
          w === 'ambiguous_identity' ||
          w.startsWith('conflicting_') ||
          w === 'ambiguous_chat_round' ||
          w === 'heard_before_decision',
      ),
  );
  const complete = comparable.filter((r) => r.parts.length === stages.length - 1);
  // Every compared interval uses the same replies. If a mark is missing on
  // any of them, sum the exclusive pieces up to the next shared mark.
  const shared = comparable.length
    ? stages.slice(1).filter((stage) => comparable.every((r) => r.parts.some((p) => p.to === stage)))
    : [];
  const commonParts = shared.map((to, i) => {
    const from = i ? shared[i - 1] : stages[0];
    const durations = comparable.map((r) =>
      r.parts
        .filter(
          (p) =>
            stages.indexOf(p.from) >= stages.indexOf(from) && stages.indexOf(p.to) <= stages.indexOf(to),
        )
        .reduce((sum, p) => sum + p.ms, 0),
    );
    return {
      from,
      to,
      unresolved: stages.indexOf(to) - stages.indexOf(from) > 1,
      ms: summarize(durations),
      share: summarize(durations.map((ms, j) => (100 * ms) / comparable[j].total_ms)),
    };
  });
  const ranked = complete.length
    ? stages
        .slice(1)
        .map((to, i) => ({
          from: stages[i],
          to,
          ms: summarize(complete.map((r) => r.parts[i].ms)),
        }))
        .sort((a, b) => b.ms.p50 - a.ms.p50)
    : [];
  const routeSummary = Object.fromEntries(
    ['line_end_to_words', 'words_to_first_event', 'first_event_to_provider_audio'].map((k) => [
      k,
      summarize(replies.map((r) => r.route_intervals_ms[k]).filter((n) => n != null)),
    ]),
  );
  const totals = (rs) => summarize(rs.filter((r) => r.total_ms != null).map((r) => r.total_ms));
  return {
    segment: 's0',
    room_export_present: room != null,
    unmatched_events: unmatched,
    ambiguous_events: ambiguous,
    replies,
    parts,
    qualified_stage_ranking: ranked,
    qualified_common_parts: commonParts,
    route_intervals_ms: routeSummary,
    coverage: {
      played: room?.played ?? null,
      unplayed: room?.unplayed ?? null,
      plays_with_answered_verdict: room
        ? new Set(room.answered.map((r) => r.play).filter((p) => p != null)).size
        : null,
      answered_ledger: room?.answered.length ?? null,
      trace_only: replies.filter((r) => r.reason === 'trace_only').length,
      ledger_without_acoustic: room
        ? replies.slice(0, room.answered.length).filter((r) => r.total_ms == null).length
        : null,
      timed_outside_qualified_group: replies.filter((r) => r.total_ms != null && !r.qualified).length,
    },
    target: targetCoverage(replies, 1500),
    acoustic: totals(replies),
    quality_qualified: totals(replies.filter((r) => r.qualified)),
  };
}

export function joinHolderTsv(room, endpoints, kinds) {
  const source = holderEvents(room, endpoints, kinds);
  const report = join(room, source.events);
  clearUnboundBoot(report);
  report.holder_export = source.counts;
  report.holder_endpoints = source.endpoints;
  return report;
}

const display = (n) => (n == null ? '—' : String(Math.round(n * 100) / 100));
const span = (p) =>
  labels[stages.indexOf(p.from)] +
  ' → ' +
  labels[stages.indexOf(p.to)] +
  (p.unresolved ? ' (unresolved)' : '');
export function markdown(report) {
  const out = [
    '# lamp-dbda s0 reply timeline',
    '',
    'Times are milliseconds from the last input sound on mic1. The two acoustic marks stay on the sample clock.',
  ];
  const id = (r) =>
    [r.boot ?? '—', r.session ?? '—', r.play ?? '—', r.request, r.verdict_seq ?? '—'].join(' / ');
  function table(head, rows) {
    const line = (cells) => '| ' + cells.join(' | ') + ' |';
    out.push('', line(head), line(head.map(() => '---')), ...rows.map(line));
  }
  table(
    ['Boot / session / play / request / verdict sequence', ...labels, 'Outcome and flags'],
    report.replies.map((r) => [
      id(r),
      ...stages.map((k) => display(r.relative_ms[k])),
      [r.reason, r.receipt, r.direct === true ? 'direct' : null, ...r.warnings]
        .filter(Boolean)
        .join(', '),
    ]),
  );
  const unanchored = report.replies.filter((r) => r.marks_us.last_input == null);
  if (unanchored.length) {
    out.push('', 'Trace-only or unscored rows retain their lamp-clock marks below (µs).');
    table(
      ['Reply', 'Provider line end', ...labels.slice(1, -1)],
      unanchored.map((r) => [
        id(r),
        display(r.route_end_us),
        ...stages.slice(1, -1).map((k) => display(r.marks_us[k])),
      ]),
    );
  }
  table(
    ['Reply', 'Part', 'Exclusive ms', 'Share'],
    report.replies.flatMap((r) =>
      r.parts.map((p) => [id(r), span(p), display(p.ms), display(p.share) + '%']),
    ),
  );
  const percent = (n) => (n == null ? '—' : display(n) + '%');
  table(
    ['Part', 'n', 'p50 ms', 'p90 ms', 'p50 share', 'p90 share'],
    report.parts.map((p) => [
      span(p),
      p.ms.n,
      display(p.ms.p50),
      display(p.ms.p90),
      percent(p.share.p50),
      percent(p.share.p90),
    ]),
  );
  const summary = (label, v) => [label, v.n, display(v.p50), display(v.p90)];
  table(
    ['Acoustic interval', 'n', 'p50 ms', 'p90 ms'],
    [
      summary('Word-attributed replies', report.acoustic),
      summary('Complete questions with a verified direct opening', report.quality_qualified),
    ],
  );
  const coverage = report.coverage;
  const target = report.target;
  if (coverage.played != null || coverage.unplayed != null) {
    out.push(
      '',
      `The ledger records ${display(coverage.played)} played and ${display(coverage.unplayed)} unplayed. Plays with an answered verdict total ${coverage.plays_with_answered_verdict}.`,
    );
  }
  out.push(
    '',
    `Answered room-ledger verdicts: ${display(coverage.answered_ledger)}. Ledger verdicts without an acoustic interval: ${display(coverage.ledger_without_acoustic)}. Additional trace-only replies: ${coverage.trace_only}. Timed replies outside the complete-question/direct group: ${coverage.timed_outside_qualified_group}.`,
  );
  if (target.median_rank === null) {
    out.push('', 'The 1,500 ms target has no quality-qualified acoustic observations yet.');
  } else {
    out.push(
      '',
      `${target.within} of ${target.qualified} quality-qualified replies were within 1,500 ms. At nearest rank ${target.median_rank}, the median needs ${target.additional_needed} additional replies within target for this fixed cohort. Signed overlaps: ${target.overlapping}.`,
    );
    if (target.nearest.length) {
      out.push(
        '',
        'The smallest individual gains that would close the gap in this cohort are shown below. A candidate still needs a paired measurement to earn a gain.',
      );
      table(
        ['Reply', 'Measured ms', 'Required reduction ms'],
        target.nearest.map((r) => [id(r), display(r.total_ms), display(r.needed_ms)]),
      );
    }
  }
  out.push(
    '',
    'The following offsets use the provider’s own line end. The first chat event can be a tool event. These diagnostics are excluded from the exclusive-time sums.',
  );
  table(
    [
      'Reply',
      'Final words ms',
      'Cue ms',
      'Cue evidence',
      'First chat event ms',
      'First provider audio ms',
    ],
    report.replies.map((r) => [
      id(r),
      display(r.route_offsets_ms.words_ms),
      display(r.route_offsets_ms.cue_ms),
      r.cue_status,
      display(r.route_offsets_ms.chat_first_ms),
      display(r.route_offsets_ms.first_answer_audio_ms),
    ]),
  );
  table(
    ['Provider interval', 'n', 'p50 ms', 'p90 ms'],
    [
      summary('Line end → final words', report.route_intervals_ms.line_end_to_words),
      summary('Final words → first stream event', report.route_intervals_ms.words_to_first_event),
      summary(
        'First stream event → first provider audio',
        report.route_intervals_ms.first_event_to_provider_audio,
      ),
    ],
  );
  if (report.qualified_common_parts.length > 1) {
    out.push(
      '',
      'These intervals use the same quality-qualified replies throughout. Combined intervals retain unresolved internal marks.',
    );
    table(
      ['Common interval', 'n', 'p50 ms', 'p90 ms', 'p50 share', 'p90 share'],
      report.qualified_common_parts.map((p) => [
        span(p),
        p.ms.n,
        display(p.ms.p50),
        display(p.ms.p90),
        percent(p.share.p50),
        percent(p.share.p90),
      ]),
    );
    const max = Math.max(...report.qualified_common_parts.map((p) => p.ms.p50));
    const leading = report.qualified_common_parts.filter((p) => p.ms.p50 === max);
    out.push(
      '',
      `Largest common interval at p50 (${display(max)} ms): ${leading.map(span).join(' and ')}.`,
    );
  }
  const [best] = report.qualified_stage_ranking;
  if (best) {
    const tied = report.qualified_stage_ranking.filter((p) => p.ms.p50 === best.ms.p50);
    out.push(
      '',
      `On the same ${best.ms.n} fully timed, quality-qualified replies, ${tied.map(span).join(' and ')} took the most exclusive time at p50 (${display(best.ms.p50)} ms).`,
    );
  } else
    out.push(
      '',
      'Largest exclusive stage on fully timed, quality-qualified replies is unavailable (n=0).',
    );
  out.push(
    '',
    `There were ${report.unmatched_events} unmatched and ${report.ambiguous_events} ambiguous timing records.`,
  );
  if (report.replies.some((r) => r.detector_quiet_ms != null || r.reference_to_endpoint_ms != null)) {
    out.push(
      '',
      'The detector counts quiet input blocks. The reference estimate uses the played recording and its scheduled time. The acoustic totals above use mic1.',
    );
    table(
      ['Reply', 'Detector quiet ms', 'Played reference to turn end ms'],
      report.replies.map((r) => [
        id(r),
        display(r.detector_quiet_ms),
        display(r.reference_to_endpoint_ms),
      ]),
    );
  }
  if (report.holder_export) {
    if (report.holder_endpoints.some((e) => e.flag !== 'match')) {
      out.push('', 'Endpoint candidates from the holder’s played-reference matcher');
      table(
        [
          'Play',
          'Ordinal',
          'Session',
          'Turn',
          'Endpoint µs',
          'Reference to endpoint ms',
          'Matcher flag',
        ],
        report.holder_endpoints.map((e) => [
          e.play,
          display(e.ordinal),
          e.session ?? '—',
          display(e.turn),
          display(e.at_us),
          display(e.reference_to_endpoint_ms),
          e.flag,
        ]),
      );
    }
    const h = report.holder_export;
    out.push(
      '',
      `Holder TSV: ${h.endpoint_rows} endpoint/placeholder rows across ${h.plays} plays (${h.multiple_endpoint_plays} with several endpoints), ${h.kind_rows} events, ${h.joined_by_turn} timing events matched by session and turn, ${h.joined_by_window} by play window, ${h.unresolved_records} unresolved timing records. A dash in the boot column means the room export has not supplied a boot.`,
    );
  }
  return out.join('\n') + '\n';
}
function read(path) {
  const text = readFileSync(path, 'utf8').trim();
  if (!text) return [];
  try {
    return JSON.parse(text);
  } catch {
    return text
      .split(/\r?\n/)
      .filter((l) => l.trim())
      .map((l) => JSON.parse(l));
  }
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  const json = args[0] === '--json';
  if (json) args.shift();
  const holder = args[0] === '--holder-tsv';
  if (holder) args.shift();
  if (holder ? args.length !== 3 : args.length < 2 || args.length > 3)
    throw Error(
      'Usage: node join-timeline.mjs [--json] [--holder-tsv ROOM|- ENDPOINTS.tsv KINDS.tsv | ROOM|- TRACE [EXCHANGE]]',
    );
  const room = args[0] === '-' ? null : read(args[0]);
  const result = holder
    ? joinHolderTsv(room, readFileSync(args[1], 'utf8'), readFileSync(args[2], 'utf8'))
    : join(room, read(args[1]), args[2] ? read(args[2]) : []);
  process.stdout.write(json ? JSON.stringify(result, null, 2) + '\n' : markdown(result));
}
