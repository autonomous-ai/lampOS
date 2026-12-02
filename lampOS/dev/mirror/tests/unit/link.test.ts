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
const { Link } = await import('../../src/link.ts');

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

test('the most subscriptions held: the last of the batch are the ones refused, and asked for again', () => {
  {
    const { link, socket, later } = connected([]);
    for (const topic of ['a/1', 'a/2', 'a/3']) link.subscribe(topic, () => undefined);
    socket.say({ op: 'advertise', channels: [1, 2, 3].map((n) => ({ id: 100 + n, topic: `a/${n}`, encoding: 'json', schemaName: 'json' })) });
    for (let i = 0; i < 2; i += 1) socket.say({ op: 'status', level: 2, message: '256 subscriptions are held already, the most' });
    assert.equal(link.refusalOf('a/1'), null);
    assert.ok(link.refusalOf('a/2') && link.refusalOf('a/3'));
    later(1000); mock.timers.tick(1000);
    assert.deepEqual(subscribed(socket).slice(-2).map((one) => one.channelId).sort(), [102, 103]);
  }
});
