// The link's reading of the bridge's statuses (`npm test`), with a stand-in WebSocket: a status is matched only to
// what it names. A refused publish is said; a refused subscription is not taken for a refused publish, and is asked
// for again, later each time, until it is taken.

import assert from 'node:assert/strict';
import { afterEach, beforeEach, mock, test } from 'node:test';

type Sent = string | Uint8Array;
class FakeSocket {
  static OPEN = 1;
  static last: FakeSocket | null = null;
  url: string;
  sent: Sent[] = [];
  readyState = 0;
  binaryType = '';
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: ((event: { code: number; reason: string }) => void) | null = null;
  constructor(url: string) {
    this.url = url;
    FakeSocket.last = this;
  }
  send(data: Sent) { this.sent.push(data); }
  close() {}
  open() { this.readyState = 1; this.onopen?.(); }
  say(message: unknown) { this.onmessage?.({ data: JSON.stringify(message) }); }
  /** The JSON ops the page sent, of one kind. */
  ops(op: string): Record<string, unknown>[] {
    return this.sent.filter((one): one is string => typeof one === 'string').map((one) => JSON.parse(one)).filter((one) => one.op === op);
  }
  /** The channel ids the page published binary messages on. */
  published(): number[] {
    return this.sent.filter((one): one is Uint8Array => typeof one !== 'string' && one[0] === 0x01).map((one) => new DataView(one.buffer, one.byteOffset).getUint32(1, true));
  }
}
Object.assign(globalThis, { window: globalThis, WebSocket: FakeSocket });
const { Link, PROBE_WITHIN_MS, REFUSED_WHY } = await import('../../src/link.ts');

/** A link to a bridge with these channels, connected, with a clock the test moves. */
function connected(channels: [number, string][]) {
  let now = 1_000;
  const link = new Link('ws://lamp:8765/', { now: () => now });
  const socket = FakeSocket.last!;
  socket.open();
  socket.say({ op: 'serverInfo', name: 'test bridge', capabilities: ['clientPublish', 'services'], supportedEncodings: ['json'] });
  socket.say({ op: 'advertise', channels: channels.map(([id, topic]) => ({ id, topic, encoding: 'json', schemaName: 'json' })) });
  const refused: [string, string][] = [];
  link.onRefused = (topic, why) => refused.push([topic, why]);
  return { link, socket, refused, later: (ms: number) => { now += ms; } };
}
// (every test on a clock of its own: a refused subscription's timer never runs on the real one)
beforeEach(() => { mock.timers.enable({ apis: ['setTimeout'] }); });
afterEach(() => { mock.timers.reset(); });

const subscribed = (socket: FakeSocket) => socket.ops('subscribe').flatMap((op) => op.subscriptions as { id: number; channelId: number }[]);

test("a status about the bridge's own channel N is not taken for the page's publish channel N", () => {
  const { link, socket, refused } = connected([[2, 'gone/topic']]);
  link.subscribe('gone/topic', () => undefined);                  // (subscription 1, on the bridge's channel 2)
  link.publish('my/topic', { x: 1 });                             // (the page's channel 2)
  assert.deepEqual(socket.ops('advertise').map((op) => (op.channels as { id: number }[])[0].id), [2]);
  socket.say({ op: 'status', level: 2, message: 'there is no channel 2' });
  assert.deepEqual(refused, []);
  assert.deepEqual(socket.ops('unadvertise'), [], 'the page kept its channel');
  link.publish('my/topic', { x: 2 });
  assert.deepEqual(socket.published(), [2, 2], 'and publishes on it still');
  assert.equal(link.refusalOf('gone/topic')?.why, 'there is no channel 2', 'the subscription was the one refused');
});

test('a refused subscribe on a topic the page also publishes on is not taken for a refused publish', () => {
  const { link, socket, refused, later } = connected([]);
  link.subscribe('mirror/x', () => undefined);
  link.publish('mirror/x', { x: 1 });                             // (no channel yet for it: the page advertises its own)
  later(6_000);
  socket.say({ op: 'advertise', channels: [{ id: 40, topic: 'mirror/x', encoding: 'json', schemaName: 'json' }] });
  assert.equal(subscribed(socket).at(-1)?.channelId, 40);
  socket.say({ op: 'status', level: 2, message: 'mirror/x: the feed could not be opened' });
  assert.deepEqual(refused, []);
  assert.deepEqual(socket.ops('unadvertise'), []);
  assert.equal(link.refusalOf('mirror/x')?.why, 'mirror/x: the feed could not be opened');
});

test('what the bridge says of a publish it refused is said, and of nothing else', () => {
  const { link, socket, refused, later } = connected([]);
  link.publish('invalid//topic', { x: 1 });
  socket.say({ op: 'status', level: 2, message: 'invalid//topic: not a topic name' });
  assert.deepEqual(refused, [['invalid//topic', 'invalid//topic: not a topic name']]);
  assert.equal(socket.ops('unadvertise').length, 1, 'a channel the bridge did not take is let go');

  link.publish('my/topic', { x: 1 });
  const mine = (socket.ops('advertise').at(-1)!.channels as { id: number }[])[0].id;
  socket.say({ op: 'status', level: 1, message: `channel ${mine} was not advertised` });
  assert.deepEqual(refused.at(-1), ['my/topic', `channel ${mine} was not advertised`]);

  link.publish('their/topic', 'not an object');
  socket.say({ op: 'status', level: 1, message: 'a message on their/topic is not JSON' });
  assert.deepEqual(refused.at(-1), ['their/topic', 'a message on their/topic is not JSON']);

  link.publish('typed/topic', { wrong: true });
  socket.say({ op: 'status', level: 1, message: 'typed/topic: not a lamp_msgs/Light' });
  assert.deepEqual(refused.at(-1), ['typed/topic', 'typed/topic: not a lamp_msgs/Light']);
  const before = socket.ops('unadvertise').length;
  later(6_000);
  socket.say({ op: 'status', level: 1, message: 'typed/topic: not a lamp_msgs/Light' });
  assert.equal(refused.length, 4, 'a status long after the publish is not taken for it');
  assert.equal(socket.ops('unadvertise').length, before, "a message refused leaves the page's channel");
  for (const words of ['lamp-bridge does not serve fetchAsset', 'subscription 99 is in use already', 'channel 7 is closed by the lamp']) {
    socket.say({ op: 'status', level: 2, message: words });
  }
  assert.equal(refused.length, 4);
});

test('a refused subscription is asked for again, later each time, until it is taken', () => {
  {
    const { link, socket, later } = connected([[9, 'air/state']]);
    const heard: unknown[] = [];
    link.subscribe('air/state', (message) => heard.push(message));
    assert.equal(subscribed(socket).length, 1);
    socket.say({ op: 'status', level: 2, message: 'air/state: the feed could not be opened' });
    assert.deepEqual(link.refusalOf('air/state'), { why: 'air/state: the feed could not be opened', retryInMs: 1000 });
    later(999); mock.timers.tick(999);
    assert.equal(subscribed(socket).length, 1, 'not before its second');
    later(1); mock.timers.tick(1);
    assert.equal(subscribed(socket).length, 2, 'asked again after 1 s');
    socket.say({ op: 'status', level: 2, message: 'air/state: the feed could not be opened' });
    assert.equal(link.refusalOf('air/state')?.retryInMs, 2000, 'then after 2 s');
    later(2000); mock.timers.tick(2000);
    const third = subscribed(socket);
    assert.equal(third.length, 3);
    // (taken: its messages come, and the refusal is gone)
    const frame = new Uint8Array(13 + 2);
    frame[0] = 0x01;
    new DataView(frame.buffer).setUint32(1, third[2].id, true);
    frame.set(new TextEncoder().encode('{}'), 13);
    socket.onmessage?.({ data: frame.buffer });
    assert.deepEqual(heard, [{}]);
    assert.equal(link.refusalOf('air/state'), null);
  }
});

/** Counts the timers the link sets, and fails a test that sets more than `budget` (a timer that comes back at no
    delay would otherwise spin the test's clock for ever). */
function countTimers(budget: number) {
  const mocked = globalThis.setTimeout;
  const counted = { set: 0, zero: 0 };
  globalThis.setTimeout = ((handler: () => void, delay?: number, ...rest: unknown[]) => {
    counted.set += 1;
    if (!delay) counted.zero += 1;
    if (counted.set > budget) throw new Error(`more than ${budget} timers set`);
    return mocked(handler, delay, ...rest);
  }) as typeof globalThis.setTimeout;
  return counted;
}

test('a refused subscription nobody reads any more is not asked for again, and sets no timer', () => {
  const { link, socket, later } = connected([[9, 'mic2/audio']]);
  const stop = link.subscribe('mic2/audio', () => undefined);
  socket.say({ op: 'status', level: 2, message: 'mic2/audio: the feed could not be opened' });
  assert.ok(link.refusalOf('mic2/audio'));
  stop();                                                         // (the row closed before its retry)
  assert.equal(link.refusalOf('mic2/audio'), null);
  const counted = countTimers(200);
  for (let i = 0; i < 160; i += 1) { later(10); mock.timers.tick(10); }
  assert.equal(counted.zero, 0, 'no timer at no delay');
  assert.ok(counted.set <= 2, `${counted.set} timers set over 1.6 s`);
  assert.equal(subscribed(socket).length, 1, 'never asked again');
  // (read again later: asked for at once, as any topic)
  link.subscribe('mic2/audio', () => undefined);
  assert.equal(subscribed(socket).length, 2);
});

test('a refused subscription whose topic is taken back is not asked for until it is advertised again', () => {
  const { link, socket, later } = connected([[9, 'mic2/audio']]);
  link.subscribe('mic2/audio', () => undefined);
  socket.say({ op: 'status', level: 2, message: 'mic2/audio: the feed could not be opened' });
  socket.say({ op: 'unadvertise', channelIds: [9] });
  const counted = countTimers(200);
  for (let i = 0; i < 160; i += 1) { later(10); mock.timers.tick(10); }
  assert.equal(counted.zero, 0, 'no timer at no delay');
  assert.ok(counted.set <= 2, `${counted.set} timers set over 1.6 s`);
  assert.equal(subscribed(socket).length, 1);
  // (it comes back, as channel 12: read at once)
  socket.say({ op: 'advertise', channels: [{ id: 12, topic: 'mic2/audio', encoding: 'json', schemaName: 'lamp_msgs/Audio' }] });
  assert.deepEqual(subscribed(socket).map((one) => one.channelId), [9, 12]);
});

test('the bridge full, two batches out: every subscription not heard from is let go and asked for again', () => {
  const { link, socket, later } = connected([]);
  link.subscribe('a/1', () => undefined);
  link.subscribe('a/2', () => undefined);
  // (two subscribe messages, one topic each, both sent before either answer)
  socket.say({ op: 'advertise', channels: [{ id: 101, topic: 'a/1', encoding: 'json', schemaName: 'json' }] });
  socket.say({ op: 'advertise', channels: [{ id: 102, topic: 'a/2', encoding: 'json', schemaName: 'json' }] });
  assert.equal(socket.ops('subscribe').length, 2);
  for (let i = 0; i < 2; i += 1) socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
  assert.ok(link.refusalOf('a/1'), 'the first batch is not taken for bound');
  assert.ok(link.refusalOf('a/2'));
  const released = socket.ops('unsubscribe').flatMap((op) => op.subscriptionIds as number[]);
  assert.deepEqual(released.sort(), subscribed(socket).map((one) => one.id).sort(), 'each let go, in case the bridge held it');
  later(1000); mock.timers.tick(1000);
  const counts = ['a/1', 'a/2'].map((topic) => subscribed(socket).filter((one) => one.channelId === (topic === 'a/1' ? 101 : 102)).length);
  assert.deepEqual(counts, [2, 2]);
});

test('the bridge full: one heard from is the bridge\'s, and the rest are asked for again until taken', () => {
  const { link, socket, later } = connected([]);
  for (const topic of ['a/1', 'a/2', 'a/3']) link.subscribe(topic, () => undefined);
  socket.say({ op: 'advertise', channels: [1, 2, 3].map((n) => ({ id: 100 + n, topic: `a/${n}`, encoding: 'json', schemaName: 'json' })) });
  // (a/1 heard from: taken)
  const first = subscribed(socket)[0];
  const frame = new Uint8Array(13 + 2);
  frame[0] = 0x01;
  new DataView(frame.buffer).setUint32(1, first.id, true);
  frame.set(new TextEncoder().encode('{}'), 13);
  socket.onmessage?.({ data: frame.buffer });
  for (let i = 0; i < 2; i += 1) socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
  assert.equal(link.refusalOf('a/1'), null);
  assert.ok(link.refusalOf('a/2') && link.refusalOf('a/3'));
  // (still full at the next asking: asked again later; then taken)
  later(1000); mock.timers.tick(1000);
  assert.equal(subscribed(socket).length, 5);
  for (let i = 0; i < 2; i += 1) socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
  assert.equal(link.refusalOf('a/2')?.retryInMs, 2000);
  later(2000); mock.timers.tick(2000);
  assert.equal(subscribed(socket).length, 7);
  later(6000);
  assert.equal(link.refusalOf('a/2'), null, 'not refused again within its answer: taken');
  assert.equal(link.refusalOf('a/3'), null);
});

// The Reviewer's HOLD on #9470 at f1d26101b4: a refusal that comes late, after 5 s, left a subscription the bridge
// never took marked bound for good. A subscription is the bridge's only once a message came on it.

/** A message on subscription `id`, as the bridge sends one. */
function heard(socket: FakeSocket, id: number) {
  const frame = new Uint8Array(13 + 2);
  frame[0] = 0x01;
  new DataView(frame.buffer).setUint32(1, id, true);
  frame.set(new TextEncoder().encode('{}'), 13);
  socket.onmessage?.({ data: frame.buffer });
}

for (const late of [5_001, 6_000, 60_000]) {
  test(`the bridge full, said ${late} ms after the subscribe: still refused, let go and asked for again`, () => {
    const { link, socket, later } = connected([[101, 'a/1']]);
    link.subscribe('a/1', () => undefined);
    later(late); mock.timers.tick(late);
    socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
    assert.ok(link.refusalOf('a/1'), 'refused, not taken for bound');
    assert.deepEqual(socket.ops('unsubscribe').flatMap((op) => op.subscriptionIds as number[]), [subscribed(socket)[0].id]);
    later(1000); mock.timers.tick(1000);
    assert.equal(subscribed(socket).length, 2, 'asked for again');
  });
}

test('the bridge full, said late to two batches: both asked for again', () => {
  const { link, socket, later } = connected([]);
  link.subscribe('a/1', () => undefined);
  link.subscribe('a/2', () => undefined);
  socket.say({ op: 'advertise', channels: [{ id: 101, topic: 'a/1', encoding: 'json', schemaName: 'json' }] });
  socket.say({ op: 'advertise', channels: [{ id: 102, topic: 'a/2', encoding: 'json', schemaName: 'json' }] });
  later(6_000); mock.timers.tick(6_000);
  for (let i = 0; i < 2; i += 1) socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
  later(1000); mock.timers.tick(1000);
  const counts = [101, 102].map((channel) => subscribed(socket).filter((one) => one.channelId === channel).length);
  assert.deepEqual(counts, [2, 2]);
});

test('a topic heard from is the bridge\'s: a refusal for room, however late, leaves it', () => {
  const { link, socket, later } = connected([[101, 'a/1'], [102, 'a/2']]);
  link.subscribe('a/1', () => undefined);
  link.subscribe('a/2', () => undefined);
  const [first] = subscribed(socket);
  heard(socket, first.id);
  later(60_000); mock.timers.tick(60_000);
  socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
  assert.equal(link.refusalOf('a/1'), null);
  assert.ok(link.refusalOf('a/2'));
  assert.deepEqual(socket.ops('unsubscribe').flatMap((op) => op.subscriptionIds as number[]), [subscribed(socket)[1].id]);
  later(1000); mock.timers.tick(1000);
  assert.deepEqual(subscribed(socket).map((one) => one.channelId), [101, 102, 102]);
});

test("a topic's own refusal, said late: the subscription not heard from is refused and asked for again", () => {
  const { link, socket, later } = connected([[9, 'air/state']]);
  link.subscribe('air/state', () => undefined);
  later(6_000); mock.timers.tick(6_000);
  socket.say({ op: 'status', level: 2, message: 'air/state: the feed could not be opened' });
  assert.equal(link.refusalOf('air/state')?.why, 'air/state: the feed could not be opened');
  later(1000); mock.timers.tick(1000);
  assert.equal(subscribed(socket).length, 2);
});

// #9502: a lamp's bridge turns a page of another address down with a 403, which a browser hides (a close 1006
// before the socket opened). The lamp's own page answering tells that from a lamp not there.

/** Whatever was due to run once the promises now settled have: a look's answer, say. */
const settled = () => new Promise((done) => setImmediate(done));

test('a lamp that turned the page down twice in a row is said to have, with why, and tried again only after a long wait', async () => {
  const link = new Link('ws://lamp-b:8765/', { probe: async () => true });
  const states: string[] = [];
  link.onState = (state) => states.push(`${state.phase} ${state.retryInMs ?? ''} ${state.why === REFUSED_WHY ? 'why' : ''}`.trim());
  const turnedDown = async () => {
    FakeSocket.last!.onclose?.({ code: 1006, reason: '' });
    await new Promise((done) => setImmediate(done));
  };
  await turnedDown();                                             // (once may be a lamp starting: tried again soon)
  mock.timers.tick(500);
  await turnedDown();
  assert.deepEqual(states, ['closed 500', 'connecting', 'closed 1000', 'refused 30000 why']);
  assert.match(link.state.why ?? '', /^the lamp turned this page down: it takes only its own page/);
  mock.timers.tick(29_999);
  assert.equal(link.state.phase, 'refused');
  mock.timers.tick(1);
  FakeSocket.last!.open();                                        // (taken, after all: a lamp of another rule)
  assert.equal(link.state.phase, 'open');
});

test('a lamp starting, its page up a moment after its WebSocket failed, is not said to have refused', async () => {
  const link = new Link('ws://lamp-b:8765/', { probe: async () => true });
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });
  await new Promise((done) => setImmediate(done));
  assert.deepEqual([link.state.phase, link.state.why], ['closed', 'no answer']);
  mock.timers.tick(500);
  FakeSocket.last!.open();
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });         // (and lost later: an ordinary loss, no probe)
  assert.deepEqual([link.state.phase, link.state.why, link.state.retryInMs], ['closed', 'no answer', 500]);
});

test('a lamp that took the page once is not looked into when it is away later: a restart, never a refusal', async () => {
  let probes = 0;
  const link = new Link('ws://lamp-b:8765/', { probe: async () => { probes += 1; return true; } });
  FakeSocket.last!.open();
  for (let lost = 0; lost < 3; lost += 1) {
    FakeSocket.last!.onclose?.({ code: 1006, reason: '' });
    await new Promise((done) => setImmediate(done));
    assert.deepEqual([link.state.phase, link.state.why], ['closed', 'no answer']);
    mock.timers.tick(5000);
  }
  assert.equal(probes, 0);
});

test('a lamp not there is still "no answer", retried soon', async () => {
  const link = new Link('ws://lamp-b:8765/', { probe: async () => false });
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });
  await new Promise((done) => setImmediate(done));
  assert.deepEqual([link.state.phase, link.state.why, link.state.retryInMs], ['closed', 'no answer', 500]);
});

test('a lamp that never can take the page is not tried at all', () => {
  const before = FakeSocket.last;
  const link = new Link('ws://lamp-b:8765/', { refused: 'lamp-b takes only its own page' });
  assert.equal(FakeSocket.last, before, 'no socket opened');
  assert.deepEqual([link.state.phase, link.state.why, link.state.retryInMs], ['refused', 'lamp-b takes only its own page', undefined]);
});

// Tests' HOLD on #9514 at 7c32160db2: the look at a lamp's page had no deadline, and every retry waited for it.

test("a look at the lamp's page that never answers holds up no retry, is let go after 3 s, and the lamp back connects", () => {
  const looks: AbortSignal[] = [];
  const link = new Link('ws://lamp-b:8765/', { probe: (_url, signal) => { looks.push(signal); return new Promise<boolean>(() => undefined); } });
  const phases: string[] = [];
  link.onState = (state) => phases.push(state.phase);
  const first = FakeSocket.last!;
  first.onclose?.({ code: 1006, reason: '' });                    // turned down, or not there: a look, never answered
  assert.deepEqual([link.state.phase, link.state.retryInMs], ['closed', 500], 'tried again as ever, at once');
  mock.timers.tick(500);
  const second = FakeSocket.last!;
  assert.notEqual(second, first, 'a new try while the look waits');
  second.onclose?.({ code: 1006, reason: '' });                   // and another look, never answered
  mock.timers.tick(PROBE_WITHIN_MS - 500);                        // 3 s after the first look: its fetch let go
  assert.deepEqual(looks.map((signal) => signal.aborted), [true, false]);
  mock.timers.tick(500);
  assert.deepEqual(looks.map((signal) => signal.aborted), [true, true]);
  const third = FakeSocket.last!;                                 // (tried 1 s after the second failed, looks or not)
  assert.notEqual(third, second);
  third.open();                                                   // the lamp back
  assert.equal(link.state.phase, 'open');
  assert.ok(!phases.includes('refused'), phases.join(' '));
});

test('a look that answers after a newer try began is no strike', async () => {
  const answers: ((there: boolean) => void)[] = [];
  const link = new Link('ws://lamp-b:8765/', { probe: () => new Promise<boolean>((done) => { answers.push(done); }) });
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });         // look 1, still out
  mock.timers.tick(500);                                          // a newer try
  answers[0](true);                                               // look 1 answers now, late
  await settled();
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });         // the newer try fails too: look 2, the page there
  answers[1](true);
  await settled();
  assert.deepEqual([link.state.phase, link.state.retryInMs], ['closed', 1000], 'one strike, not two');
});

test('a look that answers late changes nothing of a newer connection under way', async () => {
  const answers: ((there: boolean) => void)[] = [];
  const link = new Link('ws://lamp-b:8765/', { probe: () => new Promise<boolean>((done) => { answers.push(done); }) });
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });
  answers[0](true);                                               // one strike: the page there
  await settled();
  mock.timers.tick(500);
  FakeSocket.last!.onclose?.({ code: 1006, reason: '' });         // look 2, out
  mock.timers.tick(1000);                                         // a newer try, connecting
  answers[1](true);                                               // look 2 answers now: it would be the second strike
  await settled();
  assert.equal(link.state.phase, 'connecting');
  FakeSocket.last!.open();
  assert.equal(link.state.phase, 'open');
});
