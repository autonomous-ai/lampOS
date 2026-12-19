// The kit's door from JavaScript: one WebSocket to the robot's bridge (ws://<robot>:8765, Foxglove
// WebSocket v1, sdk/reference/wire.md), and by name every topic (latest, listen, subscribe,
// publish) and every service (call), as the Python library's pai.client gives them.
// Node 22 or newer, or a browser: the platform's own WebSocket, no packages.

import { topics as installedNames } from "./bridge_names.js";
import * as wire from "./wire.js";
import { RobotError, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic } from "./errors.js";

const legacyNames = new Map([...installedNames].map(([old, current]) => [current, old]));
const currentName = (name) => installedNames.get(name) ?? name;

export const DEFAULT_PORT = 8765;

// A deploy takes the Python library along, as the Python kit's does (pai/client.py, _library_for):
// when the robot's bridge carries an older physical-ai-sdk, or one of a former name, which gives its
// programs lamp and no pai (build 21233's says lampos-kit 0.1.110). Its files, pai and the
// websockets it runs on, are in pai_library.json, written as the package is packed
// (scripts/pai-library.mjs); without that file, or outside Node, a program goes alone.
const DISTRIBUTION = "physical-ai-sdk";
const FORMER_DISTRIBUTIONS = ["lampos-kit", "lampos", "physical-ai"];
const MOST_APP_BYTES = 5 * 1024 * 1024;
let ownLibrary;

async function readOwnLibrary() {
  if (!globalThis.process?.versions?.node) return null;
  const { readFile } = await import("node:fs/promises");
  try {
    return JSON.parse(await readFile(new URL("./pai_library.json", import.meta.url), "utf8"));
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

// Whether version (as 0.1.23, 0.1.113rc4 or 0.1.113rc5.dev0) is older than than, in PEP 440's order (a
// development build comes before its version); false when either isn't one (client.py _older).
function older(version, than) {
  const parts = (text) => {
    const match = typeof text === "string" && /^(\d+)\.(\d+)\.(\d+)(?:rc(\d+))?(?:\.dev(\d+))?$/.exec(text);
    if (!match) return null;
    const stage = match[4] !== undefined ? [0, +match[4]] : match[5] !== undefined ? [-1, 0] : [1, 0];
    return [+match[1], +match[2], +match[3], ...stage, match[5] === undefined ? 1 : 0, +(match[5] ?? 0)];
  };
  const mine = parts(than), theirs = parts(version);
  if (!mine || !theirs) return false;
  for (let i = 0; i < mine.length; i++) if (theirs[i] !== mine[i]) return theirs[i] < mine[i];
  return false;
}

// An apps/deploy request with this library's files added when the robot's is older or of a former
// name: not for a program with its own pai or websockets folder, nor past 5 MiB in all.
export async function withLibrary(request, metadata = {}) {
  const files = request.files;
  if (files === null || typeof files !== "object" || Array.isArray(files)) return request;
  const named = metadata.library, theirs = metadata.library_version;
  const former = FORMER_DISTRIBUTIONS.includes(named);
  ownLibrary ??= readOwnLibrary();
  const own = await ownLibrary;
  if (!own || !(former || (named === DISTRIBUTION && older(theirs, own.version)))) return request;
  if (Object.keys(files).some((path) => ["pai", "websockets"].includes(path.split("/")[0]))) return request;
  const bytes = (all) => Object.values(all).reduce((sum, data) => sum + (typeof data === "string" ? Buffer.byteLength(data, "base64") : 0), 0);
  if (bytes(files) + bytes(own.files) > MOST_APP_BYTES) return request;
  return { ...request, files: { ...files, ...own.files } };
}

// What a topic a robot's bridge advertises may be named (client.py _ANY_TOPIC).
const ANY_TOPIC = /^[a-z0-9_-]+(\/[a-z0-9_-]+)*$/;
// A bus topic's name, which a program may publish (crates/bus/src/name.rs, client.py topic_problem).
const TOKEN = /^[a-z][a-z0-9_]{0,31}$/;
const FOLDER_NAMES = new Set(["subs", "latest", "pubs", "declaration"]);
const MOST_TOPIC_BYTES = 96;
const TOPIC_RULE = "tokens of [a-z][a-z0-9_]{0,31} joined by /, 96 bytes at most, none of them subs, latest, pubs or declaration";

const utf8 = new TextEncoder();
const text = new TextDecoder();

// Only Node can read this user's selection and ask the local CLI which simulators
// still hold their locks. Browser callers pass a host as before.
async function localRobot() {
  const env = globalThis.process?.env;
  if (!env || !globalThis.process?.versions?.node) return;
  const { readFile } = await import("node:fs/promises");
  const { homedir } = await import("node:os");
  const { join } = await import("node:path");
  try {
    const config = env.XDG_CONFIG_HOME || join(homedir(), ".config");
    return (await readFile(join(config, "pai", "robot"), "utf8")).trim();
  } catch (error) {
    if (error.code !== "ENOENT") return;
  }
  const { execFile } = await import("node:child_process");
  const { promisify } = await import("node:util");
  const args = ["--json", "sim", "status"];
  if (env.PAI_PYTHON) args.unshift("-m", "pai");
  try {
    const { stdout } = await promisify(execFile)(env.PAI_PYTHON || "pai", args, { timeout: 3000 });
    const { running } = JSON.parse(stdout);
    const addresses = new Set(running.map((item) => item.robot));
    if (addresses.size === 1) {
      const [address] = addresses;
      const match = /^127\.0\.0\.1:([0-9]{1,5})$/.exec(address);
      if (match && Number(match[1]) > 0 && Number(match[1]) <= 65535) return address;
    }
  } catch {
    // Missing CLI or unavailable simulator status: keep the usual host prompt.
  }
}

/**
 * Connect to the bridge on the robot at `host` (ws://host:8765), or in Node use ROBOT, the saved robot, then a single local pai sim.
 * A program deployed to a lamp that has not migrated is given its address as LAMP (beside its app's name), read when ROBOT is unset.
 * `host` may carry its own port, as `pai sim` prints it ("127.0.0.1:53817").
 * Resolves once the bridge has said what it serves.
 */
export async function connect(host, { port = DEFAULT_PORT, timeout = 5, onStatus } = {}) {
  if (host !== null && host !== undefined && typeof host !== "string") {
    throw new RobotError(`pai.connect() takes the robot's address first, such as pai.connect("127.0.0.1:8765", { timeout: 5 }), not ${typeName(host)}`);
  }
  checkSeconds(timeout, "timeout", false);
  const env = globalThis.process?.env;
  const where = host ?? (env?.ROBOT?.trim() || ((env?.PAI_APP || env?.LAMP_APP) && env.LAMP?.trim()) || await localRobot());
  if (!where) throw new RobotError("Pass a host to pai.connect() or set ROBOT to the address printed by pai sim");
  const url = robotUrl(where, port);
  const robot = new Robot(url, onStatus);
  await robot._opened(timeout);
  current = robot;
  return robot;
}

/** A timeout is a number of seconds above 0 (null, where allowed, waits for ever): a RangeError otherwise. */
export function checkSeconds(value, what = "timeout", allowNull = true) {
  if (value === null && allowNull) return;
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${what} is a number of seconds above 0${allowNull ? " (or null to wait for ever)" : ""}, not ${String(value)}`);
  }
}

/** The WebSocket address of the robot named `where` ("name", "ip:port", "[::1]:port", ws:// or http:// forms). */
export function robotUrl(where, port = DEFAULT_PORT) {
  const wrong = new RobotError(`${JSON.stringify(where)} is not a robot's address: use a name or an IP, with :port if it has its own`);
  const text = String(where).trim();
  const scheme = /^([a-z][a-z0-9+.-]*):\/\//i.exec(text);
  let protocol = "ws:", authority = text;
  if (scheme) {
    protocol = { ws: "ws:", wss: "wss:", http: "ws:", https: "wss:" }[scheme[1].toLowerCase()];
    authority = text.slice(scheme[0].length).split(/[/?#]/, 1)[0];
    if (!protocol) throw wrong;
  }
  if (!authority || /[\s/?#@\\]/.test(authority)) throw wrong;
  // The port is read from the text: URL drops 80 and 443, which would make them look unsaid.
  let name = authority, number = port;
  // ws:// and wss:// with no port stay on their scheme's own, as in the Python library.
  if (scheme?.[1].toLowerCase() === "ws") number = 80;
  if (scheme?.[1].toLowerCase() === "wss") number = 443;
  if (authority.startsWith("[") || authority.indexOf(":") === authority.lastIndexOf(":")) {
    const said = /:(\d*)$/.exec(authority);
    if (said) {
      name = authority.slice(0, said.index);
      if (said[1]) number = Number(said[1]);
      else if (!scheme) throw wrong;
    }
  } else {
    name = `[${authority}]`; // an IPv6 address with no brackets has no port of its own
  }
  if (!name || !Number.isInteger(number) || !(number > 0 && number < 65536)) throw wrong;
  let url;
  try {
    url = new URL(`ws://${name}`);
  } catch {
    throw wrong;
  }
  if (!url.hostname || url.port) throw wrong;
  return `${protocol}//${url.hostname}:${number}`;
}

// The connection `api`'s entries use: the last one made, as the Python library's module functions do.
let current = null;

/** The connection last made, still open; NotConnected otherwise. */
export function theRobot() {
  if (current === null || current.closed) throw new NotConnected("Connect to your robot with await pai.connect() first");
  return current;
}

/** Why `name` can't be a bus topic a program publishes, in the bus's own words, or null when it can. */
export function topicProblem(name) {
  if (typeof name !== "string") return `a topic is a name such as 'my/topic', not ${typeName(name)}`;
  if (utf8.encode(name).length <= MOST_TOPIC_BYTES && name.split("/").every((part) => TOKEN.test(part) && !FOLDER_NAMES.has(part))) {
    return null;
  }
  const shown = name.slice(0, 48) + (name.length > 48 ? "..." : "");
  return `topic ${JSON.stringify(shown)} is not a topic: ${TOPIC_RULE}`;
}

export class Robot {
  constructor(url, onStatus) {
    this.url = url;
    this.serverInfo = null;
    this._onStatus = onStatus ?? defaultStatus;
    this._channels = new Map(); // the bridge's channel id -> its channel (topic, lamp_kind, ...)
    this._channelOf = new Map(); // topic -> the bridge's channel id
    this._services = new Map(); // the bridge's service id -> its service
    this._serviceOf = new Map(); // name -> the bridge's service id
    this._topics = new Map(); // topic -> {subscription, inboxes: Set, last}
    this._bySubscription = new Map(); // my subscription id -> topic
    this._calls = new Map(); // my call id -> {service, resolve, reject, timer}
    this._publishing = new Map(); // topic -> {channel, latest}
    this._waiters = new Set(); // functions run at each advertise, to wait for a topic
    this._ids = 0;
    this._closed = null; // the error that ended the connection, once it ended
    this._gotServices = false;
    this._ws = new WebSocket(url, wire.SUBPROTOCOL);
    this._ws.binaryType = "arraybuffer";
    this._ws.addEventListener("message", (event) => this._message(event.data));
    this._ws.addEventListener("close", (event) => this._end(new NotConnected(`the connection to ${url} closed${event.reason ? `: ${event.reason}` : ""}`)));
    this._ws.addEventListener("error", () => this._end(new NotConnected(`no connection to ${url}: check ROBOT, then run pai doctor with the same address; for pai sim, keep it running and copy its export ROBOT line`)));
  }

  /** Whether the connection has ended. */
  get closed() {
    return this._closed !== null;
  }

  /** The bridge's topics: [{topic, kind}], sorted by name. */
  topics() {
    this._checkOpen();
    return [...this._channels.values()]
      .map((channel) => ({ topic: channel.topic, kind: channel.lamp_kind ?? "unknown" }))
      .sort((a, b) => a.topic.localeCompare(b.topic));
  }

  /** The bridge's service names, sorted. */
  services() {
    this._checkOpen();
    return [...this._serviceOf.keys()].sort();
  }

  /**
   * The topic's kept value, or null. Only a topic of the bridge's kind `latest` keeps one; an
   * `event` topic keeps nothing: null at once. A topic whose kind the bridge doesn't say answers
   * with what comes first within `timeout` seconds, or null. A topic not there within `timeout`
   * rejects with UnknownTopic.
   */
  async latest(topic, { timeout = 1 } = {}) {
    checkSeconds(timeout, "timeout", false);
    checkTopic(topic);
    topic = currentName(topic);
    this._checkOpen();
    const deadline = Date.now() + timeout * 1000;
    const kind = this._kind(topic);
    if (kind === "event") return null;
    const listened = this._topics.get(topic);
    if (kind === "latest" && listened?.last !== undefined) return listened.last;
    await this._appear(topic, deadline);
    if (this._kind(topic) === "event") return null;
    const inbox = this._attach(topic, 1);
    try {
      return await inbox.take(deadline);
    } catch (error) {
      if (error instanceof Timeout) return null;
      throw error;
    } finally {
      this._detach(inbox);
    }
  }

  /**
   * The messages on `topic`, oldest first, as an async iterator (`for await`); close() it, or
   * `await using` it. A `latest` topic gives its kept value first; an event topic only what comes
   * after. `seconds` ends the listening that long after it began; `timeout` rejects with Timeout
   * when no message comes for that long (none: waits for ever). A topic not advertised yet is
   * waited for: without `timeout` until it comes, warning once of a name near it; with one, up to
   * it, then UnknownTopic. At most `queueSize` messages wait unread; past that the oldest are
   * dropped and counted in `.dropped`.
   */
  listen(topic, { seconds, timeout, queueSize = 100 } = {}) {
    checkTopic(topic);
    topic = currentName(topic);
    this._checkOpen();
    if (seconds !== undefined) checkSeconds(seconds, "seconds", false);
    if (timeout !== undefined) checkSeconds(timeout);
    const until = seconds === undefined ? undefined : Date.now() + seconds * 1000;
    if (timeout === undefined) this._warnNear(topic);
    const inbox = this._attach(topic, queueSize);
    return new Listener(this, topic, inbox, timeout, until);
  }

  /** Call `fn(message)` for each message on `topic`, oldest first. Returns a Subscription; close() it to stop. */
  subscribe(topic, fn, { queueSize = 100 } = {}) {
    if (typeof fn !== "function") throw new TypeError("subscribe() takes a function to call with each message");
    const listener = this.listen(topic, { queueSize });
    const done = (async () => {
      for await (const message of listener) {
        try {
          await fn(message);
        } catch (error) {
          this._onStatus({ level: 2, message: `robot: the function for ${topic} threw: ${error?.stack ?? error}` });
        }
      }
    })().catch(() => {});
    return new Subscription(listener, done);
  }

  /**
   * Send `msg` (any JSON value) on `topic`, as the robot's own programs publish. The name must keep
   * the bus's rule (checked here first: a RangeError otherwise). A topic a program makes is an
   * event; `latest: true` makes it keep its newest message. One connection publishes a topic as
   * one kind. The protocol never confirms a message: one the bridge refuses comes back as a status.
   */
  publish(topic, msg, { latest = false } = {}) {
    const why = topicProblem(topic);
    if (why !== null) throw new RangeError(why);
    topic = currentName(topic);
    const payload = encode(msg, "the message");
    this._checkOpen();
    this._require("clientPublish", "takes no messages from clients");
    let mine = this._publishing.get(topic);
    if (mine !== undefined && mine.latest !== latest) {
      throw new RangeError(`${topic} is published here as ${mine.latest ? "a latest" : "an event"} topic: a connection publishes a topic as one kind`);
    }
    if (mine === undefined) {
      mine = { channel: ++this._ids, latest };
      this._publishing.set(topic, mine);
      const known = this._channels.get(this._channelOf.get(topic));
      this._send({
        op: "advertise",
        channels: [{
          id: mine.channel, topic: known?.wireTopic ?? legacyNames.get(topic) ?? topic, encoding: "json", schemaName: String(known?.schemaName || "json"),
          schemaEncoding: "jsonschema", schema: "{}", ...(latest ? { lamp_kind: "latest" } : {}),
        }],
      });
    }
    this._ws.send(wire.clientMessageData(mine.channel, payload));
  }

  /**
   * Call `service` with `request` (an object) and resolve with its answer. Rejects with
   * UnknownService, ServiceError when the bridge says the call failed, Timeout when no answer
   * comes within `timeout` seconds (null waits for ever), NotConnected when the connection ends first.
   */
  call(service, request = {}, { timeout = 30 } = {}) {
    try {
      checkSeconds(timeout);
    } catch (error) {
      return Promise.reject(error);
    }
    if (request === null || typeof request !== "object" || Array.isArray(request)) {
      return Promise.reject(new TypeError(`a service request is an object, such as {text: "Hello"}, not ${typeName(request)}`));
    }
    if (currentName(service) === "apps/deploy") {
      return withLibrary(request, this.serverInfo?.metadata ?? {}).then((sent) => this._call(service, sent, timeout));
    }
    return this._call(service, request, timeout);
  }

  _call(service, request, timeout) {
    let payload;
    try {
      payload = encode(request, "the request");
      this._checkOpen();
      this._require("services", "offers no services");
    } catch (error) {
      return Promise.reject(error);
    }
    const serviceId = this._serviceOf.get(currentName(service));
    if (serviceId === undefined) {
      return Promise.reject(new UnknownService(unknown("service", service, [...this._serviceOf.keys()], "robot.services()")));
    }
    const encoding = requestEncoding(this._services.get(serviceId));
    if (encoding !== "json") return Promise.reject(new RobotError(`${service} takes ${encoding}; this library speaks JSON`));
    const callId = ++this._ids;
    const asked = new Error(); // where the program made this call, for the error if the connection ends first
    return new Promise((resolve, reject) => {
      const pending = { service, resolve, reject, asked, timer: undefined };
      if (timeout !== null && timeout !== undefined) {
        pending.timer = setTimeout(() => {
          this._calls.delete(callId);
          reject(new Timeout(`${service} gave no answer within ${timeout} s`));
        }, timeout * 1000);
      }
      this._calls.set(callId, pending);
      this._ws.send(wire.serviceCallRequest(serviceId, callId, "json", payload));
    });
  }

  /**
   * Light the robot's ring: `colour` (one of COLOURS) at `level` 1 (the dimmest) to 5, for `seconds`
   * (omitted: until released). Asked on light/request as a skill's claim, until a time on the robot's
   * own clock (read from expression/state); a claim holds 10 s, so a longer light is asked again
   * every 4 s while held, and lapses a few seconds after the program ends. As a skill it gives way
   * to talk. Resolves with a Glow: `.release()` (or `await using`) gives the ring back. RangeError
   * for another colour, level or seconds; ServiceError when the robot says no clock.
   * Unlike the Python kit it does not wait for the ring's word (light/reached), so `shown` is null.
   */
  async light(colour, level, seconds = null, { source = null } = {}) {
    if (!COLOURS.includes(colour)) throw new RangeError(`a colour is one of ${COLOURS.join(", ")}; not ${JSON.stringify(colour)}`);
    if (!Number.isInteger(level) || level < 1 || level > 5) throw new RangeError(`a level is 1 (the dimmest) to 5; not ${String(level)}`);
    if (seconds !== null && !(typeof seconds === "number" && seconds > 0 && Number.isFinite(seconds))) {
      throw new RangeError(`seconds is a number above 0, or null until released; not ${String(seconds)}`);
    }
    if (source !== null) checkSource(source);
    const claimed = claimName(source ?? "skill:pai-js", `#${lightPrefix}-${++lightSequence}`);
    const glow = new Glow(this, { source: claimed, priority: "skill" }, { on: true, colour, level }, seconds);
    await glow._ask();
    return glow;
  }

  /** Close the connection: listeners end (their loop just finishes), calls under way reject with NotConnected. */
  close() {
    if (current === this) current = null;
    if (this._closed === null) {
      this._closedHere = new NotConnected("this connection was closed");
      this._end(this._closedHere);
      try {
        this._ws.close(1000);
      } catch {
        // already closing
      }
    }
  }

  [Symbol.dispose]() {
    this.close();
  }

  async [Symbol.asyncDispose]() {
    this.close();
  }

  // --- the connection ------------------------------------------------------------------------

  _opened(timeout) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        // Say why first: closing would otherwise reject with NotConnected.
        this._ready = undefined;
        reject(new Timeout(`${this.url} did not answer as a robot's bridge within ${timeout} s`));
        this.close();
      }, timeout * 1000);
      this._ready = (error) => {
        clearTimeout(timer);
        this._ready = undefined;
        if (error) reject(error);
        else resolve();
      };
    });
  }

  _readyIfAll() {
    if (!this._ready || !this.serverInfo) return;
    const offersServices = this.serverInfo.capabilities?.includes("services");
    if (!offersServices || this._gotServices) this._ready();
  }

  _message(data) {
    if (typeof data === "string") {
      let message;
      try {
        message = JSON.parse(data);
      } catch {
        return;
      }
      this._op(message);
      return;
    }
    const op = wire.opcode(data);
    if (op === wire.MESSAGE_DATA) {
      const { subscription, payload } = wire.messageData(data);
      const topic = this._bySubscription.get(subscription);
      const listened = topic === undefined ? undefined : this._topics.get(topic);
      if (listened === undefined) return;
      let value;
      try {
        value = JSON.parse(text.decode(payload));
      } catch {
        this._onStatus({ level: 1, message: `robot: a message on ${topic} was not JSON` });
        return;
      }
      listened.last = value;
      for (const inbox of listened.inboxes) inbox.offer(value);
    } else if (op === wire.SERVICE_CALL_RESPONSE) {
      const { call, payload } = wire.serviceCallResponse(data);
      const pending = this._calls.get(call);
      if (pending === undefined) return;
      this._calls.delete(call);
      clearTimeout(pending.timer);
      try {
        pending.resolve(JSON.parse(text.decode(payload)));
      } catch {
        pending.reject(new RobotError(`${pending.service} answered with something that is not JSON`));
      }
    }
  }

  _op(message) {
    switch (message.op) {
      case "serverInfo":
        this.serverInfo = message;
        this._readyIfAll();
        break;
      case "advertise":
        for (const raw of message.channels ?? []) {
          const channel = { ...raw, wireTopic: raw.topic, topic: currentName(raw.topic) };
          const old = this._channelOf.get(channel.topic);
          if (old !== undefined && old !== channel.id) this._channels.delete(old);
          this._channels.set(channel.id, channel);
          this._channelOf.set(channel.topic, channel.id);
          const listened = this._topics.get(channel.topic);
          if (listened !== undefined && listened.inboxes.size) this._subscribeTo(channel.topic, listened);
        }
        for (const waiter of [...this._waiters]) waiter();
        break;
      case "unadvertise":
        for (const id of message.channelIds ?? []) {
          const channel = this._channels.get(id);
          if (channel === undefined) continue;
          this._channels.delete(id);
          if (this._channelOf.get(channel.topic) === id) this._channelOf.delete(channel.topic);
          const listened = this._topics.get(channel.topic);
          if (listened?.subscription !== undefined) {
            this._bySubscription.delete(listened.subscription);
            listened.subscription = undefined; // subscribed again when it is advertised again
          }
        }
        break;
      case "advertiseServices":
        for (const raw of message.services ?? []) {
          const service = { ...raw, name: currentName(raw.name) };
          this._services.set(service.id, service);
          this._serviceOf.set(service.name, service.id);
        }
        this._gotServices = true;
        this._readyIfAll();
        break;
      case "unadvertiseServices":
        for (const id of message.serviceIds ?? []) {
          const service = this._services.get(id);
          if (service === undefined) continue;
          this._services.delete(id);
          if (this._serviceOf.get(service.name) === id) this._serviceOf.delete(service.name);
        }
        break;
      case "serviceCallFailure": {
        const pending = this._calls.get(message.callId);
        if (pending === undefined) break;
        this._calls.delete(message.callId);
        clearTimeout(pending.timer);
        pending.reject(new ServiceError(`${pending.service}: ${message.message}`));
        break;
      }
      case "status":
        this._onStatus({ level: message.level, message: message.message });
        break;
      default:
        break;
    }
  }

  _end(why) {
    if (this._closed !== null) return;
    this._closed = why;
    if (this._ready) this._ready(why);
    for (const pending of this._calls.values()) {
      clearTimeout(pending.timer);
      pending.reject(unanswered(why, pending));
    }
    this._calls.clear();
    for (const listened of this._topics.values()) for (const inbox of listened.inboxes) inbox.end(why);
    for (const waiter of [...this._waiters]) waiter();
  }

  _send(message) {
    this._ws.send(JSON.stringify(message));
  }

  _checkOpen() {
    if (this._closed !== null) throw this._closed;
  }

  _require(capability, what) {
    if (!this.serverInfo?.capabilities?.includes(capability)) throw new RobotError(`this bridge ${what}`);
  }

  _kind(topic) {
    const channel = this._channels.get(this._channelOf.get(topic));
    return channel === undefined ? undefined : channel.lamp_kind ?? "unknown";
  }

  _warnNear(topic) {
    if (this._channelOf.has(topic)) return;
    const near = closeMatches(topic, [...this._channelOf.keys()]);
    if (near.length) {
      this._onStatus({ level: 1, message: `robot: no topic '${topic}' on this robot yet, waiting for it; did you mean ${near.map((n) => `'${n}'`).join(" or ")}?` });
    }
  }

  /** Resolves once `topic` is advertised; rejects with UnknownTopic at `deadline` (ms). */
  _appear(topic, deadline) {
    if (this._channelOf.has(topic)) return Promise.resolve();
    return new Promise((resolve, reject) => {
      const done = () => {
        this._waiters.delete(check);
        clearTimeout(timer);
      };
      const check = () => {
        if (this._closed !== null) {
          done();
          reject(this._closed);
        } else if (this._channelOf.has(topic)) {
          done();
          resolve();
        }
      };
      const timer = setTimeout(() => {
        done();
        reject(new UnknownTopic(unknown("topic", topic, [...this._channelOf.keys()], "robot.topics()")));
      }, Math.max(0, deadline - Date.now()));
      this._waiters.add(check);
    });
  }

  _attach(topic, size) {
    let listened = this._topics.get(topic);
    if (listened === undefined) {
      listened = { subscription: undefined, inboxes: new Set(), last: undefined };
      this._topics.set(topic, listened);
    }
    const inbox = new Inbox(size, this, topic);
    // A latest topic already listened to here gives its kept value at once.
    if (listened.subscription !== undefined && listened.last !== undefined && this._kind(topic) === "latest") inbox.offer(listened.last);
    listened.inboxes.add(inbox);
    if (listened.subscription === undefined && this._channelOf.has(topic)) this._subscribeTo(topic, listened);
    return inbox;
  }

  _subscribeTo(topic, listened) {
    if (listened.subscription !== undefined) {
      this._bySubscription.delete(listened.subscription);
      this._send({ op: "unsubscribe", subscriptionIds: [listened.subscription] });
    }
    const id = ++this._ids;
    listened.subscription = id;
    listened.last = undefined;
    this._bySubscription.set(id, topic);
    this._send({ op: "subscribe", subscriptions: [{ id, channelId: this._channelOf.get(topic) }] });
  }

  _detach(inbox) {
    const listened = this._topics.get(inbox.topic);
    if (listened === undefined || !listened.inboxes.delete(inbox) || listened.inboxes.size) return;
    if (listened.subscription !== undefined) {
      this._bySubscription.delete(listened.subscription);
      if (this._closed === null) this._send({ op: "unsubscribe", subscriptionIds: [listened.subscription] });
    }
    this._topics.delete(inbox.topic);
  }
}

const COLOURS = ["yellow", "red", "green", "blue", "cyan", "purple", "orange", "pink", "white", "warm"];
// Distinguish tabs and processes, then number claims across all their connections.
const lightPrefix = crypto.getRandomValues(new Uint32Array(2)).join("-");
let lightSequence = 0;
const LIGHT_HOLD = 10;
const LIGHT_RENEW = 4;

/** One light asked for with `robot.light()`: `release()` gives the ring back to what it showed. */
export class Glow {
  constructor(robot, claim, light, seconds) {
    this.shown = null;
    this._robot = robot;
    this._claim = claim;
    this._light = light;
    this._ends = seconds === null ? null : Date.now() + seconds * 1000;
    this._done = false;
    this._timer = null;
  }

  async _clock() {
    const state = await this._robot.latest("expression/state", { timeout: 2 });
    const stamp = state?.stamp;
    if (!stamp?.clock_id || !Number.isInteger(stamp.at_us)) {
      throw new ServiceError("light/request needs the robot's clock from expression/state, which it does not say");
    }
    return stamp;
  }

  async _ask() {
    if (this._done) return;
    const left = this._ends === null ? null : (this._ends - Date.now()) / 1000;
    if (left !== null && left <= 0) return this._over();
    const hold = left === null ? LIGHT_HOLD : Math.min(left, LIGHT_HOLD);
    const stamp = await this._clock();
    if (this._done) return; // release() may have run while the clock was pending.
    const claim = { ...this._claim, clock_id: stamp.clock_id, until_us: stamp.at_us + Math.round(hold * 1e6) };
    this._robot.publish("light/request", { claim, light: this._light });
    if (this._timer === null && (left === null || left > hold)) {
      this._timer = setInterval(() => {
        this._ask().catch(() => this._over());
      }, LIGHT_RENEW * 1000);
      this._timer.unref?.();
    }
  }

  _over() {
    this._done = true;
    if (this._timer !== null) clearInterval(this._timer);
    this._timer = null;
  }

  /** Give the ring back: the claim ends now. Nothing once it is over; a robot gone lapses it by itself. */
  async release() {
    if (this._done) return;
    const running = this._ends === null || Date.now() < this._ends;
    this._over();
    if (!running) return;
    try {
      const stamp = await this._clock();
      this._robot.publish("light/request", { claim: { ...this._claim, clock_id: stamp.clock_id, until_us: stamp.at_us }, light: this._light });
    } catch {
      // the robot is gone: what was asked lapses by itself
    }
  }

  async [Symbol.asyncDispose]() {
    await this.release();
  }
}

/** A topic's messages, oldest first: `for await (const message of listener)`. */
export class Listener {
  constructor(robot, topic, inbox, timeout, until) {
    this._robot = robot;
    this.topic = topic;
    this._inbox = inbox;
    this._timeout = timeout;
    this._until = until;
    this._started = Date.now();
  }

  /** How many messages were dropped for want of room. */
  get dropped() {
    return this._inbox.dropped;
  }

  async next() {
    if (this._inbox.closed) return { done: true, value: undefined };
    if (!this._robot._channelOf.has(this.topic) && this._timeout !== undefined) {
      let appearBy = this._started + this._timeout * 1000;
      if (this._until !== undefined) appearBy = Math.min(appearBy, this._until);
      try {
        await this._robot._appear(this.topic, appearBy);
      } catch (error) {
        this.close();
        if (error === this._robot._closedHere) return { done: true, value: undefined };
        throw error;
      }
    }
    const timeoutAt = this._timeout === undefined ? undefined : Date.now() + this._timeout * 1000;
    const deadline = this._until === undefined ? timeoutAt : timeoutAt === undefined ? this._until : Math.min(timeoutAt, this._until);
    try {
      return { done: false, value: await this._inbox.take(deadline) };
    } catch (error) {
      if (error instanceof Timeout && this._until !== undefined && Date.now() >= this._until && (timeoutAt === undefined || this._until <= timeoutAt)) {
        this.close();
        return { done: true, value: undefined };
      }
      if (error instanceof Timeout) {
        this.close();
        throw new Timeout(`no message on ${this.topic} for ${this._timeout} s`);
      }
      if (error === Inbox.CLOSED) return { done: true, value: undefined };
      this.close();
      // The program's own robot.close() ends the loop, as in Python; a connection that was lost throws.
      if (error === this._robot._closedHere) return { done: true, value: undefined };
      throw error;
    }
  }

  async return() {
    this.close();
    return { done: true, value: undefined };
  }

  [Symbol.asyncIterator]() {
    return this;
  }

  close() {
    if (!this._inbox.closed) {
      this._inbox.close();
      this._robot._detach(this._inbox);
    }
  }

  [Symbol.dispose]() {
    this.close();
  }

  async [Symbol.asyncDispose]() {
    this.close();
  }
}

/** A function called with each message of a topic; close() it to stop. */
export class Subscription {
  constructor(listener, done) {
    this._listener = listener;
    this.done = done;
  }

  get dropped() {
    return this._listener.dropped;
  }

  close() {
    this._listener.close();
  }

  [Symbol.dispose]() {
    this.close();
  }

  async [Symbol.asyncDispose]() {
    this.close();
    await this.done;
  }
}

class Inbox {
  static CLOSED = Symbol("closed");

  constructor(size, robot, topic) {
    this.size = size;
    this.topic = topic;
    this.items = [];
    this.dropped = 0;
    this.closed = false;
    this._why = null;
    this._wake = null;
    this._robot = robot;
  }

  offer(item) {
    if (this.closed) return;
    this.items.push(item);
    if (this.items.length > this.size) {
      this.items.shift();
      this.dropped += 1;
      if (this.dropped === 1 && this.size > 1) {
        this._robot._onStatus({ level: 1, message: `robot: messages on ${this.topic} come faster than they are read; the oldest are dropped` });
      }
    }
    this._wake?.();
  }

  end(why) {
    this._why = why;
    this._wake?.();
  }

  close() {
    this.closed = true;
    this._wake?.();
  }

  /** The oldest item; rejects with Timeout at `deadline` (ms), with Inbox.CLOSED once closed. */
  async take(deadline) {
    for (;;) {
      if (this.items.length) return this.items.shift();
      if (this.closed) throw Inbox.CLOSED;
      if (this._why) throw this._why;
      if (deadline !== undefined && Date.now() >= deadline) throw new Timeout("nothing came in time");
      await new Promise((resolve) => {
        const timer = deadline === undefined ? undefined : setTimeout(resolve, Math.max(0, deadline - Date.now()));
        this._wake = () => {
          clearTimeout(timer);
          this._wake = null;
          resolve();
        };
      });
    }
  }
}

/** Why a call under way failed when the connection ended: which one, with the program's own line in the stack. */
function unanswered(why, { service, asked }) {
  const error = new NotConnected(`${why.message} before ${service} answered`, { cause: why });
  error.stack = [`${error.name}: ${error.message}`, ...String(asked.stack).split("\n").slice(1)].join("\n");
  return error;
}

function checkTopic(name) {
  if (typeof name !== "string") throw new TypeError(`a topic is a name such as 'room/presence', not ${typeName(name)}`);
  if (!ANY_TOPIC.test(name)) {
    throw new RangeError(`no topic can be named ${JSON.stringify(name)}: a topic's name is words of a-z, 0-9, _ and -, joined by /, such as 'room/presence'`);
  }
}

function encode(value, what) {
  let json;
  try {
    json = JSON.stringify(value);
  } catch (error) {
    throw new TypeError(`${what} is not JSON: ${error.message}`);
  }
  if (json === undefined) throw new TypeError(`${what} is not JSON: ${typeName(value)}`);
  return utf8.encode(json);
}

function requestEncoding(service) {
  return service?.request?.encoding ?? service?.requestEncoding ?? "json";
}

function unknown(kind, name, names, where) {
  const near = closeMatches(name, names);
  return `no ${kind} ${JSON.stringify(name)} on this robot${near.length ? `; did you mean ${near.map((n) => JSON.stringify(n)).join(" or ")}?` : ""} (all of them: ${where})`;
}

/** Up to three names near `name`, nearest first, as Python's difflib.get_close_matches(cutoff=0.6) would pick. */
function closeMatches(name, names) {
  return names
    .map((other) => [similarity(name, other), other])
    .filter(([ratio]) => ratio >= 0.6)
    .sort((a, b) => b[0] - a[0] || a[1].localeCompare(b[1]))
    .slice(0, 3)
    .map(([, other]) => other);
}

// difflib's ratio, 2*M/T, with M from the longest common substrings found recursively.
function similarity(a, b) {
  const matched = (x, y) => {
    if (!x.length || !y.length) return 0;
    let best = 0, bi = 0, bj = 0;
    for (let i = 0; i < x.length; i++) {
      for (let j = 0; j < y.length; j++) {
        let k = 0;
        while (i + k < x.length && j + k < y.length && x[i + k] === y[j + k]) k++;
        if (k > best) [best, bi, bj] = [k, i, j];
      }
    }
    if (!best) return 0;
    return best + matched(x.slice(0, bi), y.slice(0, bj)) + matched(x.slice(bi + best), y.slice(bj + best));
  };
  return a.length + b.length ? (2 * matched(a, b)) / (a.length + b.length) : 1;
}

function typeName(value) {
  if (value === null) return "null";
  if (Array.isArray(value)) return "an array";
  return typeof value;
}

function defaultStatus({ level, message }) {
  if (level >= 2) console.error(`robot: ${message}`);
  else console.warn(message.startsWith("robot:") ? message : `robot: ${message}`);
}

// Who asks, as the body takes it (moves.rs Source::new; Python's _check_source): 1 to 64 bytes of
// text, no control character (C0, DEL and C1).
const MOST_SOURCE_BYTES = 64;

function checkSource(source) {
  if (
    typeof source !== "string" ||
    source === "" ||
    utf8.encode(source).length > MOST_SOURCE_BYTES ||
    /[\u0000-\u001f\u007f-\u009f]/u.test(source)
  ) {
    throw new RangeError(`a source names who asks, such as 'skill:my-dance': 1 to 64 bytes, no control characters; not ${JSON.stringify(source)}`);
  }
}

// A light's claim: the base cut at a character's edge so base + tail stays within 64 bytes (Python's _claim_name).
function claimName(base, tail) {
  const room = MOST_SOURCE_BYTES - utf8.encode(tail).length;
  let cut = "";
  for (const character of base) {
    if (utf8.encode(cut + character).length > room) break;
    cut += character;
  }
  return cut + tail;
}
