// The chats the backend holds, in memory and nowhere else: each is one Claude Code session that answers as the lamp
// (agent.ts), the tries it has made (mcp.ts try_move), and, while a turn runs, the page's open stream to say them to.
// A chat is to teach one new skill; when the backend stops, its chats are gone, and the skills kept from them are in
// the person's browser.

import { randomBytes, randomUUID } from 'node:crypto';
import type { Move, Report } from '../src/lamp/moves.ts';
import type { ChatEvent } from '../src/lamp/wire.ts';
import { usual, type Chosen } from './ais.ts';

export type Try = { n: number; move: Move; report: Report };
export type Chat = {
  id: string;                 // as the page names it
  session: string;            // Claude Code's own id for it
  token: string;              // what Claude Code shows the tool endpoint for this chat, and nobody else has
  begun: boolean;             // its session is there: a turn after the first resumes it
  ai: Chosen;                 // the AI its session is with (ais.ts): another one chosen begins a session of its own
  carry: boolean;             // its next turn begins a new session, to be told what was said so far
  busy: boolean;              // a turn is running: one at a time
  tries: Try[];               // the newest KEPT_TRIES, with their moves
  count: number;              // tries made so far: a try's number is its place among all of them
  tooLong: number;            // the count of tries when a draft was last sent back for its length (mcp.ts): once between tries
  said: { who: 'person' | 'lamp'; text: string }[];      // what was said, to carry a chat on if its session is lost
  send: ((event: ChatEvent) => void) | null;             // the open stream of the turn under way
  stop: (() => void) | null;                             // ends the turn under way
  touched: number;
};

const MOST = 200;                      // chats held at once: the one least lately used goes first
const IDLE = 6 * 3600 * 1000;          // ms a chat nobody has used is held
export const KEPT_TRIES = 30;          // tries of a chat held with their moves (each is tens of kilobytes)
export const SAID_MOST = 60;           // lines of a chat kept for carrying it on

const chats = new Map<string, Chat>();
const tokens = new Map<string, Chat>();

function tidy(now: number): void {
  for (const chat of chats.values()) {
    if (!chat.busy && now - chat.touched > IDLE) drop(chat);
  }
  if (chats.size < MOST) return;
  const idle = [...chats.values()].filter((chat) => !chat.busy).sort((a, b) => a.touched - b.touched);
  for (const chat of idle.slice(0, chats.size - MOST + 1)) drop(chat);
}
function drop(chat: Chat): void {
  chats.delete(chat.id);
  tokens.delete(chat.token);
}

/** A new chat. None when every chat the backend can hold is in a turn. */
export function open(): Chat | null {
  const now = Date.now();
  tidy(now);
  if (chats.size >= MOST) return null;
  const chat: Chat = { id: randomBytes(9).toString('base64url'), session: randomUUID(), token: randomBytes(24).toString('base64url'),
    begun: false, ai: usual(), carry: false, busy: false, tries: [], count: 0, tooLong: -1, said: [], send: null, stop: null, touched: now };
  chats.set(chat.id, chat);
  tokens.set(chat.token, chat);
  return chat;
}
export const chatOf = (id: string): Chat | undefined => chats.get(id);
/** Whose chat a tool call is for, by the token it carries. */
export const chatOfToken = (token: string): Chat | undefined => tokens.get(token);
export const howMany = (): { chats: number; busy: number } => ({ chats: chats.size, busy: [...chats.values()].filter((chat) => chat.busy).length });

/** Said to the page, if it is listening: a tool's try or what was kept goes out through the turn's own stream. */
export function send(chat: Chat, event: ChatEvent): void {
  chat.touched = Date.now();
  chat.send?.(event);
}
/** A try put among the chat's own. */
export function tried(chat: Chat, move: Move, report: Report): Try {
  chat.count += 1;
  const one: Try = { n: chat.count, move, report };
  chat.tries.push(one);
  if (chat.tries.length > KEPT_TRIES) chat.tries.splice(0, chat.tries.length - KEPT_TRIES);
  return one;
}
/** A line of the chat kept, in case its session has to be begun again. */
export function noted(chat: Chat, who: 'person' | 'lamp', text: string): void {
  const line = text.trim();
  if (!line) return;
  chat.said.push({ who, text: line.slice(0, 2000) });
  if (chat.said.length > SAID_MOST) chat.said.splice(0, chat.said.length - SAID_MOST);
}
/** Every chat forgotten: the tests' own. */
export function forgetAll(): void {
  chats.clear();
  tokens.clear();
}
