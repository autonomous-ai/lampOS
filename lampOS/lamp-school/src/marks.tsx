// A skill's drawing in the row: the move itself, in one weight and one colour, on a grid of 24 with a line of 2.
// One for each kind of thing
// a lamp does (skills.ts MARKS); a skill kept with none has the one its name's words ask for, and the rest a spark.

import type { ReactNode } from 'react';
import { MARKS, type Mark } from './lamp/skills.ts';

const path: Record<Mark, ReactNode> = {
  // (up and down: yes)
  nod: <><path d="M12 4v16" /><path d="M8 8l4-4 4 4" /><path d="M8 16l4 4 4-4" /></>,
  // (side to side: no)
  shake: <><path d="M4 12h16" /><path d="M8 8l-4 4 4 4" /><path d="M16 8l4 4-4 4" /></>,
  // (the head cocked: a slanted line, and the turn that put it there)
  tilt: <><path d="M5 17l13-6" /><path d="M14 4.5a7 7 0 0 1 5.5 3.5" /><path d="M19.8 4.300l-.300 3.700-3.700-.300" /></>,
  // (over an edge, a look)
  peek: <><path d="M3 16h18" /><path d="M7 16a5 5 0 0 1 10 0" /><path d="M12 12.500h.01" /></>,
  // (forward and down)
  bow: <><path d="M5 6c8 0 12 4 12 12" /><path d="M13 14.500l4 3.500 4-3.500" /></>,
  wiggle: <><path d="M3 9c3-4 6-4 9 0s6 4 9 0" /><path d="M3 16c3-4 6-4 9 0s6 4 9 0" /></>,
  look: <><path d="M2.500 12s3.500-6 9.500-6 9.500 6 9.500 6-3.500 6-9.500 6-9.500-6-9.500-6z" /><circle cx="12" cy="12" r="2.500" /></>,
  // (a hand, up)
  wave: <><path d="M7.500 13V7M10.500 12V4.500M13.500 12V5.500M16.500 13.500V8" /><path d="M7.500 13v1.500c0 3 2 5.500 4.500 5.500s4.500-2.500 4.500-5.500V13" /></>,
  // (out of the door)
  bye: <><path d="M9 5H6v14h3" /><path d="M13 8l4 4-4 4" /><path d="M17 12H9" /></>,
  dance: <><path d="M9 18V6l10-2v12" /><circle cx="6.500" cy="18" r="2.500" /><circle cx="16.500" cy="16" r="2.500" /></>,
  laugh: <><path d="M8 8.500h.01M16 8.500h.01" /><path d="M7 13h10a5 5 0 0 1-10 0z" /></>,
  sad: <><path d="M8 9h.01M16 9h.01" /><path d="M8 17c1-1.800 2.400-2.700 4-2.700s3 .9 4 2.700" /></>,
  // (eyes shut, a small mouth, a blush)
  shy: <><path d="M6.500 10c.9.800 2.100.800 3 0M14.500 10c.9.800 2.100.800 3 0" /><path d="M11 15.500h2" /><path d="M5 14.500h.01M19 14.500h.01" /></>,
  shock: <><path d="M12 4v9" /><path d="M12 17.500v.5" /><path d="M5 6l2.500 2.500M19 6l-2.500 2.500" /></>,
  // (a tremble)
  scared: <path d="M3 12l3-5 3 10 3-10 3 10 3-10 3 5" />,
  think: <><circle cx="14" cy="9" r="5.500" /><path d="M8 16.500h.01M5 19.500h.01" /></>,
  listen: <><path d="M6 12h.01" /><path d="M10 8.500a5 5 0 0 1 0 7" /><path d="M13.500 5.500a9 9 0 0 1 0 13" /><path d="M17 3a13 13 0 0 1 0 18" /></>,
  ok: <path d="M5 12.500l4.500 4.500L19 7" />,
  sleep: <><path d="M4 6h7l-7 8h7" /><path d="M14 12h6l-6 7h6" /></>,
  // (as far as it reaches, both ways)
  stretch: <><path d="M6 18L18 6" /><path d="M12.500 6H18v5.500" /><path d="M11.500 18H6v-5.500" /></>,
  breathe: <path d="M3 12c3-5 6-5 9 0s6 5 9 0" />,
  heart: <path d="M12 19.500s-7-4.200-7-9.500a3.900 3.900 0 0 1 7-2.200 3.900 3.900 0 0 1 7 2.200c0 5.300-7 9.500-7 9.500z" />,
  light: <><circle cx="12" cy="12" r="3.500" /><path d="M12 3.500v2M12 18.500v2M3.500 12h2M18.500 12h2M6 6l1.400 1.400M16.600 16.600L18 18M6 18l1.400-1.400M16.600 7.400L18 6" /></>,
  spark: <path d="M13 3L6 13h5l-1 8 7-10h-5z" />,
};

/** The drawing a skill's name asks for, by its words, where it was kept with none. */
const SAID: [RegExp, Mark][] = [
  [/\byes\b|\bnod|\bagree/, 'nod'],
  [/\bno\b|\bshake|\bdisagree|\brefus/, 'shake'],
  [/\bpeek|\bpeep|\bsneak|\bspy\b|\bhide/, 'peek'],
  [/\bbow\b|\bthank|\bcurts/, 'bow'],
  [/\bhello|\bhi\b|\bhey\b|\bwave|\bgreet|\bwelcome/, 'wave'],
  [/\bbye|\bfarewell|\bleave/, 'bye'],
  [/\bdanc|\bgroov|\bboogie|\bwaltz|\bjazz|\bbeat\b|\bmusic|\bbop\b/, 'dance'],
  [/\blaugh|\bgiggl|\bchuckl|\bfunny|\bjoke/, 'laugh'],
  [/\bsad\b|\bcry|\bsorry|\bdroop|\bsulk|\bmope|\bdisappoint/, 'sad'],
  [/\bshy\b|\bbashful|\bblush|\bcoy\b|\bembarrass/, 'shy'],
  [/\bshock|\bsurpris|\bstartl|\bgasp|\bwow\b|\bwhoa/, 'shock'],
  [/\bscared|\bfear|\bafraid|\btrembl|\bshiver|\bfright|\bnervous/, 'scared'],
  [/\bthink|\bponder|\bwonder|\bhmm/, 'think'],
  [/\blisten|\bhear\b/, 'listen'],
  [/\bok\b|\bokay|\bgot it|\bdone\b|\backnowledg|\bproud|\bgood job/, 'ok'],
  [/\bsleep|\bdoze|\byawn|\btired|\bnap\b|\bnight/, 'sleep'],
  [/\bstretch|\bwake/, 'stretch'],
  [/\bbreath|\bcalm|\brelax|\bidle|\bsigh/, 'breathe'],
  [/\blove|\bheart|\bcare|\bhug|\bcuddl/, 'heart'],
  [/\blight|\bglow|\bshine|\bflash|\bblink|\bsun/, 'light'],
  [/\blook|\bscan|\bsearch|\bwatch|\bsee\b/, 'look'],
  [/\bcurious|\btilt|\bconfus|\bpuzzl|\bhuh\b|\bquestion/, 'tilt'],
  [/\bhappy|\bwiggl|\bjoy|\bexcit|\bplay|\byay\b|\bcheer|\bcelebrat/, 'wiggle'],
];
export const markOf = (mark: string | undefined, name: string): Mark => {
  if (mark && (MARKS as readonly string[]).includes(mark)) return mark as Mark;
  const words = name.replace(/_/g, ' ').toLowerCase();
  return SAID.find(([said]) => said.test(words))?.[1] ?? 'spark';
};

export function SkillMark({ mark, name = '', size = 24 }: { mark?: string; name?: string; size?: number }) {
  const which = markOf(mark, name);
  return (
    <svg className="srow-mark" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"
      strokeLinejoin="round" aria-hidden="true" data-mark={which}>
      {path[which]}
    </svg>
  );
}
