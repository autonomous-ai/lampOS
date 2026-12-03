// The page's side of the backend (server/index.ts; the contract is lamp/wire.ts).

import type { LampMove } from './lamp/motion.ts';
import type { ChatEvent, Health } from './lamp/wire.ts';

/** What the backend said no with: its own sentence where it gave one ({error: "..."}), and its number. A chat the
    backend no longer has (it was started again) answers 404: `gone`. */
export class Refused extends Error {
  status: number;
  gone: boolean;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
    this.gone = status === 404;
  }
}
async function refused(answer: Response, otherwise: string): Promise<Refused> {
  const text = await answer.text().catch(() => '');
  let said = '';
  try { said = (JSON.parse(text) as { error?: string }).error || ''; } catch { /* (not the backend's own answer: the page's words stand) */ }
  return new Refused(said || `${otherwise} (${answer.status})`, answer.status);
}

const NOT_THERE: Health = { ok: false, ready: false, why: 'The chat is not running. Start it with pnpm dev, then load this page again.', model: '', effort: '', ais: [], ai: '' };

export const api = {
  /** A move also played on the lamp beside the page (health.lamp), if there is one. Never throws and the page does not wait for it: the
      page's own lamp plays at once; what the other lamp said no with is a line for the console. */
  async play(file: LampMove): Promise<string | null> {
    try {
      const answer = await fetch('/api/play', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(file) });
      if (answer.ok) return null;
      return (await refused(answer, 'The lamp did not take it.')).message;
    } catch {
      return 'The lamp\'s backend could not be reached.';
    }
  },

  /** Whether a chat can be had, and why not. Never throws: a backend that is not there is one that is not ready. */
  async health(): Promise<Health> {
    try {
      const answer = await fetch('/api/health');
      return answer.ok ? ((await answer.json()) as Health) : NOT_THERE;
    } catch {
      return NOT_THERE;
    }
  },

  /** A new chat, to teach one new move. */
  async newChat(): Promise<string> {
    const answer = await fetch('/api/chats', { method: 'POST' });
    if (!answer.ok) throw await refused(answer, 'The chat could not be started.');
    return ((await answer.json()) as { id: string }).id;
  },

  /** The person's words to the lamp, and everything that comes of them, one event at a time, until the turn is over.
      `stop` hangs up, which ends the lamp's turn. `ai`: the AI the person chose for it to think with, where they chose. */
  async say(chat: string, text: string, heard: (event: ChatEvent) => void, stop?: AbortSignal, ai?: string | null): Promise<void> {
    const answer = await fetch(`/api/chats/${encodeURIComponent(chat)}/say`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(ai ? { text, ai } : { text }), signal: stop,
    });
    if (!answer.ok || !answer.body) throw await refused(answer, 'The lamp did not answer.');
    const reader = answer.body.getReader(), decoder = new TextDecoder();
    let kept = '';
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      kept += decoder.decode(value, { stream: true });
      for (;;) {
        const end = kept.search(/\r?\n\r?\n/);
        if (end < 0) break;
        const block = kept.slice(0, end);
        kept = kept.slice(end).replace(/^\r?\n\r?\n/, '');
        const data = block.split(/\r?\n/).filter((line) => line.startsWith('data:')).map((line) => line.slice(5).trimStart()).join('\n');
        if (!data) continue;
        try { heard(JSON.parse(data) as ChatEvent); } catch { /* (a line that is no event is not shown) */ }
      }
    }
  },
};
