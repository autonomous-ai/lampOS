// The bus layer's moves and gestures: the kit's Python `move()` and `gesture()` (lampOS/dev/python/src/lamp/client.py) as methods of `Ros`.
//
//   await ros.move([[0, 0, 0, 0, 0], [3, 0, 15, 0, 0], [0, 0, 0, 0, 0]], { stepMs: 750, name: 'look' });   // { name: 'look', state: 'over' }
//   await ros.gesture('nod');
//
// A move is degrees from standing (head pitch, head roll, base yaw, shoulder, elbow); it goes to body/mood in the body's encoder counts, and
// the call waits for the body's word on body/gesture. Timeouts are in milliseconds.
import { NotConnected, ServiceError, Timeout, UnknownTopic } from './errors.js';

// A move's joints, in the order of its frames (crates/body/src/moves.rs).
export const MOVE_JOINTS = Object.freeze(['head_pitch', 'head_roll', 'base_yaw', 'shoulder', 'elbow']);
// The gestures this product's body plays when asked by name (body/mood { gesture }), for a body whose body/limits names none.
export const GESTURES = Object.freeze(['nod', 'headshake', 'greeting', 'laugh', 'shy', 'stretching']);

// Who asks for a move, as the body takes it (moves.rs Asker; msgs arbitration.rs Priority): lowest first.
const PRIORITIES = ['idle', 'skill', 'conversation', 'safety', 'person'];
const MOST_SOURCE_BYTES = 64;
// What the body plays of a move sent whole (moves.rs check_reach): a name of 1 to 32 of a-z, 0-9, - and _, frames 40 to 1,000 ms apart,
// 1.5 to 10 s from the first frame to the last, beginning and ending standing.
const MOVE_NAME = /^[a-z0-9_-]{1,32}$/;
const STEP_MS = [40, 1000];
const MOVE_MS = [1500, 10000];
const GESTURES_TOPIC = 'body/gesture';
// How far past a joint's least or most a frame's goal may be, in counts, before it is said: a degree's rounding.
const PAST_REACH = 2;
// The words for each way a joint goes, positive first; the others are said with a sign.
const WAYS = { head_pitch: ['up', 'down'], base_yaw: ['right', 'left'] };
// The body keeps one sent move a name, and 64 names at most until it restarts: a program that sends moves of this many names is told, once at each.
const MOST_MOVE_NAMES = 64;
const MANY_MOVE_NAMES = [9, MOST_MOVE_NAMES];
const NAME_IS_KEPT = "a move's name is like a file name: reuse it; changing the frames under the same name replaces the move";
// Which way each joint's degrees go against its encoder counts, the body's own signs: the head's pitch is positive up, which is fewer
// counts; the roll, the base's yaw (to the lamp's right), the shoulder and the elbow are positive with more.
const MOVE_WAY = [-1, 1, 1, 1, 1];
// Degrees a count: a servo counts 4,096 to a turn.
const DEGREES_A_COUNT = 360 / 4096;

// What a test may turn (the Python kit's _GESTURE_EVENTS and _RESCAN_WAIT), and the move names this program has sent.
export const moveTuning = {
  // The body's events a wait holds unread at most; one lost fails the wait, for it may have been the drop.
  gestureEvents: 1000,
  // How long (ms) a wait for body/gesture waits for a lamp that has not advertised it.
  rescanWait: 2500,
  moveNames: new Set(),
};

// ---------------------------------------------------------------- small helpers

// A value as the message shows it: a string in single quotes, the rest as it prints.
function shown(value) {
  if (typeof value === 'string') return `'${JSON.stringify(value).slice(1, -1).replace(/\\"/g, '"').replace(/'/g, "\\'")}'`;
  if (value === undefined) return 'undefined';
  return String(value);
}

const deadlineOf = (timeoutMs) => (timeoutMs === null || timeoutMs === undefined ? null : Date.now() + timeoutMs);
// Milliseconds left to `deadline` (null: none), at most `cap` when given.
function leftOf(deadline, cap = null) {
  const left = deadline === null ? null : deadline - Date.now();
  if (cap !== null) return left === null ? cap : Math.min(left, cap);
  return left;
}
const seconds = (ms) => ms / 1000;

function listed(names) { return names.length === 1 ? names[0] : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`; }

// What Python's difflib.get_close_matches(word, names, n=1, cutoff=0.6) finds: the best SequenceMatcher ratio, 2 * matches / total length.
function closeMatch(word, names) {
  const matching = (a, b) => {
    if (!a.length || !b.length) return 0;
    let best = 0; let at = 0; let bt = 0;
    for (let i = 0; i < a.length; i += 1) {
      for (let j = 0; j < b.length; j += 1) {
        let k = 0;
        while (i + k < a.length && j + k < b.length && a[i + k] === b[j + k]) k += 1;
        if (k > best) { best = k; at = i; bt = j; }
      }
    }
    if (best === 0) return 0;
    return best + matching(a.slice(0, at), b.slice(0, bt)) + matching(a.slice(at + best), b.slice(bt + best));
  };
  let found = null; let top = 0.6;
  for (const name of names) {
    const ratio = (2 * matching(word, name)) / (word.length + name.length || 1);
    if (ratio >= top && (found === null || ratio > top)) { found = name; top = ratio; }
  }
  return found;
}

const whole = (value) => Number.isInteger(value);

// JavaScript's Math.round: the nearest whole number, a half going up (exact: x - floor(x) is). Never -0.
function roundHalfUp(x) {
  const down = Math.floor(x);
  const r = x - down >= 0.5 ? down + 1 : down;
  return r === 0 ? 0 : r;
}

// Counts from a joint's standing pose as degrees, said its own way: 3.0° up, 15.0° right.
function said(joint, counts) {
  const degrees = counts * MOVE_WAY[MOVE_JOINTS.indexOf(joint)] * DEGREES_A_COUNT;
  const ways = WAYS[joint];
  if (!ways) return `${degrees < 0 ? '-' : '+'}${Math.abs(degrees).toFixed(1)}°`;
  return `${Math.abs(degrees).toFixed(1)}° ${degrees >= 0 ? ways[0] : ways[1]}`;
}

// A joint's reach, from its least to its most in counts from standing, as degrees in order.
function saidRange(joint, low, high) {
  const way = MOVE_WAY[MOVE_JOINTS.indexOf(joint)];
  const [first, last] = [low, high].sort((a, b) => a * way - b * way);
  return `${said(joint, first)} to ${said(joint, last)}`;
}

// Whether a say was refused only because its speech wasn't made in time: the one refusal worth trying again.
export function notRendered(answer) {
  if (answer === null || typeof answer !== 'object' || Array.isArray(answer)) return false;
  const outcome = String(answer.outcome || '');
  const why = String(answer.why || answer.reason || '');
  const text = why ? `${outcome}: ${why}` : outcome;
  return text.startsWith('refused') && text.includes('not rendered');
}

// Who asks, as the body takes it (moves.rs Source::new): 1 to 64 bytes of text, and no character Rust's is_control calls a control (C0, DEL, C1).
export function checkSource(source) {
  if (typeof source !== 'string' || !source || Buffer.byteLength(source) > MOST_SOURCE_BYTES || /\p{Cc}/u.test(source)) {
    throw new RangeError(`a source names who asks, such as 'skill:my-dance': 1 to 64 bytes, no control characters; not ${shown(source)}`);
  }
}

function checkPriority(priority) {
  if (priority !== null && priority !== undefined && !PRIORITIES.includes(priority)) {
    throw new RangeError(`a priority is one of ${PRIORITIES.join(', ')}, lowest first; not ${shown(priority)}`);
  }
}

// ---------------------------------------------------------------- a move's request

const FRAMES = "a move's frames are a list of frames, each five joints' degrees";

// A move's frames of degrees from standing as the body takes them: whole encoder counts from standing, with the body's own signs, rounded
// as lamp-school's toCounts rounds (Math.round: a half goes up), so the same pose is the same counts on Mirror and here.
export function moveCounts(frames) {
  if (frames === null || frames === undefined || typeof frames === 'string' || typeof frames[Symbol.iterator] !== 'function') throw new TypeError(FRAMES);
  const rows = [...frames];
  if (rows.length === 0) throw new RangeError('a move has frames: it begins and ends standing, [0, 0, 0, 0, 0]');
  return rows.map((frame, index) => {
    if (frame === null || frame === undefined || typeof frame === 'string' || typeof frame[Symbol.iterator] !== 'function') throw new TypeError(`frame ${index} is not five numbers`);
    const values = [...frame];
    if (values.length !== MOVE_JOINTS.length) {
      throw new RangeError(`frame ${index} has ${values.length} values, not 5: degrees of ${MOVE_JOINTS.join(', ')}`);
    }
    return values.map((value, joint) => {
      if (typeof value !== 'number') throw new TypeError(`frame ${index}'s ${MOVE_JOINTS[joint]} is not a number: ${shown(value)}`);
      if (!Number.isFinite(value)) throw new RangeError(`frame ${index}'s ${MOVE_JOINTS[joint]} is ${value}, not a number of degrees`);
      return roundHalfUp((value * MOVE_WAY[joint]) / DEGREES_A_COUNT);
    });
  });
}

// The body/mood request of a move, { move: { name, step_ms, frames } } in the body's counts, with who asks when given (`source`,
// `priority`, as the body reads them), once it keeps what the body asks of every move it plays (check_reach in the body's moves.rs), but
// each joint's reach and speed, which only the lamp knows: RangeError or TypeError, in the body's own words where it has them, before
// anything is sent.
export function moveRequest(frames, stepMs = 600, name = 'move', { priority = null, source = null } = {}) {
  checkPriority(priority);
  if (source !== null && source !== undefined) checkSource(source);
  if (!Number.isInteger(stepMs)) throw new RangeError(`step_ms is a whole number of milliseconds between frames, not ${shown(stepMs)}`);
  if (stepMs < STEP_MS[0] || stepMs > STEP_MS[1]) throw new RangeError(`step_ms ${stepMs} is not from ${STEP_MS[0]} to ${STEP_MS[1]}: the milliseconds between frames`);
  if (typeof name !== 'string') throw new TypeError(`a move's name is a string, not ${name === null ? 'null' : typeof name}`);
  if (!MOVE_NAME.test(name)) throw new RangeError(`${shown(name)} is not a move's name: 1 to 32 of a-z, 0-9, - and _`);
  const counts = moveCounts(frames);
  const standing = (row) => row.every((n) => n === 0);
  if (!standing(counts[0]) || !standing(counts[counts.length - 1])) throw new RangeError('a move begins and ends standing: its first and last frames are [0, 0, 0, 0, 0]');
  const lasts = (counts.length - 1) * stepMs;
  if (lasts < MOVE_MS[0] || lasts > MOVE_MS[1]) {
    throw new RangeError(`it lasts ${lasts} ms (${counts.length} frames, ${stepMs} ms apart), not ${MOVE_MS[0]} to ${MOVE_MS[1]}`);
  }
  const request = { move: { name, step_ms: stepMs, frames: counts } };
  if (source !== null && source !== undefined) request.source = source;
  if (priority !== null && priority !== undefined) request.priority = priority;
  return request;
}

// The name this program's moves have when it gives none, the same each run, as a-z, 0-9, - and _: its name as an app on the lamp
// (LAMP_APP); else its file's (peek.js: peek), or its folder's when the file is main or index (moth/main.js: moth); "move" where there
// is none (node -e, a REPL).
export function programMoveName(argv = process.argv, env = process.env) {
  const named = (text) => text.toLowerCase().replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 32).replace(/^-+|-+$/g, '');
  const app = named(env.LAMP_APP || '');
  if (app) return app;
  const first = argv[1];
  let stem = '';
  if (first) {
    const base = first.split(/[\\/]/).pop();
    stem = base.includes('.') ? base.slice(0, base.lastIndexOf('.')) : base;
    if (['main', 'index', '__main__'].includes(stem)) {
      const parts = first.split(/[\\/]/);
      stem = parts.length >= 2 ? parts[parts.length - 2] : '';
    }
  }
  const name = named(stem);
  return ['', 'c', '__main__', 'ipykernel_launcher'].includes(name) ? 'move' : name;
}

// The names this program has sent moves of, counted; said when they grow many: the body keeps 64, each until it restarts.
function countMoveName(name) {
  const names = moveTuning.moveNames;
  const fresh = !names.has(name);
  names.add(name);
  if (fresh && MANY_MOVE_NAMES.includes(names.size)) {
    console.warn(`lampos ros: this program has sent moves of ${names.size} names; the body keeps ${MOST_MOVE_NAMES} at most, each until it restarts, and drops a new one past that: ${NAME_IS_KEPT}`);
  }
}

// ---------------------------------------------------------------- the body's word

// body/gesture's messages, each with the number the client gave it as it was received (ros.received), one dropped for room too, so a
// wait can tell what was received before a moment from what was received after it. Filled by a tap (ros.taps); the client's own
// subscription machinery gets this object as an inbox only to keep the topic subscribed and to end it with the connection.
class NumberedInbox {
  constructor(size) { this.size = size; this.items = []; this.newestDropped = -1; this.waiter = null; this.over = false; this.ended = null; }

  offer() {}   // the client's own offer: unused, the tap feeds this

  feed(value, number) {
    if (this.over) return;
    if (this.items.length >= this.size) { this.newestDropped = Math.max(this.newestDropped, this.items.shift().number); }
    this.items.push({ value, number });
    this.wake();
  }

  end(error = null) { if (this.over) return; this.over = true; this.ended = error; this.wake(); }

  wake() { const w = this.waiter; this.waiter = null; w?.(); }

  lostSince(number) { return this.newestDropped >= number; }

  // The oldest message, its number, and the newest number lost for room by then; null once ended cleanly; throws what it ended with;
  // Timeout after `timeoutMs` (null: waits for ever).
  async take(timeoutMs) {
    const until = timeoutMs === null ? null : Date.now() + timeoutMs;
    for (;;) {
      if (this.items.length) { const { value, number } = this.items.shift(); return { value, number, newestLost: this.newestDropped }; }
      if (this.over) { if (this.ended) throw this.ended; return null; }
      const limit = until === null ? null : until - Date.now();
      if (limit !== null && limit <= 0) throw new Timeout(`no message on ${GESTURES_TOPIC} within ${seconds(timeoutMs)} s`);
      await new Promise((resolve) => {
        const timer = limit === null ? null : setTimeout(() => { this.waiter = null; resolve(); }, limit);
        this.waiter = () => { clearTimeout(timer); resolve(); };
      });
    }
  }
}

// ---------------------------------------------------------------- the methods of Ros

export const moveMethods = {
  // Play a move of your own: `frames` of the five joints' degrees from the pose a standing lamp is in (head pitch, head roll, base yaw,
  // shoulder, elbow; the pitch positive up, the yaw to the lamp's right), `stepMs` apart, and wait until it has played, as `lm move` does.
  //
  // Sent to body/mood in the body's encoder counts. The body plays a move only as it plays its own gestures: one that begins and ends
  // standing ([0, 0, 0, 0, 0]), lasts 1.5 to 10 s, has frames 40 to 1,000 ms apart and a name not one of its own gestures (1 to 32 of
  // a-z, 0-9, - and _), all checked here first (RangeError, TypeError); each joint's speed the body judges. Where this lamp's body/limits
  // say how far a move may take a joint (its `reach`), a frame past that is refused here too (RangeError, naming the joint and the
  // degrees), as the body would refuse it; a frame past a joint's least or most (body/limits) is logged as a warning: the joint goes only
  // as far as it reaches.
  //
  // A move's name is like a file name: reuse it; changing the frames under the same name replaces the move. The body keeps one move a
  // name, and 64 names until it restarts, past which it drops each new one: `name`, unless given, is this program's, the same each run
  // (programMoveName()).
  //
  // It waits for the body's word on body/gesture and returns it once the move is over ({ name, state: 'over' }); ServiceError when the
  // body dropped it, saying why (the lamp asleep, busy, held by a hand), or when its word can't be told from an earlier send's ("not sure
  // whether ... played"), and Timeout when the body said nothing of it within `timeout` ms (default 30 s; null for ever). The body may
  // drop a move seconds after taking it. `wait: false` sends it and returns body/mood's answer, { sent: true }, which says only that the
  // body has it.
  //
  // `source` names who asks ('skill:my-dance', 1 to 64 bytes) and `priority` how much it matters, one of idle, skill, conversation,
  // safety and person, lowest first: a move asked as a skill gives way to the conversation.
  async move(frames, { stepMs = 600, name = null, wait = true, timeout = 30_000, priority = null, source = null } = {}) {
    const called = name === null ? programMoveName() : name;
    const request = moveRequest(frames, stepMs, called, { priority, source });
    countMoveName(called);
    const deadline = deadlineOf(timeout);   // one for all of it: the reach read first, then the move
    for (const note of await reachNotes(this, request.move.frames, deadline)) console.warn(`lampos ros: ${note}`);
    if (!wait) {
      const left = leftOf(deadline);
      return this.call('body/mood', request, { timeout: left === null ? null : Math.max(0, left) });
    }
    return played(this, request, called, timeout, deadline);
  },

  // Play one of the body's own gestures, and wait until it has played, as move() does: the over event; ServiceError when the body dropped
  // it, saying why; Timeout when it said nothing of it within `timeout` ms. `wait: false` sends it and returns body/mood's { sent: true }.
  // The names are the body's own, as its body/limits says them, else this product's six, nod, headshake, greeting, laugh, shy and
  // stretching (GESTURES); any other is a RangeError at once, with the name near it. `source` and `priority` as move()'s; a move of your
  // own is move(). One deadline, `timeout`, covers it all, the body's names read first: nothing is sent past it.
  async gesture(name, { wait = true, timeout = 30_000, priority = null, source = null } = {}) {
    const deadline = deadlineOf(timeout);
    const known = await gestureNames(this, deadline);
    if (typeof name !== 'string' || !known.includes(name)) {
      const near = typeof name === 'string' ? closeMatch(name, known) : null;
      const hint = near ? `; did you mean ${shown(near)}?` : '; a move of your own is ros.move()';
      throw new RangeError(`the body's gestures are ${listed(known)}, not ${shown(name)}${hint}`);
    }
    checkPriority(priority);
    if (source !== null && source !== undefined) checkSource(source);
    const request = { gesture: name };
    if (source !== null && source !== undefined) request.source = source;
    if (priority !== null && priority !== undefined) request.priority = priority;
    const left = leftOf(deadline);
    if (left !== null && left <= 0) throw new Timeout(`${name} wasn't sent: its ${seconds(timeout)} s went on reading the body's gestures (body/limits)`);   // never sent past it
    if (!wait) return this.call('body/mood', request, { timeout: left });
    return played(this, request, name, timeout, deadline);
  },

  // Notes on how the lamp stands now, each [what, what to do]: asked by voice to stand lower than made (body/stand_asked's share under
  // 100: its moves play low, and some are dropped), or folded (its shoulder by its fold, in body/joint_states against body/limits: it
  // stands for its first gesture or move).
  async stance() {
    const notes = [];
    const asked = await kept(this, 'body/stand_asked');
    const share = asked !== null && typeof asked === 'object' ? asked.share : undefined;
    if (whole(share) && share > 0 && share < 100) {
      notes.push([`your lamp was asked to stand at ${share}% of its height: its moves play low, and it may drop some`, 'ask it to stand up tall again, by voice']);
    }
    const limits = await kept(this, 'body/limits');
    const joints = limits !== null && typeof limits === 'object' ? limits.joints : null;
    const shoulder = Array.isArray(joints) ? joints.find((each) => each !== null && typeof each === 'object' && each.name === 'shoulder') : null;
    const state = await kept(this, 'body/joint_states');
    if (shoulder && state !== null && typeof state === 'object' && Array.isArray(state.name) && Array.isArray(state.position)) {
      const at = state.position[state.name.indexOf('shoulder')];
      const { folded, stand } = shoulder;
      if (typeof at === 'number' && whole(folded) && whole(stand) && stand !== folded) {
        const counted = 2048 + (at * 4096) / (2 * Math.PI);
        if (Math.abs(counted - folded) < Math.abs(stand - folded) / 4) {
          notes.push(['your lamp is folded: it stands up for its first gesture or move, which takes a moment', '']);
        }
      }
    }
    return notes;
  },
};

// A topic's kept value; null, at once, on a lamp without the topic. `within` in ms.
async function kept(ros, topic, within = 1000) {
  ros.checkOpen();
  if (!ros.channelOf.has(topic)) return null;
  try { return await ros.latest(topic, { timeout: within }); } catch (error) {
    if (error instanceof UnknownTopic) return null;   // gone as it was asked
    throw error;
  }
}

// The names this lamp's body plays as gestures: its body/limits' `gestures` (its clips and its --moves), else this product's six, from a
// body before it. Read within a second, never past `deadline`: with no time left, the six.
async function gestureNames(ros, deadline) {
  const within = leftOf(deadline, 1000);
  if (within <= 0) return GESTURES;
  const limits = await kept(ros, 'body/limits', within);
  const names = limits !== null && typeof limits === 'object' ? limits.gestures : null;
  if (Array.isArray(names) && names.length && names.every((each) => typeof each === 'string')) return [...names];
  return GESTURES;
}

// Ask the body (body/mood) for a gesture or a move named `name`, and wait for its word on body/gesture: the over event; ServiceError when
// it was dropped, saying why, or when its word can't be told apart from an earlier send's or was lost; Timeout when none came within
// `timeout` ms. `deadline` is the one `timeout` began earlier (its reach read first).
//
// The body's events carry no request's id, only the name, so its word on this request is what comes after the request has gone out on the
// wire (events of an earlier send of the same name may arrive after the request was queued, and are left out), and an over only after a
// began since then. A message lost before it was read (more came than the inbox holds) may have been the drop: the wait then fails, never
// says played. Here the request is written in the same step as the number is read (ros.received), so every event numbered below that
// came before it and every one from it on after: there is no in-between the Python kit's writer thread has.
async function played(ros, request, name, timeout, deadline = null) {
  deadline = deadline === null ? deadlineOf(timeout) : deadline;
  let appearBy = Date.now() + moveTuning.rescanWait;
  if (deadline !== null) appearBy = Math.min(appearBy, deadline);
  const inbox = new NumberedInbox(moveTuning.gestureEvents);
  const tap = (topic, value, number) => { if (topic === GESTURES_TOPIC) inbox.feed(value, number); };
  ros.taps.add(tap);   // listening first: the body's word is an event, kept nowhere
  try {
    try {
      await ros.attach(GESTURES_TOPIC, inbox, appearBy);
    } catch (error) {
      if (!(error instanceof UnknownTopic)) throw error;
      throw new ServiceError(`this lamp says nothing of its gestures (no ${GESTURES_TOPIC}), so whether ${name} played can't be known: send it without waiting`);
    }
    const asker = request.source;
    const unsure = (why) => new ServiceError(`not sure whether ${name} played: ${why}`);
    const lost = unsure('the body\'s messages came faster than they were read, and one lost may have been its drop');
    let left = leftOf(deadline);
    const before = ros.received + 1;   // the number the next message received will have; the request is written in this step
    const answer = await ros.call('body/mood', request, { timeout: left === null ? null : Math.max(0, left) });
    if (!(answer !== null && typeof answer === 'object' && answer.sent === true)) throw new ServiceError(`the body didn't take ${name}: ${shown(JSON.stringify(answer))}`);
    let began = false;
    for (;;) {
      if (inbox.lostSince(before)) throw lost;   // one since it was written: maybe its drop
      left = leftOf(deadline);
      if (left !== null && left <= 0) {
        if (began) throw new Timeout(`${name} began, and wasn't over within ${seconds(timeout)} s`);
        throw new Timeout(`the body said nothing of ${name} within ${seconds(timeout)} s: it may not have played`);
      }
      let taken;
      try { taken = await inbox.take(left); } catch (error) {
        if (error instanceof Timeout) continue;
        throw error;
      }
      if (taken === null) throw ros.gone ?? new NotConnected('this connection is closed');
      if (taken.newestLost >= before) throw lost;   // lost before this one was taken: maybe its drop
      if (taken.number < before) continue;          // came before the request was written: an earlier send's
      const event = taken.value;
      if (event === null || typeof event !== 'object' || event.name !== name) continue;   // another's gesture, or the body's own
      const told = event.source;
      if (asker !== undefined && told !== undefined && told !== null && told !== asker) continue;   // another asker's of the same name
      const state = event.state;
      if (state === 'dropped') throw new ServiceError(`the body dropped ${name}: ${await whyDropped(ros, event, 'move' in request, deadline)}`);
      if (state === 'began') began = true;   // the first since the request, the name being fixed, is this one's
      else if (state === 'over' && began) {   // an over with no began since then is an earlier one's
        if (inbox.lostSince(before)) throw lost;   // once more, just before saying it played
        return event;
      }
    }
  } finally {
    ros.taps.delete(tap);
    ros.detach(GESTURES_TOPIC, inbox);
  }
}

// Why the body dropped (or ended) a gesture or a move, in its own words: its `reason`, the plain words it says of every drop and end
// whatever its switches ("a hand holds it", "paused", "asleep", "a move this body cannot play: ..."), else its `why` (a move it refused;
// the rest only under its arbitration). "asleep" is said with the skill that holds the nights, and a name refused past the body's 64 with
// what to do. With neither, whether the lamp sleeps, else that it gave none; for a move, only then, that its name may be one past the 64
// the body keeps (a guess, said as one).
async function whyDropped(ros, event, move = false, deadline = null) {
  const restarted = 'reuse a move\'s name, or restart the body (a restarted body starts folded, and stands for its first gesture)';
  for (const field of ['reason', 'why']) {
    let text = event[field];
    if (!(typeof text === 'string' && text.trim())) continue;
    text = text.trim();
    if (text.startsWith('dropped: ')) text = text.slice('dropped: '.length);
    if (text === 'asleep') return (await asleep(ros, deadline)) || 'the lamp is asleep';
    return text.includes('until the body restarts') ? `${text}: ${restarted}` : text;
  }
  const sleeping = await asleep(ros, deadline);
  if (sleeping) return sleeping;
  if (move) {
    return `the body gave no reason; maybe this name is new to it and it keeps ${MOST_MOVE_NAMES} move names already, dropping each new one: if so, ${restarted}`;
  }
  return 'the body gave no reason';
}

// Whether the lamp sleeps now, as its body's night latch reads it (expression/state: enabled and asleep), said with the skill that holds
// its nights (expression/sleep_claim); null while awake, or on a lamp that doesn't say. Each read takes a second at most, and nothing
// past `deadline`: with no time left, it isn't asked.
async function asleep(ros, deadline = null) {
  const within = () => { const left = leftOf(deadline, 1000); return left <= 0 ? null : left; };
  let wait = within();
  const state = wait !== null ? await kept(ros, 'expression/state', wait) : null;
  if (!(state !== null && typeof state === 'object' && state.enabled === true && state.asleep === true)) return null;
  wait = within();
  const claim = wait !== null ? await kept(ros, 'expression/sleep_claim', wait) : null;
  const skill = claim !== null && typeof claim === 'object' && claim.on === true ? claim.skill : null;
  return typeof skill === 'string' && skill ? `the lamp is asleep (${skill} holds the body)` : 'the lamp is asleep';
}

// What a move (in the body's counts) asks past a joint's reach on this lamp, by its body/limits. Where a joint says how far a move may
// take it (its `reach`, counts each side of standing, `low` toward fewer), a frame past that is refused here, RangeError naming the joint
// and the degrees, as the body would refuse the move. Past a joint's least or most (`min` and `max`, around the pose its degrees count
// from: the head's and base's home, the arm's stand), warnings, since the body goes only as far as a joint reaches. Only a joint a frame
// drives past its reach: a lamp at rest may sit outside a joint's window (folded), and moves from there as usual.
async function reachNotes(ros, counts, deadline = null) {
  const within = () => Math.max(10, leftOf(deadline, 1000) / 2);   // each read a second at most, never past the caller's deadline
  const limits = await kept(ros, 'body/limits', within());
  const joints = limits !== null && typeof limits === 'object' ? limits.joints : null;
  if (!Array.isArray(joints)) return [];
  const bounds = new Map(joints.filter((each) => each !== null && typeof each === 'object').map((each) => [each.name, each]));
  const notes = [];
  const refused = [];
  MOVE_JOINTS.forEach((joint, column) => {
    const asked = counts.map((frame) => frame[column]);
    const each = bounds.get(joint) || {};
    if (!asked.some((n) => n !== 0)) return;
    const reach = each.reach;
    const [fewer, more] = reach !== null && typeof reach === 'object' ? [reach.low, reach.high] : [null, null];
    if (whole(fewer) && whole(more) && fewer >= 0 && more >= 0) {   // exactly as the body holds a move
      const past = [];
      asked.forEach((offset, frame) => { if (!(-fewer <= offset && offset <= more)) past.push([frame, offset]); });
      if (past.length) {
        const [frame, offset] = farthest(past, (o) => Math.max(-fewer - o, o - more));
        refused.push(`frame ${frame} asks ${joint} for ${said(joint, offset)}, farther than a move may take it on this lamp (${saidRange(joint, -fewer, more)} from standing)`);
        return;
      }
    }
    const zero = each.home !== undefined && each.home !== null ? each.home : each.stand;
    const { min: low, max: high } = each;
    if (![zero, low, high].every(whole)) return;
    const window = `${saidRange(joint, low - zero, high - zero)} from standing`;
    const past = [];
    asked.forEach((offset, frame) => { if (!(low - PAST_REACH <= zero + offset && zero + offset <= high + PAST_REACH)) past.push([frame, offset]); });
    if (past.length) {
      const [frame, offset] = farthest(past, (o) => Math.max(low - zero - o, o - (high - zero)));
      notes.push(`frame ${frame} asks ${joint} for ${said(joint, offset)}, past its reach on this lamp (${window}): it goes only as far as it reaches`);
    }
  });
  if (refused.length) throw new RangeError(`${refused.join('; ')}: the body refuses such a move, so it wasn't sent`);
  return notes;
}

// The [frame, offset] whose key is greatest; the first of equals.
function farthest(past, key) {
  let best = past[0];
  for (const one of past) if (key(one[1]) > key(best[1])) best = one;
  return best;
}
