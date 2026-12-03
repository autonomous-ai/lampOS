// A kit-style bus bridge for the fake lamp (testing.js): after a paired `hello` and op `ros`, the connection speaks Foxglove v1
// (wire.js): the lamp's topics (each with a kept value if it is a `latest` topic), its services, a client's own topics. Stands in
// for the kit's test bridge (lampOS/dev/python/src/lamp/testing.py) so a program and its tests need no lamp.
//
//   const fake = await FakeLamp.start();
//   fake.ros.publish('room/presence', { people: 1 });            // as the lamp's own part would
//   fake.ros.service('voice/say', (request) => ({ outcome: 'spoken' }));
//   fake.ros.calls('voice/say')                                     // what was called, oldest first
//
// Rules a real door keeps and this fake keeps too: a client may advertise and publish only under its own `app/<client id>/` or `demo/`
// (seen: demo/ by every connection, app/<id>/ by its pairing only; 16384 bytes a message), and on a COMMAND topic
// (`command(topic, handler)`: `light/request`, which the fake lamp routes to its light op): a command is never put on the bus nor listed, its
// handler answers null (taken) or a refusal, said to the client as an error `status` while the connection stays; anything else is refused
// with an error `status`, never published; a subscribe to a channel that does not exist is refused with `status`; a
// service that is not offered fails with `serviceCallFailure`.
import * as wire from './wire.js';

// The lamp's topics as the Python fake has them (lampos.ros.testing: the room, the body, the ring, the voice, the tasks): name -> [schemaName,
// kind, first kept value (null: none yet)]. A smaller set than a lamp's (docs/ros-door.md lists them all): `ros.topics()` says which.
const STAND = { name: ['base_yaw', 'shoulder', 'elbow', 'head_roll', 'head_pitch'], position: [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393], velocity: [], effort: [], commanded: [] };
export const LIMITS = Object.freeze({
  joints: [
    { name: 'base_yaw', min: 1564, max: 2524, home: 2044 },
    { name: 'shoulder', min: 1628, max: 3061, folded: 2048, stand: 2641 },
    { name: 'elbow', min: 1628, max: 2999, folded: 2048, stand: 2579 },
    { name: 'head_roll', min: 2046, max: 2048, home: 2047 },
    { name: 'head_pitch', min: 1864, max: 2029, home: 2014 },
  ],
  speed: 300.0, acceleration: 1800.0, force: 600, heat_stop: 69, stands: true,
});
export const BASE_LIGHT = Object.freeze({ on: true, colour: 'orange', level: 2 });
export const DEFAULT_TOPICS = Object.freeze({
  'room/presence': ['lamp_msgs/RoomPresence', 'latest', { someone: true, nobody_s: 0, by: 'face' }],
  'body/joint_states': ['lamp_msgs/JointState', 'latest', STAND],
  'body/limits': ['lamp_msgs/BodyLimits', 'latest', LIMITS],
  'body/gesture': ['lamp_msgs/BodyGesture', 'event', null],
  'expression/state': ['lamp_msgs/ExpressionState', 'latest', {
    stamp: { clock_id: 'boot-1203', at_us: 5_000_000_000, seq: 1 }, enabled: true, behaviours: ['breathing'], missing: [], warnings: [], body: true, light: true, asleep: false,
  }],
  'expression/sleep_claim': ['lamp_msgs/ExpressionSleepClaim', 'latest', { skill: 'night-sleep', on: true }],
  'air/state': ['lamp_msgs/AirState', 'latest', { co2_ppm: 612 }],
  'light/state': ['lamp_msgs/Light', 'latest', BASE_LIGHT],
  'light/drawn': ['lamp_msgs/Light', 'latest', BASE_LIGHT],
  'light/reached': ['lamp_msgs/LightReached', 'event', null],
  'light/outranked': ['lamp_msgs/LightOutranked', 'event', null],
  'voice/heard': ['lamp_msgs/Speech', 'event', null],
  'voice/said': ['lamp_msgs/Speech', 'event', null],
  'voice/state': ['lamp_msgs/VoiceState', 'latest', { state: 'idle' }],
  'tasks/status': ['lamp_msgs/TaskStatus', 'latest', { store_id: '0123456789abcdef0123456789abcdef', run: 1, tasks: [] }],
});

export const DEFAULT_SERVICES = Object.freeze(['dev/echo', 'voice/say', 'body/mood', 'body/gaze', 'light/request', 'think/fast', 'think/slow']);

// `light/request` as a service, read as the door's own parser reads it (crates/control/src/ros/services.rs, `light_op`): `light`
// `{ on, colour, level }` (and `pattern`), or `pixels` / `rgb`; the answer is `{ sent: true }`. What the door cannot read fails the call with
// its own words: the flat `{ colour, level }` among them (the Reviewer's HOLD on #9546: a fake that took it let a fake-only run pass a call
// the lamp refuses), an off light, a light with no colour.
function lightRequest(request) {
  if (!request || typeof request !== 'object' || Array.isArray(request)) throw new Error('a light request is a JSON object');
  if ('pixels' in request) {
    const pixel = (each) => Array.isArray(each) && each.length === 3 && each.every((part) => Number.isInteger(part) && part >= 0 && part <= 255);
    if (!Array.isArray(request.pixels) || !request.pixels.every(pixel)) throw new Error('pixels are lists of [r, g, b] of 0 to 255');
    return { sent: true };
  }
  if ('rgb' in request) return { sent: true };
  const light = request.light;
  if (!light || typeof light !== 'object' || Array.isArray(light)) throw new Error('light is {on, colour, level}');
  if (light.on === false) throw new Error('a light is asked for with a colour and a level, and lapses by itself');
  if (typeof light.colour !== 'string') throw new Error('light.colour is one of the ten colours');
  return { sent: true };
}

// Programs' own topics (docs/ros-door.md, "Writing", and the door's rule for them, nine's, 3 Dec): `demo/...` is every bus connection's,
// `app/<client id>/...` only its own pairing's; names are tokens `[a-z][a-z0-9_]{0,31}` joined by `/`, 96 bytes at most.
const TOKEN = '[a-z][a-z0-9_]{0,31}';
const MOST_TOPIC_BYTES = 96;
export const MOST_PROGRAM_MESSAGE_BYTES = 16384;   // a client's message on demo/ or app/<id>/ (lead's guard 9)
const FIRST_PROGRAM_CHANNEL = 1000;                 // programs' topics' channel ids, from 1000 up (point 7)
const PROGRAM_SCHEMA = 'ros/Json';                  // what a program's topic is advertised as (point 3): never the client's own schemaName
const isProgramTopic = (topic) => topic.startsWith('demo/') || topic.startsWith('app/');
// Who sees `topic`: a lamp topic and demo/ every connection; app/<id>/ only pairing <id> (point 1).
const seenBy = (client, topic) => !topic.startsWith('app/') || (client !== null && topic.split('/')[1] === client);
const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const mayWrite = (client, topic) => Buffer.byteLength(topic) <= MOST_TOPIC_BYTES
  && new RegExp(`^(${client === null ? 'demo' : `app/${escape(client)}|demo`})(/${TOKEN})+$`).test(topic);
const nowNs = () => BigInt(Date.now()) * 1_000_000n;

export class RosBridge {
  // `streams`: { topic: hz }, topics the lamp's own part says that often (`{ 'body/joint_states': 20 }`): what a rate probe measures.
  // `offerServices` false: no advertiseServices frame at all (a door before nine's change, with no service granted); a test sends it later with
  // offerServices(). An empty `services` list is still offered, as an empty frame.
  constructor({ topics = DEFAULT_TOPICS, services = DEFAULT_SERVICES, streams = {}, offerServices = true } = {}) {
    this.timers = [];
    this.offering = offerServices;
    this.channels = new Map();   // topic -> { id, topic, schemaName, kind, kept }
    this.nextChannel = 1;
    this.nextProgramChannel = FIRST_PROGRAM_CHANNEL;
    this.handlers = new Map();   // service name -> { id, handler }
    this.nextService = 1;
    this.sessions = new Map();   // ws -> { client: pairing id | null, subs: Map<subId, topic>, own: Map<channelId, topic> }
    this.published = [];         // what clients published: { topic, message }
    this.called = [];            // { name, request }
    this.commands = new Map();   // topic -> (message, { ws }) => null | 'why not'
    for (const [topic, [schemaName, kind, kept]] of Object.entries(topics)) this.addTopic(topic, schemaName, kind, kept);
    for (const name of services) this.service(name, this.defaultService(name));
    for (const [topic, hz] of Object.entries(streams)) this.stream(topic, hz);
  }

  // What a service answers until a test gives it another: the Python fake's: a say is `spoken`, a gesture or move is `sent` and the body
  // says it began and was over on body/gesture, an echo is its request.
  defaultService(name) {
    if (name === 'dev/echo') return (request) => request;
    if (name === 'voice/say') return () => ({ outcome: 'spoken' });
    if (name === 'body/mood') {
      return (request) => {
        const played = request.gesture ?? request.move?.name;
        if (played && this.channels.has('body/gesture')) {
          const say = (state) => this.publish('body/gesture', { name: played, state });
          const timer = setTimeout(() => { this.publish('body/gesture', { name: 'idle', state: 'began' }); say('began'); const over = setTimeout(() => say('over'), 20); over.unref(); }, 10);
          timer.unref();
        }
        return { sent: true };
      };
    }
    if (name === 'light/request') return lightRequest;
    return () => ({});
  }

  // Says a little different message on `topic` `hz` times a second, until close().
  stream(topic, hz) {
    let n = 0;
    const timer = setInterval(() => { n += 1; this.publish(topic, { name: ['base_yaw'], position: [Math.sin(n / 10)], n }); }, 1000 / hz);
    timer.unref();
    this.timers.push(timer);
  }

  close() { for (const timer of this.timers.splice(0)) clearInterval(timer); }

  addTopic(topic, schemaName = 'json', kind = 'event', kept = null) {
    const known = this.channels.get(topic);
    if (known) {
      if (kept !== null) known.kept = kept;       // a test says what the topic keeps: that is what it keeps
      return known;
    }
    const program = isProgramTopic(topic);
    const channel = { id: program ? this.nextProgramChannel : this.nextChannel, topic, schemaName: program && schemaName === 'json' ? PROGRAM_SCHEMA : schemaName, kind, kept };
    if (program) this.nextProgramChannel += 1; else this.nextChannel += 1;
    this.channels.set(topic, channel);
    this.tell(topic, wire.advertise([channel]));
    return channel;
  }

  // `frame` to every connection that sees `topic`.
  tell(topic, frame) {
    for (const [ws, session] of this.sessions) if (seenBy(session.client, topic)) this.send(ws, frame);
  }

  // A program's topic whose kept value has expired: it goes too if no connection advertises it any more (point 2).
  expire(topic) {
    const channel = this.channels.get(topic);
    if (!channel) return;
    channel.kept = null;
    this.release(topic);
  }

  // A program's topic stays listed while a connection advertises it, or a latest one keeps a value (point 2); else it goes.
  release(topic) {
    const channel = this.channels.get(topic);
    if (!channel || !isProgramTopic(topic)) return;
    const advertised = [...this.sessions.values()].some((session) => [...session.own.values()].includes(topic));
    if (!advertised && !(channel.kind === 'latest' && channel.kept !== null)) this.removeTopic(topic);
  }

  // The lamp has no such topic any more: told to every connection (a test of a lamp without a body, a clock...).
  removeTopic(topic) {
    const channel = this.channels.get(topic);
    if (!channel) return;
    this.channels.delete(topic);
    this.tell(topic, wire.unadvertise([channel.id]));
    for (const session of this.sessions.values()) for (const [id, name] of session.subs) if (name === topic) session.subs.delete(id);
  }

  // A command topic: a client may advertise and publish on it; nothing is listed or kept, and each message goes to `handler` (null: taken,
  // else why it is refused).
  command(topic, handler) { this.commands.set(topic, handler); }

  // Offers a service; `handler(request)` returns the reply (an object) or throws (the caller gets `serviceCallFailure` with the message).
  service(name, handler) {
    const known = this.handlers.get(name);
    if (known) { known.handler = handler; return; }
    const entry = { id: this.nextService, name, handler };
    this.nextService += 1;
    this.handlers.set(name, entry);
    for (const ws of this.sessions.keys()) this.send(ws, wire.advertiseServices([entry]));
  }

  // The lamp's own part says `message` on `topic`: kept if the topic is a `latest` one, told to every subscriber.
  publish(topic, message) {
    const channel = this.addTopic(topic);
    if (channel.kind === 'latest') channel.kept = message;
    const at = nowNs();
    const payload = JSON.stringify(message);
    for (const [ws, session] of this.sessions) {
      for (const [id, name] of session.subs) if (name === topic) ws.send(wire.messageData(id, at, payload));
    }
  }

  // The requests a service took, oldest first.
  calls(name) { return this.called.filter((call) => call.name === name).map((call) => call.request); }
  // What clients published on `topic`, oldest first.
  heard(topic) { return this.published.filter((one) => one.topic === topic).map((one) => one.message); }

  send(ws, frame) { ws.send(JSON.stringify(frame)); }
  status(ws, level, message) { this.send(ws, wire.status(level, message)); }

  // The connection has switched (`ros` op answered): tell it what the lamp has.
  // `client`: the pairing's id (an app's or the agent's too), which says what `app/<id>/` it sees and may write.
  attach(ws, { client = null } = {}) {
    this.sessions.set(ws, { client, subs: new Map(), own: new Map() });
    this.send(ws, wire.serverInfo({ name: 'fake lamp-bridge (sdk js testing.js)', session: `fake-${this.sessions.size}`, metadata: { bus_root: '/fake' } }));
    this.send(ws, wire.advertise([...this.channels.values()].filter((channel) => seenBy(client, channel.topic))));
    if (this.offering) this.send(ws, wire.advertiseServices([...this.handlers.values()]));
  }

  // Every service now, to every connection (from here on each new connection is told them too).
  offerServices() {
    this.offering = true;
    for (const ws of this.sessions.keys()) this.send(ws, wire.advertiseServices([...this.handlers.values()]));
  }

  // The connection ended: its topics go with it, unless another connection advertises them or a latest one keeps a value.
  detach(ws) {
    const session = this.sessions.get(ws);
    this.sessions.delete(ws);
    for (const topic of new Set(session?.own.values() ?? [])) this.release(topic);
  }

  has(ws) { return this.sessions.has(ws); }

  message(ws, data, isBinary) {
    try {
      if (isBinary) this.binary(ws, wire.clientBinary(data));
      else this.text(ws, wire.clientOp(data.toString()));
    } catch (error) {
      if (!(error instanceof wire.WireError)) throw error;
      this.status(ws, wire.STATUS_ERROR, error.message);
    }
  }

  text(ws, op) {
    const session = this.sessions.get(ws);
    if (op.op === 'subscribe') {
      const byId = new Map([...this.channels.values()].map((channel) => [channel.id, channel]));
      for (const [id, channelId] of op.subscriptions) {
        const channel = byId.get(channelId);
        if (!channel || !seenBy(session.client, channel.topic)) { this.status(ws, wire.STATUS_ERROR, `there is no channel ${channelId}`); continue; }
        session.subs.set(id, channel.topic);
        // A `latest` topic's kept value comes first, at once; an event topic has none.
        if (channel.kind === 'latest' && channel.kept !== null) ws.send(wire.messageData(id, nowNs(), JSON.stringify(channel.kept)));
      }
    } else if (op.op === 'unsubscribe') {
      for (const id of op.ids) session.subs.delete(id);
    } else if (op.op === 'advertise') {
      for (const channel of op.channels) {
        if (channel.encoding !== 'json') { this.status(ws, wire.STATUS_ERROR, `channel ${channel.id}: only json is taken, not ${channel.encoding}`); continue; }
        if (!this.commands.has(channel.topic) && !mayWrite(session.client, channel.topic)) {
          const own = session.client === null ? 'demo/' : `app/${session.client}/ or demo/`;
          this.status(ws, wire.STATUS_ERROR, `${channel.topic}: a client may publish only under ${own} (names a-z, 0-9 and _, 96 bytes at most)`);
          continue;
        }
        if (session.own.has(channel.id)) { this.status(ws, wire.STATUS_ERROR, `channel ${channel.id} is advertised already`); continue; }
        session.own.set(channel.id, channel.topic);
        // Its kind is the bus's if it has one, else the first advertiser's (none said: event); its type ros/Json (point 3). Told at once (point 4).
        if (!this.commands.has(channel.topic)) this.addTopic(channel.topic, PROGRAM_SCHEMA, channel.kind === 'latest' ? 'latest' : 'event');
      }
    } else if (op.op === 'unadvertise') {
      for (const id of op.ids) {
        const topic = session.own.get(id);
        session.own.delete(id);
        if (topic) this.release(topic);
      }
    } else {
      this.status(ws, wire.STATUS_WARNING, `${op.name}: not served by this bridge`);
    }
  }

  binary(ws, frame) {
    const session = this.sessions.get(ws);
    if (frame.kind === 'publish') {
      const topic = session.own.get(frame.channel);
      if (!topic) { this.status(ws, wire.STATUS_ERROR, `channel ${frame.channel} was not advertised`); return; }
      if (isProgramTopic(topic) && frame.payload.length > MOST_PROGRAM_MESSAGE_BYTES) {
        // The door's own words (publish.rs, Refused::TooBig): they name no topic, so a client cannot tell which message by its text.
        this.status(ws, wire.STATUS_ERROR, `a message of ${frame.payload.length} bytes: ${MOST_PROGRAM_MESSAGE_BYTES} at most`);
        return;
      }
      let message;
      try { message = JSON.parse(frame.payload.toString()); } catch { this.status(ws, wire.STATUS_ERROR, `a message on ${topic} is not JSON`); return; }
      this.published.push({ topic, message });
      const command = this.commands.get(topic);
      if (command) {
        const why = command(message, { ws });
        if (why) this.status(ws, wire.STATUS_ERROR, `${topic}: ${why}`);
        return;
      }
      this.publish(topic, message);
      return;
    }
    const entry = [...this.handlers.values()].find((one) => one.id === frame.service);
    if (!entry) { ws.send(JSON.stringify(wire.serviceCallFailure(frame.service, frame.call, `there is no service ${frame.service}`))); return; }
    let request;
    try { request = JSON.parse(frame.payload.toString() || '{}'); } catch { ws.send(JSON.stringify(wire.serviceCallFailure(entry.id, frame.call, `${entry.name}: the request is not JSON`))); return; }
    this.called.push({ name: entry.name, request });
    Promise.resolve().then(() => entry.handler(request)).then(
      (reply) => ws.send(wire.serviceCallResponse(entry.id, frame.call, JSON.stringify(reply ?? {}))),
      (error) => ws.send(JSON.stringify(wire.serviceCallFailure(entry.id, frame.call, error?.message ?? String(error)))),
    );
  }
}
