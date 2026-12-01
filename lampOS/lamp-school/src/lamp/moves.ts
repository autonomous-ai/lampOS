// A move, and how one is made. A move is what the lamp plays: poses 30 a second in HAL's own units, the ring's light
// over them, and small sounds. A draft is how one is written, by the agent in a chat: parts in order, each one of the
// lamp's own recorded moves (bent: slower, bigger, mirrored, a piece of it), key poses, or a wait. `made` turns a draft
// into a move and holds it to what the real lamp holds a recording to (body.ts): every joint inside its limits, the
// body never leaning past its tip-over bound, no joint asked to turn faster than it may. What it answers is what the
// agent reads. Nothing here draws or plays.

import { FPS, HOME, JOINTS, LIMITS, MAX_COG_MM, MAX_SPEED, clamped, cogOffset, resampled, said, speedBetween, stretched, worstFrame,
  type Joint, type Pose } from './body.ts';
import { EFFECTS, RESTING, isHex, type Effect, type LightKey } from './led.ts';
import recordings from './recordings.json' with { type: 'json' };

export const SOUNDS = ['chirp', 'chirp-up', 'chirp-down', 'hmm', 'giggle', 'gasp', 'sigh', 'purr', 'beeps', 'whee', 'yawn', 'uh-oh'] as const;
export type Sound = (typeof SOUNDS)[number];
export type Cue = { t: number; sound: Sound };
export const EASES = ['smooth', 'linear', 'in', 'out', 'spring'] as const;
export type Ease = (typeof EASES)[number];

/** What the lamp plays. `held`: it stays in its last pose a moment before it goes back to sitting. */
export type Move = { fps: number; frames: Pose[]; light: LightKey[]; sounds: Cue[]; held?: boolean };
export const seconds = (move: Move): number => (move.frames.length - 1) / move.fps;

export type Key = { at: number; ease?: Ease } & Partial<Record<Joint, number>>;
export type Part = { clip?: string; from?: number; to?: number; speed?: number; size?: number; mirror?: boolean; repeat?: number; keys?: Key[]; hold?: number };
export type Draft = {
  parts: Part[];
  light?: { at?: number; color: string; effect?: Effect; speed?: number }[];
  sounds?: { at: number; sound: string }[];
  ends?: 'home' | 'held';
};

type Recording = { hz: number | null; times?: number[]; frames: number[][] };
/** The lamp's own recorded moves, by name (hal/recordings, captured from a person steering a lamp). */
export const CLIPS = recordings as Record<string, Recording>;
export const clipSeconds = (name: string): number => {
  const clip = CLIPS[name];
  return clip.times ? clip.times[clip.times.length - 1] : (clip.frames.length - 1) / (clip.hz || 20);
};

export const LONGEST = 20;             // seconds a move may last (the lamp's own longest is 18)
const CRUISE = 70;                      // deg/s a joint goes at from one part to the next, eased (its peak is half as fast again)
/** How long the lamp takes to go `far` degrees between two parts: a real distance at its cruising speed and never under
    0.3 s; a degree or two (a recording that begins a hair off where the lamp sits) in a frame or three. */
const timeFor = (far: number): number => (far < 2 ? Math.max(1 / FPS, far / 20) : Math.max(0.3, far / CRUISE));
const round2 = (value: number) => Math.round(value * 100) / 100;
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
  /** deg/s the fastest joint was asked for before the lamp's limit slowed it. */
  asked: number;
  /** What the move is, joint by joint. */
  reads: string[];
};

/** A draft's parts laid end to end, 30 poses a second, from the lamp sitting at home: the times and the poses, as written. */
function laid(draft: Draft, problems: string[]): { times: number[]; frames: Pose[] } {
  const step = 1 / FPS;
  const times = [0], frames: Pose[] = [[...HOME]];
  const now = () => frames[frames.length - 1];
  const add = (pose: Pose, after = step) => { times.push(times[times.length - 1] + after); frames.push(pose); };
  // (from where the lamp is to a pose, eased, in a time its distance asks for; `over` when the draft gives the time)
  const go = (to: Pose, ease: Ease = 'smooth', over?: number) => {
    const from = now();
    if (near(from, to, 0.05) && !over) return;
    const far = Math.max(...from.map((value, i) => Math.abs(to[i] - value)));
    const took = over ?? timeFor(far);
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
      if (!clip) { problems.push(`Part ${n + 1}: the lamp has no recorded move called "${part.clip}". It has: ${Object.keys(CLIPS).join(', ')}.`); return; }
      const hz = clip.hz || 20, whole = clipSeconds(part.clip);
      const from = Math.max(0, part.from ?? 0), to = Math.min(whole, part.to ?? whole);
      if (!(to - from >= 0.2)) { problems.push(`Part ${n + 1}: "${part.clip}" is ${round2(whole)} s long; from ${from} to ${to} leaves nothing to play.`); return; }
      const speed = Math.min(3, Math.max(0.25, part.speed ?? 1)), size = Math.min(2.5, Math.max(0, part.size ?? 1));
      const first = Math.round(from * hz), last = Math.min(clip.frames.length - 1, Math.round(to * hz));
      const start = clip.frames[first];
      const bent = clip.frames.slice(first, last + 1).map((frame) => {
        const pose = frame.map((value, i) => start[i] + (value - start[i]) * size);
        if (part.mirror) { pose[0] = 2 * HOME[0] - pose[0]; pose[4] = 2 * HOME[4] - pose[4]; }      // (the other way round: its turn and its tilt)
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
function turns(values: number[], least = 3): number[] {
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
export function reads(move: Move): string[] {
  const out = [`${round2(seconds(move))} s, ${move.frames.length} poses.`];
  JOINTS.forEach((joint, i) => {
    const values = move.frames.map((frame) => frame[i]);
    const low = Math.min(...values), high = Math.max(...values);
    if (high - low < 2) return;
    const points = turns(values).map((value) => Math.round(value));
    const shown = points.length > 12 ? [...points.slice(0, 11), '…', points[points.length - 1]] : points;
    out.push(`${joint}: ${shown.join(' → ')} (between ${Math.round(low)} and ${Math.round(high)})`);
  });
  if (out.length === 1) out.push('No joint moves more than 2 degrees.');
  const last = move.frames[move.frames.length - 1];
  out.push(near(last, HOME, 2) ? 'Ends sitting at home.' : `Ends held at ${said(last)}.`);
  out.push(`Light: ${move.light.map((key) => `${key.effect} ${key.color}${key.t > 0 ? ` from ${round2(key.t)} s` : ''}`).join(', ')}.`
    + (move.sounds.length ? ` Sounds: ${move.sounds.map((cue) => `${cue.sound} at ${round2(cue.t)} s`).join(', ')}.` : ''));
  return out;
}

/** A draft made into a move, held to what the real lamp holds a recording to. Not ok: no move, and `problems` say why. */
export function made(draft: Draft): { move: Move | null; report: Report } {
  const problems: string[] = [], notes: string[] = [];
  const blank: Report = { ok: false, problems, notes, seconds: 0, lean: 0, asked: 0, reads: [] };
  if (!draft || !Array.isArray(draft.parts) || !draft.parts.length) {
    problems.push('A move needs parts: a list with at least one clip, keys or hold.');
    return { move: null, report: blank };
  }
  const { times, frames } = laid(draft, problems);
  if (problems.length) return { move: null, report: blank };
  const held = draft.ends === 'held';
  if (!held && !near(frames[frames.length - 1], HOME, 0.05)) {
    // (back to sitting, eased, in the time its distance asks for)
    const from = frames[frames.length - 1];
    const far = Math.max(...from.map((value, i) => Math.abs(HOME[i] - value)));
    const took = timeFor(far), count = Math.max(1, Math.round(took * FPS));
    for (let k = 1; k <= count; k += 1) {
      const u = EASE.smooth(k / count);
      times.push(times[times.length - 1] + took / count);
      frames.push(from.map((value, i) => value + (HOME[i] - value) * u));
    }
  }
  // Inside each joint's limits: the lamp clamps every goal, so a pose past one is flattened there, and that is said.
  const over: Partial<Record<Joint, number>> = {};
  const inside = frames.map((frame) => {
    const kept = clamped(frame);
    frame.forEach((value, i) => {
      const past = Math.abs(value - kept[i]);
      if (past > 0.5) over[JOINTS[i]] = Math.max(over[JOINTS[i]] || 0, past);
    });
    return kept;
  });
  for (const joint of JOINTS) {
    if (over[joint]) notes.push(`${joint} was asked ${Math.round(over[joint]!)} degrees past its limit (${LIMITS[joint][0]} to ${LIMITS[joint][1]}) and is flat there: it will not look as written.`);
  }
  // The tip-over bound: the lamp refuses a recording that leans further, so this does too.
  const worst = worstFrame(inside);
  if (worst.mm > MAX_COG_MM) {
    const pose = inside[worst.index];
    // (which one joint, moved 6 degrees, brings it back furthest: the place to start)
    let best = '', gain = 0;
    JOINTS.forEach((joint, i) => {
      if (joint === 'base_yaw') return;
      for (const by of [-6, 6]) {
        const tried = [...pose];
        tried[i] += by;
        const mm = cogOffset(clamped(tried));
        if (worst.mm - mm > gain) { gain = worst.mm - mm; best = `Taking ${joint} ${by > 0 ? 'up' : 'down'} by 6 there brings it to ${round2(mm)} mm.`; }
      }
    });
    problems.push(`At ${round2(times[worst.index])} s the lamp leans ${round2(worst.mm)} mm off its base, past the ${MAX_COG_MM} mm it may: the real lamp would refuse this move, `
      + `so it was not played. The pose there: ${said(pose)}.${best ? ` ${best}` : ''}`);
    return { move: null, report: { ...blank, lean: round2(worst.mm) } };
  }
  // No joint faster than it may turn: the lamp stretches the time, so this does, and says by how much.
  let asked = 0;
  for (let i = 1; i < inside.length; i += 1) asked = Math.max(asked, speedBetween(inside[i - 1], inside[i], times[i] - times[i - 1]));
  const slow = stretched(times, inside, MAX_SPEED);
  const was = times[times.length - 1], is = slow[slow.length - 1];
  // (a snap written a little too fast is slowed by a few tenths of a second, which nobody watching sees: the lamp is
  // told so, or it says sorry for it in every answer: seen in the browser on 1 December 2026, in most of its answers)
  if (is > was * 1.02) {
    const unseen = is - was < 0.6 && is < was * 1.12;
    notes.push(`Parts of it asked a joint for ${Math.round(asked)} degrees a second; the lamp may turn ${MAX_SPEED}. Those parts were slowed, so it lasts ${round2(is)} s where ${round2(was)} s was written.`
      + (unseen ? ' That is too little for anyone watching to see: it is as you meant it, and not worth a word to them.' : ''));
  }
  if (is > LONGEST) {
    problems.push(`It lasts ${round2(is)} s. A move is ${LONGEST} s at most: make it shorter.`);
    return { move: null, report: { ...blank, lean: round2(worst.mm), asked: Math.round(asked) } };
  }
  if (is < 0.4) {
    problems.push('It is over in under half a second: nothing would be seen. Give it more time.');
    return { move: null, report: { ...blank, lean: round2(worst.mm), asked: Math.round(asked) } };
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
  if (problems.length) return { move: null, report: { ...blank, lean: round2(worst.mm), asked: Math.round(asked) } };
  // (the lamp's even grid stops up to half a frame short of a move's end: its last pose is added, so that a move ends
  // where it was written to end)
  const played = resampled(slow, inside, FPS), end = inside[inside.length - 1];
  if (!near(played[played.length - 1], end, 0.005)) played.push([...end]);
  const move: Move = { fps: FPS, frames: played.map((frame) => frame.map(round2)), light, sounds, ...(held ? { held: true } : {}) };
  if (worst.mm > MAX_COG_MM * 0.85) notes.push(`It leans ${round2(worst.mm)} mm off its base at its furthest, close to the ${MAX_COG_MM} mm it may.`);
  return { move, report: { ok: true, problems, notes, seconds: round2(seconds(move)), lean: round2(worst.mm), asked: Math.round(asked), reads: reads(move) } };
}

/** One of the lamp's own recorded moves as it is played: 30 poses a second, its light as the lamp shows that feeling. */
export function recorded(name: string, light: LightKey[]): Move {
  const clip = CLIPS[name];
  const hz = clip.hz || 20;
  const times = clip.times || clip.frames.map((_, i) => i / hz);
  const inside = clip.frames.map((frame) => clamped(frame));
  return { fps: FPS, frames: resampled(stretched(times, inside, MAX_SPEED), inside, FPS).map((frame) => frame.map(round2)), light, sounds: [] };
}

/** A move as a recording the lamp's HAL takes (POST /servo/upload): its own columns, a row a pose. */
export function toCSV(move: Move): string {
  const rows = move.frames.map((frame, i) => [Math.round((i / move.fps) * 10000) / 10000, ...frame.map((value) => Math.round(value * 1000) / 1000)].join(','));
  return [`timestamp,${JOINTS.map((joint) => `${joint}.pos`).join(',')}`, ...rows].join('\n') + '\n';
}
