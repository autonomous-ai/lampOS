// The bus layer, in JavaScript: `lampos/ros`. The kit's Python client (lampOS/dev/python/src/lamp/client.py) as a Promise API: connect,
// topics, services, listen, subscribe, latest, publish, flush, call. The connection is the SDK's own paired one, switched with op `ros`
// after its hello (docs/ros-door.md): from then on it speaks Foxglove v1 (wire.js).
import * as debug from '../debug.js';
import { WebSocket } from '../ws.js';
import * as wire from './wire.js';
import { NotConnected, RosError, ServiceError, Timeout, UnknownService, UnknownTopic } from './errors.js';

const ANY_TOPIC = /^[a-z0-9_-]+(\/[a-z0-9_-]+)*$/;
const TOKEN = /^[a-z][a-z0-9_]{0,31}$/;
const FOLDER_NAMES = new Set(['subs', 'latest', 'pubs', 'declaration']);
const MOST_TOPIC_BYTES = 96;
const ROOM_WITHIN_MS = 10_000;
const SERVICES_GRACE_MS = 250;  // how long connect() waits past the topics for the lamp's advertiseServices
const SERVICES_WAIT_MS = 2000;   // how long a call to a service not heard of waits for the lamp's advertiseServices

function checkTopic(name) {
  if (typeof name !== 'string') throw new TypeError(`a topic is a name such as 'room/presence', not ${typeof name}`);
  if (!ANY_TOPIC.test(name)) {
    throw new RangeError(`no topic can be named ${JSON.stringify(name)}: a topic's name is words of a-z, 0-9, _ and -, joined by /, such as 'room/presence'`);
  }
}

// Why `name` cannot be a bus topic a program publishes, or null.
export function topicProblem(name) {
  if (typeof name !== 'string') return `a topic is a name such as 'my/topic', not ${typeof name}`;
  if (Buffer.byteLength(name) <= MOST_TOPIC_BYTES && name.split('/').every((part) => TOKEN.test(part) && !FOLDER_NAMES.has(part))) return null;
  const shown = name.length > 48 ? `${name.slice(0, 48)}...` : name;
  return `topic ${JSON.stringify(shown)} is not a topic: tokens of [a-z][a-z0-9_]{0,31} joined by /, ${MOST_TOPIC_BYTES} bytes at most, none of them ${[...FOLDER_NAMES].join(', ')}`;
}

function near(name, known) {
  const score = (a, b) => {
    const row = Array.from({ length: b.length + 1 }, (_, j) => j);
    for (let i = 1; i <= a.length; i += 1) {
      let prev = row[0];
      row[0] = i;
      for (let j = 1; j <= b.length; j += 1) {
        const keep = row[j];
        row[j] = Math.min(row[j] + 1, row[j - 1] + 1, prev + (a[i - 1] === b[j - 1] ? 0 : 1));
        prev = keep;
      }
    }
    return 1 - row[b.length] / Math.max(a.length, b.length, 1);
  };
  return [...known].map((k) => [score(name, k), k]).filter(([s]) => s >= 0.6).sort((a, b) => b[0] - a[0]).slice(0, 3).map(([, k]) => k);
}

function unknown(kind, name, known, lister) {
  const close = near(String(name), known);
  const hint = close.length ? `did you mean ${close.map((k) => `'${k}'`).join(' or ')}?` : `${lister} lists them`;
  return `no ${kind} '${name}' on this lamp; ${hint}`;
}

// What waits for messages: a bounded queue (oldest dropped, counted), read by an async iterator.
class Inbox {
  constructor(size) { this.size = size; this.items = []; this.dropped = 0; this.waiter = null; this.ended = null; this.over = false; }

  offer(message) {
    if (this.over) return;
    if (this.items.length >= this.size) { this.items.shift(); this.dropped += 1; }
    this.items.push(message);
    this.wake();
  }

  end(error = null) { if (this.over) return; this.over = true; this.ended = error; this.wake(); }

  wake() { const w = this.waiter; this.waiter = null; w?.(); }

  // The next message; null when ended cleanly; throws the error it ended with; Timeout after `timeoutMs` with none.
  async take(timeoutMs, until = null) {
    for (;;) {
      if (this.items.length) return { value: this.items.shift() };
      if (this.over) { if (this.ended) throw this.ended; return null; }
      let limit = timeoutMs;
      let byUntil = false;
      if (until !== null) {
        const left = until - Date.now();
        if (limit === null || left <= limit) { limit = Math.max(0, left); byUntil = true; }
      }
      const timedOut = await new Promise((resolve) => {
        const timer = limit === null ? null : setTimeout(() => { this.waiter = null; resolve(true); }, limit);
        this.waiter = () => { clearTimeout(timer); resolve(false); };
      });
      if (timedOut) {
        if (this.items.length) continue;
        if (byUntil) return null;
        throw new Timeout(`no message for ${timeoutMs / 1000} s`);
      }
    }
  }
}

// The messages on a topic, oldest first, as an async iterator of payloads: `for await (const m of ros.listen('room/presence'))`.
export class Listener {
  constructor(ros, topic, inbox, timeoutMs, until) { this.ros = ros; this.topic = topic; this.inbox = inbox; this.timeoutMs = timeoutMs; this.until = until; }
  get dropped() { return this.inbox.dropped; }
  async next() {
    const item = await this.inbox.take(this.timeoutMs, this.until);
    if (item === null) { this.close(); return { done: true, value: undefined }; }
    return { done: false, value: item.value };
  }
  [Symbol.asyncIterator]() { return this; }
  // for-await's `break` calls this.
  async return() { this.close(); return { done: true, value: undefined }; }
  close() { this.ros.detach(this.topic, this.inbox); this.inbox.end(); }
}

// `fn(message)` for each message on a topic, oldest first, one at a time. An exception in `fn` is logged; the next message still comes.
export class Subscription {
  constructor(ros, topic, inbox, fn) {
    this.ros = ros; this.topic = topic; this.inbox = inbox; this.fn = fn;
    this.run = this.loop();
  }
  get dropped() { return this.inbox.dropped; }
  async loop() {
    for (;;) {
      let item;
      try { item = await this.inbox.take(null); } catch { return; }
      if (item === null) return;
      try { await this.fn(item.value); } catch (error) { console.error(`lampos ros: your function for ${this.topic} threw: ${error?.stack ?? error}`); }
    }
  }
  // Stops; resolves when a message in progress has finished.
  async close() { this.ros.detach(this.topic, this.inbox); this.inbox.end(); await this.run; }
}

export class Ros {
  // `ws` is a connection already switched with op `ros` (see `connect()` in index.js), `lamp` the SDK Lamp it came from, if any.
  constructor(ws, { lamp = null } = {}) {
    this.ws = ws;
    this.lamp = lamp;
    this.info = null;
    this.channels = new Map();        // id -> advertised channel
    this.channelOf = new Map();       // topic -> id
    this.services_ = new Map();       // id -> service
    this.serviceOf = new Map();       // name -> id
    this.topics_ = new Map();         // topic -> { inboxes: Set, sub: number|null, last: {value}|null }
    this.subs = new Map();            // subscription id -> topic
    this.publishing = new Map();      // topic -> client channel id
    this.latestKind = new Map();      // topic -> published as latest
    this.calls = new Map();           // call id -> { service, resolve, reject }
    this.said = [];                   // the bridge's statuses: { at, level, text }
    this.next = { sub: 1, channel: 1, call: 1 };
    this.sending = 0;                 // frames handed to the socket and not yet written
    this.received = 0;                // messages received so far, numbered in order (a helper marks where its own write falls among them)
    this.taps = new Set();            // fn(topic, value, number) for each message received on a subscribed topic (light.js reads the ring's words with it)
    this.idle = [];
    this.gone = null;
    this.closing = false;
    // `ros.trace = (event) => ...` sees every frame: { at (performance.now(), ms), dir: 'out' | 'in', data, isBinary }, `out` as it is handed to the
    // socket, `in` as it is received, before anything is read of it. For a latency probe (examples/ros-latency.js); null costs nothing.
    this.trace = null;
    this.advertised = false;
    this.offered = false;
    this.grace = null;                // the timer of connect()'s short wait for advertiseServices
    this.ready = new Promise((resolve) => { this.becameReady = resolve; });
    // The services come in their own frame, which a lamp may send late, or (a door before nine's change, with no service granted) never:
    // the connection is ready without them, and a call to a service not heard of yet waits for that frame (`call`).
    this.servicesCame = new Promise((resolve) => { this.becameOffered = resolve; });
    ws.on('message', (data, isBinary) => this.onMessage(data, isBinary));
    ws.on('close', (code, reason) => this.finish(new NotConnected(`the connection to the lamp ended${reason?.length ? `: ${reason}` : ''}`)));
    ws.on('error', () => {});
  }

  // Waits for serverInfo, the first advertise and advertiseServices: what `topics()` and `services()` need. A lamp with no service granted
  // may send an empty advertiseServices, or (an older door) none: then it is ready SERVICES_GRACE_MS after the topics, `services()` is
  // empty, and a call waits a moment for the services to come (`call`).
  async open(timeoutMs = 5000) {
    const timer = new Promise((_, reject) => setTimeout(() => reject(new Timeout(`the bridge did not describe itself within ${timeoutMs / 1000} s`)), timeoutMs));
    timer.catch(() => {});
    await Promise.race([this.ready, timer, new Promise((_, reject) => { this.openFailed = reject; })]);
    return this;
  }

  get closed() { return this.gone !== null || this.closing; }
  get serverInfo() { return this.info; }
  // This connection's client id (`c_` and 16 hex): what the lamp names its own topics with, so `app/${ros.clientId}/...`
  // is this program's. As the lamp's hello says it; from an older lamp, a pairing's own id or an app's or a skill run's
  // by lamp-control's rule; null where neither says (the local agent on an older lamp).
  get clientId() { return this.lamp?.clientId ?? null; }
  get protocol() { return wire.SUBPROTOCOL; }

  checkOpen() { if (this.gone) throw this.gone; if (this.closing) throw new NotConnected('this connection is closed'); }

  // Every topic on the lamp now, with its type: [{ topic: 'room/presence', type: 'lamp_msgs/Presence' }].
  topics() {
    this.checkOpen();
    return [...this.channelOf].map(([topic, id]) => ({ topic, type: String(this.channels.get(id)?.schemaName || 'json') })).sort((a, b) => (a.topic < b.topic ? -1 : 1));
  }

  // Every service on the lamp now, by name.
  services() { this.checkOpen(); return [...this.serviceOf.keys()].sort(); }

  kindOf(topic) { return this.channels.get(this.channelOf.get(topic))?.lamp_kind ?? 'unknown'; }

  // ---------------------------------------------------------------- listening

  // The messages on `topic`, oldest first. A latest topic gives its kept value first; an event topic only what comes after. A topic not
  // advertised yet is waited for (without `timeout`, until it comes, saying once a name near it there is); with `timeout` (ms), up to it,
  // never past `seconds`, then UnknownTopic. `seconds` ends the listening that long after it began.
  async listen(topic, { seconds = null, timeout = null, queueSize = 100 } = {}) {
    checkTopic(topic);
    const until = seconds === null ? null : Date.now() + seconds * 1000;
    const inbox = new Inbox(queueSize);
    let by = timeout === null ? null : Date.now() + timeout;
    if (by !== null && until !== null) by = Math.min(by, until);
    await this.attach(topic, inbox, by);
    return new Listener(this, topic, inbox, timeout, until);
  }

  // `fn(message)` for each message on `topic`; returns a Subscription (close() to stop). `timeout` (ms) as in listen().
  async subscribe(topic, fn, { queueSize = 100, timeout = null } = {}) {
    if (typeof fn !== 'function') throw new TypeError('subscribe() takes a function to call with each message');
    checkTopic(topic);
    const inbox = new Inbox(queueSize);
    await this.attach(topic, inbox, timeout === null ? null : Date.now() + timeout);
    return new Subscription(this, topic, inbox, fn);
  }

  async attach(topic, inbox, by) {
    this.checkOpen();
    if (!this.channelOf.has(topic)) {
      if (by === null) {
        const close = near(topic, this.channelOf.keys());
        if (close.length) console.warn(`lampos ros: no topic '${topic}' on this lamp yet, waiting for it; did you mean ${close.map((k) => `'${k}'`).join(' or ')}?`);
      } else {
        await this.appear(topic, by);
      }
    }
    let state = this.topics_.get(topic);
    if (!state) { state = { inboxes: new Set(), sub: null, last: null }; this.topics_.set(topic, state); }
    // A topic already listened to here has had its kept value given to the first listener; a latest topic gives it to this one too, first
    // (the bridge sends it once per subscription, and this one is shared). Never an event topic's last message: old events are not replayed.
    // Only while subscribed: a topic gone and back is subscribed again, and the bridge sends its kept value afresh.
    if (state.last && state.sub !== null && this.kindOf(topic) === 'latest') inbox.offer(state.last.value);
    state.inboxes.add(inbox);
    this.sync(topic);
  }

  // Waits until `topic` is advertised, or UnknownTopic at `by` (a time).
  appear(topic, by) {
    return new Promise((resolve, reject) => {
      const check = () => {
        if (this.gone) { clearInterval(timer); reject(this.gone); } else if (this.channelOf.has(topic)) { clearInterval(timer); resolve(); } else if (Date.now() >= by) {
          clearInterval(timer);
          reject(new UnknownTopic(unknown('topic', topic, this.channelOf.keys(), 'ros.topics()')));
        }
      };
      const timer = setInterval(check, 10);
      check();
    });
  }

  detach(topic, inbox) {
    const state = this.topics_.get(topic);
    if (!state) return;
    state.inboxes.delete(inbox);
    if (state.inboxes.size === 0) {
      if (state.sub !== null && !this.gone) this.control(wire.unsubscribe([state.sub]));
      if (state.sub !== null) this.subs.delete(state.sub);
      this.topics_.delete(topic);
    }
  }

  // Subscribes `topic` on the wire if something here listens to it, it is advertised, and it is not yet.
  sync(topic) {
    const state = this.topics_.get(topic);
    const channel = this.channelOf.get(topic);
    if (!state || state.sub !== null || channel === undefined || this.gone) return;
    state.sub = this.next.sub;
    this.next.sub += 1;
    this.subs.set(state.sub, topic);
    this.control(wire.subscribe([{ id: state.sub, channelId: channel }]));
  }

  // The topic's kept value, or null. Only a `latest` topic keeps one. An `event` topic: null at once. UnknownTopic if it is not there
  // within `timeout` ms; a topic of unsaid kind answers with what comes first within `timeout`, or null.
  async latest(topic, { timeout = 1000 } = {}) {
    checkTopic(topic);
    const by = Date.now() + timeout;
    this.checkOpen();
    const kind = this.kindOf(topic);
    if (kind === 'event') return null;
    const state = this.topics_.get(topic);
    if (state?.last && kind === 'latest') return state.last.value;
    const inbox = new Inbox(1);
    await this.attach(topic, inbox, by);
    try {
      const item = await inbox.take(Math.max(0, by - Date.now()));
      return item === null ? null : item.value;
    } catch (error) {
      if (error instanceof Timeout) return null;
      throw error;
    } finally {
      this.detach(topic, inbox);
    }
  }

  // ---------------------------------------------------------------- publishing

  // Sends `msg` (any JSON value) on `topic` as a program: queued, in order; `flush()` waits until it has gone out. `latest: true` makes
  // the topic keep its newest message for a later listener. A connection publishes a topic as one kind. A refusal by the bridge comes back
  // as a status (`ros.statuses()`), never as a reply.
  publish(topic, msg, { latest = false } = {}) {
    const why = topicProblem(topic);
    if (why !== null) throw new RangeError(why);
    const payload = encode(msg, 'the message');
    // The door's limit on demo/ and app/ topics: it refuses a larger one with a status that names no topic, so it is said here, before sending.
    const bytes = Buffer.byteLength(payload);
    if ((topic.startsWith('demo/') || topic.startsWith('app/')) && bytes > MOST_PROGRAM_MESSAGE_BYTES) {
      throw new RangeError(`${topic}: a message of ${bytes} bytes: ${MOST_PROGRAM_MESSAGE_BYTES} at most on demo/ and app/ topics`);
    }
    this.checkOpen();
    let channel = this.publishing.get(topic);
    if (channel !== undefined && (this.latestKind.get(topic) ?? false) !== latest) {
      throw new RangeError(`${topic} is published here as ${this.latestKind.get(topic) ? 'a latest' : 'an event'} topic: a connection publishes a topic as one kind`);
    }
    if (channel === undefined) {
      channel = this.next.channel;
      this.next.channel += 1;
      this.publishing.set(topic, channel);
      this.latestKind.set(topic, latest);
      const known = this.channels.get(this.channelOf.get(topic));
      this.control(wire.clientAdvertise([{ id: channel, topic, schemaName: String(known?.schemaName || 'json'), kind: latest ? 'latest' : undefined }]));
    }
    this.write(wire.clientMessageData(channel, payload));
  }

  // Waits until everything sent so far has gone out, handed to the network. Timeout (ms) past `timeout` (null: for ever).
  async flush({ timeout = 10_000 } = {}) {
    this.checkOpen();
    if (this.sending === 0 && this.ws.bufferedAmount === 0) return;
    await new Promise((resolve, reject) => {
      const timer = timeout === null ? null : setTimeout(() => { this.idle = this.idle.filter((w) => w !== waiter); reject(new Timeout(`what was sent waited more than ${timeout / 1000} s to go out: the connection is backed up`)); }, timeout);
      const waiter = (error) => { clearTimeout(timer); if (error) reject(error); else resolve(); };
      this.idle.push(waiter);
    });
  }

  // The bridge's statuses so far (what it said about what was sent): [{ at, level, text }].
  statuses(since = 0) { return this.said.filter((s) => s.at >= since); }

  // ---------------------------------------------------------------- calling

  // Calls `service` with `request` (an object): its reply. UnknownService; ServiceError when the bridge says the call failed; Timeout
  // (ms, default 30 s; null waits for ever) when it is not answered in time; NotConnected when the connection ends first.
  async call(service, request = {}, { timeout = 30_000 } = {}) {
    if (request === null || typeof request !== 'object' || Array.isArray(request)) {
      throw new TypeError(`a service request is an object, such as { text: 'Hello' }, not ${request === null ? 'null' : Array.isArray(request) ? 'a list' : typeof request}`);
    }
    const payload = encode(request, 'the request');
    this.checkOpen();
    // Not offered yet: the lamp's advertiseServices may still be coming; wait for it a moment (never past `timeout`), then say so.
    if (!this.offered && !this.serviceOf.has(service)) await this.offering(Math.min(SERVICES_WAIT_MS, timeout ?? SERVICES_WAIT_MS));
    const id = this.serviceOf.get(service);
    if (id === undefined) throw new UnknownService(unknown('service', service, this.serviceOf.keys(), 'ros.services()'));
    const callId = this.next.call;
    this.next.call += 1;
    const answer = new Promise((resolve, reject) => this.calls.set(callId, { service, resolve, reject }));
    answer.catch(() => {});
    this.write(wire.serviceCallRequest(id, callId, payload));
    let timer;
    const limit = timeout === null ? null : new Promise((_, reject) => { timer = setTimeout(() => reject(new Timeout(`${service} did not answer within ${timeout / 1000} s`)), timeout); });
    try {
      return await (limit ? Promise.race([answer, limit]) : answer);
    } finally {
      clearTimeout(timer);
      this.calls.delete(callId);
    }
  }

  // Waits up to `ms` for the lamp's advertiseServices (or the connection's end); never throws.
  async offering(ms) {
    let timer;
    await Promise.race([this.servicesCame, new Promise((resolve) => { timer = setTimeout(resolve, ms); })]);
    clearTimeout(timer);
    this.checkOpen();
  }

  // ---------------------------------------------------------------- the connection

  // Everything sent goes out first, then the connection closes.
  async close() {
    if (this.closing) return;
    if (!this.gone) await this.flush({ timeout: 2000 }).catch(() => {});
    this.closing = true;
    if (this.lamp) await this.lamp.close().catch(() => {}); else this.ws.close();
    this.finish(new NotConnected('this connection is closed'));
  }

  control(frame) { this.write(JSON.stringify(frame)); }

  write(data) {
    if (this.gone) throw this.gone;
    if (this.ws.readyState !== WebSocket.OPEN) throw new NotConnected('the connection to the lamp is not open');
    this.trace?.({ at: performance.now(), dir: 'out', data, isBinary: typeof data !== 'string' });
    this.sending += 1;
    this.ws.send(data, (error) => {
      this.sending -= 1;
      if (error) { this.finish(new NotConnected(`the connection to the lamp ended: ${error.message}`)); return; }
      if (this.sending === 0) { const waiting = this.idle.splice(0); for (const w of waiting) w(); }
    });
  }

  onMessage(data, isBinary) {
    this.trace?.({ at: performance.now(), dir: 'in', data, isBinary });
    try {
      if (isBinary) this.onBinary(wire.serverBinary(data));
      else this.onText(wire.parseText(data.toString()));
    } catch (error) {
      if (!(error instanceof wire.WireError)) throw error;
      debug.frame('<-', { bad: error.message });
    }
  }

  onText(message) {
    debug.frame('<-', message);
    switch (message.op) {
      case 'serverInfo': this.info = message; this.serverInfoAt ??= performance.now(); break;
      case 'status': this.said.push({ at: Date.now(), level: message.level, text: String(message.message ?? '') }); if (this.said.length > 64) this.said.shift(); break;
      case 'advertise': for (const channel of message.channels ?? []) this.onAdvertise(channel); this.advertised = true; this.maybeReady(); break;
      case 'unadvertise': for (const id of message.channelIds ?? []) this.onUnadvertise(id); break;
      case 'advertiseServices': for (const service of message.services ?? []) { this.services_.set(service.id, service); this.serviceOf.set(service.name, service.id); } this.offered = true; this.becameOffered(); this.maybeReady(); break;
      case 'unadvertiseServices': for (const id of message.serviceIds ?? []) { const s = this.services_.get(id); if (s) this.serviceOf.delete(s.name); this.services_.delete(id); } break;
      case 'serviceCallFailure': {
        const call = this.calls.get(message.callId);
        call?.reject(new ServiceError(String(message.message ?? `${call.service} failed`)));
        break;
      }
      default: break;
    }
  }

  // Ready with serverInfo, the first advertise and the services; a lamp that has said the first two and not the services (a door with no
  // service granted, before it always sent an empty list) is ready SERVICES_GRACE_MS later without them.
  maybeReady() {
    if (!this.advertised || !this.info) return;
    if (this.offered) { clearTimeout(this.grace); this.becameReady(); return; }
    this.grace ??= setTimeout(() => this.becameReady(), SERVICES_GRACE_MS);
  }

  onAdvertise(channel) {
    if (typeof channel?.topic !== 'string' || !Number.isInteger(channel.id)) return;
    this.channels.set(channel.id, channel);
    this.channelOf.set(channel.topic, channel.id);
    this.sync(channel.topic);
  }

  onUnadvertise(id) {
    const channel = this.channels.get(id);
    if (!channel) return;
    this.channels.delete(id);
    if (this.channelOf.get(channel.topic) === id) this.channelOf.delete(channel.topic);
    const state = this.topics_.get(channel.topic);
    if (state?.sub != null) { this.subs.delete(state.sub); state.sub = null; }    // subscribed again if it comes back
    // Its kept value went with it: a topic back again keeps only what it says from then on (the bridge sends that on the new subscription),
    // so a listener that joins later is never given the old one (the Reviewer's second HOLD on #9545).
    if (state) state.last = null;
  }

  onBinary(frame) {
    if (frame.kind === 'message') {
      const topic = this.subs.get(frame.subscription);
      const state = topic === undefined ? undefined : this.topics_.get(topic);
      if (!state) return;
      let value;
      try { value = JSON.parse(frame.payload.toString()); } catch { return; }
      this.received += 1;
      for (const tap of this.taps) tap(topic, value, this.received);
      state.last = { value };
      for (const inbox of state.inboxes) inbox.offer(value);
    } else if (frame.kind === 'response') {
      const call = this.calls.get(frame.call);
      if (!call) return;
      try { call.resolve(JSON.parse(frame.payload.toString() || '{}')); } catch { call.reject(new ServiceError(`${call.service} answered something that is not JSON`)); }
    }
  }

  finish(why) {
    if (this.gone) return;
    this.gone = why;
    for (const state of this.topics_.values()) for (const inbox of state.inboxes) inbox.end(why);
    for (const call of this.calls.values()) call.reject(why);
    for (const w of this.idle.splice(0)) w(why);
    this.becameOffered();
    clearTimeout(this.grace);
    this.openFailed?.(why);
  }
}

// The door's limit on a client's message on its own topics (docs/ros-door.md): demo/ and app/<id>/.
export const MOST_PROGRAM_MESSAGE_BYTES = 16384;

function encode(value, what) {
  let text;
  try { text = JSON.stringify(value); } catch (error) { throw new TypeError(`${what} is not JSON: ${error.message}`); }
  if (text === undefined) throw new TypeError(`${what} is not JSON`);
  return text;
}

export { RosError };
