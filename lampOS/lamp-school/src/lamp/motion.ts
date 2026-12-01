// A motion, and how one is made. A motion is what the lamp plays: poses a fixed time apart (degrees from standing,
// body.ts), the ring's light over them, and small sounds. Under a name it is a move (moves.ts). A draft is how one is
// written, by the agent in a chat: parts in order, each one of the lamp's own clips (bent: slower, bigger, mirrored, a
// piece of it), key poses, or a hold. `made` turns a draft into a motion and holds it to what the lamp holds a move to
// (crates/body/src/moves.rs check_reach, cog.rs): it begins and ends standing, lasts 1.5 to 10 s, takes no joint past
// its reach or faster than it may go, and never leans the body past its tip-over bound. What it answers is what the
// agent reads. A motion is made at the wide reach (body.ts WIDE) and `fitted` to the reach of the lamp it goes to, so
// that a lamp which takes less plays it smaller and whole. `lampMove` is the move as the lamp is sent it, and `check`
// is the lamp's own check of that, mirrored, so that the tests can hold every move the page makes to it. Nothing here
// draws or plays.

import { FASTEST, FPS, HOME, JOINTS, LONGEST as LONGEST_S, MAX_COG_MM, SHORTEST, TODAY, WIDE, FASTEST_DPS, clamped, cogOffset, fromCounts, hurry, limitsOf,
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

/** A draft's parts laid end to end, 25 poses a second, from the lamp standing: the times and the poses, as written. */
function laid(draft: Draft, problems: string[]): { times: number[]; frames: Pose[] } {
  const step = 1 / FPS;
  const times = [0], frames: Pose[] = [[...HOME]];
  const now = () => frames[frames.length - 1];
  const add = (pose: Pose, after = step) => { times.push(times[times.length - 1] + after); frames.push(pose); };
  // (from where the lamp is to a pose, eased, in a time its distance asks for; `over` when the draft gives the time)
  const go = (to: Pose, ease: Ease = 'smooth', over?: number) => {
    const from = now();
    if (near(from, to, 0.05) && !over) return;
    const took = over ?? timeFor(from, to);
    const count = Math.max(1, Math.round(took / step));
    for (let k = 1; k <= count; k += 1) {
      const u = EASE[ease](k / count);
      add(from.map((value, i) => value + (to[i] - value) * u), took / count);
    }
  };
  (draft.parts || []).forEach((part, n) => {
    const kinds = ['clip', 'keys', 'hold'].filter((kind) => part[kind as keyof Part] !== undefined);
    if (kinds.length !== 1) { problems.push(`Part ${n + 1} must be exactly one of: a clip, keys, or a hold. It has ${kinds.length ? kinds.join(' and ') : 'none'}.`); return; }
    if (part.hold !== undefined) {
      if (!(part.hold > 0)) { problems.push(`Part ${n + 1}: a hold is a number of seconds above 0.`); return; }
      add([...now()], part.hold);
      return;
    }
    if (part.clip !== undefined) {
      const clip = CLIPS[part.clip];
      if (!clip) { problems.push(`Part ${n + 1}: the lamp has no clip called "${part.clip}". It has: ${Object.keys(CLIPS).join(', ')}.`); return; }
      const hz = clip.hz, whole = clipSeconds(part.clip);
      const from = Math.max(0, part.from ?? 0), to = Math.min(whole, part.to ?? whole);
      if (!(to - from >= 0.2)) { problems.push(`Part ${n + 1}: "${part.clip}" is ${round2(whole)} s long; from ${from} to ${to} leaves nothing to play.`); return; }
      const speed = Math.min(3, Math.max(0.25, part.speed ?? 1)), size = Math.min(4, Math.max(0, part.size ?? 1));
      const first = Math.round(from * hz), last = Math.min(clip.frames.length - 1, Math.round(to * hz));
      const start = clip.frames[first];
      const bent = clip.frames.slice(first, last + 1).map((frame) => {
        const pose = frame.map((value, i) => start[i] + (value - start[i]) * size);
        if (part.mirror) { pose[1] = -pose[1]; pose[2] = -pose[2]; }      // (the other way round: its turn and its roll)
        return pose;
      });
      for (let again = 0; again < Math.min(8, Math.max(1, Math.round(part.repeat ?? 1))); again += 1) {
        go(bent[0]);
        for (let k = 1; k < bent.length; k += 1) add(bent[k], 1 / hz / speed);
      }
      return;
    }
    const keys = [...(part.keys || [])].sort((a, b) => (a.at || 0) - (b.at || 0));
    if (!keys.length) { problems.push(`Part ${n + 1}: keys is empty.`); return; }
    let before = 0;
    keys.forEach((key, k) => {
      const unknown = Object.keys(key).filter((name) => name !== 'at' && name !== 'ease' && !JOINTS.includes(name as Joint));
      if (unknown.length) problems.push(`Part ${n + 1}, key ${k + 1}: ${unknown.join(', ')} is not a joint. The joints are ${JOINTS.join(', ')}.`);
      if (key.ease && !EASES.includes(key.ease)) problems.push(`Part ${n + 1}, key ${k + 1}: ease is one of ${EASES.join(', ')}.`);
      const to = now().map((value, i) => (typeof key[JOINTS[i]] === 'number' && Number.isFinite(key[JOINTS[i]]) ? (key[JOINTS[i]] as number) : value));
      const at = Math.max(0, Number(key.at) || 0), took = at - before;
      before = Math.max(before, at);
      // (no time given to get there: the time its distance asks for)
      if (took < step) go(to, EASES.includes(key.ease as Ease) ? key.ease : 'smooth');
      else go(to, EASES.includes(key.ease as Ease) ? key.ease : 'smooth', took);
    });
  });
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
  if (!draft || !Array.isArray(draft.parts) || !draft.parts.length) {
    problems.push('A move needs parts: a list with at least one clip, keys or hold.');
    return { motion: null, report: blank };
  }
  const { times, frames } = laid(draft, problems);
  if (problems.length) return { motion: null, report: blank };
  if (!near(frames[frames.length - 1], HOME, 0.05)) {
    // (back to standing, eased, in the time its distance asks for: the lamp takes no move that ends anywhere else)
    const from = frames[frames.length - 1];
    const took = timeFor(from, HOME), count = Math.max(1, Math.round(took * FPS));
    for (let k = 1; k <= count; k += 1) {
      const u = EASE.smooth(k / count);
      times.push(times[times.length - 1] + took / count);
      frames.push(from.map((value) => value * (1 - u)));
    }
  }
  frames[frames.length - 1] = [...HOME];
  // Inside each joint's reach: the lamp refuses a move that goes past one, so a pose past one is flattened there, and that is said.
  const limits = limitsOf(reach);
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
  const step = file.step_ms / 1000;
  for (let at = 0; at < frames.length - 1; at += 1) {
    for (let joint = 0; joint < 5; joint += 1) {
      const offset = frames[at + 1][joint];
      const side = offset < 0 ? reach.low[joint] : reach.high[joint];
      if (Math.abs(offset) > side) {
        return `frame ${at + 1} takes joint ${joint} ${offset} counts, farther than ${side}${joint === 2 ? ", this lamp's yaw reach (--reach)" : ", this lamp's reach"}`;
      }
      const speed = Math.abs(frames[at + 1][joint] - frames[at][joint]) / step;
      if (speed > FASTEST[joint] + 2 / step) return `frame ${at + 1} asks joint ${joint} for ${speed.toFixed(0)} counts a second, faster than ${FASTEST[joint]}`;
    }
  }
  return null;
}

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
