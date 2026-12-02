// Mirror's link to the lamp: Foxglove's WebSocket protocol, version 1
// (https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md), as lamp-bridge serves it on port 8765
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
export type LinkState = { phase: 'connecting' | 'open' | 'closed'; retryInMs?: number; why?: string };
/** A message on a topic: the payload as JSON (or as text, if it is not JSON), how many bytes it was, and the time
    the bridge gave it (ns since 1970, by the lamp's clock: a bus message's sending time; for the bridge's camera/jpeg,
    the picture's capture time). */
export type Listener = (message: unknown, bytes: number, sentNs: bigint) => void;

type Pending = { resolve: (reply: unknown) => void; reject: (error: Error) => void; timer: number };

const OP_MESSAGE = 0x01;
const OP_SERVICE_REPLY = 0x03;
const OP_CALL = 0x02;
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
  onChannels: () => void = () => {};
  onServices: () => void = () => {};
  onStatus: (level: number, message: string) => void = () => {};
  /** Every message, as it comes: its topic and the time the bridge gave it (for the lamp's clock, fresh.ts). */
  onMessage: (topic: string, sentNs: bigint) => void = () => {};
  /** The bridge refused what this page published on `topic` (a warning or an error status that names the topic or
      its channel). Foxglove's protocol acknowledges nothing it takes, so a publish is only ever "sent", or refused. */
  onRefused: (topic: string, why: string) => void = () => {};

  private socket: WebSocket | null = null;
  private wanted = new Map<string, Set<Listener>>();      // topic -> who reads it (kept across connections)
  private subscriptions = new Map<number, { topic: string; channel: number }>();   // this connection's
  private byTopic = new Map<string, number>();             // topic -> its subscription id, this connection
  private published = new Map<string, number>();          // topic -> the channel this page advertised for it
  private pending = new Map<number, Pending>();
  private nextId = 1;
  private retries = 0;
  private timer = 0;

  constructor(url: string) {
    this.url = url;
    this.open();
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
      const id = this.byTopic.get(topic);
      if (id === undefined) return;
      this.byTopic.delete(topic);
      this.subscriptions.delete(id);
      this.send({ op: 'unsubscribe', subscriptionIds: [id] });
    };
  }

  /** Whether anyone on this page reads `topic`. */
  reading(topic: string): boolean {
    return (this.wanted.get(topic)?.size ?? 0) > 0;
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
    }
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
    socket.onopen = () => {
      this.retries = 0;
      this.setState({ phase: 'open' });
    };
    socket.onmessage = (event: MessageEvent) => {
      if (typeof event.data === 'string') this.text(event.data);
      else if (event.data instanceof ArrayBuffer) this.binary(event.data);
    };
    socket.onclose = (event: CloseEvent) => {
      if (this.socket === socket) this.lost(event.reason || (event.code === 1006 ? 'no answer' : `closed (${event.code})`));
    };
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

  /** Subscribes every topic someone reads that the bridge has a channel for and this connection has not yet. */
  private bind() {
    if (this.state.phase !== 'open') return;
    const asks: { id: number; channelId: number }[] = [];
    for (const topic of this.wanted.keys()) {
      if (this.byTopic.has(topic)) continue;
      const channel = this.channelOf(topic);
      if (!channel) continue;
      const id = this.nextId++;
      this.byTopic.set(topic, id);
      this.subscriptions.set(id, { topic, channel: channel.id });
      asks.push({ id, channelId: channel.id });
    }
    if (asks.length) this.send({ op: 'subscribe', subscriptions: asks });
  }

  /** A status that names a topic this page publishes on, or its channel: the bridge refused it. The channel is
      let go (and taken back from the bridge), so the next publish on the topic advertises it again. */
  private refused(words: string) {
    for (const [topic, id] of this.published) {
      if (!refers(words, topic, id)) continue;
      this.published.delete(topic);
      this.send({ op: 'unadvertise', channelIds: [id] });
      this.onRefused(topic, words);
      return;
    }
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
        if (level >= 1) this.refused(words);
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
          this.channels.delete(id);
          // (the bridge forgets the subscriptions to a channel it took back: a channel for the topic later is subscribed anew)
          for (const [sub, at] of this.subscriptions) {
            if (at.channel !== id) continue;
            this.subscriptions.delete(sub);
            if (this.byTopic.get(at.topic) === sub) this.byTopic.delete(at.topic);
          }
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
      this.onMessage(at.topic, sentNs);
      const payload = new Uint8Array(data, 13);
      const message = parse(payload);
      for (const listener of [...(this.wanted.get(at.topic) ?? [])]) {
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

/** Whether a bridge's status is about `topic` or the page's channel `id` for it: lamp-bridge says "<topic>: <why>",
    "a message on <topic> ...", or "channel <id> ...". */
export function refers(words: string, topic: string, id: number): boolean {
  return words.startsWith(`${topic}:`) || words.includes(` on ${topic} `) || words.endsWith(` on ${topic}`)
    || new RegExp(`\\bchannel ${id}\\b`).test(words);
}
