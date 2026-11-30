import test from 'node:test';
import assert from 'node:assert/strict';
import { Readable } from 'node:stream';
import { spawnSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { performance } from 'node:perf_hooks';
import { Watchdog } from './watchdog.mjs';
import { parseLine, diagnostic, boundedLines, timestamp } from './journal.mjs';

const BASE = Date.parse('2026-11-30T00:00:00Z');
const CLI = fileURLToPath(new URL('./watch.mjs', import.meta.url));
const audio = n => 'lamp-voice second: request ' + n + ' first answer audio 200 ms after the words were heard';
const own = n => 'lamp-voice second: request ' + n + " is the onboarding walk's own line; its words are said, no chat asked";
const length = (n, chars = 63, begun = 1, asked = 1) => 'lamp-voice second: request ' + n + ' ElevenLabs: ' + begun + ' of ' + asked + ' pieces began, 0 on a reused connection, ' + chars + " chars; the first piece's first audio byte 200 ms after it went, the slowest 200 ms";
const name = 'lamp-name: heard its name: score=0.900 began_ms_ago=200';
const line = (ms, message, actor = 'lamp-voice', pid = '101') => new Date(BASE + ms).toISOString() + ' fixture-host ' + actor + '[' + pid + ']: ' + message;
function harness(options) {
  const alerts = [];
  const w = new Watchdog(options, value => alerts.push(value));
  const feed = (ms, msg, actor, pid) => w.accept(parseLine(line(ms, msg, actor, pid)));
  const speak = (ms, n, chars = 63, pid) => { feed(ms, audio(n), 'lamp-voice', pid); feed(ms + 1, length(n, chars), 'lamp-voice', pid); };
  return { w, alerts, feed, speak, codes: () => alerts.map(a => a.code) };
}
function cli(input = '', args = []) {
  return spawnSync(process.execPath, [CLI, ...args], { input, encoding: 'utf8', timeout: 5000, maxBuffer: 1_000_000 });
}
function events(r) { return r.stdout.trim().split('\n').filter(Boolean).map(JSON.parse); }

test('strict N+1 threshold; one alert per incident', () => {
  const h = harness();
  for (let n = 1; n <= 3; n++) h.speak(n * 1000, n, n);
  assert.deepEqual(h.codes(), []);
  h.speak(4000, 4, 4); h.speak(5000, 5, 5);
  assert.deepEqual(h.codes(), ['SPEECH_WITHOUT_CALL']); assert.equal(h.alerts[0].lines_at_least, 4);
});
test('call expiry alerts without new speech; half-open window', () => {
  const h = harness({ windowMs: 1000 });
  h.feed(0, name, 'lamp-name', '202');
  for (let n = 1; n <= 4; n++) h.speak(10 * n, n, n);
  assert.deepEqual(h.codes(), []); h.w.advance(BASE + 1000);
  assert.deepEqual(h.codes(), ['SPEECH_WITHOUT_CALL']);
  const b = harness({ windowMs: 1000, maxLines: 1 });
  b.speak(0, 1, 1); b.speak(1000, 2, 2); assert.deepEqual(b.codes(), []);
});
test('same-timestamp call is handled before window evaluation', () => {
  const h = harness({ windowMs: 1000 }); h.feed(0, name, 'lamp-name', '202');
  for (let n = 1; n <= 4; n++) h.speak(100 * n, n, n);
  h.feed(1000, name, 'lamp-name', '202'); assert.deepEqual(h.codes(), []);
});
test('later call rearms the burst alert', () => {
  const h = harness({ windowMs: 1000, maxLines: 1 });
  h.speak(0, 1, 1); h.speak(10, 2, 2); h.feed(20, name, 'lamp-name', '202');
  h.speak(900, 3, 3); h.speak(950, 4, 4); h.w.advance(BASE + 1020);
  assert.equal(h.codes().filter(c => c === 'SPEECH_WITHOUT_CALL').length, 2);
});
test('duplicate audio cannot inflate counts', () => {
  const h = harness({ maxLines: 1 }); h.speak(0, 1); h.feed(2, audio(1)); h.feed(3, audio(1));
  assert.equal(h.w.stats.spoken_lines, 1); assert.deepEqual(h.codes(), []);
});
test('restart retains device rate window; resets IDs and streaks', () => {
  const h = harness({ maxLines: 2 }); h.speak(0, 1); h.speak(10, 2); h.speak(20, 1, 63, '303');
  assert.deepEqual(h.codes(), ['SPEECH_WITHOUT_CALL']); assert.equal(h.w.stats.voice_processes, 2);
});
test('third equal completed length alerts once; another length rearms it', () => {
  const h = harness({ maxLines: 100 });
  [63, 63, 63, 63, 10, 63, 63, 63].forEach((v, i) => h.speak(i * 10, i + 1, v));
  assert.deepEqual(h.codes(), ['REPEATED_LENGTH', 'REPEATED_LENGTH']);
});
test('input word counts and individual pieces are not complete lengths', () => {
  const h = harness({ maxLines: 100 });
  for (let n = 1; n <= 3; n++) {
    h.feed(n * 100, 'lamp-voice second: request ' + n + ' heard 11 words');
    h.feed(n * 100 + 1, audio(n));
    h.feed(n * 100 + 2, 'lamp-voice second: request ' + n + " ElevenLabs piece 1: 63 chars, sent 1 ms after the words were heard on a new connection; its first audio byte 200 ms after it went");
  }
  h.w.finish(); assert.deepEqual(h.codes(), ['LENGTH_UNAVAILABLE']); assert.equal(h.w.stats.unknown_lengths, 3);
});
test('incomplete synthesis breaks adjacency; complete multi-piece totals qualify', () => {
  const h = harness({ maxLines: 100 }); h.speak(0, 1); h.speak(10, 2);
  h.feed(20, audio(3)); h.feed(21, length(3, 63, 1, 2));
  h.speak(30, 4); h.speak(40, 5); assert.deepEqual(h.codes(), ['LENGTH_UNAVAILABLE']);
  h.feed(50, audio(6)); h.feed(51, length(6, 63, 2, 2));
  assert.deepEqual(h.codes(), ['LENGTH_UNAVAILABLE', 'REPEATED_LENGTH']);
});
test('unknown lengths break adjacency, even with late metadata', () => {
  const h = harness({ maxLines: 100, lengthWaitMs: 100 });
  h.speak(0, 1); h.feed(10, audio(2)); h.speak(20, 3);
  h.w.advance(BASE + 110); h.feed(120, length(2)); h.speak(130, 4);
  assert.deepEqual(h.codes(), ['LENGTH_UNAVAILABLE']); assert.equal(h.w.stats.unknown_lengths, 1);
});
test('completion metadata is evaluated in first-audio order', () => {
  const h = harness({ maxLines: 100 });
  h.feed(0, audio(1)); h.feed(1, audio(2)); h.feed(2, audio(3));
  h.feed(3, length(3)); h.feed(4, length(1)); h.feed(5, length(2));
  assert.deepEqual(h.codes(), ['REPEATED_LENGTH']);
});
test('metadata before audio works; duplicate totals are not extra lines', () => {
  const h = harness({ maxLines: 100 });
  for (let n = 1; n <= 3; n++) { h.feed(n * 10, length(n)); h.feed(n * 10 + 1, audio(n)); h.feed(n * 10 + 2, length(n)); }
  assert.equal(h.w.stats.lengths, 3); assert.deepEqual(h.codes(), ['REPEATED_LENGTH']);
});
test('conflicting totals stop interpretation', () => {
  const h = harness(); h.speak(0, 1);
  assert.throws(() => h.feed(2, length(1, 12)), { code: 'LENGTH_CONFLICT' });
});
test('orphan own line alerts immediately without flooding', () => {
  const h = harness(); h.feed(0, own(1)); h.feed(1, own(2));
  assert.deepEqual(h.codes(), ['OWN_LINE_WITHOUT_SETUP']); assert.equal(h.w.stats.own_lines_without_setup, 2);
});
test('operator marker must precede the line and match voice PID', () => {
  const h = harness(); h.feed(0, 'setup_requested voice_pid=101 kind=setup', 'lamp-trial-ask', '999');
  h.feed(1, own(1)); assert.deepEqual(h.codes(), []);
  h.feed(2, own(1), 'lamp-voice', '303'); assert.deepEqual(h.codes(), ['OWN_LINE_WITHOUT_SETUP']);
});
test('operator redo expires; later evidence does not erase prior alert', () => {
  const h = harness({ setupMs: 1000 }); h.feed(0, own(1));
  h.feed(1, 'setup_requested voice_pid=101 kind=redo', 'lamp-trial-ask', '999');
  h.feed(2, own(2)); h.feed(1001, own(3));
  assert.equal(h.w.stats.own_lines_without_setup, 2);
  assert.deepEqual(h.codes(), ['OWN_LINE_WITHOUT_SETUP', 'OWN_LINE_WITHOUT_SETUP']);
});
test('pause revokes setup evidence', () => {
  const h = harness(); h.feed(0, 'setup_requested voice_pid=101 kind=setup', 'lamp-trial-ask', '999');
  h.feed(1, own(1)); h.feed(2, 'lamp-voice: onboarding: paused by voice: nothing asked until they carry on');
  h.feed(3, own(2)); assert.deepEqual(h.codes(), ['OWN_LINE_WITHOUT_SETUP']);
});
for (const [label, msg] of [
  ['model redo', 'lamp-voice: onboarding: redo_setup step all outcome none: noted'],
  ['resume', 'lamp-voice: onboarding: carried on by voice'],
  ['own ask', "lamp-voice second: request 1 is the walk's ask for a name: nothing read from memory, nothing kept (LAMP_FACE_LEARN_LATER)"],
  ['walk waiting', "lamp-voice second: request 1: the setup walk's ask waits for its answer: taken as said to the lamp"],
  ['model name judgment', 'lamp-voice second: request 1: the model said it heard its name'],
  ['startup keyword', 'lamp-voice: startup configuration hey_lamp=true'],
]) test('non-authorizing diagnostic: ' + label, () => assert.equal(diagnostic('lamp-voice', msg), null));
test('health counters, near/rejected events, embedded text and wrong actor are not calls', () => {
  for (const msg of ['lamp-name: last minute: steps=1 heard=42', 'lamp-name: near its name: score=0.999 began_ms_ago=1',
    'lamp-name: passed over a hearing that began while the lamp spoke: score=0.999 began_ms_ago=1',
    'lamp-name: raw transcript: ' + name]) assert.equal(diagnostic('lamp-name', msg), null);
  assert.equal(diagnostic('other', name), null);
});
test('observed detector and dedicated setup-call diagnostic count', () => {
  assert.equal(diagnostic('lamp-name', name).kind, 'call');
  assert.equal(diagnostic('lamp-voice', "lamp-voice second: request 1: only the lamp's name, while how_you_sound waits for a call: left to the step, not answered").kind, 'call');
});
test('ISO offsets and microseconds normalize to milliseconds', () => {
  const p = parseLine('2026-11-30T07:00:11.217458+0700 fixture-host lamp-voice[101]: ' + own(5));
  assert.equal(p.at, BASE + 11217); assert.equal(p.event.kind, 'own');
});
test('JSON journal uses boot, PID and realtime metadata', () => {
  const p = parseLine(JSON.stringify({ __REALTIME_TIMESTAMP: String(BigInt(BASE) * 1000n), _HOSTNAME: 'fixture-host',
    _BOOT_ID: 'a'.repeat(32), _PID: '101', SYSLOG_IDENTIFIER: 'lamp-voice', MESSAGE: own(1) }));
  assert.equal(p.at, BASE); assert.equal(p.event.kind, 'own');
});
test('mixed sources and backwards event time fail closed', () => {
  const h = harness(); h.speak(10, 1);
  assert.throws(() => h.feed(5, audio(2)), { code: 'OUT_OF_ORDER' });
  assert.throws(() => h.w.accept(parseLine(line(20, audio(3)).replace('fixture-host', 'other-host'))), { code: 'SOURCE_CHANGED' });
});
test('timer projection allows a delayed but ordered event', () => {
  const h = harness(); h.feed(0, audio(1)); h.w.advance(BASE + 1000);
  h.feed(900, length(1)); assert.equal(h.w.stats.lengths, 1);
});
test('request and rate state remains bounded', () => {
  const h = harness({ maxLines: 100 }); for (let n = 1; n <= 5000; n++) h.speak(n * 10, n, n);
  assert.equal(h.w.requests.size, 4096); assert.ok(h.w.audio.length <= 101);
});
test('unfinished-line overflow stops before active state is evicted', () => {
  const h = harness({ maxLines: 1000 }); for (let n = 0; n < 256; n++) h.feed(n, audio(n));
  assert.throws(() => h.feed(256, audio(256)), { code: 'PENDING_LIMIT' });
});
test('invalid options, unsafe IDs and impossible dates are rejected', () => {
  for (const opts of [{ maxLines: 0 }, { repeat: 2 }, { windowMs: 100 }, { setupMs: Infinity }])
    assert.throws(() => harness(opts), { code: 'INVALID_OPTIONS' });
  assert.throws(() => diagnostic('lamp-voice', audio('99999999999999999')), { code: 'INVALID_NUMBER' });
  assert.throws(() => timestamp('2026-02-30T00:00:00Z'), { code: 'INVALID_TIME' });
});
test('bounded reader handles split UTF-8; rejects torn, invalid or huge lines', async () => {
  const source = Buffer.from('héllo\r\n'), got = [];
  for await (const l of boundedLines(Readable.from([source.subarray(0, 2), source.subarray(2)]))) got.push(l);
  assert.deepEqual(got, ['héllo']);
  async function read(chunks) { for await (const ignored of boundedLines(Readable.from(chunks))) void ignored; }
  await assert.rejects(read(['unterminated']), { code: 'TRUNCATED_INPUT' });
  await assert.rejects(read([Buffer.from([255, 10])]), { code: 'INVALID_UTF8' });
  await assert.rejects(read(['x'.repeat(65_537)]), { code: 'LINE_LIMIT' });
});
test('CLI three alerts disclose no raw words, host or request IDs', () => {
  const rows = [line(0, own(887766)), line(1, 'CANARY_PRIVATE_WORDS')];
  for (let n = 1; n <= 4; n++) rows.push(line(n * 10, audio(n)), line(n * 10 + 1, length(n)));
  const r = cli(rows.join('\n') + '\n'); assert.equal(r.status, 1); assert.equal(r.error, undefined);
  assert.deepEqual(events(r).map(a => a.code), ['OWN_LINE_WITHOUT_SETUP', 'REPEATED_LENGTH', 'SPEECH_WITHOUT_CALL']);
  for (const hidden of ['CANARY_PRIVATE_WORDS', 'fixture-host', '887766', 'lamp-voice'])
    assert.equal((r.stdout + r.stderr).includes(hidden), false);
});
test('CLI input errors, paths and arguments stay sanitized', () => {
  for (const [input, args, code] of [['', [], 'NO_RECORDS'], [line(0, audio(1)), [], 'TRUNCATED_INPUT'],
    ['CANARY_PRIVATE_WORDS\n', [], 'INPUT_FORMAT'], ['', ['/no/such/CANARY_PRIVATE_WORDS'], 'INPUT_IO'],
    ['', ['--max-lines', 'NaN'], 'INVALID_OPTIONS']]) {
    const r = cli(input, args); assert.equal(r.status, 2); assert.equal(events(r).at(-1).code, code);
    assert.equal((r.stdout + r.stderr).includes('CANARY_PRIVATE_WORDS'), false);
  }
});
test('CLI gzip replay and corrupt-gzip handling', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'trial-watchdog-test-'));
  try {
    const path = join(dir, 'input.gz'); await writeFile(path, gzipSync(line(0, own(1)) + '\n'));
    let r = cli('', [path]); assert.equal(r.status, 1); assert.equal(events(r)[0].code, 'OWN_LINE_WITHOUT_SETUP');
    await writeFile(path, 'CANARY_PRIVATE_WORDS'); r = cli('', [path]); assert.equal(r.status, 2);
    assert.equal(events(r).at(-1).code, 'INPUT_IO'); assert.equal((r.stdout + r.stderr).includes('CANARY_PRIVATE_WORDS'), false);
  } finally { await rm(dir, { recursive: true, force: true }); }
});
test('live alert arrives before EOF within one second; EOF is flagged', async () => {
  const child = spawn(process.execPath, [CLI, '--follow'], { stdio: ['pipe', 'pipe', 'pipe'] });
  let stdout = '', stderr = ''; child.stderr.on('data', b => { stderr += b; });
  const began = performance.now();
  const first = new Promise((resolve, reject) => {
    const timeout = setTimeout(() => reject(new Error('alert deadline')), 3000);
    child.stdout.on('data', b => { stdout += b; if (stdout.includes('\n')) { clearTimeout(timeout); resolve(performance.now() - began); } });
    child.on('error', reject);
  });
  const closed = new Promise(resolve => child.on('close', resolve));
  child.stdin.write(line(0, own(1)) + '\n');
  try { assert.ok(await first < 1000); } finally { child.stdin.end(); }
  assert.equal(await closed, 2);
  assert.deepEqual(stdout.trim().split('\n').map(x => JSON.parse(x).code), ['OWN_LINE_WITHOUT_SETUP', 'INPUT_ENDED']);
  assert.equal(JSON.parse(stderr).status, 'INCOMPLETE');
});
test('live silence alert does not wait for another line', async () => {
  const child = spawn(process.execPath, [CLI, '--follow', '--stale-seconds', '1'], { stdio: ['pipe', 'pipe', 'pipe'] });
  let output = ''; child.stderr.resume();
  const closed = new Promise(resolve => child.on('close', resolve));
  const alert = new Promise((resolve, reject) => {
    const timeout = setTimeout(() => reject(new Error('stale deadline')), 3500);
    child.stdout.on('data', b => { output += b; if (output.includes('INPUT_STALE')) { clearTimeout(timeout); resolve(); } });
  });
  try { await alert; } finally { child.stdin.end(); }
  assert.equal(await closed, 2); assert.ok(output.includes('INPUT_STALE'));
});

test('systemd invocation change resets authorization even when PID is reused', () => {
  const h = harness();
  const record = (ms, msg, epoch) => ({ ...parseLine(line(ms, msg)), epoch });
  h.w.accept(record(0, audio(1), 'a'.repeat(32)));
  h.w.accept(record(1, length(1), 'a'.repeat(32)));
  h.feed(2, 'setup_requested voice_pid=101 kind=setup', 'lamp-trial-ask', '999');
  h.w.accept(record(3, own(2), 'b'.repeat(32)));
  assert.deepEqual(h.codes(), ['OWN_LINE_WITHOUT_SETUP']);
  assert.equal(h.w.stats.voice_processes, 2);
});
test('a malformed name-event suffix does not count as a call', () => {
  assert.equal(diagnostic('lamp-name', name + ' invalid=true'), null);
  assert.equal(diagnostic('lamp-name', name + ' rescued=no after_speech_ms=10').kind, 'call');
});
test('invalid JSON metadata and normalized overflow clocks are rejected', () => {
  assert.throws(() => timestamp('2026-11-30T24:00:00Z'), { code: 'INVALID_TIME' });
  assert.throws(() => parseLine(JSON.stringify({ MESSAGE: audio(1), __REALTIME_TIMESTAMP: '0',
    _HOSTNAME: 'fixture-host', _BOOT_ID: 'a'.repeat(32), _SYSTEMD_INVOCATION_ID: 'bad',
    _PID: '101', SYSLOG_IDENTIFIER: 'lamp-voice' })), { code: 'INPUT_SCOPE' });
});
test('missing length is visible and makes a finished replay incomplete', () => {
  const r = cli(line(0, audio(1)) + '\n');
  assert.equal(r.status, 2);
  assert.equal(events(r)[0].code, 'LENGTH_UNAVAILABLE');
  assert.equal(JSON.parse(r.stderr).status, 'INCOMPLETE');
});

test('regression: projected timer must retain history for delayed ordered input', () => {
  const h = harness();
  h.feed(0, name, 'lamp-name', '202');
  h.speak(1000, 1, 1); h.speak(2000, 2, 2); h.speak(3000, 3, 3);
  h.feed(299000, 'heartbeat');
  h.w.advance(BASE + 301001, true);
  h.speak(300999, 4, 4);
  assert.ok(h.codes().includes('SPEECH_WITHOUT_CALL'));
});
test('regression: an intervening process invalidates a reused PID authorization', () => {
  const h = harness();
  const accept = (at, msg, pid, epoch) => h.w.accept({ ...parseLine(line(at, msg, 'lamp-voice', pid)), epoch });
  accept(0, 'heartbeat', '101', 'a'.repeat(32));
  h.feed(1, 'setup_requested voice_pid=101 kind=setup', 'lamp-trial-ask', '999');
  accept(2, own(1), '101', 'a'.repeat(32));
  accept(3, 'heartbeat', '202', 'b'.repeat(32));
  accept(4, own(1), '101', 'c'.repeat(32));
  assert.deepEqual(h.codes(), ['OWN_LINE_WITHOUT_SETUP']);
});
test('regression: a full alert queue still reports a sanitized monitoring failure', () => {
  const rows = [];
  for (let n = 0; n < 256; n++) {
    rows.push(line(2 * n, audio(n)));
    if (n) rows.push(line(2 * n + 1, length(n, Math.floor((n - 1) / 3) + 1)));
  }
  rows.push(line(31000, 'heartbeat'));
  const r = cli(rows.join('\n') + '\n', ['--max-lines', '1000']);
  assert.equal(r.status, 2);
  assert.equal(events(r).at(-1).code, 'OUTPUT_LIMIT');
  assert.equal(JSON.parse(r.stderr).status, 'INCOMPLETE');
  assert.equal((r.stdout + r.stderr).includes('kind-glacier'), false);
});

test('live idle expiry emits the rate alert without another record', async () => {
  const child = spawn(process.execPath, [CLI, '--follow', '--minutes', '0.05'], { stdio: ['pipe', 'pipe', 'pipe'] });
  let output = ''; child.stderr.resume();
  const closed = new Promise(resolve => child.on('close', resolve));
  const alert = new Promise((resolve, reject) => {
    const timeout = setTimeout(() => reject(new Error('expiry deadline')), 4500);
    child.stdout.on('data', b => { output += b; if (output.includes('SPEECH_WITHOUT_CALL')) { clearTimeout(timeout); resolve(); } });
  });
  child.stdin.write(line(0, name, 'lamp-name', '202') + '\n');
  for (let n = 1; n <= 4; n++)
    child.stdin.write(line(100 * n, audio(n)) + '\n' + line(100 * n + 1, length(n, n)) + '\n');
  try { await alert; } finally { child.stdin.end(); }
  assert.equal(await closed, 2);
  assert.ok(output.includes('SPEECH_WITHOUT_CALL'));
});

test('a short expired-call interval cannot fall between projected checks', () => {
  const h = harness({ windowMs: 1000 });
  h.feed(0, name, 'lamp-name', '202');
  for (let n = 1; n <= 4; n++) h.speak(10 * n, n, n);
  h.w.advance(BASE + 1250, true);
  assert.deepEqual(h.codes(), ['SPEECH_WITHOUT_CALL']);
  assert.equal(h.alerts[0].at, new Date(BASE + 1000).toISOString());
});
test('a later call cannot erase a violating interval before its own arrival', () => {
  const h = harness({ windowMs: 1000 });
  h.feed(0, name, 'lamp-name', '202');
  for (let n = 1; n <= 4; n++) h.speak(10 * n, n, n);
  h.feed(1005, name, 'lamp-name', '202');
  assert.deepEqual(h.codes(), ['SPEECH_WITHOUT_CALL']);
});
