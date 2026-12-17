import { momentCaption } from './moment-text.ts';

// Which part of a recording a clip starts with, and how its trim handles move.
// All times are WebCodecs microseconds on the replay's performance clock.
export type Span = { start: number; end: number };
/** One moment run seen on sim/stage: from its first playing update to its last. */
export type Run = { id: string; title: string; start: number; end?: number; met: number; total: number };
/** A caption line as it stood at time t. Later lines replace it. A story line is the
    moment's own narration from the simulator's stage ("The build failed: 3 tests"). */
export type Cue = { t: number; text: string; who: 'robot' | 'person' | 'story'; said?: string };

export const MIN_US = 1_000_000;
const LEAD_US = 500_000, TAIL_US = 1_500_000;
export const CUE_US = 4_800_000;

/** A run's whole span, from just before its story to just after its result. */
export function runSpan(span: Span, run: Run): Span {
  return { start: Math.max(span.start, run.start - LEAD_US), end: Math.min(span.end, (run.end ?? span.end) + TAIL_US) };
}

/** Move one handle, keeping at least MIN_US selected inside `span`. */
export function trim(span: Span, selected: Span, edge: 'start' | 'end', to: number): Span {
  const shortest = Math.min(MIN_US, span.end - span.start);
  if (edge === 'start') return { start: Math.max(span.start, Math.min(to, selected.end - shortest)), end: selected.end };
  return { start: selected.start, end: Math.min(span.end, Math.max(to, selected.start + shortest)) };
}

/** The recorded caption keeps the stage's wording. Keep the spoken part separately
    so addCue can recognize the same line arriving on voice/heard. */
export function stageCue(t: number, caption: string): Cue | undefined {
  const text = momentCaption(caption);
  if (!text) return;
  const said = caption.match(/^.+? says?: (.+)$/)?.[1];
  return said ? { t, text, who: 'person', said } : { t, text, who: 'story' };
}

/** Add a caption unless the robot's ears report exactly the words a stage utterance
    has just shown: the stage says "You: Yes!" a moment before voice/heard says "Yes!".
    `heard` marks a voice/heard line; `said` on a stage cue holds its spoken words.
    Robot replies and any other line are always kept, even when they repeat words. */
export function addCue(cues: Cue[], cue: Cue, heard = false) {
  const last = cues.at(-1);
  if (heard && last?.said !== undefined && cue.t - last.t < 2_500_000 && cue.text === last.said) return false;
  cues.push(cue);
  return true;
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
