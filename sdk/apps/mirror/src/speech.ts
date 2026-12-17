// A spoken line as mouth shapes over time, for a person's face (the MakeHuman visemes kept in the GLB). Spelling is a
// good enough guide at Mirror's distance: vowels open the mouth into their shape, m, b and p close it, and words start
// with a small nod. No audio is analysed, so it works with any voice or none.

/** The face shapes a track uses: the GLB's own viseme and expression names. */
export const SHAPES = ['aa_02', 'ey_eh_uh_04', 'y_iy_ih_ix_06', 'ow_08', 'w_uw_07', 'mouthPress'] as const;
export type Shape = typeof SHAPES[number];
export type Key = { at: number; shape: Shape | null; weight: number; word: boolean };
export type Track = { keys: Key[]; seconds: number; question: boolean; exclaim: boolean };

/** About 14 letters a second: an unhurried speaking voice. */
export const LETTERS_PER_SECOND = 14;

function shapeOf(c: string, next: string): [Shape | null, number] {
  if ('a'.includes(c)) return ['aa_02', 1];
  if ('e'.includes(c)) return ['ey_eh_uh_04', .85];
  if ('iy'.includes(c)) return ['y_iy_ih_ix_06', .8];
  if (c === 'o') return next === 'o' ? ['w_uw_07', .9] : ['ow_08', .95];
  if ('uw'.includes(c)) return ['w_uw_07', .9];
  if ('mbp'.includes(c)) return ['mouthPress', .8];
  if ('fv'.includes(c)) return ['ey_eh_uh_04', .25];
  return [null, 0.15];
}

/** The line's mouth track; `seconds` stretches it to a known duration (a voice's own length, or a stage step's). */
export function track(text: string, seconds?: number): Track {
  const clean = text.toLowerCase().replace(/[^a-z' ?!.,]/g, ' ');
  const keys: Key[] = [];
  let at = 0, word = true;
  const step = 1 / LETTERS_PER_SECOND;
  for (let i = 0; i < clean.length; i++) {
    const c = clean[i];
    if (c === ' ') { at += step; word = true; continue; }
    if ('.,!?'.includes(c)) { keys.push({ at, shape: null, weight: 0, word: false }); at += c === ',' ? 3 * step : 5 * step; word = true; continue; }
    const [shape, weight] = shapeOf(c, clean[i + 1] ?? '');
    keys.push({ at, shape, weight, word });
    word = false;
    at += step;
  }
  keys.push({ at, shape: null, weight: 0, word: false });
  const length = Math.max(at, step);
  const scale = seconds && seconds > 0 ? seconds / length : 1;
  for (const key of keys) key.at *= scale;
  return { keys, seconds: length * scale, question: /\?\s*$/.test(text), exclaim: /!\s*$/.test(text) };
}

/** Each shape's weight at `time`, eased between letters so the mouth never snaps; plus whether a word starts. */
export function mouthAt(t: Track, time: number): { weights: Record<Shape, number>; open: number; onset: number } {
  const weights = Object.fromEntries(SHAPES.map(s => [s, 0])) as Record<Shape, number>;
  const keys = t.keys;
  let i = 0;
  while (i < keys.length - 1 && keys[i + 1].at <= time) i++;
  const a = keys[i], b = keys[Math.min(i + 1, keys.length - 1)];
  const span = Math.max(1e-6, b.at - a.at);
  const k = Math.min(1, Math.max(0, (time - a.at) / span));
  const ease = k * k * (3 - 2 * k);
  if (a.shape) weights[a.shape] += a.weight * (1 - ease);
  if (b.shape) weights[b.shape] += b.weight * ease;
  const open = time >= t.seconds ? 0 : (a.shape && a.shape !== 'mouthPress' ? a.weight * (1 - ease) : .1) * .55
    + (b.shape && b.shape !== 'mouthPress' ? b.weight * ease : .1) * .45;
  // A word's start, fading over 0.25 s: the head nods a little with it.
  let onset = 0;
  for (let j = i; j >= 0 && time - keys[j].at < .25; j--) if (keys[j].word) { onset = 1 - (time - keys[j].at) / .25; break; }
  return { weights, open: Math.min(1, open), onset };
}

/** Speech with no words known: a plausible babble of syllables for `seconds`. */
export function babble(seconds: number, seed = 1) {
  const syllables = ['ba', 'de', 'li', 'mo', 'ta', 'ne', 'so', 'wu', 'ka', 'pi', 'ro', 'ye'];
  let text = '', n = seed;
  while (text.length < seconds * LETTERS_PER_SECOND) {
    n = (n * 1103515245 + 12345) >>> 0;
    text += syllables[n % syllables.length] + (n % 5 === 0 ? ' ' : n % 17 === 0 ? ', ' : '');
  }
  return track(text, seconds);
}
