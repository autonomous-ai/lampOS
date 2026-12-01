// The free AI's way to its model, DeepSeek. A turn on the free
// AI is the same Claude Code as any other (agent.ts), pointed here by its environment (ANTHROPIC_BASE_URL); what it
// asks is passed on to DeepSeek's Anthropic-compatible API with the backend's own key, which so never reaches Claude
// Code, its arguments or the page. What keeps that way safe:
// - a request is let through only with the token made for one turn, and only while that turn runs. It is never the
//   tools' token, which is on Claude Code's command line for anyone on this computer to read;
// - the model is this backend's choice, whatever the request names (a small one for a title included);
// - a request is 16 MB at most, and a turn has three running at once at most.
// An answer of its own is in Anthropic's form for an error, which Claude Code understands and reports.
//
//   POST /llm/deepseek/v1/messages                 a request, streamed or whole, as DeepSeek answers it
//   POST /llm/deepseek/v1/messages/count_tokens    roughly how long a request is: DeepSeek does not count as Anthropic does

import { randomBytes } from 'node:crypto';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { deepseek } from './ais.ts';
import { json, sent } from './http.ts';

export const LARGEST = 16_000_000;
export const AT_ONCE = 3;

const turns = new Map<string, { chat: string; running: number }>();

/** A way through for one turn of a chat on the free AI: its token, good until it is `shut`. */
export function opened(chat: string): string {
  const token = randomBytes(24).toString('base64url');
  turns.set(token, { chat, running: 0 });
  return token;
}
/** The turn is over: its token opens nothing any more. */
export function shut(token: string): void { turns.delete(token); }
/** Every way through shut: the tests' own. */
export function shutAll(): void { turns.clear(); }

const refuse = (response: ServerResponse, status: number, kind: string, message: string) => json(response, status, { type: 'error', error: { type: kind, message } });

/** A request of Claude Code's for the free AI's model. `path`: what follows /llm/deepseek in its address. */
export async function relay(request: IncomingMessage, response: ServerResponse, path: string): Promise<void> {
  // (the turn's token as a bearer token, which is how Claude Code sends ANTHROPIC_AUTH_TOKEN; x-api-key is read only
  // without one: a key of the person's own could be sent there, and is never taken for a token)
  const auth = String(request.headers.authorization || '');
  const token = /^bearer /i.test(auth) ? auth.slice(7).trim() : String(request.headers['x-api-key'] || '');
  const turn = token ? turns.get(token) : undefined;
  if (!turn) { request.resume(); refuse(response, 401, 'authentication_error', 'This is open only to a lamp\'s turn that is running.'); return; }
  const whole = `A request is a JSON object of at most ${LARGEST / 1_000_000} MB.`;
  if (path === '/v1/messages/count_tokens') {
    const raw = await sent(request, LARGEST);
    if (!raw) { refuse(response, 400, 'invalid_request_error', whole); return; }
    json(response, 200, { input_tokens: Math.max(1, Math.floor(raw.length / 4)) });
    return;
  }
  if (path !== '/v1/messages') { request.resume(); refuse(response, 404, 'not_found_error', 'The lamp\'s model has nothing at that address.'); return; }
  if (turn.running >= AT_ONCE) { request.resume(); refuse(response, 429, 'rate_limit_error', 'Too many requests at once from this turn.'); return; }
  turn.running += 1;
  try {
    const raw = await sent(request, LARGEST);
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
    // (the page hung up, or the turn was ended: the request to DeepSeek ends with it)
    const stop = new AbortController();
    response.on('close', () => { if (!response.writableFinished) stop.abort(); });
    let upstream: Response;
    try {
      upstream = await fetch(`${deepseek.url}/v1/messages`, { method: 'POST', signal: stop.signal,
        headers: { 'x-api-key': deepseek.key, 'anthropic-version': '2023-06-01', 'content-type': 'application/json' }, body: JSON.stringify(body) });
    } catch (error) {
      if (!stop.signal.aborted) {
        console.warn(`[lamp-school] the free AI's model was not reached: ${error instanceof Error ? error.message : String(error)}`);
        refuse(response, 502, 'api_error', 'The lamp\'s model could not be reached.');
      }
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
  }
}
