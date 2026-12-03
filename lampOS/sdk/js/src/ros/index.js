// `lampos/ros`: the lamp's bus as the kit's Python library gives it, for JavaScript.
//
//   import { connect } from 'lampos/ros';
//   const ros = await connect();                       // this computer's pairing, as `Lamp.connect()`
//   console.log(ros.topics(), ros.services());
//   for await (const presence of await ros.listen('room/presence')) { ... }
//   await ros.call('voice/say', { text: 'Hello' });
//   ros.publish('app/mine/count', { n: 1 }, { latest: true }); await ros.flush();
//   await ros.close();
import { Lamp } from '../client.js';
import { Keyring } from '../keys.js';
import { choose } from './door.js';
import { fromReply } from '../errors.js';
import { Ros } from './client.js';
import { lightMethods } from './light.js';
import { moveMethods } from './move.js';
import { thinkMethods } from './think.js';

// The kit's high-level calls, each in its own file as methods of `Ros` (their `this` is the connection).
Object.assign(Ros.prototype, lightMethods, moveMethods, thinkMethods);

export { choose } from './door.js';
export * from './errors.js';
export * from './light.js';
export * from './move.js';
export * from './think.js';
export { Ros, Listener, Subscription, topicProblem } from './client.js';
export * as wire from './wire.js';

// Connects as `Lamp.connect(lamp, options)` does (the pairing hello), then switches the connection to the bus with op `ros`. With `lamp`
// an already connected `Lamp`, its connection is the one switched: it can no longer be used for control requests.
export async function connect(lamp, options = {}) {
  // `timing`, an object the call fills (performance.now() ms): start (before the socket opens), hello (the pairing's hello answered),
  // rosSent, rosOk (the lamp's ok of `ros`) and serverInfo (the first serverInfo frame received): for a latency probe.
  const { timeout = 5000, timing = null, ...rest } = options;
  if (timing) timing.start = performance.now();
  let connection = lamp;
  if (!(lamp instanceof Lamp)) {
    // `lamp` is a pairing's id, a kept host or an address, or nothing (then `LAMP`, else the only pairing): see door.js.
    const keyring = rest.keyring ?? new Keyring();
    const [pairing, address] = choose(keyring, lamp ?? null, rest.host ?? null);
    connection = await Lamp.connect(pairing ? pairing.lamp : lamp, { ...rest, keyring, host: address ?? undefined });
  }
  if (timing) timing.hello = performance.now();
  const { ws } = connection;
  ws.removeAllListeners('message');
  const id = connection.nextId;
  connection.nextId += 1;
  // Every frame after the answer (serverInfo, the channels) is held until the bus layer is attached: none is lost between.
  const held = [];
  const hold = (data, isBinary) => {
    if (timing && timing.serverInfo === undefined && !isBinary && data.toString().includes('"serverInfo"')) timing.serverInfo = performance.now();
    held.push([data, isBinary]);
  };
  const answer = new Promise((resolve, reject) => {
    ws.once('close', () => reject(new Error('the connection closed before the lamp answered ros')));
    ws.on('message', (data, isBinary) => {
      if (!isBinary) {
        let frame = null;
        try { frame = JSON.parse(data.toString()); } catch { /* not for this */ }
        if (frame?.re === id) { if (timing) timing.rosOk = performance.now(); resolve(frame); return; }
      }
      hold(data, isBinary);
    });
  });
  if (timing) timing.rosSent = performance.now();
  ws.send(JSON.stringify({ id, op: 'ros' }));
  let reply;
  let timer;
  try {
    reply = await Promise.race([answer, new Promise((_, reject) => { timer = setTimeout(() => reject(new Error('the lamp did not answer ros')), timeout); })]);
  } catch (error) { ws.close(); throw error; } finally { clearTimeout(timer); }
  if (!reply.ok) { ws.close(); throw fromReply(reply.error); }
  ws.removeAllListeners('message');
  const ros = new Ros(ws, { lamp: connection });
  for (const [data, isBinary] of held) ros.onMessage(data, isBinary);
  await ros.open(timeout);
  if (timing && timing.serverInfo === undefined) timing.serverInfo = ros.serverInfoAt;
  return ros;
}
