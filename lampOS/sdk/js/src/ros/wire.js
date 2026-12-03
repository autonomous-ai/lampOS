// Foxglove's WebSocket protocol v1 (`foxglove.websocket.v1`), as the kit's bridge speaks it (lampOS/dev/bridge/src/wire.rs): JSON text
// frames for the protocol's own ops, little-endian binary frames for message data and service calls. Pure functions: bytes and
// objects in, bytes and objects out, no socket. Both directions are here, so the client (src/ros/) and the fake bridge
// (src/testing.js) share one codec and a test of one is a test of the other.
//
// Server to client: serverInfo, status, advertise, unadvertise, advertiseServices, serviceCallFailure (text); Message Data 0x01 and
// Service Call Response 0x03 (binary).
// Client to server: subscribe, unsubscribe, advertise, unadvertise (text); Client Message Data 0x01 and Service Call Request 0x02 (binary).

export const SUBPROTOCOL = 'foxglove.websocket.v1';
export const JSON_ENCODING = 'json';
export const JSON_SCHEMA = 'jsonschema';
export const ANY_OBJECT = '{"type":"object"}';
export const CAPABILITIES = Object.freeze(['clientPublish', 'services']);
export const STATUS_INFO = 0;
export const STATUS_WARNING = 1;
export const STATUS_ERROR = 2;

const MESSAGE_DATA = 0x01;
const SERVICE_CALL_RESPONSE = 0x03;
const CLIENT_MESSAGE_DATA = 0x01;
const SERVICE_CALL_REQUEST = 0x02;
const U32_MAX = 0xffff_ffff;
const U64_MAX = 0xffff_ffff_ffff_ffffn;

export class WireError extends Error {
  constructor(why) { super(why); this.name = 'WireError'; }
}

const u32 = (value, what) => {
  if (!Number.isInteger(value) || value < 0 || value > U32_MAX) throw new WireError(`${what}: not a u32: ${value}`);
  return value;
};
const bytesOf = (payload) => (typeof payload === 'string' ? Buffer.from(payload, 'utf8') : Buffer.from(payload));

// ------------------------------------------------------------------ text frames: server to client

export function serverInfo({ name = 'lamp-bridge', session = '', metadata = {} } = {}) {
  const strings = Object.fromEntries(Object.entries(metadata).map(([key, value]) => [key, String(value)]));
  return { op: 'serverInfo', name, capabilities: [...CAPABILITIES], supportedEncodings: [JSON_ENCODING], metadata: strings, sessionId: session };
}

// One channel as `advertise` tells it: { id, topic, schemaName, schema, kind }; `kind` (latest | event | unknown) rides in `lamp_kind`.
export function advertise(channels) {
  return {
    op: 'advertise',
    channels: channels.map((c) => ({
      id: u32(c.id, 'channel id'),
      topic: c.topic,
      encoding: JSON_ENCODING,
      schemaName: c.schemaName,
      schemaEncoding: JSON_SCHEMA,
      schema: c.schema ?? ANY_OBJECT,
      lamp_kind: c.kind ?? 'unknown',
    })),
  };
}

export const unadvertise = (ids) => ({ op: 'unadvertise', channelIds: ids.map((id) => u32(id, 'channel id')) });

// The services, each with any JSON object both ways (the current `request`/`response` objects and the older strings both).
export function advertiseServices(services) {
  const part = (name, kind) => ({ encoding: JSON_ENCODING, schemaName: `${name}/${kind}`, schemaEncoding: JSON_SCHEMA, schema: ANY_OBJECT });
  return {
    op: 'advertiseServices',
    services: services.map((s) => ({
      id: u32(s.id, 'service id'),
      name: s.name,
      type: s.name,
      request: part(s.name, 'Request'),
      response: part(s.name, 'Response'),
      requestSchema: ANY_OBJECT,
      responseSchema: ANY_OBJECT,
    })),
  };
}

export const status = (level, message) => ({ op: 'status', level, message });
export const serviceCallFailure = (service, call, message) => ({ op: 'serviceCallFailure', serviceId: u32(service, 'service id'), callId: u32(call, 'call id'), message });

// ------------------------------------------------------------------ text frames: client to server

export const subscribe = (subscriptions) => ({
  op: 'subscribe',
  subscriptions: subscriptions.map(({ id, channelId }) => ({ id: u32(id, 'subscription id'), channelId: u32(channelId, 'channel id') })),
});
export const unsubscribe = (ids) => ({ op: 'unsubscribe', subscriptionIds: ids.map((id) => u32(id, 'subscription id')) });
export const clientAdvertise = (channels) => ({
  op: 'advertise',
  channels: channels.map((c) => {
    const out = { id: u32(c.id, 'channel id'), topic: c.topic, encoding: JSON_ENCODING, schemaName: c.schemaName ?? c.topic };
    if (c.kind) out.lamp_kind = c.kind;
    return out;
  }),
});
export const clientUnadvertise = (ids) => ({ op: 'unadvertise', channelIds: ids.map((id) => u32(id, 'channel id')) });

// A text frame as an object, or a WireError saying what is wrong (never a throw of anything else).
export function parseText(text) {
  let value;
  try { value = JSON.parse(text); } catch { throw new WireError('a text message that is not JSON'); }
  if (!value || typeof value !== 'object' || Array.isArray(value) || typeof value.op !== 'string') throw new WireError('a text message with no op');
  return value;
}

const list = (value, op, field) => {
  if (!Array.isArray(value)) throw new WireError(`${op}: ${field} is not a list`);
  return value;
};
const whole = (value, op, field) => {
  if (!Number.isInteger(value) || value < 0 || value > U32_MAX) throw new WireError(`${op}: ${field} is not a whole number`);
  return value;
};

// A client's text frame, as the bridge reads it (wire.rs client_op): { op: 'subscribe', subscriptions: [[id, channelId]] },
// { op: 'unsubscribe', ids }, { op: 'advertise', channels: [{ id, topic, encoding, kind }] }, { op: 'unadvertise', ids },
// or { op: 'other', name } for an op the bridge does not serve.
export function clientOp(text) {
  const frame = typeof text === 'string' ? parseText(text) : text;
  const { op } = frame;
  switch (op) {
    case 'subscribe':
      return {
        op,
        subscriptions: list(frame.subscriptions, op, 'subscriptions').map((s) => [whole(s?.id, op, 'id'), whole(s?.channelId, op, 'channelId')]),
      };
    case 'unsubscribe':
      return { op, ids: list(frame.subscriptionIds, op, 'subscriptionIds').map((id) => whole(id, op, 'subscriptionIds')) };
    case 'advertise':
      return {
        op,
        channels: list(frame.channels, op, 'channels').map((c) => {
          if (typeof c?.topic !== 'string' || typeof c?.encoding !== 'string') throw new WireError(`${op}: a channel needs topic and encoding`);
          return { id: whole(c.id, op, 'id'), topic: c.topic, encoding: c.encoding, kind: typeof c.lamp_kind === 'string' ? c.lamp_kind : null };
        }),
      };
    case 'unadvertise':
      return { op, ids: list(frame.channelIds, op, 'channelIds').map((id) => whole(id, op, 'channelIds')) };
    default:
      return { op: 'other', name: op };
  }
}

// ------------------------------------------------------------------ binary frames

// Message Data: opcode, subscription id (u32), time in ns since 1970 (u64), payload. `atNs` is a BigInt (or a safe integer).
export function messageData(subscription, atNs, payload) {
  const at = BigInt(atNs);
  if (at < 0n || at > U64_MAX) throw new WireError('message time out of range');
  const body = bytesOf(payload);
  const out = Buffer.alloc(13 + body.length);
  out[0] = MESSAGE_DATA;
  out.writeUInt32LE(u32(subscription, 'subscription id'), 1);
  out.writeBigUInt64LE(at, 5);
  body.copy(out, 13);
  return out;
}

// Service Call Response: opcode, service id, call id, encoding length, encoding, payload (JSON).
export function serviceCallResponse(service, call, payload) {
  const body = bytesOf(payload);
  const out = Buffer.alloc(13 + JSON_ENCODING.length + body.length);
  out[0] = SERVICE_CALL_RESPONSE;
  out.writeUInt32LE(u32(service, 'service id'), 1);
  out.writeUInt32LE(u32(call, 'call id'), 5);
  out.writeUInt32LE(JSON_ENCODING.length, 9);
  out.write(JSON_ENCODING, 13, 'utf8');
  body.copy(out, 13 + JSON_ENCODING.length);
  return out;
}

// Client Message Data: opcode, channel id, payload.
export function clientMessageData(channel, payload) {
  const body = bytesOf(payload);
  const out = Buffer.alloc(5 + body.length);
  out[0] = CLIENT_MESSAGE_DATA;
  out.writeUInt32LE(u32(channel, 'channel id'), 1);
  body.copy(out, 5);
  return out;
}

// Service Call Request: opcode, service id, call id, encoding length, encoding, payload.
export function serviceCallRequest(service, call, payload, encoding = JSON_ENCODING) {
  const body = bytesOf(payload);
  const name = Buffer.from(encoding, 'utf8');
  const out = Buffer.alloc(13 + name.length + body.length);
  out[0] = SERVICE_CALL_REQUEST;
  out.writeUInt32LE(u32(service, 'service id'), 1);
  out.writeUInt32LE(u32(call, 'call id'), 5);
  out.writeUInt32LE(name.length, 9);
  name.copy(out, 13);
  body.copy(out, 13 + name.length);
  return out;
}

const view = (data) => (Buffer.isBuffer(data) ? data : Buffer.from(data.buffer ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : data));

// A binary frame from a client (wire.rs binary): { kind: 'publish', channel, payload } or { kind: 'call', service, call, encoding, payload };
// cut short anywhere is a WireError, never a read past the end.
export function clientBinary(data) {
  const b = view(data);
  if (b.length === 0) throw new WireError('an empty binary message');
  if (b[0] === CLIENT_MESSAGE_DATA) {
    if (b.length < 5) throw new WireError('a binary message cut short');
    return { kind: 'publish', channel: b.readUInt32LE(1), payload: b.subarray(5) };
  }
  if (b[0] === SERVICE_CALL_REQUEST) {
    if (b.length < 13) throw new WireError('a binary message cut short');
    const length = b.readUInt32LE(9);
    if (b.length - 13 < length) throw new WireError('a service call cut short in its encoding');
    return { kind: 'call', service: b.readUInt32LE(1), call: b.readUInt32LE(5), encoding: b.toString('utf8', 13, 13 + length), payload: b.subarray(13 + length) };
  }
  throw new WireError(`binary opcode ${b[0]} is not one a client sends`);
}

// A binary frame from the server: { kind: 'message', subscription, atNs (BigInt), payload } or
// { kind: 'response', service, call, encoding, payload }.
export function serverBinary(data) {
  const b = view(data);
  if (b.length === 0) throw new WireError('an empty binary message');
  if (b[0] === MESSAGE_DATA) {
    if (b.length < 13) throw new WireError('a binary message cut short');
    return { kind: 'message', subscription: b.readUInt32LE(1), atNs: b.readBigUInt64LE(5), payload: b.subarray(13) };
  }
  if (b[0] === SERVICE_CALL_RESPONSE) {
    if (b.length < 13) throw new WireError('a binary message cut short');
    const length = b.readUInt32LE(9);
    if (b.length - 13 < length) throw new WireError('a service response cut short in its encoding');
    return { kind: 'response', service: b.readUInt32LE(1), call: b.readUInt32LE(5), encoding: b.toString('utf8', 13, 13 + length), payload: b.subarray(13 + length) };
  }
  throw new WireError(`binary opcode ${b[0]} is not one the server sends`);
}
