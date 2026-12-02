// What the page and the backend say to each other (server/index.ts, src/api.ts): the one contract between them.
//
//   GET  /api/health                 -> Health
//   POST /api/chats                  -> { id }        a new chat, to teach one new move
//   POST /api/play <lamp move file>  -> { ok }        play it on the lamp beside the page, where one is set (health.lamp)
//   POST /api/chats/<id>/say {text, ai?}  -> text/event-stream: one `data: <ChatEvent as JSON>` a line pair, ending
//                                       with {type:"done"}; the page hanging up stops the lamp's turn. `ai`: the AI
//                                       the person chose (an Ai's id); left out, the backend's usual one
//
// A chat is one Claude Code session, which answers as the lamp and has three tools of the page's own:
// try_move (a draft made into a move, checked as the real lamp checks one, and played on the page), keep_move (the
// try the person liked, kept under a name) and look_at (one of the lamp's own clips, read out).

import type { Motion, Report } from './motion.ts';
import type { Mark } from './moves.ts';

/** An AI the lamp can think with, as the chat's picker shows it: "DeepSeek", free; "Opus 5.5", on your Claude plan. */
export type Ai = {
  id: string;
  name: string;
  /** "free", or whose it is: "your Claude plan". */
  note: string;
  /** Whether it can answer now; and why not, in a sentence for the person. */
  ready: boolean;
  why?: string;
};

export type Health = {
  ok: boolean;
  /** Whether a chat can be had with the usual AI, and why not, in a sentence for the person. */
  ready: boolean;
  why?: string;
  model: string;
  effort: string;
  /** Every AI offered here, in the picker's order, and the one a person who has chosen nothing is answered by. */
  ais?: Ai[];
  ai?: string;
  /** A lamp is set beside the page (LAMP_SCHOOL_LAMP): a move played here is played on it too. */
  lamp?: boolean;
};

export type ChatEvent =
  /** The lamp's words as they come, a piece at a time. */
  | { type: 'delta'; text: string }
  /** A whole block of the lamp's words: what the pieces before it made, to be shown in their place. */
  | { type: 'text'; text: string }
  /** What the lamp is doing while it has not spoken: "working it out", "trying it". */
  | { type: 'doing'; what: string }
  /** A try: the move to play now, its number in this chat, and what the lamp's checks said of it. */
  | { type: 'attempt'; n: number; motion: Motion; report: Report }
  /** A draft the lamp's checks refused (it leaned too far, a name was wrong): the lamp is told and tries again by itself. */
  | { type: 'refused'; problems: string[] }
  /** Try `n` is kept as a move, under this name. */
  | { type: 'kept'; n: number; name: string; label: string; title: string; mark: Mark }
  /** The turn could not go on; said to the person as it is. */
  | { type: 'error'; message: string }
  /** The turn is over. */
  | { type: 'done' };
