// A motion, and how one is made. A motion is what the lamp plays: poses a fixed time apart (degrees from standing,
// body.ts), the ring's light over them, and small sounds. Under a name it is a move (moves.ts). A draft is how one is
// written, by the agent in a chat: parts in order, each one of the lamp's own clips (bent: slower, bigger, mirrored, a
// piece of it), key poses, or a hold. A draft comes from a model, so it is read whole before anything is made of it
// (`sound`, BOUNDS), and how long it lasts is worked out before a pose is laid: what a draft says never decides how
// much work is done. `made` turns a draft into a motion and holds it to what the lamp holds a move to
// (crates/body/src/moves.rs check_reach, cog.rs): it begins and ends standing, lasts 1.5 to 10 s, takes no joint past
// its reach or faster than it may go, and never leans the body past its tip-over bound. What it answers is what the
// agent reads. A motion is made at the wide reach (body.ts WIDE) and `fitted` to the reach of the lamp it goes to, so
// that a lamp which takes less plays it smaller and whole. `lampMove` is the move as the lamp is sent it, and `check`
// is the lamp's own check of that, mirrored, so that the tests can hold every move the page makes to it. Nothing here
// draws or plays.

import { FASTEST, FPS, HOME, JOINTS, LIMITS, LONGEST as LONGEST_S, MAX_COG_MM, SHORTEST, TODAY, WIDE, FASTEST_DPS, clamped, cogOffset, fromCounts, hurry, limitsOf,
  resampled, said, speedBetween, stretched, toCounts, worstFrame, type Joint, type Pose, type Reach } from './body.ts';
import { EFFECTS, RESTING, isHex, type Effect, type LightKey } from './led.ts';
import clips from './clips.json' with { type: 'json' };

export const SOUNDS = ['chirp', 'chirp-up', 'chirp-down', 'hmm', 'giggle', 'gasp', 'sigh', 'purr', 'beeps', 'whee', 'yawn', 'uh-oh'] as const;
export type Sound = (typeof SOUNDS)[number];
export type Cue = { t: number; sound: Sound };
export const EASES = ['smooth', 'linear', 'in', 'out', 'spring'] as const;
export type Ease = (typeof EASES)[number];

/** What the lamp plays: `fps` poses a second, from standing to standing, with the ring's light and the sounds over
    them. It has no name: a move (moves.ts) is one of these under a name. */
export type Motion = { fps: number; frames: Pose[]; light: LightKey[]; sounds: Cue[] };
export const seconds = (motion: Motion): number => (motion.frames.length - 1) / motion.fps;

export type Key = { at: number; ease?: Ease } & Partial<Record<Joint, number>>;
export type Part = { clip?: string; from?: number; to?: number; speed?: number; size?: number; mirror?: boolean; repeat?: number; keys?: Key[]; hold?: number };
export type Draft = {
  parts: Part[];
  light?: { at?: number; color: string; effect?: Effect; speed?: number }[];
  sounds?: { at: number; sound: string }[];
};

type Clip = { hz: number; step_ms: number; frames: Pose[] };
/** The lamp's own clips, by name: the gestures its body plays (crates/body/src/clips/data.rs, brought in by
    scripts/import-clips.mjs as counts), here as poses in degrees, each at its own pace. */
export const CLIPS: Record<string, Clip> = Object.fromEntries(Object.entries(clips as Record<string, { step_ms: number; frames: number[][] }>)
  .map(([name, clip]) => [name, { hz: 1000 / clip.step_ms, step_ms: clip.step_ms, frames: clip.frames.map(fromCounts) }]));
export const clipSeconds = (name: string): number => ((CLIPS[name].frames.length - 1) * CLIPS[name].step_ms) / 1000;
/** The names a move sent to the lamp may not take: its own gestures, and the small moves it makes at rest (moves.rs
    check_reach; clips.rs CALLED; idle.rs MOVES). */
export const OWN_GESTURES: readonly string[] = [...Object.keys(CLIPS), 'called', 'tilt_left', 'tilt_right', 'look_up', 'dip', 'settle'];

export const LONGEST = LONGEST_S;      // seconds a move may last (moves.rs: 10)
/** How long the lamp takes between two poses when no time is written: each joint at six tenths of its own top speed,
    eased (an eased turn peaks at half as fast again), never under 0.3 s for a real distance; a degree or less in a
    frame or three. */
const timeFor = (from: Pose, to: Pose): number => {
  const far = Math.max(...from.map((value, i) => Math.abs(to[i] - value)));
  const needs = Math.max(...from.map((value, i) => Math.abs(to[i] - value) / (FASTEST_DPS[i] * 0.6)));
  return far < 1 ? Math.max(1 / FPS, far / 12) : Math.max(0.3, needs);
};
const round2 = (value: number) => { const rounded = Math.round(value * 100) / 100; return rounded === 0 ? 0 : rounded; };
const near = (a: Pose, b: Pose, by = 1.5) => a.every((value, i) => Math.abs(value - b[i]) <= by);
const EASE: Record<Ease, (u: number) => number> = {
  smooth: (u) => u * u * (3 - 2 * u),
  linear: (u) => u,
  in: (u) => u * u,
  out: (u) => 1 - (1 - u) * (1 - u),
  // (a little past it, then back: a joint with weight arrives so)
  spring: (u) => 1 + 2.2 * (u - 1) ** 3 + 1.2 * (u - 1) ** 2,
};

export type Report = {
  ok: boolean;
  /** What is wrong, in words whoever wrote the draft can act on (ok: none). */
  problems: string[];
  /** What was changed to make it playable, or is worth knowing. */
  notes: string[];
  seconds: number;
  /** mm the body leans off its base at its worst, of MAX_COG_MM. */
  lean: number;
  /** deg/s the fastest joint was asked for before the lamp's limits slowed it. */
  asked: number;
  /** What the move is, joint by joint. */
  reads: string[];
};

// ---------------------------------------------------------------------------- a draft, read before anything is made of it
/** What a draft may hold at the most, and how far its numbers may go. A draft is written by a model and comes in over
    the tools' door (server/mcp.ts), so nothing here loops, allocates or grows by one of its numbers until `sound` has
    passed the whole of it. The counts leave room: of the moves taught at the school the largest has 20 parts, 12 keys
    in one part, 6 lights and 8 sounds, and a move is ten seconds at most. A joint's angle past its reach is still
    flattened there, and that is said (`made`); past a whole turn it is no angle. A clip's speed, size and repeat are
    the ones the lamp is told (server/prompt.ts). The tools' schemas say the same numbers; these are the ones that count. */
export const BOUNDS = { parts: 32, keys: 60, lights: 12, sounds: 12, degrees: 360, speed: [0.25, 3], size: [0, 4], repeat: 8 } as const;
/** The poses a draft may be laid out as before it is put on the lamp's own clock, a last guard that a sound draft never
    meets: a move is 251 poses on the lamp (moves.rs), a clip may be played three times as fast as it was made, and each
    part's easing adds a few. */
const LAID_MOST = 251 * 4;
const SAID_MOST = 8;                   // problems said of one draft: one wrong in a thousand places is wrong in the first few

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
const from0 = (value: unknown, most: number): value is number => finite(value) && value >= 0 && value <= most;
const thing = (value: unknown): value is Record<string, unknown> => Boolean(value) && typeof value === 'object' && !Array.isArray(value);
/** A value of the draft's own, as it is said back: short, whatever it was. */
const shown = (value: unknown): string => (typeof value === 'string' ? JSON.stringify(value.slice(0, 32)) : String(value).slice(0, 32));

/** What is wrong with a draft as it is written, found by reading it and making nothing of it: its shape, how much it
    holds, and every number in it (a number, finite, and inside what a move can be; one given as nothing at all, null,
    is one left out, as it is to everything below). None: the draft is sound, and what is made of it below is bounded
    by BOUNDS and the longest move, whatever it says. */
export function sound(draft: unknown): string[] {
  if (!thing(draft) || !Array.isArray(draft.parts) || !draft.parts.length) return ['A move needs parts: a list with at least one clip, keys or hold.'];
  const parts = draft.parts as unknown[];
  if (parts.length > BOUNDS.parts) return [`A move is ${BOUNDS.parts} parts at most, and this has ${parts.length}. Say it in fewer: a move is one idea.`];
  const problems: string[] = [];
  const no = (text: string) => { if (problems.length < SAID_MOST) problems.push(text); };
  for (let n = 0; n < parts.length && problems.length < SAID_MOST; n += 1) {
    const part = parts[n], at = `Part ${n + 1}`;
    if (!thing(part)) { no(`${at} is not a part: each is an object with a clip, keys or a hold.`); continue; }
    const kinds = ['clip', 'keys', 'hold'].filter((kind) => part[kind] !== undefined);
    if (kinds.length !== 1) { no(`${at} must be exactly one of: a clip, keys, or a hold. It has ${kinds.length ? kinds.join(' and ') : 'none'}.`); continue; }
    if (part.hold !== undefined) {
      if (!finite(part.hold) || !(part.hold > 0)) no(`${at}: a hold is a number of seconds above 0.`);
      else if (part.hold > LONGEST) no(`${at}: a hold of ${shown(part.hold)} s is longer than a whole move, which is ${LONGEST} s at most.`);
      continue;
    }
    if (part.clip !== undefined) {
      if (typeof part.clip !== 'string' || !Object.hasOwn(CLIPS, part.clip)) { no(`${at}: the lamp has no clip called ${shown(part.clip)}. It has: ${Object.keys(CLIPS).join(', ')}.`); continue; }
      const whole = clipSeconds(part.clip);
      let whens = true;
      for (const name of ['from', 'to'] as const) {
        if (part[name] != null && !from0(part[name], LONGEST)) { whens = false; no(`${at}: ${name} is a number of seconds into the clip, which is ${round2(whole)} s long.`); }
      }
      if (part.speed != null && !(finite(part.speed) && part.speed >= BOUNDS.speed[0] && part.speed <= BOUNDS.speed[1])) no(`${at}: speed is from ${BOUNDS.speed[0]} to ${BOUNDS.speed[1]} (1 is as it is).`);
      if (part.size != null && !(finite(part.size) && part.size >= BOUNDS.size[0] && part.size <= BOUNDS.size[1])) no(`${at}: size is from ${BOUNDS.size[0]} to ${BOUNDS.size[1]} (1 is as it is).`);
      if (part.repeat != null && !(Number.isInteger(part.repeat) && (part.repeat as number) >= 1 && (part.repeat as number) <= BOUNDS.repeat)) no(`${at}: repeat is a whole number from 1 to ${BOUNDS.repeat}.`);
      if (part.mirror != null && typeof part.mirror !== 'boolean') no(`${at}: mirror is true or false.`);
      if (whens) {
        const from = Math.max(0, (part.from as number | undefined) ?? 0), to = Math.min(whole, (part.to as number | undefined) ?? whole);
        if (!(to - from >= 0.2)) no(`${at}: "${part.clip}" is ${round2(whole)} s long; from ${from} to ${to} leaves nothing to play.`);
      }
      continue;
    }
    const keys = part.keys;
    if (!Array.isArray(keys) || !keys.length) { no(`${at}: keys is empty.`); continue; }
    if (keys.length > BOUNDS.keys) { no(`${at} has ${keys.length} keys. A part is ${BOUNDS.keys} keys at most.`); continue; }
    let before = 0;
    for (let k = 0; k < keys.length && problems.length < SAID_MOST; k += 1) {
      const key = keys[k] as unknown, where = `${at}, key ${k + 1}`;
      if (!thing(key)) { no(`${where} is not a key: each is an object with its time (at) and the joints it moves.`); continue; }
      const names = Object.keys(key);
      // (a key names its time, its ease and up to five joints: one that names more is not gone through name by name)
      if (names.length > JOINTS.length + 2) { no(`${where} names ${names.length} things. A key is its time (at), its ease, and the joints it moves: ${JOINTS.join(', ')}.`); continue; }
      const unknown = names.filter((name) => name !== 'at' && name !== 'ease' && !JOINTS.includes(name as Joint));
      if (unknown.length) no(`${where}: ${unknown.map((name) => name.slice(0, 32)).join(', ')} is not a joint. The joints are ${JOINTS.join(', ')}.`);
      if (key.ease != null && !EASES.includes(key.ease as Ease)) no(`${where}: ease is one of ${EASES.join(', ')}.`);
      // (a key with no time is gone to in the time its distance asks for; one with a time has it inside a move, in order)
      if (key.at != null) {
        if (!from0(key.at, LONGEST)) no(`${where}: at is its time in seconds from the start of the part, from 0 to ${LONGEST}.`);
        else if (key.at < before) no(`${where}: its time, ${key.at} s, is before the key before it. Keys go in the order of their times.`);
        else before = key.at;
      }
      for (const joint of JOINTS) {
        const value = key[joint];
        if (value != null && !(finite(value) && Math.abs(value) <= BOUNDS.degrees)) no(`${where}: ${joint} is a number of degrees from standing (it reaches ${LIMITS[joint][0]} to ${LIMITS[joint][1]}).`);
      }
    }
  }
  for (const [name, one, most] of [['light', 'Light', BOUNDS.lights], ['sounds', 'Sound', BOUNDS.sounds]] as const) {
    const list = draft[name];
    if (list === undefined || list === null) continue;
    if (!Array.isArray(list)) { no(`${name} is a list.`); continue; }
    if (list.length > most) { no(`A move has ${most} ${name === 'light' ? 'lights' : 'sounds'} at most, and this has ${list.length}.`); continue; }
    for (let n = 0; n < list.length && problems.length < SAID_MOST; n += 1) {
      const item = list[n] as unknown;
      if (!thing(item)) { no(`${one} ${n + 1} is not one: it is an object with its time (at) and ${name === 'light' ? 'a color' : 'a sound'}.`); continue; }
      if (item.at != null && !from0(item.at, LONGEST)) no(`${one} ${n + 1}: at is its time in seconds into the move, from 0 to ${LONGEST}.`);
      if (name === 'light' && item.speed != null && !(finite(item.speed) && item.speed > 0)) no(`${one} ${n + 1}: speed is a number above 0 (0.05 to 3).`);
    }
  }
  return problems;
}

/** One thing the lamp does on the way through a draft: goes to a pose, eased, in a time; stays as it is; or plays a
    piece of one of its own clips, frame after frame. */
type Step = { kind: 'go'; to: Pose; ease: Ease; took: number } | { kind: 'hold'; took: number }
  | { kind: 'clip'; clip: Clip; first: number; last: number; size: number; mirror: boolean; dt: number };
/** A frame of a clip's piece as the draft bends it: as far from the piece's first frame as its size says, and the other
    way round (its turn and its roll) where it is mirrored. */
function bent(piece: Extract<Step, { kind: 'clip' }>, k: number): Pose {
  const start = piece.clip.frames[piece.first];
  const pose = piece.clip.frames[k].map((value, i) => start[i] + (value - start[i]) * piece.size);
  if (piece.mirror) { pose[1] = -pose[1]; pose[2] = -pose[2]; }
  return pose;
}

/** A sound draft as the steps the lamp takes, in order, from standing and back to standing (the lamp takes no move that
    ends anywhere else). No pose between two keys is made here, and no frame of a clip but its piece's first and last:
    there is a step for each key and a few for each clip, however long the draft says anything takes. */
function steps(draft: Draft): Step[] {
  const step = 1 / FPS;
  const out: Step[] = [];
  let pose: Pose = [...HOME];
  // (from where the lamp is to a pose, eased, in the time its distance asks for; `over` when the draft gives the time)
  const go = (to: Pose, ease: Ease = 'smooth', over?: number) => {
    if (near(pose, to, 0.05) && !over) return;
    out.push({ kind: 'go', to, ease, took: over ?? timeFor(pose, to) });
    pose = to;
  };
  for (const part of draft.parts) {
    if (part.hold !== undefined) { out.push({ kind: 'hold', took: part.hold }); continue; }
    if (part.clip !== undefined) {
      const clip = CLIPS[part.clip], whole = clipSeconds(part.clip);
      const from = Math.max(0, part.from ?? 0), to = Math.min(whole, part.to ?? whole);
      const piece: Extract<Step, { kind: 'clip' }> = { kind: 'clip', clip, first: Math.round(from * clip.hz), last: Math.min(clip.frames.length - 1, Math.round(to * clip.hz)),
        size: part.size ?? 1, mirror: part.mirror === true, dt: 1 / clip.hz / (part.speed ?? 1) };
      for (let again = 0; again < (part.repeat ?? 1); again += 1) {
        go(bent(piece, piece.first));
        out.push(piece);
        pose = bent(piece, piece.last);
      }
      continue;
    }
    let before = 0;
    for (const key of part.keys || []) {
      const to = pose.map((value, i) => key[JOINTS[i]] ?? value);
      const at = key.at ?? before, took = at - before;
      before = Math.max(before, at);
      // (no time given to get there: the time its distance asks for)
      if (took < step) go(to, key.ease ?? 'smooth');
      else go(to, key.ease ?? 'smooth', took);
    }
  }
  if (!near(pose, HOME, 0.05)) out.push({ kind: 'go', to: [...HOME], ease: 'smooth', took: timeFor(pose, HOME) });
  return out;
}

/** The least a move laid out from these steps can last once no joint goes faster than it may: each step's own time, or
    the time its furthest joint needs at its top speed between the two poses as the reach leaves them, whichever is
    longer (the poses in between can only add to it). Worked out from the steps alone, before a pose is made, so that a
    draft too long for the lamp costs nothing. */
function least(plan: Step[], limits: Record<Joint, readonly [number, number]>): number {
  let total = 0, pose = clamped([...HOME], limits);
  for (const one of plan) {
    if (one.kind === 'hold') { total += one.took; continue; }
    if (one.kind === 'clip') { total += (one.last - one.first) * one.dt; pose = clamped(bent(one, one.last), limits); continue; }
    const to = clamped(one.to, limits);
    total += Math.max(one.took, ...to.map((value, i) => Math.abs(value - pose[i]) / FASTEST_DPS[i]));
    pose = to;
  }
  return total;
}

let poses = 0;
/** How many poses have been laid out since this began: the tests read it, to see that a draft refused cost none. */
export const posesLaid = (): number => poses;

/** The steps laid end to end, from the lamp standing: the times and the poses, as written. */
function laid(plan: Step[]): { times: number[]; frames: Pose[] } {
  const step = 1 / FPS;
  const times = [0], frames: Pose[] = [[...HOME]];
  const add = (pose: Pose, after: number) => {
    if (frames.length >= LAID_MOST) throw new Error('more poses than any move has');
    poses += 1;
    times.push(times[times.length - 1] + after);
    frames.push(pose);
  };
  for (const one of plan) {
    const from = frames[frames.length - 1];
    if (one.kind === 'hold') add([...from], one.took);
    else if (one.kind === 'clip') { for (let k = one.first + 1; k <= one.last; k += 1) add(bent(one, k), one.dt); }
    else {
      const count = Math.max(1, Math.round(one.took / step));
      for (let k = 1; k <= count; k += 1) {
        const u = EASE[one.ease](k / count);
        add(from.map((value, i) => value + (one.to[i] - value) * u), one.took / count);
      }
    }
  }
  return { times, frames };
}

/** Where a joint goes over a move: its turning points, from its first value to its last. */
function turns(values: number[], least = 2): number[] {
  const out = [values[0]];
  let way = 0, held = values[0];
  for (const value of values) {
    if (way >= 0 && value > held) { held = value; way = 1; }
    else if (way <= 0 && value < held) { held = value; way = -1; }
    else if (Math.abs(value - held) >= least) { out.push(held); way = -way; held = value; }
  }
  if (Math.abs(held - out[out.length - 1]) >= least) out.push(held);
  const last = values[values.length - 1];
  if (Math.abs(last - out[out.length - 1]) >= 0.5) out.push(last);
  return out;
}

/** What a move is, joint by joint, in the lamp's own numbers: what each joint that moves does, and for how long. */
export function reads(motion: Motion): string[] {
  const out = [`${round2(seconds(motion))} s, ${motion.frames.length} poses.`];
  JOINTS.forEach((joint, i) => {
    const values = motion.frames.map((frame) => frame[i]);
    const low = Math.min(...values), high = Math.max(...values);
    if (high - low < 1.5) return;
    const points = turns(values).map((value) => Math.round(value) || 0);
    const shown = points.length > 12 ? [...points.slice(0, 11), '…', points[points.length - 1]] : points;
    out.push(`${joint}: ${shown.join(' → ')} (between ${Math.round(low) || 0} and ${Math.round(high) || 0})`);
  });
  if (out.length === 1) out.push('No joint moves more than a degree or so.');
  out.push('Ends standing, as every move does.');
  out.push(`Light: ${motion.light.map((key) => `${key.effect} ${key.color}${key.t > 0 ? ` from ${round2(key.t)} s` : ''}`).join(', ')}.`
    + (motion.sounds.length ? ` Sounds: ${motion.sounds.map((cue) => `${cue.sound} at ${round2(cue.t)} s`).join(', ')}.` : ''));
  return out;
}

/** A draft made into a motion, held to what the lamp holds a move to, at a reach (the wide one, unless another is
    given). Not ok: no motion, and `problems` say why. */
export function made(draft: Draft, reach: Reach = WIDE): { motion: Motion | null; report: Report } {
  const problems: string[] = [], notes: string[] = [];
  const blank: Report = { ok: false, problems, notes, seconds: 0, lean: 0, asked: 0, reads: [] };
  // First the draft as it is written, with nothing made of it: what is wrong there is said, and that is all.
  problems.push(...sound(draft));
  if (problems.length) return { motion: null, report: blank };
  const limits = limitsOf(reach);
  // Then how long it lasts at the least, from its steps alone: one too long for the lamp is refused before a pose is made.
  const plan = steps(draft);
  const atLeast = least(plan, limits);
  if (atLeast > LONGEST + 1e-6) {
    problems.push(`It lasts ${round2(atLeast)} s or more. A move is ${LONGEST} s at most on the lamp: make it shorter (a smaller move is a quicker one).`);
    return { motion: null, report: blank };
  }
  let times: number[], frames: Pose[];
  try {
    ({ times, frames } = laid(plan));
  } catch (error) {
    problems.push(`It came to ${error instanceof Error ? error.message : 'too much'}. Write it shorter and simpler.`);
    return { motion: null, report: blank };
  }
  frames[frames.length - 1] = [...HOME];
  // Inside each joint's reach: the lamp refuses a move that goes past one, so a pose past one is flattened there, and that is said.
  const over: Partial<Record<Joint, number>> = {};
  const inside = frames.map((frame) => {
    const kept = clamped(frame, limits);
    frame.forEach((value, i) => {
      const past = Math.abs(value - kept[i]);
      if (past > 0.5) over[JOINTS[i]] = Math.max(over[JOINTS[i]] || 0, past);
    });
    return kept;
  });
  for (const joint of JOINTS) {
    if (over[joint]) notes.push(`${joint} was asked ${Math.round(over[joint]!)} degrees past what it may reach (${limits[joint][0]} to ${limits[joint][1]}) and is flat there: it will not look as written.`);
  }
  // The tip-over bound: the lamp drops a move that leans further, whole, so this does too.
  const worst = worstFrame(inside);
  if (worst.mm > MAX_COG_MM) {
    const pose = inside[worst.index];
    // (which one joint, moved 6 degrees, brings it back furthest: the place to start. The base's turn and the head's
    // roll change which way it leans, never how far.)
    let best = '', gain = 0;
    JOINTS.forEach((joint, i) => {
      if (joint === 'yaw' || joint === 'roll') return;
      for (const by of [-6, 6]) {
        const tried = [...pose];
        tried[i] += by;
        const mm = cogOffset(clamped(tried, limits));
        if (worst.mm - mm > gain) { gain = worst.mm - mm; best = `Taking ${joint} ${by > 0 ? 'up' : 'down'} by 6 there brings it to ${round2(mm)} mm.`; }
      }
    });
    problems.push(`At ${round2(times[worst.index])} s the lamp leans ${round2(worst.mm)} mm off its base, past the ${MAX_COG_MM} mm it may: the lamp would drop this move, `
      + `so it was not played. The pose there: ${said(pose)}.${best ? ` ${best}` : ''}`);
    return { motion: null, report: { ...blank, lean: round2(worst.mm) } };
  }
  // No joint faster than it may go: the lamp refuses a move that asks for more, so the time is stretched, and by how much is said.
  let asked = 0, hurried = { joint: JOINTS[0] as Joint, share: 0, dps: 0 };
  for (let i = 1; i < inside.length; i += 1) {
    asked = Math.max(asked, speedBetween(inside[i - 1], inside[i], times[i] - times[i - 1]));
    const one = hurry(inside[i - 1], inside[i], times[i] - times[i - 1]);
    if (one.share > hurried.share) hurried = one;
  }
  const slow = stretched(times, inside);
  const was = times[times.length - 1];
  let is = slow[slow.length - 1];
  // (a snap written a little too fast is slowed by a few tenths of a second, which nobody watching sees: the lamp is
  // told so, or it says sorry for it in every answer: seen in the browser on 1 December 2026, in most of its answers)
  if (is > was * 1.02) {
    const unseen = is - was < 0.6 && is < was * 1.12;
    notes.push(`Parts of it asked the ${hurried.joint} for ${Math.round(hurried.dps)} degrees a second; it may go ${Math.round(FASTEST_DPS[JOINTS.indexOf(hurried.joint)])}. `
      + `Those parts were slowed, so it lasts ${round2(is)} s where ${round2(was)} s was written.`
      + (unseen ? ' That is too little for anyone watching to see: it is as you meant it, and not worth a word to them.' : ''));
  }
  if (is > LONGEST + 1e-6) {
    problems.push(`It lasts ${round2(is)} s. A move is ${LONGEST} s at most on the lamp: make it shorter (a smaller move is a quicker one).`);
    return { motion: null, report: { ...blank, lean: round2(worst.mm), asked: Math.round(asked) } };
  }
  if (is < SHORTEST) {
    // (the lamp takes no move under a second and a half: it stands a moment longer at the end)
    notes.push(`It was ${round2(is)} s long. A move is ${SHORTEST} s at least on the lamp, so it stands still at the end until then.`);
    times.push(SHORTEST);
    slow.push(SHORTEST);
    inside.push([...HOME]);
    is = SHORTEST;
  }
  // (a time as the draft wrote it, on the slowed clock)
  const onClock = (t: number): number => {
    const at = Math.min(was, Math.max(0, t));
    let i = 0;
    while (i < times.length - 2 && times[i + 1] < at) i += 1;
    const span = times[i + 1] - times[i];
    return round2(slow[i] + (span > 0 ? ((at - times[i]) / span) * (slow[i + 1] - slow[i]) : 0));
  };
  const light: LightKey[] = [];
  for (const [n, one] of (draft.light || []).entries()) {
    if (!isHex(one?.color)) { problems.push(`Light ${n + 1}: color is a hex colour such as "#ffb347".`); continue; }
    if (one.effect && !EFFECTS.includes(one.effect)) { problems.push(`Light ${n + 1}: effect is one of ${EFFECTS.join(', ')}.`); continue; }
    light.push({ t: onClock(Number(one.at) || 0), color: one.color.trim().toLowerCase(), effect: one.effect || 'solid', speed: Math.min(3, Math.max(0.05, Number(one.speed) || 1)) });
  }
  light.sort((a, b) => a.t - b.t);
  if (!light.length) light.push({ ...RESTING });
  else if (light[0].t > 0.05) light.unshift({ ...RESTING });
  else light[0].t = 0;
  const sounds: Cue[] = [];
  for (const [n, one] of (draft.sounds || []).entries()) {
    if (!SOUNDS.includes(one?.sound as Sound)) { problems.push(`Sound ${n + 1}: sound is one of ${SOUNDS.join(', ')}.`); continue; }
    sounds.push({ t: onClock(Number(one.at) || 0), sound: one.sound as Sound });
  }
  sounds.sort((a, b) => a.t - b.t);
  if (problems.length) return { motion: null, report: { ...blank, lean: round2(worst.mm), asked: Math.round(asked) } };
  const played = resampled(slow, inside, FPS).map((frame) => frame.map(round2));
  played[0] = [...HOME];
  played[played.length - 1] = [...HOME];
  const motion: Motion = { fps: FPS, frames: played, light, sounds };
  // (what the page makes is what the lamp takes: its own check, on the move as it would be sent)
  const refused = check(lampMove(motion, 'try'), reach);
  if (refused) {
    problems.push(`The lamp would refuse this move as it came out (${refused}). That is a fault in how the page made it, not in what you wrote: write it a little slower or smaller.`);
    return { motion: null, report: { ...blank, lean: round2(worst.mm), asked: Math.round(asked) } };
  }
  if (worst.mm > MAX_COG_MM * 0.85) notes.push(`It leans ${round2(worst.mm)} mm off its base at its furthest, close to the ${MAX_COG_MM} mm it may.`);
  return { motion, report: { ok: true, problems, notes, seconds: round2(seconds(motion)), lean: round2(worst.mm), asked: Math.round(asked), reads: reads(motion) } };
}

/** One of the lamp's own clips as its body plays it: its own frames at its own pace, with the light the page gives it. */
export function recorded(name: string, light: LightKey[]): Motion {
  const clip = CLIPS[name];
  return { fps: clip.hz, frames: clip.frames.map((frame) => frame.map(round2)), light, sounds: [] };
}

// ---------------------------------------------------------------------------- the move as the lamp is sent it
/** A move as the lamp takes one, in a file (`moves/NAME.json` of a skill) or sent whole: its name, the time between
    frames, and each frame's counts from the standing pose (crates/body/src/moves.rs Move). */
export type LampMove = { name: string; step_ms: number; frames: number[][] };

/** A name the lamp takes for a move: 1 to 32 of a-z, 0-9, - and _, and never one of its own gestures' (those get
    `school_` before them). */
export function moveName(name: string): string {
  const plain = String(name).toLowerCase().replace(/[^a-z0-9_-]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 32) || 'move';
  return OWN_GESTURES.includes(plain) ? `school_${plain}`.slice(0, 32) : plain;
}
/** A motion as the lamp is sent it: a move, under the name given. */
export const lampMove = (motion: Motion, name: string): LampMove => ({ name: moveName(name), step_ms: Math.round(1000 / motion.fps), frames: motion.frames.map(toCounts) });

/** The lamp's own check of a move, mirrored (crates/body/src/moves.rs check_reach): why this body cannot play it, in
    the body's own words, or null when it can. `reach`: the lamp's (today's, as the lamp's door asks, unless another is
    given). Whether it may play now, from the pose the lamp is in (the tip-over rule), is the body's to judge as it begins. */
export function check(file: LampMove, reach: Reach = TODAY): string | null {
  if (!file || typeof file.name !== 'string' || !Number.isInteger(file.step_ms) || !Array.isArray(file.frames)
    || file.frames.some((frame) => !Array.isArray(frame) || frame.length !== 5 || frame.some((count) => !Number.isInteger(count) || Math.abs(count) > 32767))) return 'not a move';
  const { name } = file;
  if (!/^[a-z0-9_-]{1,32}$/.test(name)) return `${JSON.stringify(name)} is not a name: 1 to 32 of a-z, 0-9, - and _`;
  if (OWN_GESTURES.includes(name)) return `${JSON.stringify(name)} is one of the body's own gestures`;
  if (file.step_ms < 40 || file.step_ms > 1000) return `step_ms ${file.step_ms} is not from 40 to 1000`;
  const { frames } = file;
  const ms = Math.max(0, frames.length - 1) * file.step_ms;
  if (ms < SHORTEST * 1000 || ms > LONGEST * 1000) return `it lasts ${ms} ms, not 1500 to 10000`;
  const nothing = (frame: number[] | undefined) => Boolean(frame) && frame!.every((count) => count === 0);
  if (!nothing(frames[0]) || !nothing(frames[frames.length - 1])) return 'it does not begin and end at nothing';
  // (the body works these out in single precision, f32, one operation at a time: so does this, each result rounded to
  // a single as it is made, or the two would part at a speed right on the bound: 56 counts in a 60 ms step is over the
  // head's top speed there and exactly on it in doubles)
  const step = single(file.step_ms / 1000);
  for (let at = 0; at < frames.length - 1; at += 1) {
    for (let joint = 0; joint < 5; joint += 1) {
      const offset = frames[at + 1][joint];
      const side = offset < 0 ? reach.low[joint] : reach.high[joint];
      if (Math.abs(offset) > side) {
        return `frame ${at + 1} takes joint ${joint} ${offset} counts, farther than ${side}${joint === 2 ? ", this lamp's yaw reach (--reach)" : ", this lamp's reach"}`;
      }
      const speed = single(Math.abs(single(frames[at + 1][joint] - frames[at][joint])) / step);
      if (speed > single(FASTEST[joint] + single(2 / step))) return `frame ${at + 1} asks joint ${joint} for ${whole(speed)} counts a second, faster than ${FASTEST[joint]}`;
    }
  }
  return null;
}
/** A number as the body holds it: a single-precision float. A sum, a difference or a quotient of two singles, worked
    out in doubles and then rounded to a single, is the single the body's own arithmetic gives. */
const single = Math.fround;
/** A speed as the body writes it in its words (`{speed:.0}`): to the nearest whole, a half to the even one. */
const whole = (value: number): string => { const near = Math.round(value); return String(Math.abs(value % 1) === 0.5 && near % 2 !== 0 ? near - 1 : near); };

/** A motion fitted to a lamp's reach: scaled about the standing pose by the largest factor (1 at most) that puts every
    joint inside the reach, so that its shape and its timing stay and only its size changes. (A smaller one leans less
    in all but odd poses: where one still leans past the tip-over bound, it is made smaller again.) */
export function fitted(motion: Motion, reach: Reach): { motion: Motion; factor: number } {
  const limits = limitsOf(reach);
  let factor = 1;
  for (const frame of motion.frames) {
    frame.forEach((value, i) => {
      const [least, most] = limits[JOINTS[i]];
      if (value > most) factor = Math.min(factor, most / value);
      else if (value < least) factor = Math.min(factor, least / value);
    });
  }
  if (factor >= 1) return { motion, factor: 1 };
  const sized = (by: number): Pose[] => motion.frames.map((frame) => frame.map((value) => round2(value * by)));
  let frames = sized(factor);
  for (let n = 0; n < 60 && worstFrame(frames).mm > MAX_COG_MM; n += 1) { factor *= 0.95; frames = sized(factor); }
  return { motion: { ...motion, frames }, factor };
}
