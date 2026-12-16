// audio.js's sound code: the downsampler, the 16-bit conversion, the 100 ms messages and the playout clock; and the bridge's frames.
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { createServer } from 'node:net';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { PLAY_AHEAD_S, SEND_SAMPLES, createAudio, messages, playout, resampler, toFloat, toInt16 } from '../../../crates/sim/src/audio.mjs';
import { MIC, MOST_BACKLOG_BYTES, SPEAKER, createBridge, frame, frames } from '../examples/twin/page-audio-bridge.js';

test('48 kHz to 16 kHz keeps a tone\'s length and shape across chunk edges', () => {
  const rate = 48_000;
  const tone = Float32Array.from({ length: rate }, (_, i) => 0.5 * Math.sin((2 * Math.PI * 440 * i) / rate));
  const whole = resampler(rate).push(tone);
  assert.ok(Math.abs(whole.length - 16_000) <= 1, `${whole.length}`);
  // The same sound in odd-sized chunks gives the same samples (the fraction is kept between calls).
  const part = resampler(rate);
  const pieces = [];
  for (let at = 0; at < tone.length; at += 1013) pieces.push(...part.push(tone.subarray(at, at + 1013)));
  assert.ok(Math.abs(pieces.length - whole.length) <= 1);
  for (let i = 0; i < Math.min(pieces.length, whole.length) - 2; i += 1) assert.ok(Math.abs(pieces[i] - whole[i]) <= 1, `sample ${i}`);
  // The peak is about half scale: nothing is lost or boosted.
  const peak = Math.max(...whole.map(Math.abs));
  assert.ok(peak > 0.4 * 32767 && peak < 0.55 * 32767, `${peak}`);
  // 44.1 kHz (a fraction that does not divide) still gives 16 000 a second.
  assert.ok(Math.abs(resampler(44_100).push(new Float32Array(44_100)).length - 16_000) <= 1);
});

test('16-bit conversion clips, and the voice\'s bytes come back as floats, an odd byte ignored', () => {
  assert.deepEqual([...toInt16(Float32Array.from([0, 1, -1, 2, -2, 0.5]))], [0, 32767, -32768, 32767, -32768, 16384]);
  const bytes = new Uint8Array([0x00, 0x40, 0x00, 0xc0, 0x7f]); // 16384, -16384 and a stray byte
  assert.deepEqual([...toFloat(bytes)], [0.5, -0.5]);
});

test('the microphone goes out in whole 100 ms messages and a remainder waits', () => {
  const out = messages();
  assert.equal(out.push(new Int16Array(SEND_SAMPLES - 1)).length, 0);
  const sent = out.push(new Int16Array(2)); // SEND_SAMPLES + 1 in all: one message, one sample left
  assert.equal(sent.length, 1);
  assert.equal(sent[0].length, SEND_SAMPLES * 2);
  out.clear();
  assert.equal(out.push(new Int16Array(SEND_SAMPLES - 1)).length, 0);
});

test('the voice\'s sound is queued back to back, and a block too far ahead of the clock is dropped', () => {
  const clock = playout();
  assert.equal(clock.at(10, 0.01), 10);
  assert.ok(Math.abs(clock.at(10, 0.01) - 10.01) < 1e-9);
  // Pile up: the queue stays within the lead; past it blocks are refused until the clock catches up.
  let refused = 0;
  for (let i = 0; i < 100; i += 1) if (clock.at(10, 0.01) === null) refused += 1;
  assert.ok(refused > 70 && clock.queued(10) <= PLAY_AHEAD_S + 0.011);
  assert.ok(clock.at(11, 0.01) >= 11, 'caught up');
});

test('the socket\'s frames are cut and joined across chunk edges', () => {
  const parser = frames();
  const a = frame(SPEAKER, Buffer.from([1, 2, 3, 4]));
  assert.equal(parser.push(a.subarray(0, 3)).length, 0);
  const got = parser.push(Buffer.concat([a.subarray(3), frame(MIC, Buffer.from([9, 9]))]));
  assert.deepEqual(got.map((f) => [f.kind, [...f.payload]]), [[SPEAKER, [1, 2, 3, 4]], [MIC, [9, 9]]]);
  assert.throws(() => parser.push(Buffer.from([1, 0xff, 0xff, 0xff, 0x7f])));
});

test('the bridge: the audio page\'s microphone reaches the socket, the voice reaches that page alone, a second page is refused', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'lpab-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const path = join(dir, 'page-audio.sock');
  const received = [];
  let lampSide;
  const lamp = createServer((socket) => {
    lampSide = socket;
    const parser = frames();
    socket.on('data', (chunk) => received.push(...parser.push(chunk)));
  });
  await new Promise((resolve) => lamp.listen(path, resolve));
  t.after(() => lamp.close());
  const told = [];
  const make = (name) => ({ name, got: [], send(data, options) { this.got.push({ data, binary: options?.binary }); } });
  const first = make('first');
  const second = make('second');
  const bridge = createBridge({ socketPath: path, tell: (page, message) => told.push([page.name, message]) });
  t.after(() => bridge.close());
  const until = async (ok) => { for (let i = 0; i < 100 && !ok(); i += 1) await new Promise((r) => setTimeout(r, 20)); assert.ok(ok()); };
  assert.equal(bridge.onBinary(first, Buffer.alloc(640)), false, 'no sound before the page asked');
  assert.equal(bridge.onJson(first, { type: 'hello' }), false);
  assert.equal(bridge.onJson(first, { type: 'page_audio', on: true }), true);
  await until(() => lampSide);
  await until(() => bridge.onBinary(first, Buffer.alloc(640, 1)) === true);
  await until(() => received.length >= 1);
  assert.deepEqual([received[0].kind, received[0].payload.length], [MIC, 640]);
  assert.equal(bridge.onBinary(first, Buffer.alloc(3)), false, 'a half sample is refused');
  assert.equal(bridge.onBinary(second, Buffer.alloc(640)), false, 'another page is not the microphone');
  bridge.onJson(second, { type: 'page_audio', on: true });
  assert.match(told.at(-1)[1].why, /another page/);
  lampSide.write(frame(SPEAKER, Buffer.from([7, 7, 7, 7])));
  await until(() => first.got.length === 1);
  assert.deepEqual([...first.got[0].data], [SPEAKER, 7, 7, 7, 7]);
  assert.equal(first.got[0].binary, true);
  assert.equal(second.got.length, 0);
  // The page turns it off: the microphone is silent again.
  bridge.onJson(first, { type: 'page_audio', on: false });
  assert.equal(bridge.onBinary(first, Buffer.alloc(640)), false);
});

// ---- the page's microphone lifecycle and the bridge's backlog (Reviewer-four's holds on #9120) ----

function browser({ defer = false, holdResume = false } = {}) {
  const made = { players: [], resumes: [], tracks: [], modules: 0, contexts: 0, nodes: 0, pending: [], json: [], disconnected: 0 };
  const stream = () => { const t = { live: true, stop() { t.live = false; } }; made.tracks.push(t); return { getTracks: () => [t] }; };
  const media = { getUserMedia: () => (defer ? new Promise((resolve) => made.pending.push(() => resolve(stream()))) : Promise.resolve(stream())) };
  class Context {
    constructor() { made.contexts += 1; this.sampleRate = 48000; this.audioWorklet = { addModule: async () => { made.modules += 1; if (made.modules > 1) throw new Error('NotSupportedError: the name is already registered'); } }; }
    resume() { return holdResume ? new Promise((resolve) => made.resumes.push(resolve)) : Promise.resolve(); }
    createMediaStreamSource() { return { connect() {}, disconnect() { made.disconnected += 1; } }; }
    createBuffer(_c, length) { return { copyToChannel() {}, length }; }
    createBufferSource() { const p = { stopped: false, connect() {}, disconnect() {}, start() {}, stop() { p.stopped = true; } }; made.players.push(p); return p; }
    get currentTime() { return made.now ?? 0; }
    get destination() { return {}; }
  }
  globalThis.URL.createObjectURL ??= () => 'blob:x';
  globalThis.AudioWorkletNode = class { constructor() { made.nodes += 1; this.port = {}; } disconnect() { made.disconnected += 1; } };
  const audio = createAudio({ send() {}, sendJson: (m) => made.json.push(m), media, AudioContextClass: Context });
  return { made, audio };
}

test('start, mute, unmute registers the worklet once, and mute lets every microphone track go', async () => {
  const { made, audio } = browser();
  await audio.start();
  assert.equal(audio.state(), 'listening');
  audio.mute();
  assert.equal(audio.state(), 'muted');
  assert.ok(made.tracks.every((t) => !t.live), 'muted: no track is live');
  await audio.unmute();
  assert.equal(audio.state(), 'listening');
  assert.equal(made.modules, 1, 'the worklet is registered once per context');
  assert.equal(made.tracks.filter((t) => t.live).length, 1);
});

test('a setup that fails lets the track it got go and says so', async () => {
  const { made, audio } = browser();
  made.modules = 1; // the registration already failed once: addModule now throws
  await audio.start();
  assert.equal(audio.state(), 'denied');
  assert.ok(made.tracks.every((t) => !t.live), 'no track left live');
  assert.ok(!made.json.some((m) => m.on === true), 'the lamp was not told the page is listening');
});

test('a stop while the permission is pending keeps nothing and tells the lamp nothing', async () => {
  const { made, audio } = browser({ defer: true });
  const started = audio.start();
  audio.stop();
  made.pending.forEach((grant) => grant());
  await started;
  assert.equal(audio.state(), 'off');
  assert.ok(made.tracks.every((t) => !t.live));
  assert.ok(!made.json.some((m) => m.on === true), 'no on:true after the stop');
});

test('a dropped link lets the microphone go, and the page does not say listening', async () => {
  const { made, audio } = browser();
  await audio.start();
  audio.lost();
  assert.equal(audio.state(), 'off');
  assert.ok(made.tracks.every((t) => !t.live));
});

test('the bridge drops microphone blocks behind a lamp socket that does not read, and speaker blocks behind a page that does not read', () => {
  const socket = Object.assign(new EventEmitter(), { writableLength: 0, written: 0, write() { this.written += 1; return false; }, destroy() {} });
  const bridge = createBridge({ socketPath: 'unused', connect: () => socket, tell() {} });
  const page = { sent: 0, bufferedAmount: 0, send() { this.sent += 1; } };
  bridge.onJson(page, { type: 'page_audio', on: true });
  socket.emit('connect');
  const block = new Uint8Array(640);
  for (let i = 0; i < 1000; i += 1) { socket.writableLength += 640; bridge.onBinary(page, block); }
  assert.ok(socket.written * 640 <= MOST_BACKLOG_BYTES + 640, `${socket.written} blocks written`);
  assert.ok(bridge.dropped().mic > 0);
  page.bufferedAmount = MOST_BACKLOG_BYTES + 1;
  socket.emit('data', frame(SPEAKER, Buffer.alloc(960)));
  assert.equal(page.sent, 0);
  assert.equal(bridge.dropped().speaker, 1);
  page.bufferedAmount = 0;
  socket.emit('data', frame(SPEAKER, Buffer.alloc(960)));
  assert.equal(page.sent, 1);
});

test('an older start whose permission arrives after a newer start is up does not disturb the newer one', async () => {
  const { made, audio } = browser({ defer: true });
  const a = audio.start();
  audio.stop();
  const b = audio.start();
  made.pending[1](); // B's permission first
  await b;
  assert.equal(audio.state(), 'listening');
  const bTrack = made.tracks[0];
  made.pending[0](); // then A's, late
  await a;
  assert.equal(audio.state(), 'listening');
  assert.ok(bTrack.live, "B's microphone track is still live");
  assert.equal(made.tracks[1].live, false, "A's track was let go");
  assert.equal(made.disconnected, 0, "B's graph was not disconnected by A's cleanup");
});

const voiceBlock = () => { const b = new Uint8Array(1 + 480); b[0] = 2; b[1] = 1; return b; };

test('the lamp\'s voice playing and finishing does not undo a mute: unmute still works and the mode stays muted', async () => {
  const { made, audio } = browser();
  await audio.start();
  audio.mute();
  assert.equal(audio.state(), 'muted');
  audio.hear(voiceBlock());
  assert.equal(audio.speaking(), true);
  assert.equal(audio.state(), 'muted', 'playback does not change the capture mode');
  await new Promise((resolve) => setTimeout(resolve, 600)); // the voice finishes: idle
  assert.equal(audio.speaking(), false);
  assert.equal(audio.state(), 'muted', 'still muted after the voice finished');
  await audio.unmute();
  assert.equal(audio.state(), 'listening', 'unmute is not a no-op');
  assert.equal(made.tracks.filter((t) => t.live).length, 1);
});

test('the lamp refusing the page\'s audio while a start waits voids that start: no microphone, no on:true', async () => {
  const { made, audio } = browser({ defer: true });
  const started = audio.start();
  audio.told({ type: 'page_audio', on: false, why: 'another page is the lamp\'s microphone and speaker' });
  made.pending.forEach((grant) => grant());
  await started;
  assert.equal(audio.state(), 'denied');
  assert.ok(made.tracks.every((t) => !t.live), 'the microphone is not kept');
  assert.ok(!made.json.some((m) => m.on === true), 'no on:true after the refusal');
});

test('a microphone track granted while the audio context is still resuming is let go at once by stop, mute, a lost link and a refusal', async () => {
  for (const [name, act] of [['stop', (a) => a.stop()], ['mute', (a) => a.mute()], ['lost', (a) => a.lost()], ['refusal', (a) => a.told({ type: 'page_audio', on: false, why: 'no' })]]) {
    const { made, audio } = browser({ holdResume: true }); // a suspended context's resume() waits for a gesture, perhaps for ever
    const started = audio.start();
    await new Promise((resolve) => setImmediate(resolve)); // the permission is granted; resume() is pending
    assert.ok(made.tracks.some((t) => t.live), `${name}: the track is live while the start waits`);
    act(audio);
    assert.ok(made.tracks.every((t) => !t.live), `${name}: no microphone track stays live while resume() is pending`);
    made.resumes.forEach((resolve) => resolve());
    await started;
    assert.ok(made.tracks.every((t) => !t.live), `${name}: and none comes back`);
    assert.ok(!made.json.some((m) => m.on === true), `${name}: the lamp was never told on:true`);
    assert.notEqual(audio.state(), 'listening', name);
  }
});

test('stop and a lost link cancel the voice\'s scheduled blocks, mute keeps them, and the last block ends inside the bound', async () => {
  const block = () => { const bytes = new Uint8Array(1 + 960); bytes[0] = 2; return bytes; }; // 480 samples at 24 kHz: 20 ms
  for (const [name, act, cancels] of [['stop', (a) => a.stop(), true], ['lost', (a) => a.lost(), true], ['mute', (a) => a.mute(), false]]) {
    const { made, audio } = browser();
    await audio.start();
    for (let i = 0; i < 30; i += 1) audio.hear(block());
    assert.ok(made.players.length > 0, `${name}: some blocks were scheduled`);
    // Nothing is scheduled past the bound: at most PLAY_AHEAD_S of sound is queued, the last block's end included.
    assert.ok(made.players.length * 0.02 <= PLAY_AHEAD_S + 1e-9, `${name}: ${made.players.length} blocks of 20 ms queued, over the ${PLAY_AHEAD_S} s bound`);
    act(audio);
    if (cancels) assert.ok(made.players.every((p) => p.stopped), `${name}: every scheduled block is stopped`);
    else assert.ok(made.players.every((p) => !p.stopped), 'mute deliberately keeps the speaker');
  }
});

test('a link that drops under a listening page brings the microphone back when it returns, and a person\'s stop or mute does not', async () => {
  const { made, audio } = browser();
  await audio.start();
  audio.lost(); // the page's websocket closed
  assert.equal(audio.state(), 'off');
  assert.equal(audio.reconnecting(), true, 'it says it is waiting for the link');
  assert.ok(made.tracks.every((t) => !t.live));
  await audio.opened(); // the websocket is open again
  assert.equal(audio.state(), 'listening');
  assert.equal(audio.reconnecting(), false);
  assert.equal(made.tracks.filter((t) => t.live).length, 1);
  assert.equal(made.json.filter((m) => m.on === true).length, 2, 'the lamp is told again');
  // The person stopped it: a link that drops and returns leaves it off.
  audio.stop();
  audio.lost();
  await audio.opened();
  assert.equal(audio.state(), 'off');
  assert.equal(audio.reconnecting(), false);
  // The person muted it: the same.
  await audio.start();
  audio.mute();
  audio.lost();
  await audio.opened();
  assert.equal(audio.state(), 'off', 'a muted page that lost its link stays off, and its microphone is not started');
  assert.ok(made.tracks.every((t) => !t.live));
});

test('no microphone message the page sends is near the twin\'s 16 KiB frame cap, at any rate or batch size', async () => {
  const CAP = 16 * 1024; // server.js: the /live websocket's maxPayload closes a page that sends more
  for (const rate of [8000, 16000, 22050, 44100, 48000, 96000]) {
    const down = resampler(rate);
    const out = messages();
    // One enormous batch (a page that stalled and then delivered a second of its sound at once), and ordinary 128-sample quanta.
    const sent = [...out.push(down.push(new Float32Array(rate * 5))), ...Array.from({ length: 400 }, () => out.push(down.push(new Float32Array(128)))).flat()];
    assert.ok(sent.length > 0, `${rate} Hz sent something`);
    const biggest = Math.max(...sent.map((m) => m.byteLength));
    assert.ok(biggest <= SEND_SAMPLES * 2 && biggest < CAP / 4, `${rate} Hz: the biggest message is ${biggest} bytes`);
  }
});

test('the page as the lamp\'s speaker alone: the voice plays here, the microphone is never asked for and stays off', async () => {
  const { made, audio } = browser();
  const answer = await audio.speaker();
  assert.equal(answer.ok, true);
  assert.deepEqual(made.json, [{ type: 'page_audio', on: true }], 'the twin is told this page is the lamp\'s audio page');
  assert.equal(made.tracks.length, 0, 'no getUserMedia: no microphone, no prompt');
  assert.equal(audio.state(), 'off', 'the microphone mode is untouched');
  assert.equal(audio.speakerOnly(), true);
  audio.hear(voiceBlock());
  assert.equal(audio.speaking(), true, 'the lamp\'s voice plays');
  assert.equal(made.players.length, 1);
});

test('a speaker-only page: the lamp refusing it, a lost link and a stop each end it', async () => {
  const { audio } = browser();
  await audio.speaker();
  audio.told({ type: 'page_audio', on: false, why: 'another page is the lamp\'s speaker' });
  assert.equal(audio.speakerOnly(), false);
  await audio.speaker();
  audio.lost();
  assert.equal(audio.speakerOnly(), false, 'the server forgot this page');
  await audio.speaker();
  audio.stop();
  assert.equal(audio.speakerOnly(), false);
});

test('a speaker() still waiting gives up on a stop, a lost link, an Off or the lamp\'s refusal: nothing is taken or told', async () => {
  const ends = {
    stop: (audio) => audio.stop(),
    lost: (audio) => audio.lost(),
    off: (audio) => audio.cancelSpeaker(),
    refusal: (audio) => audio.told({ type: 'page_audio', on: false, why: 'another page is the lamp\'s speaker' }),
  };
  for (const [name, end] of Object.entries(ends)) {
    const { made, audio } = browser({ holdResume: true });
    const answer = audio.speaker();
    end(audio);
    made.resumes.forEach((resolve) => resolve());
    assert.deepEqual([(await answer).ok, (await answer).cancelled, audio.speakerOnly()], [false, true, false], name);
    assert.ok(!made.json.some((m) => m.on === true), `${name}: the twin is never told this page is the lamp's audio`);
    const again = audio.speaker();
    made.resumes.forEach((resolve) => resolve());
    assert.equal((await again).ok, true, `${name}: a later one works`);
  }
});

test('a start after speaker() adds the microphone and the speaker stays', async () => {
  const { made, audio } = browser();
  await audio.speaker();
  await audio.start();
  assert.equal(audio.state(), 'listening');
  assert.equal(audio.speakerOnly(), true);
  assert.equal(made.tracks.length, 1);
});
