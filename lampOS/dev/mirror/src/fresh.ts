// How old what Mirror shows is. A camera picture says when it was captured, by the lamp's own clock; this computer's
// clock may differ from the lamp's by any amount, and a picture may come late (a slow network, a queue in the bridge).
// So a picture's age is the lamp's time now less its capture time, with the lamp's time now worked out from the
// messages themselves: every message on the bus carries the time it was sent, by the lamp's clock (lamp-bridge puts it
// in each message's frame). The least difference seen between this computer's clock at arrival and that time, over
// the last minute, is the two clocks' difference plus the quickest delivery; this computer's clock less it is the
// lamp's time now. The camera's own frames carry their capture time there, not a sending time, so they are left out.
// A capture time that is missing, not a time, or ahead of the lamp's clock is said as such, not taken as fresh.

/** How long the least difference is kept, in seconds (one least a second). */
const WINDOW_S = 60;
/** A capture time this far (s) ahead of the lamp's time now is not believed. */
const AHEAD_S = 1;

export class LampClock {
  private least = new Map<number, number>(); // second (this computer's) -> the least difference (ms) in it

  /** A message's sending time by the lamp's clock (ns since 1970), arrived at `wallMs` by this computer's clock. */
  note(sentNs: bigint, wallMs = Date.now()): void {
    if (sentNs <= 0n) return;
    const difference = wallMs - Number(sentNs / 1_000_000n);
    const second = Math.floor(wallMs / 1000);
    const was = this.least.get(second);
    if (was === undefined || difference < was) this.least.set(second, difference);
    if (this.least.size > WINDOW_S + 5) {
      for (const at of this.least.keys()) if (at <= second - WINDOW_S) this.least.delete(at);
    }
  }

  /** The lamp's time now (ms since 1970, by its clock), or null before any message has said it. */
  lampNowMs(wallMs = Date.now()): number | null {
    const second = Math.floor(wallMs / 1000);
    let least: number | null = null;
    for (const [at, difference] of this.least) if (at > second - WINDOW_S && (least === null || difference < least)) least = difference;
    return least === null ? null : wallMs - least;
  }
}

/** A picture's age in seconds, or null with the reason it cannot be told; `basis` says whose clock it is by. */
export type Age = { seconds: number | null; why: string; basis: 'lamp' | 'computer' | 'none' };

/** The age of a picture captured at `stamp` (foxglove's {sec, nsec}, by the lamp's clock): against the lamp's time
    now if it is known (`lampNowMs`), else against this computer's clock (`wallMs`), which is said to be a guess. */
export function captureAge(stamp: unknown, lampNowMs: number | null, wallMs = Date.now()): Age {
  const { sec, nsec } = (stamp ?? {}) as { sec?: unknown; nsec?: unknown };
  const nanos = nsec ?? 0;
  if (typeof sec !== 'number' || !Number.isFinite(sec) || sec <= 0 || typeof nanos !== 'number' || !Number.isFinite(nanos) || nanos < 0 || nanos >= 1e9) {
    return { seconds: null, why: 'no capture time', basis: 'none' };
  }
  const capturedMs = sec * 1000 + nanos / 1e6;
  const basis = lampNowMs === null ? 'computer' : 'lamp';
  const age = ((lampNowMs ?? wallMs) - capturedMs) / 1000;
  if (age < -AHEAD_S) {
    const whose = basis === 'lamp' ? "the lamp's clock" : "this computer's clock (the lamp's is not known yet)";
    return { seconds: null, why: `capture time ${ago(-age)} ahead of ${whose}`, basis };
  }
  return { seconds: Math.max(0, age), why: '', basis };
}

/** A span in words: "0.4 s", "12 s", "3 min", "1.0 h", "26 h". */
export function ago(seconds: number): string {
  if (seconds < 10) return `${seconds.toFixed(1)} s`;
  if (seconds < 120) return `${Math.round(seconds)} s`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${(seconds / 3600).toFixed(seconds < 36_000 ? 1 : 0)} h`;
}

// ------------------------------------------------------------------ the light the lamp shows

/** How long a `light/drawn` holds: the ring says what it drew when it changes and once a second, each lasting 3 s
    (crates/voice ring_light.rs, DRAWN_TOPIC published with STATE_LASTS); `light/state` is said and lasts the same. */
export const LIGHT_LASTS_MS = 3000;
export type LightSource = 'light/drawn' | 'light/state';

/** The ten colours a light may be (crates/msgs Light::COLOURS). */
export const LIGHT_COLOURS: readonly string[] = ['yellow', 'red', 'green', 'blue', 'cyan', 'purple', 'orange', 'pink', 'white', 'warm'];
/** A light as the lamp says it (lamp_msgs/Light). */
export type Light = { on: boolean; colour: string; level: number };

/** `value` as a light, if it is one as crates/msgs Light::check holds it: `on` true or false, `colour` one of the ten,
    `level` a whole number from 1 to 5. Anything else (null, {}, a colour or a level there is not) is no light. */
export function lightOf(value: unknown): Light | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null;
  const { on, colour, level } = value as Record<string, unknown>;
  if (typeof on !== 'boolean' || typeof colour !== 'string' || !LIGHT_COLOURS.includes(colour)) return null;
  if (typeof level !== 'number' || !Number.isInteger(level) || level < 1 || level > 5) return null;
  return { on, colour, level };
}

/** The light Mirror shows, where it is from, and whether it is current. */
export type Shown = { light: Light; source: LightSource; stale: boolean };
type Heard = { light: Light; arrivedMs: number; sentMs: number };

/** Which light Mirror's ring shows. What the ring drew (`light/drawn`: a program's glow from `light/request`
    included) while it is current; else the person's own light (`light/state`), current or not; else, if that was
    never heard, the last drawn light, not current. Current means said within LIGHT_LASTS_MS, by its arrival here and,
    once the lamp's clock is known, by its sending time too (a kept value the bridge hands over on subscribing can be
    long past). Only a light there is is taken: a message that is not one (null, {}, a colour or level there is not)
    is passed over, and the light before it stands. Being current is read at each call, so a caller that calls on a
    timer sees a light go out of date with no message. */
export class ShownLight {
  private state: Heard | null = null;
  private drawn: Heard | null = null;

  /** A `light/state` message; false if it is no light. */
  fromState(value: unknown, sentNs = 0n, arrivedMs = performance.now()): boolean {
    const light = lightOf(value);
    if (light) this.state = { light, arrivedMs, sentMs: Number(sentNs / 1_000_000n) };
    return light !== null;
  }

  /** A `light/drawn` message; false if it is no light. */
  fromDrawn(value: unknown, sentNs = 0n, arrivedMs = performance.now()): boolean {
    const light = lightOf(value);
    if (light) this.drawn = { light, arrivedMs, sentMs: Number(sentNs / 1_000_000n) };
    return light !== null;
  }

  /** The light to show now, or null before any light was heard. */
  now(nowMs = performance.now(), lampNowMs: number | null = null): Shown | null {
    const current = (heard: Heard) =>
      nowMs - heard.arrivedMs <= LIGHT_LASTS_MS && (lampNowMs === null || heard.sentMs <= 0 || lampNowMs - heard.sentMs <= LIGHT_LASTS_MS);
    if (this.drawn && current(this.drawn)) return { light: this.drawn.light, source: 'light/drawn', stale: false };
    if (this.state) return { light: this.state.light, source: 'light/state', stale: !current(this.state) };
    if (this.drawn) return { light: this.drawn.light, source: 'light/drawn', stale: true };
    return null;
  }
}
