import assert from 'node:assert/strict';
import test from 'node:test';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join as pathJoin } from 'node:path';
import { fileURLToPath } from 'node:url';
import { join, markdown } from './join-timeline.mjs';

// Shape of a positive room_marks.py fixture, including optional voice/exchange
// members that are omitted from the lamp-bus payload.
const roomRow = {
  boot: 'boot-A',
  session: 'one',
  play: 3,
  request: 8,
  verdict_seq: 90,
  cohort: 'question',
  receipt: 'complete_question',
  direct: true,
  reason: 'measured',
  room_last_input_us: 1000000,
  room_first_answer_us: 2750000,
  route_offsets_ms: { words_ms: 240, cue_ms: null, chat_first_ms: 740, first_answer_audio_ms: 1040 },
};
const room = (...answered) => ({ segment: 's0', answered });
const ev = (kind, at_us, other = {}) => ({ kind, at_us, turn: 8, ...other });
const trace = (events, context = {}) => ({
  segment: 's0',
  boot: 'boot-A',
  session: 'one',
  play: 3,
  events,
  ...context,
});
const serial = [
  ev('local_endpoint', 1600000),
  ev('route_line_end', 1610000),
  ev('chat_sent', 1900000, { round: 1 }),
  ev('first_answer_text', 2430000, { round: 1 }),
  ev('answer_first_audio', 2660000),
  ev('speaker_first_write', 2680000),
];
const parts = (r) => r.parts.map((p) => p.ms);
const emptyTrace = () => trace([]);
function conserved(row) {
  assert.ok(Math.abs(parts(row).reduce((a, b) => a + b, 0) - row.total_ms) < 1e-8);
  assert.ok(Math.abs(row.parts.reduce((sum, p) => sum + p.share, 0) - 100) < 1e-8);
}

test('serial stages use the route origin and a single mic clock', () => {
  const result = join(room(roomRow), trace(serial));
  const [r] = result.replies;
  assert.deepEqual(parts(r), [600, 250, 50, 530, 230, 20, 70]);
  assert.equal(r.route_offsets_ms.chat_first_ms, 740);
  assert.equal(r.relative_ms.first_text, 1430);
  assert.equal(r.qualified, true);
  assert.deepEqual(result.acoustic, { n: 1, p50: 1750, p90: 1750 });
  assert.equal(result.qualified_stage_ranking[0].to, 'endpoint');
  conserved(r);
});

test('prepared work before the turn decision is charged only once', () => {
  const input = serial.map((e) =>
    e.kind === 'chat_sent'
      ? { ...e, at_us: 1200000 }
      : e.kind === 'first_answer_text'
        ? { ...e, at_us: 1400000 }
        : e,
  );
  const [r] = join(room(roomRow), trace(input)).replies;
  assert.equal(r.relative_ms.first_text, 400);
  assert.deepEqual(parts(r), [600, 250, 0, 0, 810, 20, 70]);
  conserved(r);
});

test('partial stages retain a combined interval; an unanchored first event never becomes text', () => {
  const result = join(
    room(roomRow),
    trace([
      ev('local_endpoint', 1600000),
      ev('answer_stages', 5999000, { decided_at_us: 1600000, words_ms: 240, chat_first_ms: 740 }),
      ev('answer_first_audio', 2660000),
    ]),
  );
  const [r] = result.replies;
  assert.equal(r.relative_ms.final_words, null);
  assert.equal(r.relative_ms.chat_sent, null);
  assert.equal(r.relative_ms.first_text, null);
  assert.equal(r.parts[1].unresolved, true);
  assert.deepEqual(parts(r), [600, 1060, 90]);
  conserved(r);
  assert.equal(result.parts.find((p) => p.from === 'chat_sent' && p.to === 'first_text').ms.n, 0);
});

test('cue writes and earlier writes cannot stand in for the spoken answer', () => {
  const cue = { ...roomRow, route_offsets_ms: { ...roomRow.route_offsets_ms, cue_ms: 80 } };
  assert.equal(join(room(cue), trace(serial)).replies[0].marks_us.speaker_write, null);
  const explicit = join(room(cue), trace([...serial, ev('answer_speaker_write', 2690000)])).replies[0];
  assert.equal(explicit.marks_us.speaker_write, 2690000);
  const early = serial.map((e) => (e.kind === 'speaker_first_write' ? { ...e, at_us: 2050000 } : e));
  assert.ok(join(room(roomRow), trace(early)).replies[0].warnings.includes('unattributed_first_write'));
});

test('raw exchange projects offsets only, checks boot, and leaves header wall time unused', () => {
  const { route_offsets_ms, ...noOffsets } = roomRow;
  const record = {
    header: { topic: 'voice/exchange', boot: roomRow.boot, at_unix_ms: 999999 },
    payload_b64: Buffer.from(
      JSON.stringify({ request: 8, words_ms: 240, sent: { text: 'CANARY Words' } }),
    ).toString('base64'),
  };
  const result = join(room(noOffsets), trace(serial), trace([record]));
  assert.equal(result.replies[0].marks_us.final_words, 1850000);
  assert.ok(!JSON.stringify(result).includes('CANARY'));
  assert.throws(() => join(room(roomRow), [], trace([record], { boot: 'boot-B' })), /boot mismatch/);
});

test('conflicting route evidence stays unresolved; a sub-ms exact final agrees with truncated offsets', () => {
  const bad = join(room(roomRow), trace([...serial, ev('answer_stages', 5000000, { words_ms: 500 })]))
    .replies[0];
  assert.equal(bad.marks_us.final_words, null);
  assert.ok(bad.warnings.includes('conflicting_words_ms'));
  for (const [stamp, expected] of [
    [1850600, 1850600],
    [1900000, null],
  ]) {
    const [row] = join(room(roomRow), trace([...serial, ev('final_stt_words', stamp)])).replies;
    assert.equal(row.marks_us.final_words, expected);
  }
});

test('unmatched boots, play numbers, and sessions cannot supply missing marks', () => {
  const wrong = [
    trace([ev('final_stt_words', 111)], { boot: 'other' }),
    trace([ev('final_stt_words', 222)], { play: 4 }),
    trace([ev('final_stt_words', 333)], { session: 'two' }),
  ];
  const result = join(room(roomRow), wrong);
  assert.equal(result.unmatched_events, 3);
  assert.equal(result.replies[0].marks_us.final_words, null);
});

test('a play-less session trace joins only to a unique matching lifecycle', () => {
  const r2 = { ...roomRow, verdict_seq: 91, play: 4, session: 'two' };
  const input = trace([ev('local_endpoint', 1730000)], { play: null });
  const result = join(room(roomRow, r2), input);
  assert.equal(result.replies[0].relative_ms.endpoint, 730);
  assert.equal(result.replies[1].marks_us.endpoint, null);
  const collision = join(room(roomRow, { ...r2, session: 'one' }), input);
  assert.equal(collision.ambiguous_events, 1);
  assert.ok(collision.replies.every((r) => r.marks_us.endpoint === null));
  assert.throws(() => join(room(roomRow, roomRow), emptyTrace()), /Duplicate/);
});

test('trace-first report retains confirmed replies absent from acoustic data', () => {
  const result = join(null, trace(serial));
  assert.equal(result.replies.length, 1);
  assert.equal(result.replies[0].reason, 'trace_only');
  assert.equal(result.replies[0].marks_us.endpoint, 1600000);
  assert.deepEqual(result.acoustic, { n: 0, p50: null, p90: null });
  assert.match(markdown(result), /1600000/);
  const absent = { ...roomRow, reason: 'missing_reference', direct: null };
  assert.equal(join(room(absent), emptyTrace()).replies[0].total_ms, null);
});

test('negative gaps and incomplete questions stay visible without inventing shares', () => {
  const overlap = { ...roomRow, room_last_input_us: 2800000 };
  const weak = { ...roomRow, receipt: 'possible_input_cutoff', play: 4, request: 9, verdict_seq: 91 };
  const result = join(room(overlap, weak), emptyTrace());
  assert.deepEqual(
    result.replies.map((r) => r.total_ms),
    [-50, 1750],
  );
  assert.deepEqual(result.replies[0].parts, []);
  assert.equal(result.quality_qualified.n, 1);
  assert.deepEqual(result.acoustic, { n: 2, p50: -50, p90: 1750 });
});

test('invalid outputs, rounds, and unknown records do not manufacture measurements', () => {
  const reversed = serial.map((e) => (e.kind === 'first_answer_text' ? { ...e, at_us: 1800000 } : e));
  const r = join(room(roomRow), trace(reversed)).replies[0];
  assert.equal(r.total_ms, 1750);
  assert.equal(r.parts.length, 0);
  assert.ok(r.warnings.includes('inconsistent_output_order'));
  const wrongRound = serial.map((e) => (e.kind === 'chat_sent' ? { ...e, round: 2 } : e));
  assert.equal(join(room(roomRow), trace(wrongRound)).replies[0].marks_us.first_text, null);
  assert.throws(() => join(room(roomRow), trace([ev('local_endpoint', -1)])), /Invalid timestamp/);
  assert.doesNotThrow(() => join(room(roomRow), trace([{ kind: 'unrelated_event', n: 4 }])));
});

test('the command reads JSONL and writes a complete Markdown or numeric report', () => {
  const dir = mkdtempSync(pathJoin(tmpdir(), 'timeline-'));
  try {
    const roomFile = pathJoin(dir, 'room.json'),
      traceFile = pathJoin(dir, 'trace.jsonl');
    writeFileSync(roomFile, JSON.stringify(room(roomRow)));
    writeFileSync(
      traceFile,
      serial.map((e) => JSON.stringify({ ...e, boot: 'boot-A', session: 'one', play: 3 })).join('\n'),
    );
    const script = fileURLToPath(new URL('./join-timeline.mjs', import.meta.url));
    const cli = (...args) => execFileSync(process.execPath, [script, ...args], { encoding: 'utf8' });
    assert.deepEqual(JSON.parse(cli('--json', roomFile, traceFile)), join(room(roomRow), trace(serial)));
    assert.match(cli(roomFile, traceFile), /Word-attributed replies \| 1 \| 1750 \| 1750/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the pinned room_marks.py recording fixture keeps the 1135 ms independently scored gap', () => {
  const tool = fileURLToPath(new URL('./join-timeline.mjs', import.meta.url));
  const input = (name) => fileURLToPath(new URL('./fixtures/s0-timeline/' + name, import.meta.url));
  const result = JSON.parse(
    execFileSync(process.execPath, [tool, '--json', input('room.json'), input('trace.json')], {
      encoding: 'utf8',
    }),
  );
  const [reply] = result.replies;
  assert.deepEqual(parts(reply), [340, 252, 9, 270, 195, 19, 50]);
  assert.equal(reply.total_ms, 1135);
  assert.deepEqual(result.route_intervals_ms.words_to_first_event, { n: 1, p50: 250, p90: 250 });
  assert.equal(result.qualified_stage_ranking[0].ms.p50, 340);
  assert.equal(result.unmatched_events + result.ambiguous_events, 0);
  conserved(reply);
});

test('partially timed replies are ranked at shared boundaries with the same denominator', () => {
  const second = { ...roomRow, play: 4, request: 9, verdict_seq: 91 };
  const result = join(room(roomRow, second), [
    trace(serial),
    trace([ev('local_endpoint', 1600000, { turn: 9 }), ev('answer_first_audio', 2660000, { turn: 9 })], {
      play: 4,
    }),
  ]);
  assert.deepEqual(
    result.qualified_common_parts.map((p) => [p.to, p.ms.n, p.ms.p50]),
    [
      ['endpoint', 2, 600],
      ['answer_packet', 2, 1060],
      ['heard', 2, 90],
    ],
  );
  assert.ok(result.qualified_common_parts[1].unresolved);
  assert.match(markdown(result), /Largest common interval at p50 \(1060 ms\)/);
  assert.equal(result.qualified_stage_ranking[0].ms.n, 1);
});

test('an unscoped packet copy cannot merge two different trace-only plays', () => {
  const full = [
    trace([ev('answer_first_audio', 1000)]),
    trace([ev('answer_first_audio', 2000)], { play: 4 }),
  ];
  const partial = trace([ev('answer_first_audio', 900)], { play: null });
  for (const inputs of [
    [partial, ...full],
    [...full, partial],
  ]) {
    const result = join(null, inputs);
    assert.deepEqual(
      result.replies.map((r) => [r.play, r.marks_us.answer_packet]),
      [
        [3, 1000],
        [4, 2000],
      ],
    );
    assert.equal(result.ambiguous_events, 1);
  }
});

test('the fixed-cohort target counts direct answers, equality, missing timings and the smallest gaps', () => {
  const replies = [1500, 1501, 1590, 1750, 1820, 1840, 1999, 2100].map((ms, i) => ({
    ...roomRow,
    play: i + 1,
    request: i + 1,
    verdict_seq: i + 1,
    room_first_answer_us: roomRow.room_last_input_us + ms * 1000,
  }));
  const extra = [
    { ...replies[0], play: 9, request: 9, verdict_seq: 9, direct: false },
    { ...replies[0], play: 10, request: 10, verdict_seq: 10, reason: 'missing_reference' },
  ];
  const result = join(
    room(...replies, ...extra),
    trace([ev('answer_first_audio', 120, { turn: 11 })], { play: 11 }),
  );
  assert.deepEqual(result.coverage, {
    answered_ledger: 10,
    trace_only: 1,
    ledger_without_acoustic: 1,
    timed_outside_qualified_group: 1,
  });
  assert.equal(result.target.median_rank, 4);
  assert.equal(result.target.within, 1);
  assert.equal(result.target.additional_needed, 3);
  assert.deepEqual(
    result.target.nearest.map((r) => [r.play, r.needed_ms]),
    [
      [2, 1],
      [3, 90],
      [4, 250],
    ],
  );
  assert.match(markdown(result), /1 of 8 quality-qualified replies/);
  const already = join(room(replies[0]), []);
  assert.equal(already.target.additional_needed, 0);
  assert.deepEqual(already.target.nearest, []);
  const empty = join(null, []);
  assert.equal(empty.target.additional_needed, null);
  assert.equal(empty.coverage.answered_ledger, null);
});
