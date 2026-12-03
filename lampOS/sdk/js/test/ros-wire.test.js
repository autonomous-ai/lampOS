// The Foxglove v1 codec (src/ros/wire.js), against the kit's own wire tests (lampOS/dev/bridge/src/wire.rs): the same bytes and the same
// inputs, so a frame this codec writes is one the kit's bridge reads, and the other way round.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as wire from '../src/ros/wire.js';

test('message data is its opcode, subscription, time and payload, little-endian (wire.rs message_data)', () => {
  const data = wire.messageData(0x0102_0304, 0x1122_3344_5566_7788n, '{}');
  assert.deepEqual([...data], [1, 4, 3, 2, 1, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x7b, 0x7d]);
  const back = wire.serverBinary(data);
  assert.equal(back.kind, 'message');
  assert.equal(back.subscription, 0x0102_0304);
  assert.equal(back.atNs, 0x1122_3344_5566_7788n);
  assert.equal(back.payload.toString(), '{}');
});

test('a service call reads back, and its response names json (wire.rs a_service_call_reads_back)', () => {
  const request = Buffer.concat([Buffer.from([2]), Buffer.from(new Uint32Array([7, 9, 4]).buffer), Buffer.from('json{"a":1}')]);
  assert.deepEqual({ ...wire.clientBinary(request), payload: wire.clientBinary(request).payload.toString() },
    { kind: 'call', service: 7, call: 9, encoding: 'json', payload: '{"a":1}' });
  assert.deepEqual(wire.serviceCallRequest(7, 9, '{"a":1}'), request);
  const response = wire.serviceCallResponse(7, 9, '{}');
  assert.equal(response[0], 3);
  assert.equal(response.readUInt32LE(1), 7);
  assert.equal(response.readUInt32LE(5), 9);
  assert.equal(response.readUInt32LE(9), 4);
  assert.equal(response.subarray(13).toString(), 'json{}');
  const read = wire.serverBinary(response);
  assert.equal(read.kind, 'response');
  assert.equal(read.encoding, 'json');
  assert.equal(read.payload.toString(), '{}');
});

test('cut short anywhere is refused, never read past the end; unknown opcodes are refused', () => {
  const request = wire.serviceCallRequest(7, 9, '{"a":1}');
  for (let end = 0; end < request.length - 7; end += 1) assert.throws(() => wire.clientBinary(request.subarray(0, end)), wire.WireError, `${end}`);
  const message = wire.messageData(1, 2n, 'x');
  for (let end = 0; end < 13; end += 1) assert.throws(() => wire.serverBinary(message.subarray(0, end)), wire.WireError, `${end}`);
  const response = wire.serviceCallResponse(1, 2, '{}');
  for (let end = 0; end < 13 + 4; end += 1) assert.throws(() => wire.serverBinary(response.subarray(0, end)), wire.WireError, `${end}`);
  assert.deepEqual({ ...wire.clientBinary(Buffer.from([1, 5, 0, 0, 0, 0x78])) }, { kind: 'publish', channel: 5, payload: Buffer.from('x') });
  assert.throws(() => wire.clientBinary(Buffer.from([9])), /not one a client sends/);
  assert.throws(() => wire.serverBinary(Buffer.from([9])), /not one the server sends/);
  // An encoding length that runs past the frame is refused, not read.
  const lying = Buffer.from(request);
  lying.writeUInt32LE(0xffff_ffff, 9);
  assert.throws(() => wire.clientBinary(lying), /cut short in its encoding/);
});

test('every service schema is an object at its root, as Foxglove requires (wire.rs)', () => {
  const told = wire.advertiseServices([{ id: 1, name: 'voice/say' }]);
  const service = told.services[0];
  for (const schema of [service.request.schema, service.response.schema, service.requestSchema, service.responseSchema]) {
    assert.equal(JSON.parse(schema).type, 'object');
  }
  assert.equal(service.request.schemaName, 'voice/say/Request');
  assert.equal(service.type, 'voice/say');
});

test('the client ops read as Foxglove writes them (wire.rs the_client_ops_read_as_foxglove_writes_them)', () => {
  assert.deepEqual(wire.clientOp('{"op":"subscribe","subscriptions":[{"id":1,"channelId":4}]}'), { op: 'subscribe', subscriptions: [[1, 4]] });
  assert.deepEqual(wire.clientOp('{"op":"unsubscribe","subscriptionIds":[1,2]}'), { op: 'unsubscribe', ids: [1, 2] });
  assert.deepEqual(
    wire.clientOp('{"op":"advertise","channels":[{"id":3,"topic":"my/topic","encoding":"json","schemaName":"x"}]}'),
    { op: 'advertise', channels: [{ id: 3, topic: 'my/topic', encoding: 'json', kind: null }] },
  );
  assert.deepEqual(wire.clientOp('{"op":"unadvertise","channelIds":[3]}'), { op: 'unadvertise', ids: [3] });
  assert.deepEqual(wire.clientOp('{"op":"getParameters","parameterNames":[]}'), { op: 'other', name: 'getParameters' });
  assert.throws(() => wire.clientOp('nope'), /not JSON/);
  assert.throws(() => wire.clientOp('{"op":"subscribe"}'), /subscriptions is not a list/);
  assert.throws(() => wire.clientOp('{"x":1}'), /no op/);
  assert.throws(() => wire.clientOp('[1]'), /no op/);
  assert.throws(() => wire.clientOp('{"op":"subscribe","subscriptions":[{"id":-1,"channelId":1}]}'), /not a whole number/);
});

test('what the client builds, the server side reads; advertise carries the kind', () => {
  assert.deepEqual(wire.clientOp(wire.subscribe([{ id: 1, channelId: 4 }])), { op: 'subscribe', subscriptions: [[1, 4]] });
  assert.deepEqual(wire.clientOp(wire.unsubscribe([1])), { op: 'unsubscribe', ids: [1] });
  const channel = { id: 3, topic: 'app/x/out', schemaName: 'json', kind: 'latest' };
  assert.deepEqual(wire.clientOp(wire.clientAdvertise([channel])).channels, [{ id: 3, topic: 'app/x/out', encoding: 'json', kind: 'latest' }]);
  assert.deepEqual(wire.clientOp(wire.clientUnadvertise([3])), { op: 'unadvertise', ids: [3] });
  const told = wire.advertise([{ id: 2, topic: 'light/state', schemaName: 'lamp_msgs/Light', kind: 'latest' }]);
  assert.equal(told.channels[0].lamp_kind, 'latest');
  assert.equal(told.channels[0].schemaEncoding, 'jsonschema');
  assert.equal(wire.advertise([{ id: 2, topic: 't', schemaName: 'x' }]).channels[0].lamp_kind, 'unknown');
});

test('serverInfo has the capabilities, json only, and string metadata; status and failure frames', () => {
  const info = wire.serverInfo({ session: 's1', metadata: { bus_root: '/run/x', n: 3 } });
  assert.deepEqual(info.capabilities, ['clientPublish', 'services']);
  assert.deepEqual(info.supportedEncodings, ['json']);
  assert.deepEqual(info.metadata, { bus_root: '/run/x', n: '3' });
  assert.equal(info.sessionId, 's1');
  assert.deepEqual(wire.status(wire.STATUS_ERROR, 'no'), { op: 'status', level: 2, message: 'no' });
  assert.deepEqual(wire.serviceCallFailure(4, 5, 'bad'), { op: 'serviceCallFailure', serviceId: 4, callId: 5, message: 'bad' });
  assert.deepEqual(wire.unadvertise([1, 2]), { op: 'unadvertise', channelIds: [1, 2] });
  assert.equal(wire.SUBPROTOCOL, 'foxglove.websocket.v1');
});

test('ids out of u32 range and times out of u64 range are refused when building', () => {
  assert.throws(() => wire.messageData(-1, 0n, ''), /not a u32/);
  assert.throws(() => wire.messageData(2 ** 32, 0n, ''), /not a u32/);
  assert.throws(() => wire.messageData(1, -1n, ''), /out of range/);
  assert.throws(() => wire.subscribe([{ id: 1.5, channelId: 1 }]), /not a u32/);
});
