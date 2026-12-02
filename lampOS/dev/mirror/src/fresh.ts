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
