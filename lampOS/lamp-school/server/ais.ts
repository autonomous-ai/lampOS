// Which AI answers as the lamp (the owner, 1 December 2026: DeepSeek for free, or bring your own login):
// - DeepSeek, free: this backend pays for it, through the lamp project's own relay, as the lamp itself asks DeepSeek
//   (lampOS/docs/core-loop.md: "through the company relay, which holds the provider account. The lamp holds only its
//   own relay key"; the owner, 1 December 2026: "use the same key through our proxy server"). What this backend holds
//   is a relay key, which a turn reaches only through llm.ts;
// - one of Claude's models, on the person's own Claude plan: the Claude Code signed in on this computer.
// Every one of them is the same Claude Code turn (agent.ts); only its model and where its requests go differ.
// The free AI is named only where it can be had (a key is set).
//
//   LAMP_SCHOOL_DEEPSEEK_KEY     the backend's key for the relay; or the one line of data/deepseek.key (never committed)
//   LAMP_SCHOOL_DEEPSEEK_MODEL   the DeepSeek model (deepseek-v4-pro)
//   LAMP_SCHOOL_DEEPSEEK_URL     where DeepSeek's Anthropic-compatible API is asked: the relay's (RELAY, below). Set to
//                                DeepSeek's own (https://api.deepseek.com/anthropic), the key is DeepSeek's own too
//   LAMP_SCHOOL_FREE_TURNS       free messages a visitor may send in a day (120)
//   LAMP_SCHOOL_MODEL            the Claude model a new visitor starts on where there is no free AI (claude-opus-5-5)

import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const NAME = /^[A-Za-z0-9][A-Za-z0-9._[\]-]{0,63}$/;        // a model's name, as Claude Code takes one

/** The Claude model a visitor starts on where there is no free AI. */
export const MODEL = (process.env.LAMP_SCHOOL_MODEL || 'claude-opus-5-5').trim();
if (!NAME.test(MODEL)) throw new Error(`LAMP_SCHOOL_MODEL is "${MODEL}": it is a model's name, as Claude Code takes it`);

function keyOnDisk(): string {
  try {
    const file = join(ROOT, 'data', 'deepseek.key');
    return existsSync(file) ? readFileSync(file, 'utf8').trim().split(/\s+/)[0] || '' : '';
  } catch {
    return '';
  }
}
/** The lamp project's own relay to DeepSeek (lampOS/docs/second-voice.md: "The relay's base is
    `https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek`, with DeepSeek's own paths under it and the relay key as
    the bearer"), and under it DeepSeek's Anthropic-compatible API, which is what a Claude Code turn speaks.
    NOT TRIED FOR REAL: there was no relay key where this was written (1 December 2026). That the relay passes this
    path as it passes DeepSeek's chat path is read from that sentence, not seen; the tests ask a stand-in. */
export const RELAY = 'https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek/anthropic';

/** The free AI's own: its key (nothing: no free AI here), where it is asked, and its model. The tests set these. */
export const deepseek = {
  key: (process.env.LAMP_SCHOOL_DEEPSEEK_KEY || '').trim() || keyOnDisk(),
  url: (process.env.LAMP_SCHOOL_DEEPSEEK_URL || RELAY).trim().replace(/\/+$/, ''),
  model: (process.env.LAMP_SCHOOL_DEEPSEEK_MODEL || 'deepseek-v4-pro').trim(),
};
if (!NAME.test(deepseek.model)) throw new Error(`LAMP_SCHOOL_DEEPSEEK_MODEL is "${deepseek.model}": it is a model's name`);

/** Claude's models, by the plain names the picker shows. */
const CLAUDES = [
  { id: 'claude-fable-5-2', name: 'Fable 5.2' },
  { id: 'claude-opus-5-5', name: 'Opus 5.5' },
  { id: 'claude-sonnet-5-5', name: 'Sonnet 5.5' },
  { id: 'claude-haiku-5-5', name: 'Haiku 5.5' },
];

/** One AI a chat can be answered by: `id` is how the page names it ("deepseek", "claude:<model>"). */
export type Chosen = { id: string; kind: 'deepseek' | 'claude'; model: string; name: string; note: string };

/** What is offered here, in the picker's order: the free AI first where there is one, then Claude's models. */
export function offered(): Chosen[] {
  const claudes = CLAUDES.some((one) => one.id === MODEL) ? CLAUDES : [{ id: MODEL, name: MODEL }, ...CLAUDES];
  return [
    ...(deepseek.key ? [{ id: 'deepseek', kind: 'deepseek' as const, model: deepseek.model, name: 'DeepSeek', note: 'free' }] : []),
    ...claudes.map((one) => ({ id: `claude:${one.id}`, kind: 'claude' as const, model: one.id, name: one.name, note: 'your Claude plan' })),
  ];
}
/** What a visitor who has chosen nothing is answered by: the free AI where there is one, else Claude. */
export function usual(): Chosen {
  const all = offered();
  return all.find((one) => one.kind === 'deepseek') || all.find((one) => one.model === MODEL) || all[0];
}
/** The one the page asked for, where it is offered; else the usual one. */
export const chosen = (id: unknown): Chosen => offered().find((one) => one.id === id) || usual();

// The free AI's limit: so many messages a day (this computer's own day) for one visitor, counted in
// memory. A visitor is where their request came from: Lamp School has no accounts yet. On one computer that is one
// visitor; a public Lamp School needs accounts before this is a limit a person cannot walk round.
export const free = { turns: Math.max(1, Math.round(Number(process.env.LAMP_SCHOOL_FREE_TURNS) || 120)), now: () => new Date() };
const used = new Map<string, number>();
let day = '';
const today = (): string => {
  const now = free.now();
  const is = `${now.getFullYear()}-${now.getMonth() + 1}-${now.getDate()}`;
  if (is !== day) { day = is; used.clear(); }
  return is;
};
/** Free messages this visitor has left today. */
export function freeLeft(who: string): number {
  today();
  return Math.max(0, free.turns - (used.get(who) || 0));
}
/** One free message taken, if this visitor has one left today. Taken last, once a turn is sure to begin. */
export function takeFree(who: string): boolean {
  if (freeLeft(who) <= 0) return false;
  used.set(who, (used.get(who) || 0) + 1);
  return true;
}
export const OVER = (): string => `That is today's ${free.turns} free messages. Come back tomorrow, or pick Claude with your own plan in the chat's menu.`;
/** Every count forgotten: the tests' own. */
export function forgetFree(): void { used.clear(); day = ''; }
