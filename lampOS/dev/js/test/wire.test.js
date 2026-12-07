// The Foxglove frames, byte for byte as dev/reference/wire.md gives them.
import { test } from "node:test";
import assert from "node:assert/strict";

import * as wire from "../src/wire.js";

const utf8 = new TextEncoder();

test("a service call request is opcode 2, the ids and the encoding's length, little-endian", () => {
  const frame = wire.serviceCallRequest(6, 0x01020304, "json", utf8.encode('{"text":"Hello"}'));
  assert.deepEqual([...frame.subarray(0, 17)], [2, 6, 0, 0, 0, 4, 3, 2, 1, 4, 0, 0, 0, ...utf8.encode("json")]);
  assert.equal(new TextDecoder().decode(frame.subarray(17)), '{"text":"Hello"}');
});

test("a client message is opcode 1 and the channel id, then the payload", () => {
  const frame = wire.clientMessageData(258, utf8.encode("{}"));
  assert.deepEqual([...frame], [1, 2, 1, 0, 0, ...utf8.encode("{}")]);
});

test("a message data frame gives its subscription, a BigInt time and the JSON from byte 13", () => {
  const frame = new Uint8Array(13 + 2);
  const view = new DataView(frame.buffer);
  view.setUint8(0, wire.MESSAGE_DATA);
  view.setUint32(1, 7, true);
  view.setBigUint64(5, 1765100000123456789n, true);
  frame.set(utf8.encode("{}"), 13);
  const got = wire.messageData(frame.buffer);
  assert.equal(got.subscription, 7);
  assert.equal(got.at, 1765100000123456789n);
  assert.equal(new TextDecoder().decode(got.payload), "{}");
});

test("a service call response round-trips with the request's layout and opcode 3", () => {
  const frame = wire.serviceCallRequest(9, 42, "json", utf8.encode('{"ok":true}'));
  frame[0] = wire.SERVICE_CALL_RESPONSE;
  const got = wire.serviceCallResponse(frame);
  assert.deepEqual({ ...got, payload: new TextDecoder().decode(got.payload) },
    { service: 9, call: 42, encoding: "json", payload: '{"ok":true}' });
});

test("a view into a larger buffer is read where it starts", () => {
  const inner = wire.serviceCallRequest(1, 2, "json", utf8.encode("[]"));
  const outer = new Uint8Array(inner.length + 8);
  outer.set(inner, 8);
  assert.equal(wire.serviceCallResponse(outer.subarray(8)).call, 2);
});

test("a time frame gives the server's time", () => {
  const frame = new Uint8Array(9);
  new DataView(frame.buffer).setBigUint64(1, 5n, true);
  frame[0] = wire.TIME;
  assert.equal(wire.serverTime(frame), 5n);
});

test("a frame too short for its kind is refused, saying how short", () => {
  assert.throws(() => wire.messageData(new Uint8Array(12)), /message data frame of 12 bytes is too short: at least 13/);
  assert.throws(() => wire.serverTime(new Uint8Array(3)), /time frame of 3 bytes/);
  const cut = wire.serviceCallRequest(1, 1, "json", new Uint8Array());
  assert.throws(() => wire.serviceCallResponse(cut.subarray(0, 15)), /service call response frame of 15 bytes is too short: at least 17/);
});

test("the subprotocol is Foxglove's v1", () => {
  assert.equal(wire.SUBPROTOCOL, "foxglove.websocket.v1");
});
