// A skill: a move with a name, as the row at the foot of the page holds it. The lamp's own are the moves it ships with
// (lampOS hal/recordings: 28 of its 29, the one left out, thinking_deep, being fifteen seconds of holding still, which the
// lamp itself plays for no feeling), each with the light the lamp shows that feeling in (hal/presets.py EMOTION_PRESETS for the
// effect and its speed, robots/lamp/presets.json for the hue; a feeling the lamp has no light for has one in the same
// family). After them, the skills taught at the school itself (taught.json): each was taught in a chat on this page, in
// a browser, on 1 December 2026 ("train a bunch of cool skills": the owner), and is kept as the draft the lamp wrote for
// the try that was liked, so it is made into a move, and checked as the real lamp checks one, every time the page
// loads (scripts/export-taught.mjs writes the file from a backend's log). Every visitor starts with both.
// A player's own are made in a chat and kept in their browser (store.ts).

import type { LightKey } from './led.ts';
import { made, recorded, type Draft, type Move } from './moves.ts';
import TAUGHT from './taught.json' with { type: 'json' };

/** What a skill's drawing can be (icons.tsx SkillMark draws them): chosen when a skill is kept, else by its name's words. */
export const MARKS = ['nod', 'shake', 'tilt', 'peek', 'bow', 'wiggle', 'look', 'wave', 'bye', 'dance', 'laugh', 'sad', 'shy', 'shock', 'scared',
  'think', 'listen', 'ok', 'sleep', 'stretch', 'breathe', 'heart', 'light', 'spark'] as const;
export type Mark = (typeof MARKS)[number];

export type Skill = {
  id: string;            // "lamp:nod" for one every visitor has (the lamp's own, or taught at the school), "own:<made>" for a player's
  name: string;          // its word, as a file would be called: "sneaky_peek"
  label: string;         // its name in the row: a word or two, eleven letters at most
  title: string;         // what it is, in one line
  mark: Mark;
  own: boolean;          // the player's own (taught in a chat); else the lamp's
  move: Move;
  made?: string;         // when it was kept
};

const look = (color: string, effect: LightKey['effect'], speed: number): LightKey[] => [{ t: 0, color, effect, speed }];
// [the recording, its name in the row, what it is, its drawing, its light]
const OWN: [string, string, string, Mark, LightKey[]][] = [
  ['greeting', 'Hello', 'Greets you', 'wave', look('#ff4dff', 'breathing', 0.3)],
  ['nod', 'Yes', 'Nods', 'nod', look('#b4ff5c', 'breathing', 0.5)],
  ['headshake', 'No', 'Shakes its head', 'shake', look('#ff4d3d', 'breathing', 0.5)],
  ['curious', 'Curious', 'Curious about something', 'tilt', look('#3df2ff', 'candle', 0.3)],
  ['happy_wiggle', 'Happy', 'A happy wiggle', 'wiggle', look('#ffe93d', 'candle', 0.2)],
  ['laugh', 'Laugh', 'Laughs', 'laugh', look('#b6ff3d', 'candle', 0.2)],
  ['shy', 'Shy', 'Shy', 'shy', look('#ff3d7a', 'breathing', 0.3)],
  ['music_groove', 'Groove', 'Dances to a groove', 'dance', look('#ff8a3d', 'rainbow', 1)],
  ['sad', 'Sad', 'Sad', 'sad', look('#3d7aff', 'breathing', 0.4)],
  ['excited', 'Excited', 'Excited', 'spark', look('#ff6a2b', 'candle', 0.5)],
  ['shock', 'Shock', 'Startled', 'shock', look('#ffffff', 'flash', 1)],
  ['fear', 'Scared', 'Scared', 'scared', look('#c9b8ff', 'candle', 0.5)],
  ['confused', 'Confused', 'Confused', 'tilt', look('#ffb43d', 'candle', 0.2)],
  ['listening', 'Listening', 'Listens', 'listen', look('#4d6bff', 'breathing', 0.3)],
  ['acknowledge', 'Got it', 'Acknowledges', 'ok', look('#3dff6e', 'breathing', 0.5)],
  ['goodbye', 'Goodbye', 'Says goodbye', 'bye', look('#ff3dbd', 'breathing', 0.5)],
  ['sleepy', 'Sleepy', 'Dozes off', 'sleep', look('#ffd9a8', 'off', 1)],
  ['stretching', 'Stretch', 'Stretches', 'stretch', look('#ffb86b', 'breathing', 0.6)],
  ['scanning', 'Look round', 'Looks round', 'look', look('#3db4ff', 'pulse', 0.3)],
  ['playful', 'Playful', 'Playful', 'wiggle', look('#ff8ad1', 'candle', 0.4)],
  ['idle', 'Breathe', 'Sits and breathes', 'breathe', look('#6bb8ff', 'breathing', 0.2)],
  ['music_chill', 'Chill', 'Dances to something slow', 'dance', look('#3dffb4', 'breathing', 0.3)],
  ['music_classical', 'Classical', 'Dances to classical music', 'dance', look('#ffe9c2', 'breathing', 0.3)],
  ['music_hiphop', 'Hip hop', 'Dances to hip hop', 'dance', look('#ff8a3d', 'rainbow', 1)],
  ['music_hype', 'Hype', 'Dances all out', 'dance', look('#ff8a3d', 'rainbow', 1.4)],
  ['music_jazz', 'Jazz', 'Dances to jazz', 'dance', look('#ffc24d', 'candle', 0.3)],
  ['music_rock', 'Rock', 'Dances to rock', 'dance', look('#ff8a3d', 'rainbow', 1)],
  ['music_waltz', 'Waltz', 'Dances a waltz', 'dance', look('#ffd9f2', 'breathing', 0.4)],
];
/** What a new row holds, in their order: four of the lamp's own and four taught at the school, with the ninth slot free
    for the first skill the player teaches. */
export const FIRST_ROW = ['greeting', 'nod', 'headshake', 'curious', 'big_sneeze', 'peekaboo', 'double_take', 'disco'].map((name) => `lamp:${name}`);

/** The lamp's recorded moves among the skills: its own, as lampOS ships them. */
export const RECORDED = OWN.length;

/** The skills taught at the school itself, each made from its draft. One whose draft no longer passes the lamp's checks
    is left out, and said (the tests hold every one of them to passing). */
function taught(): Skill[] {
  const out: Skill[] = [];
  for (const one of TAUGHT as unknown as { name: string; label: string; title: string; mark: string; draft: Draft }[]) {
    const { move, report } = made(one.draft);
    if (!move || !report.ok) { console.warn(`[lamp-school] the taught skill "${one.label}" does not pass the lamp's checks any more: ${report.problems.join(' ')}`); continue; }
    out.push({ id: `lamp:${one.name}`, name: one.name, label: one.label, title: one.title, mark: (MARKS as readonly string[]).includes(one.mark) ? (one.mark as Mark) : 'spark', own: false, move });
  }
  return out;
}

let own: Skill[] | null = null;
/** The skills every visitor has, as the lamp plays them, in the order the list of skills shows them: the eight of a new
    row, then the rest of the ones taught at the school, then the rest of the lamp's own recorded moves. */
export function lampsOwn(): Skill[] {
  if (!own) {
    const recordings: Skill[] = OWN.map(([clip, label, title, mark, light]) => ({ id: `lamp:${clip}`, name: clip, label, title, mark, own: false, move: recorded(clip, light) }));
    const all = [...taught(), ...recordings];
    const first = FIRST_ROW.map((id) => all.find((one) => one.id === id)).filter((one): one is Skill => Boolean(one));
    own = [...first, ...all.filter((one) => !first.includes(one))];
  }
  return own;
}

/** A skill's name in the row from whatever it was called: one line, eleven letters at most. */
const SMALL = new Set(['a', 'an', 'the', 'and', 'of', 'to', 'its', 'my']);
export const FITS = 11;
export function shortName(title: string): string {
  const all = title.replace(/[_\s]+/g, ' ').trim().split(' ').filter(Boolean);
  const kept = all.filter((word) => !SMALL.has(word.toLowerCase()));
  const words = (kept.length ? kept : all).slice(0, 3);
  if (!words.length) return 'Skill';
  const tries = [words, words.slice(0, 2), [words[0], words[words.length - 1]], words.slice(0, 1)].map((one) => one.join(' '));
  const text = tries.find((one) => one.length <= FITS) ?? words[0].slice(0, FITS);
  return text[0].toUpperCase() + text.slice(1).toLowerCase();
}
/** A skill's word from its name: letters, digits and underscores. */
export const wordOf = (label: string): string => label.trim().toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 40) || 'skill';
