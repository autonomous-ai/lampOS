// The free AI's way to its model, DeepSeek. A turn on the free AI is the same Claude Code as any other (agent.ts),
// pointed here by its environment (ANTHROPIC_BASE_URL); what it asks is passed on to DeepSeek's Anthropic-compatible
// API with the backend's own key, which so never reaches Claude Code, its arguments or the page. Where that API is
// asked is the lamp project's own relay (ais.ts RELAY), with the backend's relay key as the bearer, as the lamp's own
// voice asks it (lampOS/docs/second-voice.md); or DeepSeek itself, with a key of DeepSeek's, where the address is set
// so. What keeps that way safe:
// - a request is let through only with the token made for one turn, and only while that turn runs. It is never the
//   tools' token, which is on Claude Code's command line for anyone on this computer to read;
// - when the turn ends, its work here ends with it: a request of its own still coming in is refused once it has come,
//   and is never sent on, and one already sent on is broken off where it was asked;
// - the model is this backend's choice, whatever the request names (a small one for a title included);
// - a request is 16 MB at most, and a turn has three running at once at most.
// An answer of its own is in Anthropic's form for an error, which Claude Code understands and reports. So is the
// relay's no: a key it does not take (its 401), and this key's limit for the day (its 429).
//
//   POST /llm/deepseek/v1/messages                 a request, streamed or whole, as DeepSeek answers it
//   POST /llm/deepseek/v1/messages/count_tokens    roughly how long a request is: DeepSeek does not count as Anthropic does

import { randomBytes } from 'node:crypto';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { deepseek } from './ais.ts';
import { json, sent } from './http.ts';

export const LARGEST = 16_000_000;
export const AT_ONCE = 3;

/** One turn's way through: whose it is, how many of its requests are running, and what stops each one that has gone on
    to where the free AI is asked. */
type Way = { chat: string; running: number; asked: Set<AbortController> };
const turns = new Map<string, Way>();

/** A way through for one turn of a chat on the free AI: its token, good until it is `shut`. */
export function opened(chat: string): string {
  const token = randomBytes(24).toString('base64url');
  turns.set(token, { chat, running: 0, asked: new Set() });
  return token;
}
/** The turn is over: its token opens nothing any more, and what it had asked and not yet been answered ends with it.
    Nothing of an ended turn goes on where the free AI is asked: a request of its own still on its way in is refused
    when it has come (relay), and one already sent on is broken off here. */
export function shut(token: string): void {
  const way = turns.get(token);
  turns.delete(token);
  if (way) for (const one of [...way.asked]) one.abort();
}
/** Every way through shut, and what each had asked ended: the tests' own. */
export function shutAll(): void { for (const token of [...turns.keys()]) shut(token); }

const refuse = (response: ServerResponse, status: number, kind: string, message: string) => json(response, status, { type: 'error', error: { type: kind, message } });

/** Whether an address is DeepSeek's own, and not the relay's or another's. */
export function deepseeks(url: string): boolean {
  try {
    const host = new URL(url).hostname.toLowerCase();
    return host === 'deepseek.com' || host.endsWith('.deepseek.com');
  } catch {
    return false;
  }
}
/** How the backend's key goes with a request to `url`: to DeepSeek's own host as its API key, and to the relay (and
    anywhere else) as a bearer, which is the relay's way (second-voice.md: "the relay key as the bearer"). */
export const keyed = (url: string, key: string): Record<string, string> => (deepseeks(url) ? { 'x-api-key': key } : { authorization: `Bearer ${key}` });

/** A request of Claude Code's for the free AI's model. `path`: what follows /llm/deepseek in its address. */
export async function relay(request: IncomingMessage, response: ServerResponse, path: string): Promise<void> {
  // (the turn's token as a bearer token, which is how Claude Code sends ANTHROPIC_AUTH_TOKEN; x-api-key is read only
  // without one: a key of the person's own could be sent there, and is never taken for a token)
  const auth = String(request.headers.authorization || '');
  const token = /^bearer /i.test(auth) ? auth.slice(7).trim() : String(request.headers['x-api-key'] || '');
  const turn = token ? turns.get(token) : undefined;
  const closed = 'This is open only to a lamp\'s turn that is running.';
  if (!turn) { request.resume(); refuse(response, 401, 'authentication_error', closed); return; }
  // (a request takes time to come in: the turn it was let in for can end meanwhile, and then it is let no further)
  const over = () => turns.get(token) !== turn;
  const whole = `A request is a JSON object of at most ${LARGEST / 1_000_000} MB.`;
  if (path === '/v1/messages/count_tokens') {
    const raw = await sent(request, LARGEST);
    if (over()) { refuse(response, 401, 'authentication_error', closed); return; }
    if (!raw) { refuse(response, 400, 'invalid_request_error', whole); return; }
    json(response, 200, { input_tokens: Math.max(1, Math.floor(raw.length / 4)) });
    return;
  }
  if (path !== '/v1/messages') { request.resume(); refuse(response, 404, 'not_found_error', 'The lamp\'s model has nothing at that address.'); return; }
  if (turn.running >= AT_ONCE) { request.resume(); refuse(response, 429, 'rate_limit_error', 'Too many requests at once from this turn.'); return; }
  turn.running += 1;
  // (what ends this request where the free AI is asked: the page or Claude Code hanging up, and the turn's own end)
  const stop = new AbortController();
  try {
    const raw = await sent(request, LARGEST);
    // The turn ended while this was on its way in: it goes no further, and the free AI is never asked.
    if (over()) { refuse(response, 401, 'authentication_error', closed); return; }
    let body: Record<string, unknown> | null = null;
    try {
      const read: unknown = raw ? JSON.parse(raw.toString('utf8') || 'null') : null;
      if (read && typeof read === 'object' && !Array.isArray(read)) body = read as Record<string, unknown>;
    } catch {
      body = null;
    }
    if (!body) { refuse(response, 400, 'invalid_request_error', whole); return; }
    if (!deepseek.key) { refuse(response, 503, 'api_error', 'This Lamp School has no DeepSeek key.'); return; }
    body.model = deepseek.model;
    // (whoever asked hung up: the request to the free AI ends with it. The turn's end does the same, through `shut`,
    // which finds this request among the turn's own)
    response.on('close', () => { if (!response.writableFinished) stop.abort(); });
    turn.asked.add(stop);
    let upstream: Response;
    try {
      upstream = await fetch(`${deepseek.url}/v1/messages`, { method: 'POST', signal: stop.signal,
        headers: { ...keyed(deepseek.url, deepseek.key), 'anthropic-version': '2023-06-01', 'content-type': 'application/json' }, body: JSON.stringify(body) });
    } catch (error) {
      if (!stop.signal.aborted) {
        console.warn(`[lamp-school] the free AI's model was not reached: ${error instanceof Error ? error.message : String(error)}`);
        refuse(response, 502, 'api_error', 'The lamp\'s model could not be reached.');
      } else if (over() && !response.headersSent && !response.destroyed) {
        // (broken off because its turn ended, with whoever asked still there: they are told, and do not wait)
        refuse(response, 401, 'authentication_error', closed);
      }
      return;
    }
    // (answered in the moment its turn ended: nothing of the answer is passed on)
    if (over()) {
      await upstream.body?.cancel().catch(() => undefined);
      refuse(response, 401, 'authentication_error', closed);
      return;
    }
    // What was asked said no to the backend's own key: said in Anthropic's form, in words agent.ts (plainly) knows, and
    // never as whatever page of an error came. A 401 is a key it does not take. The relay's 429 is this key's limit
    // for the day (second-voice.md: "A missing key is 401 and past the lamp's limit 429"). Both are answered as a
    // 403, which Claude Code takes as its answer at once. Tried with the real Claude Code on 1 December 2026
    // (scripts/try-free.mjs --refuse=401): given the 401 itself it asked eleven times over 183 s before the person
    // was told; given the 403, once, and they were told in a fifth of a second. A 429 it asks again too, for a limit
    // that does not lift today. (DeepSeek's own 429 is a busy moment, and goes on as it came.)
    if (upstream.status === 401 || (upstream.status === 429 && !deepseeks(deepseek.url))) {
      await upstream.body?.cancel().catch(() => undefined);
      refuse(response, 403, 'permission_error', upstream.status === 401 ? 'The free AI\'s key was not taken where it is asked.' : 'The free AI has reached its limit for today where it is asked.');
      return;
    }
    response.writeHead(upstream.status, { 'Content-Type': (upstream.headers.get('content-type') || 'application/json').split(';')[0], 'Cache-Control': 'no-store', 'X-Accel-Buffering': 'no' });
    response.flushHeaders();
    try {
      const reader = upstream.body?.getReader();
      for (;reader;) {
        const { done, value } = await reader.read();
        if (done) break;
        if (!response.writableEnded) response.write(value);
      }
    } catch { /* (broken off on either side: what was said so far is what Claude Code has) */ }
    if (!response.writableEnded) response.end();
  } finally {
    turn.running -= 1;
    turn.asked.delete(stop);
  }
}
