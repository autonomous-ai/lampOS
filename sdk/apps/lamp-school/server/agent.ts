// The lamp's turn in a chat: Claude Code, run headless, with no workspace of its
// own. One process a turn, as the person signed in on this computer, with none of Claude Code's own tools and the
// lamp's three (mcp.ts) allowed by name; the chat's first turn names its session, each one after resumes it. What the
// person wrote goes in on its input, never among its arguments, where a message that begins with a dash would be read
// as one of Claude Code's own options.
//
// The lamp is not a coding agent, so what it is told (prompt.ts) is given in place
// of Claude Code's own system prompt, not after it (--system-prompt-file), and none of this computer's own settings are
// loaded (--setting-sources ""): its hooks, plugins and permissions have no part in a lamp's chat. With the prompt
// replaced no CLAUDE.md and no memory reach the turn either (tried on 2.1.332: a CLAUDE.md in the working folder
// changed neither the answer nor the count of tokens sent). --bare would do more, but reads no signed-in login.
//
// Which AI answers is the chat's own (ais.ts; the picker in the chat's head). One of Claude's models is this same turn
// with that model, on the login Claude Code has on this computer. The free AI is this same turn too, with Claude Code
// pointed by its environment at the backend's own way to DeepSeek (llm.ts) and given a token for this turn alone.

import { execFile, spawn, type ChildProcess } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import type { ChatEvent } from '../src/lamp/wire.ts';
import { MODEL, deepseek, type Chosen } from './ais.ts';
import { noted, type Chat } from './chats.ts';
import { opened, shut } from './llm.ts';
import { SERVER, TOOL_NAMES } from './mcp.ts';
import { prompt } from './prompt.ts';
import { setting } from './setting.ts';

const EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max'];
/** How hard the lamp thinks, whichever AI it thinks with (ais.ts). Low: over four chats run at both on 1 December 2026
    on claude-opus-5-5 (the same words said to each), a chat's first try was on the screen after 4.4 s on average at
    low (2.8 to 6.4) and 6.1 s at medium (2.7 to 10.9), and the lamp's first words after 5.8 s and 7.8 s; the moves
    were as good. Thinking harder bought nothing a person could see, and cost them the wait. */
export const EFFORT = (setting('EFFORT') || 'low').trim().toLowerCase();
if (!EFFORTS.includes(EFFORT)) throw new Error(`PAI_SCHOOL_EFFORT is "${EFFORT}": it is one of ${EFFORTS.join(', ')}`);
export { MODEL };
const CLAUDE = setting('CLAUDE') || 'claude';
const LONGEST_TURN = 240_000;          // ms a turn may take: one that hangs is ended, and said
const NOTE = 220;                      // letters: what the model writes before a tool call is shorter than this (run())

// The lamp's own folder, outside any project: an empty room every turn runs in (Claude Code keeps a chat's session by
// the folder it ran in, so it is the same one each time), and what the lamp is told, as a file beside it.
const HOUSE = join(tmpdir(), 'lamp-school');
const ROOM = join(HOUSE, 'room');
const TOLD = join(HOUSE, 'lamp.md');
let housed = false;
function house(): void {
  if (housed) return;
  mkdirSync(ROOM, { recursive: true });
  writeFileSync(TOLD, prompt());
  housed = true;
}

// What a Claude Code the backend runs is given of the backend's own environment: all of it but two kinds of thing.
// - The backend's own settings, every PAI_SCHOOL_* variable. None is Claude Code's to read, and one is a secret: the
//   relay key, where it is set as PAI_SCHOOL_DEEPSEEK_KEY. The key is the backend's alone (llm.ts adds it to what a
//   free turn asks, on the backend's side of its own door), so no child is given it: not a turn on the free AI, not a
//   turn on one of Claude's models, not the question whether Claude Code is signed in (ready).
// - Run from inside a Claude Code session (a developer's terminal there), the backend has that session's own marks in
//   its environment. A lamp's turn is nobody's child session: they are left out.
const SHED = /^((?:PAI|LAMP)_SCHOOL_.*|CLAUDECODE|CLAUDE_CODE_(CHILD_.*|ENTRYPOINT|EXECPATH|MESSAGING_.*|SESSION_.*)|CLAUDE_EFFORT|CLAUDE_PID)$/;
const surroundings = (): NodeJS.ProcessEnv => Object.fromEntries(Object.entries(process.env).filter(([name]) => !SHED.test(name)));

// A turn on the free AI: Claude Code asks this backend's own way to DeepSeek (llm.ts) for every model it would ask
// Anthropic for, with a token for this turn alone, and sends nothing else anywhere. Whatever the person signed in
// with on this computer is left out of it: a key or token of theirs has no business on a free turn.
const OWN = /^(ANTHROPIC_API_KEY|ANTHROPIC_AUTH_TOKEN|CLAUDE_CODE_OAUTH_TOKEN|ANTHROPIC_BASE_URL|ANTHROPIC_MODEL)$/;
/** The environment of one turn. `pass`: the free AI's token for it (llm.ts), or nothing for a turn on Claude. */
export function environment(ai: Chosen, port: number, pass: string): NodeJS.ProcessEnv {
  const all = surroundings();
  if (ai.kind !== 'deepseek') return all;
  const free = Object.fromEntries(Object.entries(all).filter(([name]) => !OWN.test(name)));
  return { ...free, ANTHROPIC_BASE_URL: `http://127.0.0.1:${port}/llm/deepseek`, ANTHROPIC_AUTH_TOKEN: pass, ANTHROPIC_MODEL: ai.model,
    ANTHROPIC_DEFAULT_OPUS_MODEL: ai.model, ANTHROPIC_DEFAULT_SONNET_MODEL: ai.model, ANTHROPIC_DEFAULT_HAIKU_MODEL: ai.model,
    ANTHROPIC_SMALL_FAST_MODEL: ai.model, CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: '1' };
}

/** The AI a chat's next turn is answered by. A chat that has begun with another goes on with the new one in a
    conversation of its own, told what was said so far. */
export function answeredBy(chat: Chat, ai: Chosen): void {
  if (chat.ai.id === ai.id) { chat.ai = ai; return; }
  chat.ai = ai;
  if (chat.begun) { chat.session = randomUUID(); chat.begun = false; chat.carry = true; }
}

/** A turn under way: `done` when it is over (it never rejects: what went wrong is said as an event), `stop` to end it. */
export type Turn = { done: Promise<void>; stop: () => void };
/** What answers as the lamp. The real one is `claude`; the tests have a scripted one. */
export type Agent = (chat: Chat, text: string, send: (event: ChatEvent) => void) => Turn;

/** The arguments of one turn of a chat, as Claude Code takes them. */
export function argumentsOf(chat: Chat, port: number): string[] {
  const servers = JSON.stringify({ mcpServers: { [SERVER]: { type: 'http', url: `http://127.0.0.1:${port}/mcp`, headers: { Authorization: `Bearer ${chat.token}` } } } });
  return ['-p', '--output-format', 'stream-json', '--verbose', '--include-partial-messages',
    '--model', chat.ai.model, '--effort', EFFORT,
    '--strict-mcp-config', '--mcp-config', servers,
    '--tools', '', '--allowedTools', ...TOOL_NAMES,
    '--disable-slash-commands', '--setting-sources', '',
    '--system-prompt-file', TOLD,
    ...(chat.begun ? ['--resume', chat.session] : ['--session-id', chat.session])];
}

const DOING: Record<string, string> = { try_move: 'trying it', keep_move: 'keeping it', look_at: 'looking at one of my own moves' };

/** Claude Code's own notice that a turn failed, in words for the person. These are never the lamp's words. `ai`: what
    the turn was answered by; the words name it, and the other one where there is another to pick. */
export function plainly(why: string, spoke: boolean, ai?: Chosen): string {
  const signedOut = /not logged in|\/login|invalid api key|authentication|unauthori[sz]ed|oauth|\b401\b/i.test(why);
  const atLimit = /usage limit|limit reached|rate.?limit|quota|out of credits|insufficient balance|\b402\b|\b429\b/i.test(why);
  const unreached = /overloaded|\b529\b|\b50[0-9]\b|timed? ?out|network|ECONN|fetch failed|could not be reached/i.test(why);
  if (ai?.kind === 'deepseek') {
    // (what the relay said no with, as llm.ts words it: this key's limit for the day, and a key it does not take;
    // then the free AI turned away at the backend's own door, or with no key at all, which is one that is not set up)
    if (/limit for today/i.test(why)) return 'The free AI has reached its limit for today. Come back tomorrow, or pick Claude in the chat\'s menu.';
    if (/key was not taken/i.test(why)) return 'The free AI has no key that works on this computer just now. Pick Claude in the chat\'s menu, then send your message again.';
    if (/no DeepSeek key|open only to a lamp/i.test(why) || signedOut) return 'The free AI is not set up on this computer just now. Pick Claude in the chat\'s menu, then send your message again.';
    if (atLimit) return 'DeepSeek is busy or at its limit just now. Try again in a moment, or pick another AI in the chat\'s menu.';
    if (unreached) return 'DeepSeek could not be reached just now. Send your message again in a moment.';
  } else {
    const free = deepseek.key ? ', or pick the free AI in the chat\'s menu' : '';
    if (signedOut) return `Claude Code on this computer is not signed in. Open a terminal, run "claude" and sign in${free}, then send your message again.`;
    if (atLimit) return `The Claude plan on this computer has reached its limit for now. Try again later${free}.`;
    if (unreached) return 'Claude could not be reached just now. Send your message again in a moment.';
  }
  const said = why ? ` Claude Code said: ${why.slice(0, 200).replace(/\s+/g, ' ').replace(/\.$/, '')}.` : '';
  return `${spoke ? 'I stopped before I finished.' : 'I could not answer just now.'} Send your message again.${said}`;
}

type Outcome = { kind: 'over' } | { kind: 'no-session' } | { kind: 'in-use' } | { kind: 'failed'; message: string };

/** One run of Claude Code for a turn: what it says is sent on as it comes, and how it ended is answered. */
function run(chat: Chat, text: string, port: number, send: (event: ChatEvent) => void, hold: { child: ChildProcess | null; stopped: boolean }): Promise<Outcome> {
  return new Promise((resolve) => {
    house();
    const ai = chat.ai;
    // (a turn on the free AI has a way through to its model for as long as it runs, and not a moment longer)
    const pass = ai.kind === 'deepseek' ? opened(chat.id) : '';
    let child: ChildProcess;
    try {
      child = spawn(CLAUDE, argumentsOf(chat, port), { cwd: ROOM, env: environment(ai, port, pass), stdio: ['pipe', 'pipe', 'pipe'] });
    } catch (error) {
      if (pass) shut(pass);
      resolve({ kind: 'failed', message: `Claude Code could not be started on this computer (${error instanceof Error ? error.message : String(error)}).` });
      return;
    }
    hold.child = child;
    let spoke = false, failed = '', stray = '', doing = '', errors = '', late = false, ended = false, handless = '';
    // Show it, then say it: what the model writes before it calls a tool (a plan, a note to itself) is not the lamp's
    // words, and is never said. So its words are held until its message is seen to end with no tool called after
    // them. A long answer (how it works, asked) is no note: once it passes NOTE letters it is said as it comes.
    let held = '', typing = false;
    const waiting: string[] = [];
    const say = (block: string) => { spoke = true; send({ type: 'text', text: block }); noted(chat, 'lamp', block); };
    const flush = () => { for (const block of waiting.splice(0)) say(block); };
    const timer = setTimeout(() => { late = true; child.kill('SIGTERM'); setTimeout(() => child.kill('SIGKILL'), 2000).unref(); }, LONGEST_TURN);
    const now = (what: string) => { if (what && what !== doing) { doing = what; send({ type: 'doing', what }); } };
    child.on('error', (error: NodeJS.ErrnoException) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      if (pass) shut(pass);
      resolve({ kind: 'failed', message: error.code === 'ENOENT' ? 'Claude Code is not installed on this computer, so the lamp cannot answer. Install it, sign in, and send your message again.'
        : `Claude Code could not be started on this computer (${error.message}).` });
    });
    child.stderr?.on('data', (piece: Buffer) => { errors = (errors + piece.toString()).slice(-4000); });
    child.stdin?.on('error', () => undefined);          // (ended before it read its input: its exit says the rest)
    child.stdin?.end(text);
    const lines = createInterface({ input: child.stdout!, crlfDelay: Infinity });
    lines.on('line', (line) => {
      if (!line.trim() || hold.stopped || handless) return;
      let event: Record<string, any>;
      try { event = JSON.parse(line); } catch { stray = line.slice(0, 300); return; }
      if (event.type === 'system') {
        if (event.subtype !== 'init') return;
        chat.begun = true;                                // (its session is there now: the next turn resumes it)
        // (Claude Code could not reach the lamp's tools: without them the lamp can try nothing, and would only talk.
        // The turn is ended there and said as it is.)
        const tools = (event.mcp_servers || []).find((server: { name?: string }) => server?.name === SERVER);
        if (tools && tools.status && !['connected', 'pending'].includes(tools.status)) { handless = String(tools.status); child.kill('SIGTERM'); }
      } else if (event.type === 'stream_event') {
        const inner = event.event || {};
        if (inner.type === 'message_start') {
          waiting.length = 0;
          held = '';
          typing = false;
        } else if (inner.type === 'content_block_start') {
          const block = inner.content_block || {};
          if (block.type === 'tool_use') {
            waiting.length = 0;                           // (what came before a tool call was a note, not the lamp's words)
            held = '';
            now(DOING[String(block.name || '').replace(`mcp__${SERVER}__`, '')] || 'working on it');
          } else if (block.type === 'thinking') now('working it out');
          else if (block.type === 'text') { held = ''; typing = false; }
        } else if (inner.type === 'content_block_delta' && inner.delta?.type === 'text_delta' && inner.delta.text) {
          if (typing) send({ type: 'delta', text: inner.delta.text });
          else {
            held += inner.delta.text;
            if (held.length > NOTE) { typing = true; doing = ''; flush(); send({ type: 'delta', text: held }); }
          }
        } else if (inner.type === 'message_stop') flush();
      } else if (event.type === 'assistant') {
        const message = event.message || {};
        const blocks: string[] = (message.content || []).filter((block: { type?: string; text?: string }) => block?.type === 'text' && (block.text || '').trim()).map((block: { text: string }) => block.text);
        if (event.is_api_error_message || event.error || message.model === '<synthetic>') {
          // Claude Code's own notice that its request failed (not signed in, the plan's limit, Anthropic not reached)
          failed = failed || blocks.join(' ').slice(0, 300) || String(event.error || 'failed');
          return;
        }
        for (const block of blocks) {
          if (typing) { say(block); typing = false; } else waiting.push(block);
          held = '';
        }
        if ((message.content || []).some((block: { type?: string }) => block?.type === 'tool_use')) { spoke = true; waiting.length = 0; }
      } else if (event.type === 'result') {
        if (event.is_error && !failed) failed = String(event.result || (Array.isArray(event.errors) ? event.errors.join(' ') : '') || event.subtype || '').slice(0, 300);
      }
    });
    child.on('close', (code) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      if (pass) shut(pass);
      if (hold.stopped) { resolve({ kind: 'over' }); return; }
      if (handless) { resolve({ kind: 'failed', message: `I could not reach my own tools just now (${handless}), so I cannot try a move. Send your message again.` }); return; }
      flush();                                            // (a message whose end was never said: its words are the lamp's)
      if (late) { resolve({ kind: 'failed', message: 'I took too long and was stopped. Send your message again.' }); return; }
      const why = failed || (code ? errors.trim().split('\n').pop() || stray : '');
      if (/No conversation found with session ID/i.test(`${why} ${errors}`)) { resolve({ kind: 'no-session' }); return; }
      if (/Session ID .* is already in use/i.test(`${why} ${errors}`)) { resolve({ kind: 'in-use' }); return; }
      if (failed || (code && !spoke)) { resolve({ kind: 'failed', message: plainly(why, spoke, ai) }); return; }
      resolve({ kind: 'over' });
    });
  });
}

/** What a chat's turn is begun with when its session is gone (the backend was moved, Claude Code's files were cleared):
    a new session, told what was said. */
function carriedOn(chat: Chat, text: string): string {
  const before = chat.said.slice(0, -1).map((line) => `${line.who === 'person' ? 'The person' : 'You'}: ${line.text}`).join('\n\n');
  const latest = chat.tries[chat.tries.length - 1];
  // (what its latest try was, as the checks read it out: the move itself was written in the session that is gone)
  const tries = latest ? ` You have made ${chat.count} ${chat.count === 1 ? 'try' : 'tries'} so far. The latest, try ${latest.n}, was this, as your checks read it out:\n${latest.report.reads.map((line) => `  ${line}`).join('\n')}\n` : '';
  return before ? `This chat is being continued.${tries} Here is what was said so far:\n\n${before}\n\nThe person now says:\n${text}` : text;
}

/** The lamp, answered by Claude Code on this computer. `port`: where the lamp's tools are (this backend). */
export function claude(port: number): Agent {
  return (chat, text, send) => {
    const hold: { child: ChildProcess | null; stopped: boolean } = { child: null, stopped: false };
    const stop = () => {
      hold.stopped = true;
      const child = hold.child;
      if (!child || child.exitCode !== null) return;
      child.kill('SIGTERM');
      setTimeout(() => { if (child.exitCode === null) child.kill('SIGKILL'); }, 2000).unref();
    };
    const done = (async () => {
      // (another AI was chosen since this chat's last turn: its new session is told what was said so far)
      let saying = chat.carry ? carriedOn(chat, text) : text;
      chat.carry = false;
      for (let attempt = 1; attempt <= 3; attempt += 1) {
        const outcome = await run(chat, saying, port, send, hold);
        if (hold.stopped || outcome.kind === 'over') return;
        if (outcome.kind === 'no-session' && attempt < 3) {         // its session is gone: a new one, told what was said
          chat.session = randomUUID();
          chat.begun = false;
          saying = carriedOn(chat, text);
          continue;
        }
        if (outcome.kind === 'in-use' && attempt < 3) {             // its session is there after all: resumed
          chat.begun = true;
          continue;
        }
        send({ type: 'error', message: outcome.kind === 'failed' ? outcome.message : plainly('', false, chat.ai) });
        return;
      }
    })();
    return { done, stop };
  };
}

let known: { at: number; ready: boolean; installed: boolean; why?: string } | null = null;
/** What Claude Code last said of itself forgotten, so that the next `ready` asks it again: the tests' own. */
export function forgetReady(): void { known = null; }
/** Whether a chat can be had on the person's own Claude plan (`ready`: Claude Code is on this computer and signed in)
    and whether one can be had at all (`installed`: the free AI's turn is Claude Code too, and needs no sign-in). Asked
    of Claude Code itself (it answers in a tenth of a second), and remembered for half a minute. */
export function ready(): Promise<{ ready: boolean; installed: boolean; why?: string }> {
  if (known && Date.now() - known.at < 30_000) return Promise.resolve({ ready: known.ready, installed: known.installed, ...(known.why ? { why: known.why } : {}) });
  return new Promise((resolve) => {
    execFile(CLAUDE, ['auth', 'status', '--json'], { timeout: 8000, env: surroundings() }, (error, out) => {
      let answer: { ready: boolean; installed: boolean; why?: string };
      if (error && (error as NodeJS.ErrnoException).code === 'ENOENT') answer = { ready: false, installed: false, why: 'Claude Code is not installed on this computer. The lamp answers through it: install it, then load this page again.' };
      else {
        let signedIn = false;
        try { signedIn = Boolean(JSON.parse(out || '{}').loggedIn); } catch { signedIn = false; }
        answer = signedIn ? { ready: true, installed: true } : { ready: false, installed: true, why: 'To use Claude, sign in to Claude Code on this computer once: open a terminal, run "claude" and sign in. Then send your message again.' };
      }
      known = { at: Date.now(), ...answer };
      resolve(answer);
    });
  });
}
