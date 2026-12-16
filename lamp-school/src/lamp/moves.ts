// A move: a motion (motion.ts) with a name, as the row at the foot of the page holds it. The owner's word for it,
// 1 December 2026: these are moves, not skills (a skill, on the lamp, is a thing with rules and permissions of its
// own, which may play a move: docs/skill-format.md). The lamp's own moves are its gestures, which its body plays
// (crates/body/src/clips/data.rs, by name through the lamp's `gesture`: the 19 a computer may ask for, and the two it
// also makes by itself, `idle` and `scanning`; docs/control.md), each with a light the page gives it for the feeling
// it shows. After them, the moves taught at the school itself (taught.json): each was taught in a chat on this page,
// in a browser, on 1 December 2026, at the owner's ask, and is kept as a draft, so it is made into a motion, and
// checked as the lamp checks one, every time the page loads (scripts/export-taught.mjs writes the file from a
// backend's log; the fifteen there now were written for the first lamp software's body and brought over by
// scripts/convert-v1-taught.mjs). Every visitor starts with both.
// A player's own are made in a chat and kept in their browser (store.ts).

import type { LightKey } from './led.ts';
import { made, recorded, type Draft, type Motion } from './motion.ts';
import TAUGHT from './taught.json' with { type: 'json' };

/** What a move's drawing can be (marks.tsx MoveMark draws them): chosen when a move is kept, else by its name's words. */
export const MARKS = ['nod', 'shake', 'tilt', 'peek', 'bow', 'wiggle', 'look', 'wave', 'bye', 'dance', 'laugh', 'sad', 'shy', 'shock', 'scared',
  'think', 'listen', 'ok', 'sleep', 'stretch', 'breathe', 'heart', 'light', 'spark'] as const;
export type Mark = (typeof MARKS)[number];

export type Move = {
  id: string;            // "lamp:nod" for one every visitor has (the lamp's own, or taught at the school), "own:<made>" for a player's
  name: string;          // its word, as a file would be called: "sneaky_peek"
  label: string;         // its name in the row: a word or two, eleven letters at most
  title: string;         // what it is, in one line
  mark: Mark;
  own: boolean;          // the player's own (taught in a chat); else the lamp's
  motion: Motion;        // what the lamp plays for it
  made?: string;         // when it was kept
};

const look = (color: string, effect: LightKey['effect'], speed: number): LightKey[] => [{ t: 0, color, effect, speed }];
// The lamp's gestures: [the clip, its name in the row, what it is, its drawing, its light]
const GESTURES: [string, string, string, Mark, LightKey[]][] = [
  ['greeting', 'Hello', 'Greets you', 'wave', look('#ff4dff', 'breathing', 0.3)],
  ['nod', 'Yes', 'Nods', 'nod', look('#b4ff5c', 'breathing', 0.5)],
  ['headshake', 'No', 'Shakes its head', 'shake', look('#ff4d3d', 'breathing', 0.5)],
  ['curious', 'Curious', 'Curious about something', 'tilt', look('#3df2ff', 'candle', 0.3)],
  ['happy', 'Happy', 'A happy wiggle', 'wiggle', look('#ffe93d', 'candle', 0.2)],
  ['laugh', 'Laugh', 'Laughs', 'laugh', look('#b6ff3d', 'candle', 0.2)],
  ['shy', 'Shy', 'Shy', 'shy', look('#ff3d7a', 'breathing', 0.3)],
  ['caring', 'Caring', 'Bows its head, caring', 'heart', look('#ff9ec4', 'breathing', 0.4)],
  ['excited', 'Excited', 'Excited, twice over', 'spark', look('#ff6a2b', 'candle', 0.5)],
  ['surprised', 'Surprised', 'Startled', 'shock', look('#ffffff', 'flash', 1)],
  ['confused', 'Confused', 'Confused', 'tilt', look('#ffb43d', 'candle', 0.2)],
  ['acknowledge', 'Got it', 'Acknowledges', 'ok', look('#3dff6e', 'breathing', 0.5)],
  ['sleepy', 'Sleepy', 'Dozes off', 'sleep', look('#ffd9a8', 'off', 1)],
  ['stretching', 'Stretch', 'Stretches', 'stretch', look('#ffb86b', 'breathing', 0.6)],
  ['scanning', 'Look round', 'Looks round', 'look', look('#3db4ff', 'pulse', 0.3)],
  ['idle', 'Breathe', 'Stands and sways a little', 'breathe', look('#6bb8ff', 'breathing', 0.2)],
  ['dance_groove', 'Groove', 'Dances to a groove', 'dance', look('#ff8a3d', 'rainbow', 1)],
  ['dance_chill', 'Chill', 'Dances to something slow', 'dance', look('#3dffb4', 'breathing', 0.3)],
  ['dance_hype', 'Hype', 'Dances all out', 'dance', look('#ff8a3d', 'rainbow', 1.4)],
  ['dance_jazz', 'Jazz', 'Dances to jazz', 'dance', look('#ffc24d', 'candle', 0.3)],
  ['dance_waltz', 'Waltz', 'Dances a waltz', 'dance', look('#ffd9f2', 'breathing', 0.4)],
];
/** What a new row holds, in their order: four of the lamp's own and four taught at the school, with the ninth slot free
    for the first move the player teaches. */
export const FIRST_ROW = ['greeting', 'nod', 'headshake', 'curious', 'big_sneeze', 'peekaboo', 'double_take', 'disco'].map((name) => `lamp:${name}`);

/** How many of the moves are the lamp's own gestures: its body's clips. */
export const GESTURE_MOVES = GESTURES.length;

/** The moves taught at the school itself, each made from its draft. One whose draft no longer passes the lamp's checks
    is left out, and said (the tests hold every one of them to passing). */
function taught(): Move[] {
  const out: Move[] = [];
  for (const one of TAUGHT as unknown as { name: string; label: string; title: string; mark: string; draft: Draft }[]) {
    const { motion, report } = made(one.draft);
    if (!motion || !report.ok) { console.warn(`[lamp-school] the taught move "${one.label}" does not pass the lamp's checks any more: ${report.problems.join(' ')}`); continue; }
    out.push({ id: `lamp:${one.name}`, name: one.name, label: one.label, title: one.title, mark: (MARKS as readonly string[]).includes(one.mark) ? (one.mark as Mark) : 'spark', own: false, motion });
  }
  return out;
}

let own: Move[] | null = null;
/** The moves every visitor has, as the lamp plays them, in the order the list of moves shows them: the eight of a new
    row, then the rest of the ones taught at the school, then the rest of the lamp's own gestures. */
export function lampsOwn(): Move[] {
  if (!own) {
    const gestures: Move[] = GESTURES.map(([clip, label, title, mark, light]) => ({ id: `lamp:${clip}`, name: clip, label, title, mark, own: false, motion: recorded(clip, light) }));
    const all = [...taught(), ...gestures];
    const first = FIRST_ROW.map((id) => all.find((one) => one.id === id)).filter((one): one is Move => Boolean(one));
    own = [...first, ...all.filter((one) => !first.includes(one))];
  }
  return own;
}

/** A move's name in the row from whatever it was called: one line, eleven letters at most. */
const SMALL = new Set(['a', 'an', 'the', 'and', 'of', 'to', 'its', 'my']);
export const FITS = 11;
export function shortName(title: string): string {
  const all = title.replace(/[_\s]+/g, ' ').trim().split(' ').filter(Boolean);
  const kept = all.filter((word) => !SMALL.has(word.toLowerCase()));
  const words = (kept.length ? kept : all).slice(0, 3);
  if (!words.length) return 'Move';
  const tries = [words, words.slice(0, 2), [words[0], words[words.length - 1]], words.slice(0, 1)].map((one) => one.join(' '));
  const text = tries.find((one) => one.length <= FITS) ?? words[0].slice(0, FITS);
  return text[0].toUpperCase() + text.slice(1).toLowerCase();
}
/** A move's word from its name: letters, digits and underscores. */
export const wordOf = (label: string): string => label.trim().toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 40) || 'move';
