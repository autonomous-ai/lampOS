// Reader for the holder's s0-endpoints.tsv and s0-kinds.tsv exports. Wall
// seconds select a played window. Only monotonic microseconds become marks.
const endpointHeader =
  'n id last_word_ms play_start_lamp play_end_lamp k session at_us at_lamp ms_after_last_word includes_silence_wait_ms basis probability silence_ms speech_ms last_block_host_read_us owner_turn flag'.split(
    ' ',
  );
const kindHeader = 'row session slot at_us wall kind fields'.split(' ');
const missing = new Set(['', '-', '?', '.', 'NA', 'null', 'None']);
const known = new Set([
  'answer_first_audio',
  'local_endpoint',
  'answer_stages',
  'speaker_first_write',
  'route_line_end',
  'final_stt_words',
  'chat_sent',
  'first_answer_text',
  'answer_speaker_write',
]);
const keyPattern = /^[a-zA-Z_][a-zA-Z0-9_]*(?:\.[a-zA-Z_][a-zA-Z0-9_]*)*$/;
const decimal = /^-?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;
function num(value, integer = false) {
  if (missing.has(value)) return null;
  if (!decimal.test(value)) throw Error('Invalid numeric TSV value');
  const n = Number(value);
  if (!Number.isFinite(n) || (integer && (!Number.isSafeInteger(n) || n < 0)))
    throw Error('Invalid TSV number');
  return n;
}
function sessionId(value) {
  if (missing.has(value)) return null;
  if (!/^[A-Za-z0-9_-]{1,8}$/.test(value)) throw Error('Invalid TSV session identifier');
  return value;
}
function* readTable(text, header) {
  // The K export includes every packet event. Walk one line at a time so
  // unrelated events do not leave a second copy of the whole table in RAM.
  let start = 0;
  while (start < text.length) {
    const newline = text.indexOf('\n', start);
    const end = newline < 0 ? text.length : newline;
    const line = text.slice(start, end).replace(/\r$/, '');
    start = end + 1;
    if (!line.trim() || line.startsWith('#')) continue;
    const cells = line.split('\t');
    if (cells.length === header.length && cells.every((v, i) => v === header[i])) continue;
    if (cells.length !== header.length) throw Error('Unexpected TSV columns for ' + header[0]);
    yield Object.fromEntries(header.map((name, i) => [name, cells[i]]));
  }
}
function fields(text) {
  const result = new Map();
  if (missing.has(text)) return result;
  for (const pair of text.trim().split(/\s+/)) {
    const eq = pair.indexOf('=');
    const name = pair.slice(0, eq);
    if (eq < 1 || !keyPattern.test(name) || result.has(name)) throw Error('Invalid TSV field name');
    const value = pair.slice(eq + 1);
    let parsed;
    if (/^(true|false)$/i.test(value)) parsed = value.toLowerCase() === 'true';
    else if (decimal.test(value)) parsed = num(value);
    else throw Error('Expected numeric or boolean TSV field');
    result.set(name, parsed);
  }
  return result;
}
const id = (session, turn) => JSON.stringify([session, turn]);
const internalBoot = (session) => 'trace-unbound.' + session;

export function holderEvents(room, endpoints, kinds) {
  const ledger = room?.answered ?? [];
  if (ledger.some((r) => String(r.boot).startsWith('trace-unbound.')))
    throw Error('Reserved trace namespace in room export');
  const byPlay = new Map();
  const endpointRows = [];
  for (const row of readTable(endpoints, endpointHeader)) {
    const n = num(row.n, true);
    const start = num(row.play_start_lamp),
      end = num(row.play_end_lamp);
    if (n == null || start == null || end == null || end < start) throw Error('Invalid played window');
    const p = byPlay.get(n) ?? { play: n, clip: row.id, start, end, endpoints: [] };
    if (p.clip !== row.id || p.start !== start || p.end !== end)
      throw Error('Inconsistent rows for one play');
    // k is an ordinal. A missing placeholder and genuine interior or late
    // endpoints can be present in the very same played window.
    const flag = row.flag.startsWith('ambiguous:') ? 'ambiguous' : row.flag;
    const e = {
      play: n,
      ordinal: num(row.k, true),
      session: sessionId(row.session),
      at: num(row.at_us, true),
      turn: num(row.owner_turn, true),
      quietMs: num(row.includes_silence_wait_ms, true),
      afterReferenceMs: num(row.ms_after_last_word),
      flag: ['match', 'ambiguous', 'interior', 'later', 'missing'].includes(flag)
        ? flag
        : 'unknown',
    };
    endpointRows.push(e);
    p.endpoints.push(e);
    byPlay.set(n, p);
  }
  const plays = [...byPlay.values()].sort((a, b) => a.start - b.start);
  for (let i = 1; i < plays.length; i++) {
    if (plays[i].start <= plays[i - 1].start || plays[i].start < plays[i - 1].end)
      throw Error('Invalid played window');
  }
  const events = [];
  const counts = {
    endpoint_rows: endpointRows.length,
    plays: plays.length,
    multiple_endpoint_plays: plays.filter((p) => p.endpoints.filter((e) => e.at != null).length > 1)
      .length,
    kind_rows: 0,
    joined_by_turn: 0,
    joined_by_window: 0,
    unresolved_records: 0,
  };
  const anchors = new Map();
  const matchesSession = (full, short) => full != null && (full === short || full.slice(0, 8) === short);
  const anchorsWithBoot = new Map();
  for (const p of endpointRows) {
    if (p.at == null || p.session == null || p.turn == null) continue;
    const boots = anchorsWithBoot.get(p.session) ?? new Set();
    for (const r of ledger) {
      if (
        r.play === p.play &&
        r.request === p.turn &&
        (r.session == null || matchesSession(r.session, p.session))
      )
        boots.add(r.boot);
    }
    anchorsWithBoot.set(p.session, boots);
  }
  const register = (p, session, turn, record) => {
    if (session == null || turn == null) return false;
    const candidates = ledger.filter((r) => r.play === p.play && r.request === turn);
    const exact = candidates.filter((r) => r.session == null || matchesSession(r.session, session));
    if (candidates.length !== exact.length || exact.length > 1) return false;
    const roomRow = exact[0];
    // A short session may not bridge two room boots. The prefix is an index,
    // never a replacement for a boot independently supplied by the room.
    const sessions = ledger.filter((r) => matchesSession(r.session, session));
    const boots = new Set([...(anchorsWithBoot.get(session) ?? []), ...sessions.map((r) => r.boot)]);
    const full = new Set(sessions.map((r) => r.session));
    // Expression may restart its publisher within the same systemd invocation
    // and append a numeric suffix to the full bus session ID.
    const invocations = new Set([...full].map((name) => name.replace(/^([a-f0-9]{32})-\d+$/i, '$1')));
    if (boots.size > 1 || invocations.size > 1 || (roomRow && boots.size && !boots.has(roomRow.boot)))
      return false;
    const boot = roomRow?.boot ?? [...boots][0] ?? internalBoot(session);
    events.push({
      ...record,
      session: roomRow?.session ?? (full.size === 1 ? [...full][0] : session),
      play: p.play,
      boot,
      turn,
    });
    return true;
  };
  for (const e of endpointRows) {
    if (e.at == null || e.session == null || e.turn == null) continue;
    const p = byPlay.get(e.play);
    const k = id(e.session, e.turn);
    if (!anchors.has(k)) anchors.set(k, new Set());
    anchors.get(k).add(p);
    const peers = p.endpoints.filter(
      (x) => x.session === e.session && x.turn === e.turn && x.at != null,
    );
    // Play-clock matching alone cannot choose which decision generated an
    // answer if the same turn has two endpoint times. A keyed answer_stages
    // record can independently supply the coordinator's actual decision.
    if (
      e.flag !== 'match' ||
      new Set(peers.map((x) => x.at)).size !== 1 ||
      p.endpoints.some((x) => x.flag === 'ambiguous' || x.flag === 'missing')
    )
      continue;
    if (
      !register(p, e.session, e.turn, {
        kind: 'local_endpoint',
        at_us: e.at,
        includes_silence_wait_ms: e.quietMs,
        after_reference_ms: e.afterReferenceMs,
      })
    )
      counts.unresolved_records++;
  }
  const windowAt = (wall) =>
    wall == null
      ? undefined
      : plays.find(
          (p, i) =>
            wall >= p.start && (i + 1 < plays.length ? wall < plays[i + 1].start : wall <= p.end),
        );
  const samples = [];
  const windowTurns = new Map();
  for (const r of readTable(kinds, kindHeader)) {
    if (r.row !== 'K' || !keyPattern.test(r.kind)) throw Error('Invalid TSV event kind');
    counts.kind_rows++;
    const f = fields(r.fields);
    if (!known.has(r.kind)) continue;
    const session = sessionId(r.session);
    const turns = [
      ...new Set(['turn', 'owner.turn', 'request'].filter((k) => f.has(k)).map((k) => f.get(k))),
    ];
    if (session == null || turns.length > 1 || turns.some((v) => !Number.isSafeInteger(v) || v < 0)) {
      counts.unresolved_records++;
      continue;
    }
    const turn = turns[0] ?? null;
    const at = num(r.at_us, true);
    const wall = num(r.wall);
    if (f.has('at_us') && f.get('at_us') !== at) {
      counts.unresolved_records++;
      continue;
    }
    const window = windowAt(wall);
    if (turn != null && window) {
      const k = id(session, window.play);
      if (!windowTurns.has(k)) windowTurns.set(k, new Set());
      windowTurns.get(k).add(turn);
    }
    samples.push({ r, f, session, turn, at, window });
  }
  for (const { r, f, session, turn, at, window } of samples) {
    const byTurn = turn == null ? [] : [...(anchors.get(id(session, turn)) ?? [])];
    let play,
      request = turn,
      method;
    if (byTurn.length === 1) {
      [play] = byTurn;
      method = 'joined_by_turn';
    } else {
      play = window;
      const candidates = play?.endpoints.filter((e) => e.at != null) ?? [];
      if (
        !play ||
        (byTurn.length && !byTurn.includes(play)) ||
        (candidates.length &&
          !candidates.some(
            (e) =>
              (e.session == null || e.session === session) &&
              (turn == null || e.turn == null || e.turn === turn),
          ))
      ) {
        counts.unresolved_records++;
        continue;
      }
      if (request == null) {
        const owners = ledger.filter((x) => x.play === play.play);
        const seen = windowTurns.get(id(session, play.play));
        const [only] = play.endpoints;
        if (
          play.endpoints.length !== 1 ||
          only.flag !== 'match' ||
          only.at == null ||
          only.session !== session ||
          only.turn == null ||
          (seen && (seen.size > 1 || !seen.has(only.turn))) ||
          owners.length > 1 ||
          (owners.length === 1 && owners[0].request !== only.turn)
        ) {
          counts.unresolved_records++;
          continue;
        }
        request = only.turn;
      }
      method = 'joined_by_window';
    }
    const record = { kind: r.kind, at_us: at };
    for (const k of [
      'decided_at_us',
      'words_ms',
      'cue_ms',
      'chat_first_ms',
      'first_answer_audio_ms',
      'round',
    ]) {
      if (f.has(k)) record[k] = f.get(k);
    }
    if (register(play, session, request, record)) counts[method]++;
    else counts.unresolved_records++;
  }
  return {
    events,
    counts,
    endpoints: endpointRows.map((e) => ({
      play: e.play,
      ordinal: e.ordinal,
      session: e.session,
      turn: e.turn,
      at_us: e.at,
      detector_quiet_ms: e.quietMs,
      reference_to_endpoint_ms: e.afterReferenceMs,
      flag: e.flag,
    })),
  };
}

export function clearUnboundBoot(report) {
  for (const r of report.replies) if (r.boot?.startsWith('trace-unbound.')) r.boot = null;
}
