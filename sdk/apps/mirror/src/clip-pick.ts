// Which part of a recording a clip starts with, and how its trim handles move.
// All times are WebCodecs microseconds on the replay's performance clock.
export type Span = { start: number; end: number };
/** One moment run seen on sim/stage: from its first playing update to its last. */
export type Run = { id: string; title: string; start: number; end?: number; met: number; total: number };
/** A caption line as it stood at time t. Later lines replace it. */
export type Cue = { t: number; text: string; who: 'robot' | 'person' };

export const MIN_US = 1_000_000;
const LEAD_US = 500_000, TAIL_US = 1_500_000;
export const CUE_US = 4_800_000;

/** A run's whole span, from just before its story to just after its result. */
export function runSpan(span: Span, run: Run): Span {
  return { start: Math.max(span.start, run.start - LEAD_US), end: Math.min(span.end, (run.end ?? span.end) + TAIL_US) };
}

/** Whether `span` of a recording heard nothing, given when sound reached it (at most one
    time per `step`, each covering the step after it). */
export function silentIn(audible: number[], span: Span, step = 250_000) {
  return !audible.some(t => t + step > span.start && t < span.end);
}

/** Move one handle, keeping at least MIN_US selected inside `span`. */
export function trim(span: Span, selected: Span, edge: 'start' | 'end', to: number): Span {
  const shortest = Math.min(MIN_US, span.end - span.start);
  if (edge === 'start') return { start: Math.max(span.start, Math.min(to, selected.end - shortest)), end: selected.end };
  return { start: selected.start, end: Math.min(span.end, Math.max(to, selected.start + shortest)) };
}

/** The caption showing at time t: the newest line, for a few seconds after it last changed. */
export function cueAt(cues: Cue[], t: number) {
  let lo = 0, hi = cues.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (cues[mid].t <= t) lo = mid + 1; else hi = mid;
  }
  const cue = cues[lo - 1];
  return cue && t - cue.t < CUE_US && cue.text ? cue : undefined;
}
