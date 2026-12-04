// Listen's player and button, without a browser (`npm test`): no two blocks ever sound at once, a burst never runs the
// line far ahead, another stream carries nothing over, and a Stop pressed while the sound was starting wins.
// tests/mirror.spec.ts renders the same in Chrome's own OfflineAudioContext.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LEAD, Listening, MOST_AHEAD, Player, type Playing } from '../../src/listen.ts';

const RATE = 16_000, BLOCK = 320;

/** One block of `value` (as a share of full scale), as lamp-bridge sends it. */
function block(sequence: number, value = 0.25, rate = RATE): unknown {
  const pcm = new Int16Array(BLOCK).fill(Math.round(value * 32768));
  return { audio: { sample_rate: rate, channels: 1, sample_format: 'S16LE', sequence }, pcm_b64: Buffer.from(pcm.buffer).toString('base64') };
}

/** A context that keeps what was scheduled: each block's start and when it was stopped, if it was. */
class FakeContext {
  currentTime = 0;
  destination = {};
  sources: { start: number; end: number; stopped: number | null }[] = [];
  closed = 0;
  resumes: { resolve: () => void; reject: (error: Error) => void }[] = [];
  live: boolean;
  constructor(live = false) { this.live = live; if (live) Object.assign(this, { close: () => { this.closed += 1; return Promise.resolve(); } }); }
  resume(): Promise<void> { return new Promise((resolve, reject) => this.resumes.push({ resolve, reject })); }
  createGain() { return { gain: { value: 1 }, connect: () => undefined }; }
  createBuffer(channels: number, frames: number, rate: number) {
    const data = Array.from({ length: channels }, () => new Float32Array(frames));
    return { duration: frames / rate, numberOfChannels: channels, getChannelData: (c: number) => data[c] };
  }
  createBufferSource() {
    const context = this;
    const record = { start: NaN, end: NaN, stopped: null as number | null };
    return {
      buffer: null as null | { duration: number },
      connect: () => undefined,
      disconnect: () => undefined,
      start(at: number) { record.start = at; record.end = at + (this.buffer?.duration ?? 0); context.sources.push(record); },
      stop() { record.stopped = context.currentTime; },
    };
  }
}

/** The stretches that actually sound: each block from its start to its end or its stop, whichever is first. */
const sounding = (context: FakeContext) => context.sources
  .map(({ start, end, stopped }) => ({ start, end: stopped === null ? end : Math.min(end, stopped) }))
  .filter(({ start, end }) => end > start)
  .sort((a, b) => a.start - b.start);

const overlaps = (spans: { start: number; end: number }[]) => spans.some((span, i) => i > 0 && span.start < spans[i - 1].end - 1e-9);

async function started(context: FakeContext): Promise<Player> {
  const player = new Player(() => context as unknown as BaseAudioContext);
  assert.equal(await player.start(), true);
  return player;
}

test('a steady stream plays each block right after the last, LEAD behind, never two at once', async () => {
  const context = new FakeContext();
  const player = await started(context);
  for (let i = 0; i < 200; i += 1) {
    player.push(block(i));
    context.currentTime += BLOCK / RATE;
  }
  const spans = sounding(context);
  assert.equal(spans.length, 200);
  assert.equal(overlaps(spans), false);
  assert.ok(Math.abs(spans[0].start - LEAD) < 1e-9);
  for (let i = 1; i < spans.length; i += 1) assert.ok(Math.abs(spans[i].start - spans[i - 1].end) < 1e-9, `a gap before block ${i}`);
  assert.equal(player.cancelled, 0);
  assert.equal(player.lost, 0);
});

test('a burst of 100 blocks at once never overlaps and never queues past MOST_AHEAD', async () => {
  const context = new FakeContext();
  const player = await started(context);
  for (let i = 0; i < 100; i += 1) {
    player.push(block(i));
    assert.ok(player.pending * (BLOCK / RATE) <= MOST_AHEAD + 1e-9, 'queued past MOST_AHEAD');
  }
  const spans = sounding(context);
  assert.equal(overlaps(spans), false);
  assert.ok(spans.length > 0, 'the newest blocks still sound');
  assert.ok(spans[spans.length - 1].end <= MOST_AHEAD + 1e-9);
  assert.ok(player.cancelled > 0);
});

test('a line that ran dry starts again LEAD ahead, after everything queued', async () => {
  const context = new FakeContext();
  const player = await started(context);
  for (let i = 0; i < 5; i += 1) player.push(block(i));
  context.currentTime = 2;
  player.push(block(5));
  const spans = sounding(context);
  assert.equal(overlaps(spans), false);
  assert.ok(Math.abs(spans[spans.length - 1].start - (2 + LEAD)) < 1e-9);
});

test('another stream cancels what is queued and forgets the last one', async () => {
  const context = new FakeContext();
  const player = await started(context);
  for (let i = 0; i < 10; i += 1) player.push(block(10 + i));
  assert.ok(player.pending > 0);
  player.restart();
  assert.equal(player.pending, 0);
  assert.equal(player.header, null);
  assert.equal(player.levelAt(), 0);
  player.push(block(1000));
  assert.equal(player.lost, 0, 'a new stream has lost nothing yet');
  assert.equal(overlaps(sounding(context)), false);
});

test('a sequence that skips counts the blocks lost; one that goes back is a stream started again', async () => {
  const player = await started(new FakeContext());
  player.push(block(1));
  player.push(block(4));
  assert.equal(player.lost, 2);
  player.push(block(0));
  assert.equal(player.lost, 2);
  player.push(block(1, 0.25, 48_000));
  assert.equal(player.lost, 0, 'another rate is another stream');
});

test('the loudness is not shown once the stream has been quiet a while', async () => {
  const player = await started(new FakeContext());
  player.push(block(1), 1000);
  assert.ok(player.levelAt(1100) > 0.2);
  assert.equal(player.levelAt(1500), 0);
  assert.equal(player.quietFor(3400), 2.4);
});

test('a Stop while the sound starts closes it, and the start then answers false', async () => {
  const context = new FakeContext(true);
  const player = new Player(() => context as unknown as BaseAudioContext);
  const starting = player.start();
  player.stop();
  assert.equal(context.closed, 1);
  context.resumes[0].resolve();
  assert.equal(await starting, false);
  assert.equal(player.playing, false);
});

/** A player whose start the test finishes, and a reader that keeps what is read. */
function harness() {
  const starts: { resolve: (on: boolean) => void; reject: (error: Error) => void }[] = [];
  const calls: string[] = [];
  const player: Playing = {
    start: () => new Promise<boolean>((resolve, reject) => { starts.push({ resolve, reject }); }),
    stop: () => { calls.push('stop'); },
    restart: () => { calls.push('restart'); },
    push: () => undefined,
  };
  const reading = new Set<string>();
  const read = (topic: string) => { reading.add(topic); return () => { reading.delete(topic); }; };
  const listening = new Listening(player, read);
  listening.choose('mic1/audio');
  return { listening, starts, calls, reading };
}
const tick = () => new Promise((done) => setTimeout(done, 0));

test('a pending Listen cannot undo a Stop', async () => {
  const { listening, starts, reading } = harness();
  const pending = listening.toggle();
  assert.equal(listening.phase, 'starting');
  await listening.toggle();
  assert.equal(listening.phase, 'off');
  starts[0].resolve(true);
  await pending;
  await tick();
  assert.equal(listening.phase, 'off');
  assert.equal(reading.size, 0);
});

test('a start after a Stop is the one that counts, read once', async () => {
  const { listening, starts, reading } = harness();
  const first = listening.start();
  listening.stop();
  const second = listening.start();
  starts[0].resolve(true);
  await first;
  assert.equal(listening.phase, 'starting');
  starts[1].resolve(true);
  await second;
  assert.equal(listening.phase, 'on');
  assert.deepEqual([...reading], ['mic1/audio']);
});

test('a start that fails leaves nothing open and says why', async () => {
  const { listening, starts, calls, reading } = harness();
  const pending = listening.start();
  starts[0].reject(new Error('not allowed'));
  await pending;
  assert.equal(listening.phase, 'off');
  assert.equal(listening.note, 'no sound: not allowed');
  assert.ok(calls.includes('stop'));
  assert.equal(reading.size, 0);
});

test('another stream while listening reads only the new one, the old one forgotten', async () => {
  const { listening, starts, calls, reading } = harness();
  const pending = listening.start();
  starts[0].resolve(true);
  await pending;
  listening.choose('mic2/audio');
  assert.deepEqual([...reading], ['mic2/audio']);
  assert.ok(calls.includes('restart'));
});
