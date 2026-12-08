// Foxglove WebSocket protocol v1 framing, as the spec gives it:
// https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md
// The JavaScript twin of the Python library's wire.py; the lamp's page on it is
// dev/reference/wire.md.
//
// Text messages are JSON objects with an "op". Binary messages begin with a one-byte opcode, and
// every integer in them is little-endian.

export const SUBPROTOCOL = "foxglove.websocket.v1";

// Binary opcodes the server sends.
export const MESSAGE_DATA = 0x01;
export const TIME = 0x02;
export const SERVICE_CALL_RESPONSE = 0x03;
export const FETCH_ASSET_RESPONSE = 0x04;

// Binary opcodes the client sends.
export const CLIENT_MESSAGE_DATA = 0x01;
export const SERVICE_CALL_REQUEST = 0x02;

const MESSAGE_DATA_SIZE = 13; // opcode, subscription id (u32), receive time in ns (u64)
const TIME_SIZE = 9; // opcode, server time in ns (u64)
const SERVICE_CALL_SIZE = 13; // opcode, service id, call id, encoding length (u32 each)
const CLIENT_MESSAGE_DATA_SIZE = 5; // opcode, channel id (u32)

const utf8 = new TextEncoder();
const text = new TextDecoder("utf-8", { fatal: true });

/** A Client Message Data frame: one message on a channel this client advertised. */
export function clientMessageData(channelId, payload) {
  const frame = new Uint8Array(CLIENT_MESSAGE_DATA_SIZE + payload.length);
  const view = new DataView(frame.buffer);
  view.setUint8(0, CLIENT_MESSAGE_DATA);
  view.setUint32(1, channelId, true);
  frame.set(payload, CLIENT_MESSAGE_DATA_SIZE);
  return frame;
}

/** A Service Call Request frame. */
export function serviceCallRequest(serviceId, callId, encoding, payload) {
  const name = utf8.encode(encoding);
  const frame = new Uint8Array(SERVICE_CALL_SIZE + name.length + payload.length);
  const view = new DataView(frame.buffer);
  view.setUint8(0, SERVICE_CALL_REQUEST);
  view.setUint32(1, serviceId, true);
  view.setUint32(5, callId, true);
  view.setUint32(9, name.length, true);
  frame.set(name, SERVICE_CALL_SIZE);
  frame.set(payload, SERVICE_CALL_SIZE + name.length);
  return frame;
}

/** A Message Data frame: {subscription, at (ns, a BigInt), payload}. */
export function messageData(data) {
  const bytes = asBytes(data);
  need(bytes, MESSAGE_DATA_SIZE, "message data");
  const view = viewOf(bytes);
  return {
    subscription: view.getUint32(1, true),
    at: view.getBigUint64(5, true),
    payload: bytes.subarray(MESSAGE_DATA_SIZE),
  };
}

/** A Time frame: the server's time in ns, a BigInt. */
export function serverTime(data) {
  const bytes = asBytes(data);
  need(bytes, TIME_SIZE, "time");
  return viewOf(bytes).getBigUint64(1, true);
}

/** A Service Call Response frame: {service, call, encoding, payload}. */
export function serviceCallResponse(data) {
  const bytes = asBytes(data);
  need(bytes, SERVICE_CALL_SIZE, "service call response");
  const view = viewOf(bytes);
  const length = view.getUint32(9, true);
  const end = SERVICE_CALL_SIZE + length;
  need(bytes, end, "service call response");
  return {
    service: view.getUint32(1, true),
    call: view.getUint32(5, true),
    encoding: text.decode(bytes.subarray(SERVICE_CALL_SIZE, end)),
    payload: bytes.subarray(end),
  };
}

/** The opcode of a binary frame, or undefined for an empty one. */
export function opcode(data) {
  const bytes = asBytes(data);
  return bytes.length ? bytes[0] : undefined;
}

function asBytes(data) {
  if (data instanceof Uint8Array) return data;
  if (data instanceof ArrayBuffer) return new Uint8Array(data);
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  throw new TypeError(`a binary frame is bytes, not ${typeof data}`);
}

function viewOf(bytes) {
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}

function need(bytes, size, what) {
  if (bytes.length < size) {
    throw new RangeError(`a ${what} frame of ${bytes.length} bytes is too short: at least ${size}`);
  }
}
