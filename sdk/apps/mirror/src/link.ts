// Mirror's link to the lamp: Foxglove's WebSocket protocol, version 1
// (https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md), as pai-bridge serves it on port 8765
// (~/lamp-tools/lamp-sdk/DESIGN.md): JSON payloads, one channel per bus topic, publishing on any topic, and the
// bridge's services. It connects by itself, and again after any loss, with the topics it was asked for.
//
// What goes each way (all integers little-endian):
//   text, from the bridge   serverInfo, status, advertise, unadvertise, advertiseServices, unadvertiseServices,
//                           serviceCallFailure
//   text, to the bridge     subscribe, unsubscribe, advertise (a channel to publish on)
//   binary, from            0x01 a message: u32 subscription, u64 receive time (ns), payload
//                           0x03 a service's reply: u32 service, u32 call, u32 encoding length, encoding, payload
//   binary, to              0x01 a message to publish: u32 channel, payload
//                           0x02 a service call: u32 service, u32 call, u32 encoding length, encoding, payload

export const SUBPROTOCOL = 'foxglove.websocket.v1';

export type Channel = { id: number; topic: string; encoding: string; schemaName: string; schema?: string; schemaEncoding?: string };
export type ServiceSide = { encoding?: string; schemaName?: string; schemaEncoding?: string; schema?: string };
export type Service = { id: number; name: string; type: string; request?: ServiceSide; response?: ServiceSide };
export type ServerInfo = { name: string; capabilities: string[]; supportedEncodings?: string[]; sessionId?: string };
/** `refused`: the lamp is there and turned this page down (its origin, #9502), said with why; tried again only
    after a long wait, or never when it never can be (`retryInMs` none). */
export type LinkState = { phase: 'connecting' | 'open' | 'closed' | 'refused'; retryInMs?: number; why?: string };
/** A message on a topic: the payload as JSON (or as text, if it is not JSON), how many bytes it was, and the time
    the bridge gave it (ns since 1970, by the lamp's clock: a bus message's sending time; for the bridge's camera/jpeg,
    the picture's capture time). */
export type Listener = (message: unknown, bytes: number, sentNs: bigint) => void;

type Pending = { resolve: (reply: unknown) => void; reject: (error: Error) => void; timer: number };

const OP_MESSAGE = 0x01;
const OP_SERVICE_REPLY = 0x03;
const OP_CALL = 0x02;
/** How long after it was sent a subscribe, an advertise or a publish may still be answered with a status that names
    its topic: the bridge answers at once, so this covers any network. A status later than this is no answer of it. */
const ANSWERED_WITHIN_MS = 5000;
/** A subscription the bridge refused is asked for again after 1 s, then 2 s, 4 s and so on, at most 30 s apart. */
const RETRY_FIRST_MS = 1000;
const RETRY_MOST_MS = 30_000;
/** The least a retry is set for, in ms: a timer is never set at no delay. */
const RETRY_LEAST_MS = 50;
/** A lamp that answers its page but turned this page's connection down is tried again this long after. */
const REFUSED_RETRY_MS = 30_000;
/** The longest a look at a lamp's page may take: its fetch is aborted then, as a page that did not answer. */
export const PROBE_WITHIN_MS = 3000;
/** Why, when a lamp's page answers and its WebSocket did not, twice in a row: the bridge's origin check
    (sdk/bridge/src/origin.rs) takes a page opened at its own address or name and port, or on this computer. */
export const REFUSED_WHY = 'the lamp turned this page down: it takes only its own page, opened at its own address or name and port, and pages on this computer';
/** How long a service call is waited for: deep_brain/ask answers at once, voice/say when the line is spoken. */
const CALL_WAIT_MS = 30_000;
const decoder = new TextDecoder();
const encoder = new TextEncoder();

const parse = (bytes: Uint8Array): unknown => {
  const text = decoder.decode(bytes);
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
};

export class Link {
  readonly url: string;
  info: ServerInfo | null = null;
  state: LinkState = { phase: 'connecting' };
  /** The bridge's channels (its topics), by id, on this connection. */
  readonly channels = new Map<number, Channel>();
  /** The bridge's services, by id, on this connection. */
  readonly services = new Map<number, Service>();
  onState: (state: LinkState) => void = () => {};
  onCall: (name: string) => void = () => {};
  onChannels: () => void = () => {};
  onServices: () => void = () => {};
  onStatus: (level: number, message: string) => void = () => {};
  /** Every message, as it comes: its topic and the time the bridge gave it (for the lamp's clock, fresh.ts). */
  onMessage: (topic: string, sentNs: bigint) => void = () => {};
  /** The bridge refused what this page published on `topic`: a status in the words pai-bridge refuses an
      advertise or a publish with, naming the page's channel or the topic just sent on (`answer`). Foxglove's
      protocol acknowledges nothing it takes, so a publish is only ever "sent", or refused. */
  onRefused: (topic: string, why: string) => void = () => {};

  private socket: WebSocket | null = null;
  private wanted = new Map<string, Set<Listener>>();      // topic -> who reads it (kept across connections)
  private overheard = new Map<string, Set<Listener>>();   // topic -> who hears it while others read it
  /** This connection's subscriptions. One is the bridge's only once a message came on it (`heard`): Foxglove's
      protocol acknowledges nothing, and a refusal may come at any time, so none is taken for bound by time alone. */
  private subscriptions = new Map<number, { topic: string; channel: number; heard: boolean }>();
  private byTopic = new Map<string, number>();             // topic -> its subscription id, this connection
  private published = new Map<string, number>();          // topic -> the channel this page advertised for it
  private pending = new Map<number, Pending>();
  private nextId = 1;
  private retries = 0;
  /** Connections in a row that a lamp answering its page turned down: two say it refuses this page (one may be a
      lamp starting, its page up a moment after its WebSocket failed). */
  private turnedDown = 0;
  /** Whether this lamp took this page's connection once: then it takes it again (a page's origin doesn't
      change), and a connection that fails later is a lamp away or restarting, never looked into. */
  private taken = false;
  /** The newest try at a connection: a look at a lamp's page that ends after a newer try began counts for nothing. */
  private attempt = 0;
  private timer = 0;
  private now: () => number;
  /** When this connection last sent each kind of request on a topic, for the statuses that answer them. */
  private sent = new Map<string, { subscribe?: number; advertise?: number; publish?: number }>();
  /** Topics whose subscription the bridge refused: why, how many times, when it is asked for again, and when it was. */
  private refusals = new Map<string, { why: string; tries: number; retryAt: number; retriedAt: number }>();
  private retryTimer = 0;

  private probe: (url: string, signal: AbortSignal) => Promise<boolean>;

  /** `now`: the clock, in ms (a test's own). `refused`: why this page can never read this lamp (a page of
      another lamp's, foreignTo): no connection is tried, and the state says why. `probe`: whether a lamp's own
      page answers (a fetch of it, let go when `signal` aborts), to tell a lamp that turned a connection down from
      one that isn't there. */
  constructor(url: string, options: { now?: () => number; refused?: string; probe?: (url: string, signal: AbortSignal) => Promise<boolean> } = {}) {
    this.url = url;
    this.now = options.now ?? (() => performance.now());
    this.probe = options.probe ?? pageAnswers;
    if (options.refused) this.setState({ phase: 'refused', why: options.refused });
    else this.open();
  }

  /** Reads a topic: `listener` has each message from now on (the topic's kept value first, if it has one). The answer
      stops it. The topic need not be there yet: it is read as soon as the bridge advertises it. */
  subscribe(topic: string, listener: Listener): () => void {
    let readers = this.wanted.get(topic);
    if (!readers) this.wanted.set(topic, (readers = new Set()));
    readers.add(listener);
    this.bind();
    return () => {
      const now = this.wanted.get(topic);
      if (!now?.delete(listener) || now.size > 0) return;
      this.wanted.delete(topic);
      // (a refused subscription nobody reads any more is not asked for again)
      if (this.refusals.delete(topic)) this.retryLater();
      const id = this.byTopic.get(topic);
      if (id === undefined) return;
      this.byTopic.delete(topic);
      this.subscriptions.delete(id);
      this.send({ op: 'unsubscribe', subscriptionIds: [id] });
    };
  }

  /** Hears `topic` while another part of the page reads it, and asks the bridge for nothing: a closed row of a topic
      the lamp's drawing reads shows what comes, and costs no bytes more. The answer stops it. */
  overhear(topic: string, listener: Listener): () => void {
    let hearers = this.overheard.get(topic);
    if (!hearers) this.overheard.set(topic, (hearers = new Set()));
    hearers.add(listener);
    return () => {
      const now = this.overheard.get(topic);
      if (now?.delete(listener) && now.size === 0) this.overheard.delete(topic);
    };
  }

  /** Whether anyone on this page reads `topic`. */
  reading(topic: string): boolean {
    return (this.wanted.get(topic)?.size ?? 0) > 0;
  }

  /** Why the bridge refused to let this page read `topic`, and how long until it is asked again; null when it did
      not, or when the last asking has gone unrefused for as long as a refusal takes to come. */
  refusalOf(topic: string): { why: string; retryInMs: number } | null {
    const refusal = this.refusals.get(topic);
    if (!refusal) return null;
    const now = this.now();
    if (refusal.retriedAt && now - refusal.retriedAt > ANSWERED_WITHIN_MS) {
      this.refusals.delete(topic);
      return null;
    }
    return { why: refusal.why, retryInMs: refusal.retriedAt ? 0 : Math.max(0, refusal.retryAt - now) };
  }

  /** The channel the bridge has for a topic, if it has one now. */
  channelOf(topic: string): Channel | undefined {
    for (const channel of this.channels.values()) if (channel.topic === topic) return channel;
    return undefined;
  }

  /** Sends `message` (JSON) to be published on `topic`, any topic: the bridge puts it on the lamp's bus as source
      `bridge`, or refuses it with a status (onRefused). */
  publish(topic: string, message: unknown): void {
    const socket = this.ready();
    if (!this.info?.capabilities.includes('clientPublish')) throw new Error('this bridge takes no messages (no clientPublish)');
    let id = this.published.get(topic);
    if (id === undefined) {
      id = this.nextId++;
      this.published.set(topic, id);
      this.send({ op: 'advertise', channels: [{ id, topic, encoding: 'json', schemaName: this.channelOf(topic)?.schemaName || 'json' }] });
      this.sentOn(topic).advertise = this.now();
    }
    this.sentOn(topic).publish = this.now();
    const body = encoder.encode(JSON.stringify(message));
    const frame = new Uint8Array(5 + body.length);
    frame[0] = OP_MESSAGE;
    new DataView(frame.buffer).setUint32(1, id, true);
    frame.set(body, 5);
    socket.send(frame);
  }

  /** Calls a service by its name with a JSON request; the reply, as JSON (or text). */
  call(name: string, request: unknown, waitMs = CALL_WAIT_MS): Promise<unknown> {
    try {
      const socket = this.ready();
      if (!this.info?.capabilities.includes('services')) throw new Error('this bridge offers no services');
      const service = [...this.services.values()].find((one) => one.name === name);
      if (!service) throw new Error(`the bridge has no service "${name}"`);
      const encoding = service.request?.encoding || this.info.supportedEncodings?.[0] || 'json';
      const id = this.nextId++;
      const label = encoder.encode(encoding), body = encoder.encode(JSON.stringify(request));
      const frame = new Uint8Array(13 + label.length + body.length);
      const view = new DataView(frame.buffer);
      frame[0] = OP_CALL;
      view.setUint32(1, service.id, true);
      view.setUint32(5, id, true);
      view.setUint32(9, label.length, true);
      frame.set(label, 13);
      frame.set(body, 13 + label.length);
      return new Promise((resolve, reject) => {
        const timer = window.setTimeout(() => {
          this.pending.delete(id);
          reject(new Error(`no reply in ${Math.round(waitMs / 1000)} s`));
        }, waitMs);
        this.pending.set(id, { resolve, reject, timer });
        socket.send(frame);
        this.onCall(name);
      });
    } catch (error) {
      return Promise.reject(error instanceof Error ? error : new Error(String(error)));
    }
  }

  // ------------------------------------------------------------------ the connection

  private ready(): WebSocket {
    if (!this.socket || this.state.phase !== 'open') throw new Error('not connected to the lamp');
    return this.socket;
  }

  private setState(state: LinkState) {
    this.state = state;
    this.onState(state);
  }

  private open() {
    const attempt = (this.attempt += 1);
    this.setState({ phase: 'connecting' });
    let socket: WebSocket;
    try {
      socket = new WebSocket(this.url, [SUBPROTOCOL]);
    } catch (error) {
      this.lost(error instanceof Error ? error.message : String(error));
      return;
    }
    socket.binaryType = 'arraybuffer';
    this.socket = socket;
    let opened = false;
    socket.onopen = () => {
      opened = true;
      this.taken = true;
      this.retries = 0;
      this.turnedDown = 0;
      this.setState({ phase: 'open' });
    };
    socket.onmessage = (event: MessageEvent) => {
      if (typeof event.data === 'string') this.text(event.data);
      else if (event.data instanceof ArrayBuffer) this.binary(event.data);
    };
    socket.onclose = (event: CloseEvent) => {
      if (this.socket !== socket) return;
      const why = event.reason || (event.code === 1006 ? 'no answer' : `closed (${event.code})`);
      this.lost(why);                                // tried again as ever: a look at the lamp's page holds up nothing
      if (!opened && !this.taken && event.code === 1006) this.look(attempt);
    };
  }

  /** A connection that never opened, with no word why (a browser hides a refused upgrade's 403): a look at the
      lamp's own page tells a lamp that turned this page down (its page answers) from one not there (no answer).
      Twice in a row is a refusal: once may be a lamp starting, its page up by the time a browser says a failed
      connection, a second or two late. The look takes PROBE_WITHIN_MS at most, its fetch aborted then, and holds
      up no retry; one that ends after a newer try began counts for nothing. */
  private look(attempt: number) {
    const abort = new AbortController();
    let ended = false;
    const end = (there: boolean) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      abort.abort();
      if (attempt !== this.attempt) return;          // (a newer try began: not this look's to change)
      this.turnedDown = there ? this.turnedDown + 1 : 0;
      if (this.turnedDown >= 2) this.refuse();
    };
    const timer = window.setTimeout(() => end(false), PROBE_WITHIN_MS);
    this.probe(this.url, abort.signal).then(end, () => end(false));
  }

  /** The lamp turned this page down twice in a row: said, with why, and tried again only after a long wait. */
  private refuse() {
    clearTimeout(this.timer);
    this.setState({ phase: 'refused', retryInMs: REFUSED_RETRY_MS, why: REFUSED_WHY });
    this.timer = window.setTimeout(() => this.open(), REFUSED_RETRY_MS);
  }

  /** The connection is gone: everything of it is forgotten, and it is tried again, a little later each time. */
  private lost(why: string) {
    this.socket = null;
    this.info = null;
    this.channels.clear();
    this.services.clear();
    this.subscriptions.clear();
    this.byTopic.clear();
    this.published.clear();
    this.sent.clear();
    this.refusals.clear();
    clearTimeout(this.retryTimer);
    for (const call of this.pending.values()) {
      clearTimeout(call.timer);
      call.reject(new Error(`the connection was lost (${why})`));
    }
    this.pending.clear();
    this.onChannels();
    this.onServices();
    const wait = Math.min(5000, 500 * 2 ** this.retries);
    this.retries = Math.min(this.retries + 1, 4);
    this.setState({ phase: 'closed', retryInMs: wait, why });
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.open(), wait);
  }

  private send(message: unknown) {
    if (this.socket?.readyState === WebSocket.OPEN) this.socket.send(JSON.stringify(message));
  }

  /** Subscribes every topic someone reads that the bridge has a channel for and this connection has not yet; one
      the bridge refused, once its wait is over. */
  private bind() {
    if (this.state.phase !== 'open') return;
    const asks: { id: number; channelId: number }[] = [];
    const now = this.now();
    for (const topic of this.wanted.keys()) {
      if (this.byTopic.has(topic)) continue;
      const refusal = this.refusals.get(topic);
      if (refusal && !refusal.retriedAt && refusal.retryAt > now) continue;
      const channel = this.channelOf(topic);
      if (!channel) continue;
      const id = this.nextId++;
      this.byTopic.set(topic, id);
      this.subscriptions.set(id, { topic, channel: channel.id, heard: false });
      asks.push({ id, channelId: channel.id });
      this.sentOn(topic).subscribe = now;
      if (refusal) refusal.retriedAt = now;
    }
    if (asks.length) {
      this.send({ op: 'subscribe', subscriptions: asks });
    }
    this.retryLater();
  }

  private sentOn(topic: string) {
    let sent = this.sent.get(topic);
    if (!sent) this.sent.set(topic, (sent = {}));
    return sent;
  }

  /** The next refused subscription is asked for again when its wait is over: only one someone still reads, not
      subscribed now, that the bridge has a channel for (a topic it takes back is asked for when it advertises it
      again), and never at no delay. */
  private retryLater() {
    clearTimeout(this.retryTimer);
    this.retryTimer = 0;
    let soonest = Infinity;
    for (const [topic, refusal] of this.refusals) {
      if (!refusal.retriedAt && this.wanted.has(topic) && !this.byTopic.has(topic) && this.channelOf(topic)) soonest = Math.min(soonest, refusal.retryAt);
    }
    if (soonest === Infinity) return;
    this.retryTimer = window.setTimeout(() => this.bind(), Math.max(RETRY_LEAST_MS, soonest - this.now()));
  }

  /** What a status from the bridge answers, by pai-bridge's own words (sdk/bridge/src/client.rs): a subscription
      it refused (it is let go and asked for again later), or a publish it refused (said by onRefused). A status that
      names a channel names it as the bridge numbers it: the page's own for an advertise or a publish ("channel N
      was not advertised"), the bridge's for a subscribe ("there is no channel N"). One that names a topic answers
      what was sent on that topic lately: a subscribe or an advertise if an error, a publish if a warning; else, if
      an error, a subscription to the topic not yet heard from, however long ago it was sent (a refusal can come
      late); else nothing. A refusal for room names nothing: it is taken for every subscription not yet heard from. */
  private answer(level: number, words: string) {
    const now = this.now();
    const lately = (at: number | undefined) => at !== undefined && now - at <= ANSWERED_WITHIN_MS;
    let match = /^channel (\d+)(?:: only json is taken, not .*| is advertised already| was not advertised)$/.exec(words);
    if (match) {
      const id = Number(match[1]);
      const topic = [...this.published].find(([, channel]) => channel === id)?.[0];
      if (topic !== undefined) this.refusePublish(topic, words, true);
      return;
    }
    if ((match = /^a message on (.+) is not JSON$/.exec(words))) {
      if (this.published.has(match[1])) this.refusePublish(match[1], words, false);
      return;
    }
    if ((match = /^there is no channel (\d+)$/.exec(words))) {
      const channel = Number(match[1]);
      for (const [id, at] of [...this.subscriptions]) if (at.channel === channel) this.refuseSubscription(id, words);
      return;
    }
    if ((match = /^subscription (\d+) is in use already$/.exec(words))) {
      this.refuseSubscription(Number(match[1]), words);
      return;
    }
    if (/^\d+ subscriptions are held already, the most$/.test(words)) {
      // (the bridge is full and does not say which subscription it refused, nor when it was asked: any subscription not
      // yet heard from may be it, however long ago it was sent. Each is taken for refused: let go, with an unsubscribe
      // in case the bridge holds it after all, which it takes quietly if it does not, and asked for again later, as any
      // refused one, until it is taken or nobody reads it. One heard from is the bridge's, and is left.)
      const unheard = [...this.subscriptions].filter(([, at]) => !at.heard).map(([id]) => id);
      if (unheard.length) this.send({ op: 'unsubscribe', subscriptionIds: unheard });
      for (const id of unheard) this.refuseSubscription(id, words);
      return;
    }
    let topic = '';
    for (const known of new Set([...this.wanted.keys(), ...this.published.keys(), ...this.sent.keys()])) {
      if (words.startsWith(`${known}: `) && known.length > topic.length) topic = known;
    }
    if (!topic) return;
    const sent = this.sent.get(topic) ?? {};
    const subscription = this.byTopic.get(topic);
    const unheard = subscription !== undefined && this.subscriptions.get(subscription)?.heard === false;
    if (level >= 2 && unheard && lately(sent.subscribe)) this.refuseSubscription(subscription, words);
    else if (level >= 2 && this.published.has(topic) && lately(sent.advertise)) this.refusePublish(topic, words, true);
    else if (level >= 2 && unheard) this.refuseSubscription(subscription, words);
    else if (level === 1 && this.published.has(topic) && lately(sent.publish)) this.refusePublish(topic, words, false);
  }

  /** A subscription the bridge did not take: let go (the bridge holds nothing of it) and asked for again later. */
  private refuseSubscription(id: number, why: string) {
    const at = this.subscriptions.get(id);
    if (!at) return;
    this.subscriptions.delete(id);
    if (this.byTopic.get(at.topic) === id) this.byTopic.delete(at.topic);
    const tries = (this.refusals.get(at.topic)?.tries ?? 0) + 1;
    const wait = Math.min(RETRY_MOST_MS, RETRY_FIRST_MS * 2 ** (tries - 1));
    this.refusals.set(at.topic, { why, tries, retryAt: this.now() + wait, retriedAt: 0 });
    this.retryLater();
  }

  /** A publish the bridge refused; `unheld`: the bridge holds no channel of it, so it is let go and advertised anew
      with the next publish. */
  private refusePublish(topic: string, why: string, unheld: boolean) {
    const id = this.published.get(topic);
    if (unheld && id !== undefined) {
      this.published.delete(topic);
      this.send({ op: 'unadvertise', channelIds: [id] });
    }
    this.onRefused(topic, why);
  }

  private text(data: string) {
    let message: Record<string, unknown>;
    try {
      message = JSON.parse(data);
    } catch {
      return;
    }
    switch (message.op) {
      case 'serverInfo':
        this.info = {
          name: String(message.name ?? ''),
          capabilities: Array.isArray(message.capabilities) ? message.capabilities.map(String) : [],
          supportedEncodings: Array.isArray(message.supportedEncodings) ? message.supportedEncodings.map(String) : undefined,
          sessionId: typeof message.sessionId === 'string' ? message.sessionId : undefined,
        };
        this.onState(this.state);
        break;
      case 'status': {
        const level = Number(message.level) || 0, words = String(message.message ?? '');
        if (level >= 1) this.answer(level, words);
        this.onStatus(level, words);
        break;
      }
      case 'advertise':
        for (const channel of (message.channels as Channel[]) ?? []) {
          if (typeof channel?.id === 'number' && typeof channel.topic === 'string') this.channels.set(channel.id, channel);
        }
        this.bind();
        this.onChannels();
        break;
      case 'unadvertise':
        for (const id of (message.channelIds as number[]) ?? []) {
          const topic = this.channels.get(id)?.topic;
          this.channels.delete(id);
          // (the bridge forgets the subscriptions to a channel it took back: a channel for the topic later is subscribed anew)
          for (const [sub, at] of this.subscriptions) {
            if (at.channel !== id) continue;
            this.subscriptions.delete(sub);
            if (this.byTopic.get(at.topic) === sub) this.byTopic.delete(at.topic);
          }
          // (and a refusal of it is let go: the topic is asked for afresh if it is advertised again)
          if (topic !== undefined && !this.channelOf(topic)) this.refusals.delete(topic);
        }
        this.bind();
        this.onChannels();
        break;
      case 'advertiseServices':
        for (const service of (message.services as Service[]) ?? []) {
          if (typeof service?.id === 'number' && typeof service.name === 'string') this.services.set(service.id, service);
        }
        this.onServices();
        break;
      case 'unadvertiseServices':
        for (const id of (message.serviceIds as number[]) ?? []) this.services.delete(id);
        this.onServices();
        break;
      case 'serviceCallFailure': {
        const call = this.pending.get(Number(message.callId));
        if (!call) break;
        this.pending.delete(Number(message.callId));
        clearTimeout(call.timer);
        call.reject(new Error(String(message.message ?? 'the call failed')));
        break;
      }
      default:
        break;
    }
  }

  private binary(data: ArrayBuffer) {
    if (data.byteLength < 1) return;
    const view = new DataView(data);
    const op = view.getUint8(0);
    if (op === OP_MESSAGE && data.byteLength >= 13) {
      const at = this.subscriptions.get(view.getUint32(1, true));
      if (!at) return;
      const sentNs = view.getBigUint64(5, true);
      at.heard = true;
      this.refusals.delete(at.topic);
      this.onMessage(at.topic, sentNs);
      const payload = new Uint8Array(data, 13);
      const message = parse(payload);
      for (const listener of [...(this.wanted.get(at.topic) ?? []), ...(this.overheard.get(at.topic) ?? [])]) {
        try {
          listener(message, payload.byteLength, sentNs);
        } catch (error) {
          console.error(`[mirror] a reader of ${at.topic} failed`, error);
        }
      }
    } else if (op === OP_SERVICE_REPLY && data.byteLength >= 13) {
      const id = view.getUint32(5, true), length = view.getUint32(9, true);
      const call = this.pending.get(id);
      if (!call || 13 + length > data.byteLength) return;
      this.pending.delete(id);
      clearTimeout(call.timer);
      call.resolve(parse(new Uint8Array(data, 13 + length)));
    }
  }
}

/** Whether a lamp's own page answers at the address of its WebSocket: an opaque fetch (no-cors), which only a
    lamp that is there and serving answers; let go when `signal` aborts. */
function pageAnswers(url: string, signal: AbortSignal): Promise<boolean> {
  const page = url.replace(/^ws(s?):\/\//i, 'http$1://');
  return fetch(page, { mode: 'no-cors', cache: 'no-store', signal }).then(() => true, () => false);
}
