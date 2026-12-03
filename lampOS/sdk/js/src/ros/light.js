// The bus layer's light: `ros.light(colour, level, opts)`, the kit's `lamp.light()` (lampOS/dev/python/src/lamp/client.py) in JavaScript.
// The ring's light asked for on light/request with a claim on the lamp's own clock (read from expression/state), renewed while held,
// and given back by `glow.release()` (or `await using`). Each light is its own claim on the ring, named for its owner, this run of the
// program and the light's number.
import { randomBytes } from 'node:crypto';
import path from 'node:path';
import { ServiceError } from './errors.js';

// The light a program may ask for (lamp_msgs::Light): the ring's ten colours, and levels 1 to 5.
export const COLOURS = Object.freeze(['yellow', 'red', 'green', 'blue', 'cyan', 'purple', 'orange', 'pink', 'white', 'warm']);
const PRIORITIES = Object.freeze(['idle', 'skill', 'conversation', 'safety', 'person']);
const BRIGHTEST = 5;
const MOST_SOURCE_BYTES = 64;
const LIGHT = 'light/request';
const LIGHT_REACHED = 'light/reached';
const LIGHT_OUTRANKED = 'light/outranked';

// Times in milliseconds, read at each use (a test shortens them). A light/request holds 30 s at most past the lamp's now: one held longer
// is asked again, each time for `hold`, every `renew`, so it lapses soon after a program ends. `seen`: how long the ring's word on a
// light is waited for. `run`: this run of the program, at random, so two programs, or two runs of one, never share a claim.
export const lightTuning = { hold: 10_000, renew: 4_000, seen: 2_000, run: randomBytes(3).toString('hex') };

let glowNumber = 0;

// One thing at a time, in the order asked (the kit's locks).
class Mutex {
  constructor() { this.tail = Promise.resolve(); }

  async acquire() {
    let release;
    const mine = new Promise((resolve) => { release = resolve; });
    const before = this.tail;
    this.tail = before.then(() => mine);
    await before;
    return release;
  }

  async run(fn) {
    const release = await this.acquire();
    try { return await fn(); } finally { release(); }
  }
}

// The ring's words (light/reached, light/outranked) as received, each with its number among the messages this connection received.
class Words {
  constructor() { this.items = []; this.waiter = null; }

  push(item) {
    if (this.items.length >= 64) this.items.shift();
    this.items.push(item);
    const w = this.waiter;
    this.waiter = null;
    w?.();
  }

  // The oldest word, or null when none comes within `ms`.
  async take(ms) {
    const until = Date.now() + ms;
    for (;;) {
      if (this.items.length) return this.items.shift();
      const left = until - Date.now();
      if (left <= 0) return null;
      await new Promise((resolve) => {
        const timer = setTimeout(() => { this.waiter = null; resolve(); }, left);
        this.waiter = () => { clearTimeout(timer); resolve(); };
      });
    }
  }
}

function repr(value) {
  return typeof value === 'string' ? `'${value.replaceAll('\\', '\\\\').replaceAll("'", "\\'")}'` : String(value);
}

function checkSource(source) {
  if (typeof source !== 'string' || !source || Buffer.byteLength(source) > MOST_SOURCE_BYTES || /\p{Cc}/u.test(source)) {
    throw new RangeError(`a source names who asks, such as 'skill:my-dance': 1 to 64 bytes, no control characters; not ${repr(source)}`);
  }
}

// The name this program's lights have when it gives no source, the same each run, as a-z, 0-9, - and _: its name as an app on the lamp
// (LAMP_APP), else its file's, or its folder's when the file is main.js; "move" where there is none.
function programName() {
  const named = (text) => text.toLowerCase().replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 32).replace(/^-+|-+$/g, '');
  const app = named(process.env.LAMP_APP ?? '');
  if (app) return app;
  const first = process.argv[1];
  let stem = first ? path.parse(first).name : '';
  if ((stem === 'main' || stem === 'index') && first) stem = path.basename(path.dirname(path.resolve(first)));
  const name = named(stem);
  return ['', 'c', 'repl', '[eval]'].includes(name) ? 'move' : name;
}

// A light's claim on the ring: `base` (its owner, or skill:NAME), this run's nonce and the light's number, as skill:red#3fa9c1-2, within
// the body's Source bounds (1 to 64 bytes, no control characters): the base cut at a character's edge to leave room.
export function lightClaimName(base, number) {
  const tail = `#${lightTuning.run}-${number}`;
  let room = MOST_SOURCE_BYTES - Buffer.byteLength(tail);
  const bytes = Buffer.from(base);
  if (bytes.length <= room) return base + tail;
  while (room > 0 && (bytes[room] & 0xc0) === 0x80) room -= 1;
  return bytes.subarray(0, room).toString() + tail;
}

// Whether the light a ring's receipt names (lamp_msgs Light: on, colour, level) is the one asked for, a pattern included.
function sameLight(said, asked) {
  if (said === null || typeof said !== 'object' || Array.isArray(said)) return false;
  return ['on', 'colour', 'level', 'pattern'].every((key) => said[key] === asked[key]);
}

// This program's connections that hold lights (one owner of a light per program), weakly.
const holders = new Set();
const states = new WeakMap();

function stateOf(ros) {
  let state = states.get(ros);
  if (!state) {
    state = { glows: new Map(), replacing: new Mutex() };    // glows: the newest light held of each owner (light()'s source)
    states.set(ros, state);
    holders.add(new WeakRef(ros));
  }
  return state;
}

// Refuse a light owner another open connection of this program holds a light of: one owner of a light per program.
function heldElsewhere(ros, owner) {
  for (const ref of [...holders]) {
    const other = ref.deref();
    if (other === undefined) { holders.delete(ref); continue; }
    if (other === ros || other.closed) continue;
    const held = states.get(other)?.glows.get(owner);
    if (held?.held) {
      throw new RangeError(`another connection of this program holds a light of source ${repr(owner)}: one source per program, one light at a time; release that one, or give this one its own`);
    }
  }
}

const asyncDispose = Symbol.asyncDispose ?? Symbol.for('Symbol.asyncDispose');

// A light asked for with `ros.light()`: held (asked again while held) until its seconds are over, `release()`, which gives the ring back
// to what it showed, or a newer light of its owner. `await using glow = await ros.light(...)` releases it at the block's end. `shown`:
// whether the ring showed it as it was asked for (true), held it under another (false; `outrankedBy` names that one), or said neither (null).
export class Glow {
  constructor(ros, claim, light, seconds, owner) {
    this.shown = null;
    this.outrankedBy = null;
    this.ros = ros;
    this.claim = claim;      // its source, its own claim on the ring, and its priority
    this.owner = owner;      // light()'s source, or its claim's when none was given
    this.light = light;
    this.ends = seconds === null ? null : Date.now() + seconds * 1000;
    this.done = false;
    this.lock = new Mutex(); // an asking again and the giving back, one at a time
    this.renewing = null;    // the renewal loop, a promise, once there is one
    this.over = new Promise((resolve) => { this.finish = () => { this.done = true; resolve(); }; });
  }

  // Whether it is still held: neither released, replaced nor over.
  get held() { return !this.done && (this.ends === null || Date.now() < this.ends); }

  // Ask for it until the earlier of its end and `hold` from now; renewed while held. `marks`, the first time, gets where the write falls
  // among the messages received: `after`, the number the next one will have.
  async ask(marks = null) {
    const left = this.ends === null ? null : this.ends - Date.now();
    if (left !== null && left <= 0) { this.finish(); this.forget(); return; }
    const hold = left === null ? lightTuning.hold : Math.min(left, lightTuning.hold);
    await this.lock.run(async () => {
      if (this.done) return;     // given back as it was about to be asked again
      const [clock, now] = await this.ros.lampNow();
      this.ros.publish(LIGHT, { claim: { ...this.claim, clock_id: clock, until_us: now + Math.trunc(hold * 1000) }, light: this.light });
      if (marks) marks.after = this.ros.received + 1;
    });
    if ((left === null || left > hold) && this.renewing === null) this.renewing = this.renew();
  }

  async renew() {
    for (;;) {
      let timer;
      const slept = await Promise.race([
        this.over.then(() => true),
        new Promise((resolve) => { timer = setTimeout(() => resolve(false), lightTuning.renew); timer.unref(); }),
      ]);
      clearTimeout(timer);
      if (slept || this.done) return;
      try {
        await this.ask();
      } catch (error) {         // the lamp gone: the light lapses by itself
        if (!this.ros.closing) console.warn(`lampos ros: the light couldn't be asked for again: ${error?.why ?? error?.message ?? error}`);
        return;
      }
    }
  }

  forget() {
    const { glows } = stateOf(this.ros);
    if (glows.get(this.owner) === this) glows.delete(this.owner);
  }

  // A newer light of this one's owner is asked for: this one is given back, once a renewal of it in flight has gone out. Its give-back
  // names its own claim, never the newer's.
  replaced() { return this.release(); }

  // Give the light back: it is asked for until now, which no longer holds, so the ring shows what it would without it. Nothing once it is
  // over (its seconds run out, released, or replaced by a newer light of its owner): giving back its source could take a newer light's.
  async release() {
    await this.lock.run(async () => {
      if (this.done) return;
      this.finish();
      if (this.ends === null || Date.now() < this.ends) {
        try {
          const [clock, now] = await this.ros.lampNow();
          this.ros.publish(LIGHT, { claim: { ...this.claim, clock_id: clock, until_us: now }, light: this.light });
        } catch (error) {         // the lamp gone: what was asked lapses by itself
          console.warn(`lampos ros: the light couldn't be given back at once; it lapses by itself: ${error?.why ?? error?.message ?? error}`);
        }
      }
    });
    this.forget();
  }

  async [asyncDispose]() { await this.release(); }
}

// The ring's word on `glow`, its light asked for a moment ago, within `seen`: shown (light/reached) or held under another (light/outranked).
// The ring's words name a source, the claim's, and each light has its own, so a word naming it is this light's; and only one that came
// after this request went out counts, light/reached only for the light asked.
async function ringSaid(glow, words, claimed, marks) {
  const deadline = Date.now() + lightTuning.seen;
  for (;;) {
    const left = deadline - Date.now();
    if (left <= 0) return;
    const word = await words.take(left);
    if (word === null) return;
    if (word.number < marks.after) continue;      // came before this request had gone out: an earlier one's
    const said = word.value;
    if (said === null || typeof said !== 'object' || said.source !== claimed) continue;   // another light's, of this program's or another's
    if (word.topic === LIGHT_REACHED) {
      if (!sameLight(said.light, glow.light)) continue;   // not the light asked: not a word on it
      glow.shown = true;
      glow.outrankedBy = null;
      return;
    }
    glow.shown = false;
    glow.outrankedBy = typeof said.by === 'string' ? said.by : null;
    return;
  }
}

export const lightMethods = {
  // The lamp's own clock now, [clock_id, microseconds], from expression/state's stamp, a moment old at most (said every 200 ms) and moved
  // on by the time since it was asked for.
  async lampNow() {
    this.checkOpen();
    const received = performance.now();
    let state = null;
    if (this.channelOf.has('expression/state')) {
      try { state = await this.latest('expression/state', { timeout: 1000 }); } catch (error) { if (error?.code !== 'unknown_topic') throw error; }
    }
    const stamp = state !== null && typeof state === 'object' ? state.stamp : null;
    const clock = stamp !== null && typeof stamp === 'object' ? stamp.clock_id : null;
    const at = stamp !== null && typeof stamp === 'object' ? stamp.at_us : null;
    if (typeof clock !== 'string' || !Number.isInteger(at)) throw new ServiceError("this lamp says no clock (no expression/state stamp), so its light can't be asked for");
    return [clock, at + Math.trunc((performance.now() - received) * 1000)];
  },

  // Light the lamp's ring: `colour`, one of yellow, red, green, blue, cyan, purple, orange, pink, white and warm, at `level` 1 (the
  // dimmest) to 5, for `seconds` (null: until released). It is asked for on light/request as the body's arbitration reads it (a claim: who
  // asks, how much it matters, until when on the lamp's own clock, read from expression/state); a claim holds 30 s at most, so one held
  // longer is asked again while held, and lapses a few seconds after the program ends. `source` names the light's owner and `priority`
  // how much it matters, one of idle, skill, conversation, safety and person: as a skill, it gives way to talk.
  //
  // The ring keeps one light a source, and shows the highest priority held, the newest of equal priority. Each light is its own claim
  // there, named for its owner (`source`, else skill:NAME, the program's), this run of the program and the light's number, as
  // skill:my-show#3fa9c1-2, so lights held at once never take each other's place (the newest shows, and releasing it shows the one under
  // it again), and the ring's word on a light, or its give-back however late, is that light's alone. `source` is its owner here: unless
  // given, each light is its own; a light given an owner another light of this connection holds replaces that one, which is given back
  // once this one is asked; one another connection of this program holds is a RangeError: one owner per program. The ring keeps 16
  // sources at once, the lamp's own skills' among them.
  //
  // It waits, 2 s at most, for the ring's word on it: its Glow's `shown` is true once the ring shows it (light/reached, said after 350 ms
  // shown), false when it holds it under another (light/outranked; `outrankedBy` names that one, or person: the person's own light), and
  // null when the ring said neither (while the lamp talks it says nothing; a lamp before #1146 has neither topic). Only a word naming this
  // light's own claim that comes after its request went out counts, light/reached only when it names this light. `wait: false` asks and
  // returns at once, `shown` null.
  //
  // Returns a Glow: `await glow.release()`, or `await using`, gives the light back to what it was. RangeError for another colour or level;
  // ServiceError on a lamp that says no clock (no expression/state).
  async light(colour, level, { seconds = null, source = null, priority = 'skill', wait = true } = {}) {
    if (!COLOURS.includes(colour)) throw new RangeError(`a colour is one of ${COLOURS.join(', ')}; not ${repr(colour)}`);
    if (typeof level !== 'number' || !Number.isInteger(level) || level < 1 || level > BRIGHTEST) {
      throw new RangeError(`a level is 1 (the dimmest) to ${BRIGHTEST}; not ${repr(level)}`);
    }
    if (seconds !== null && (typeof seconds !== 'number' || !(seconds > 0))) {
      throw new RangeError(`seconds is a number above 0, or null until released; not ${repr(seconds)}`);
    }
    if (!PRIORITIES.includes(priority)) throw new RangeError(`a priority is one of ${PRIORITIES.join(', ')}, lowest first; not ${repr(priority)}`);
    if (source !== null) checkSource(source);
    // Its own claim on the ring, every light: the ring's words and a late give-back name one claim, never another's.
    glowNumber += 1;
    const claimed = lightClaimName(source === null ? `skill:${programName()}` : source, glowNumber);
    const owner = source === null ? claimed : source;
    const glow = new Glow(this, { source: claimed, priority }, { on: true, colour, level }, seconds, owner);
    const words = wait ? [LIGHT_REACHED, LIGHT_OUTRANKED].filter((topic) => this.channelOf.has(topic)) : [];
    const state = stateOf(this);
    const heard = new Words();
    const tap = (topic, value, number) => { if (words.includes(topic)) heard.push({ topic, value, number }); };
    const marks = { after: 0 };
    let listeners = [];
    const cleanup = () => { this.taps.delete(tap); for (const listener of listeners) listener.close(); listeners = []; };
    // One replacement at a time, whole: this light asked for, then the one of its owner it replaces given back (its renewal in flight
    // gone out first).
    await state.replacing.run(async () => {
      // The owner checked and taken as one step (no await between), across this program's connections.
      heldElsewhere(this, owner);
      const older = state.glows.get(owner);
      for (const [each, kept] of [...state.glows]) if (!kept.held) state.glows.delete(each);   // those over, forgotten
      state.glows.set(owner, glow);
      try {
        // Listening first (the ring's words are events), numbered as received, and the request's write marked among them: what came
        // before it is another's.
        if (words.length) {
          this.taps.add(tap);
          listeners = await Promise.all(words.map((topic) => this.listen(topic, { queueSize: 64 })));
        }
        await glow.ask(marks);
      } catch (error) {         // never asked: the owner is let go, or the older holds on
        glow.finish();
        if (state.glows.get(owner) === glow) {
          if (older !== undefined && older.held) state.glows.set(owner, older); else state.glows.delete(owner);
        }
        cleanup();
        throw error;
      }
      if (older !== undefined) await older.replaced();
    });
    try {
      if (words.length) await ringSaid(glow, heard, claimed, marks);
    } finally {
      cleanup();
    }
    return glow;
  },
};
