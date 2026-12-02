// Lamp School's backend: one small HTTP server on this computer alone. It gives the page its chats (each a Claude Code
// session that answers as the lamp: agent.ts), gives that agent the lamp's tools (mcp.ts), is the free AI's way to its
// model (llm.ts), and serves the built page from dist/ when there is one. The contract with the page is
// src/lamp/wire.ts. Nothing is kept on disk: a chat lives while the backend runs, and what is kept from one is in the
// person's browser.
//
//   node server/index.ts
//     LAMP_SCHOOL_PORT     where it listens (8810)
//     LAMP_SCHOOL_EFFORT   how hard the lamp thinks (low); which AI it thinks with is the person's choice (ais.ts,
//                          where the free AI's key and the usual Claude model are set)
//     LAMP_SCHOOL_CLAUDE   the Claude Code to run, where it is not `claude` on the path
//     LAMP_SCHOOL_LOG      set: every tool call the lamp makes is printed, with the move it wrote

import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { dirname, extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import type { Ai, ChatEvent, Health } from '../src/lamp/wire.ts';
import { EFFORT, answeredBy, claude, ready, type Agent, type Turn } from './agent.ts';
import { OVER, chosen, deepseek, free, offered, takeFree, usual } from './ais.ts';
import { chatOf, chatOfToken, noted, open } from './chats.ts';
import { json, sent } from './http.ts';
import { relay } from './llm.ts';
import { lampOn, playOnLamp, letGo } from './lamp.ts';
import { LARGEST, answer } from './mcp.ts';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const SAID_MOST = 4000;                 // letters of one message
const BODY_MOST = 64_000;               // bytes of a request from the page
const AT_ONCE = 4;                      // turns running at one moment, over every chat: each is a Claude Code of its own
const KINDS: Record<string, string> = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp',
  '.ico': 'image/x-icon', '.glb': 'model/gltf-binary', '.woff2': 'font/woff2', '.woff': 'font/woff', '.txt': 'text/plain; charset=utf-8',
  '.map': 'application/json; charset=utf-8', '.wasm': 'application/wasm',
};

// This computer alone: the backend listens on 127.0.0.1, and a page somewhere else on the web that makes the person's
// browser call it is turned away. Such a page's request comes under a name that is not this computer's (a domain
// pointed at 127.0.0.1) or with an Origin that is not this computer's, which a browser puts on every request a page
// makes to another site. Both are refused, so nobody else's page can spend this person's Claude plan on a lamp's turn.
const HERE = new Set(['localhost', '127.0.0.1', '[::1]', '::1']);
const nameOf = (host: string): string => (host.startsWith('[') ? host.slice(0, host.indexOf(']') + 1) : host.split(':')[0]).toLowerCase();
function ours(request: IncomingMessage): boolean {
  if (!HERE.has(nameOf(String(request.headers.host || '')))) return false;
  const origin = request.headers.origin;
  if (!origin) return true;
  try { return HERE.has(new URL(String(origin)).hostname.toLowerCase()); } catch { return false; }
}

/** A file of the built page, or its index for a path that is no file (the page has its own places). */
function page(dist: string, path: string, request: IncomingMessage, response: ServerResponse): void {
  if (!existsSync(join(dist, 'index.html'))) {
    response.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8' });
    response.end('Lamp School\'s backend is running. The page is not built: run `pnpm dev` and open http://127.0.0.1:5273, or `pnpm build` and open this address again.\n');
    return;
  }
  let wanted: string;
  try { wanted = normalize(join(dist, decodeURIComponent(path))); } catch { wanted = join(dist, 'index.html'); }
  if (wanted !== dist && !wanted.startsWith(dist + sep)) wanted = join(dist, 'index.html');
  let stat = existsSync(wanted) ? statSync(wanted) : null;
  if (!stat || !stat.isFile()) {
    // (a file that is not there is not there; any other path is one of the page's own)
    if (extname(path)) { response.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' }); response.end('Not found\n'); return; }
    wanted = join(dist, 'index.html');
    stat = statSync(wanted);
  }
  const fixed = wanted.startsWith(join(dist, 'assets') + sep);      // (Vite names these by their contents: they never change)
  response.writeHead(200, { 'Content-Type': KINDS[extname(wanted).toLowerCase()] || 'application/octet-stream', 'Content-Length': stat.size,
    'Cache-Control': fixed ? 'public, max-age=31536000, immutable' : 'no-cache', 'X-Content-Type-Options': 'nosniff' });
  if (request.method === 'HEAD') { response.end(); return; }
  createReadStream(wanted).on('error', () => response.destroy()).pipe(response);
}

/** Every AI offered here as the page's picker shows it, and whether each can answer now. */
async function ais(): Promise<Ai[]> {
  const can = await ready();
  return offered().map((one) => {
    // (the free AI's turn is Claude Code too, signed in or not; one of Claude's models needs the person's own sign-in)
    const able = one.kind === 'deepseek' ? can.installed : can.ready;
    return { id: one.id, name: one.name, note: one.note, ready: able, ...(able || !can.why ? {} : { why: can.why }) };
  });
}

// The turns running at this moment, counted as each begins and ends, and by nothing else: the chats the backend holds
// come and go (chats.ts lets the least lately used go to make room), and a turn is a Claude Code of its own whether its
// chat is still held or not.
let running = 0;
/** How many turns are running now: the tests' own. */
export const turnsRunning = (): number => running;
const GONE = 'This chat is gone: the lamp\'s backend was started again, or the chat was left too long. Start a new one.';

/** A turn of a chat, said to the page as it happens: one `data:` line an event, `done` last. */
async function say(agent: Agent, id: string, request: IncomingMessage, response: ServerResponse): Promise<void> {
  const chat = chatOf(id);
  if (!chat) { json(response, 404, { error: GONE }); return; }
  const body = await sent(request, BODY_MOST);
  // While its message was on its way, a chat nobody was using can have been let go to make room for others: it is
  // looked up again, and a turn begins only for the chat that is still held. (Before this a message sent slowly kept
  // its chat past that, and began a turn nothing counted.)
  if (chatOf(id) !== chat) { json(response, 404, { error: GONE }); return; }
  let text = '', asked: unknown;
  try {
    const read = JSON.parse(body ? body.toString('utf8') : 'null') as { text?: unknown; ai?: unknown } | null;
    text = String(read?.text ?? '').trim();
    asked = read?.ai;
  } catch {
    text = '';
  }
  if (!body || !text) { json(response, 400, { error: 'A message is {"text": "..."} with something in it.' }); return; }
  if (text.length > SAID_MOST) { json(response, 413, { error: `A message is ${SAID_MOST} letters at most.` }); return; }
  if (chat.busy) { json(response, 409, { error: 'I am still answering your last message.' }); return; }
  if (running >= AT_ONCE) { json(response, 429, { error: 'Too many lamps are thinking at once on this computer. Try again in a moment.' }); return; }
  // Which AI answers: the person's choice where it is offered, else the usual one. A free message is counted last,
  // once nothing else stands in the turn's way.
  const ai = chosen(asked);
  if (ai.kind === 'deepseek' && !takeFree(request.socket.remoteAddress || 'here')) { json(response, 429, { error: OVER() }); return; }
  answeredBy(chat, ai);
  // (from here to the turn's end nothing waits: the turn is counted in the same breath it is let in)
  chat.busy = true;
  running += 1;
  chat.touched = Date.now();
  let heard = true;                    // the page is still listening
  const write = (event: ChatEvent) => { if (heard && !response.writableEnded) response.write(`data: ${JSON.stringify(event)}\n\n`); };
  const beat = setInterval(() => { if (heard && !response.writableEnded) response.write(': still here\n\n'); }, 15_000);
  let turn: Turn | null = null;
  try {
    response.writeHead(200, { 'Content-Type': 'text/event-stream; charset=utf-8', 'Cache-Control': 'no-cache, no-transform', Connection: 'keep-alive', 'X-Accel-Buffering': 'no' });
    response.flushHeaders();
    chat.send = write;
    noted(chat, 'person', text);
    // (the page hung up, by closing the chat or the tab: the lamp's turn ends with it)
    response.on('close', () => { if (!response.writableFinished) { heard = false; turn?.stop(); } });
    turn = agent(chat, text, write);
    chat.stop = turn.stop;
    await turn.done;
  } catch (error) {
    write({ type: 'error', message: `I could not answer just now. Send your message again. (${error instanceof Error ? error.message : String(error)})` });
  } finally {
    running -= 1;
    clearInterval(beat);
    chat.busy = false;
    chat.send = null;
    chat.stop = null;
    chat.touched = Date.now();
    write({ type: 'done' });
    heard = false;
    if (!response.writableEnded) response.end();
  }
}

export type Served = { server: Server; port: number; close: () => Promise<void> };
/** The backend, listening. `agent`: what answers as the lamp (a scripted one in the tests); `dist`: where the built page is. */
export function serve(options: { port?: number; agent?: (port: number) => Agent; dist?: string; deepseek?: Partial<typeof deepseek>; freeTurns?: number } = {}): Promise<Served> {
  const dist = resolve(options.dist ?? join(ROOT, 'dist'));
  if (options.deepseek) Object.assign(deepseek, options.deepseek);          // (the tests' own free AI: a stand-in for DeepSeek)
  if (options.freeTurns) free.turns = options.freeTurns;
  let agent: Agent;
  const server = createServer((request, response) => {
    handle(request, response).catch((error) => {
      console.error('[lamp-school]', error);
      if (!response.headersSent) json(response, 500, { error: 'The lamp\'s backend tripped over that.' });
      else response.destroy();
    });
  });
  async function handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const path = (request.url || '/').split('?')[0];
    const method = request.method || 'GET';
    if (path === '/mcp') {
      // The lamp's tools, for Claude Code alone: its token says whose chat a call is for.
      if (method !== 'POST') { response.writeHead(405, { Allow: 'POST' }); response.end(); return; }
      if (!HERE.has(nameOf(String(request.headers.host || '')))) { json(response, 403, { error: 'not this computer' }); return; }
      const header = String(request.headers.authorization || '');
      const chat = /^bearer /i.test(header) ? chatOfToken(header.slice(7).trim()) : undefined;
      const body = chat ? await sent(request, LARGEST) : (request.resume(), Buffer.alloc(0));
      const reply = answer(chat, body ? body.toString('utf8') : null);
      if (reply.body === undefined) { response.writeHead(reply.status); response.end(); return; }
      json(response, reply.status, reply.body);
      return;
    }
    if (path.startsWith('/llm/')) {
      // The free AI's way to its model, for a running turn's Claude Code alone: its token says whose turn it is.
      if (method !== 'POST') { response.writeHead(405, { Allow: 'POST' }); response.end(); return; }
      if (!HERE.has(nameOf(String(request.headers.host || ''))) || !path.startsWith('/llm/deepseek/')) { request.resume(); json(response, 404, { type: 'error', error: { type: 'not_found_error', message: 'No such AI.' } }); return; }
      await relay(request, response, path.slice('/llm/deepseek'.length));
      return;
    }
    if (path.startsWith('/api/')) {
      if (!ours(request)) { json(response, 403, { error: 'This is the lamp\'s backend on someone\'s own computer: it answers that computer\'s page only.' }); return; }
      if (path === '/api/health' && method === 'GET') {
        const all = await ais(), mine = usual();
        const one = all.find((ai) => ai.id === mine.id);
        json(response, 200, { ok: true, ready: Boolean(one?.ready), ...(one?.why ? { why: one.why } : {}), model: mine.model, effort: EFFORT, ais: all, ai: mine.id, ...(lampOn() ? { lamp: true } : {}) } satisfies Health);
        return;
      }
      if (path === '/api/chats' && method === 'POST') {
        if ((await sent(request, BODY_MOST)) === null) { json(response, 413, { error: 'That is too much to send.' }); return; }
        const chat = open();
        if (!chat) { json(response, 429, { error: 'Too many chats are open on this computer. Close one and try again.' }); return; }
        json(response, 200, { id: chat.id });
        return;
      }
      if (path === '/api/play' && method === 'POST') {
        // A move the page plays also plays on the lamp beside it (lamp.ts), where there is one.
        if (!lampOn()) { json(response, 404, { error: 'No lamp is set for this page.' }); return; }
        const body = await sent(request, BODY_MOST);
        let file: unknown = null;
        try { file = JSON.parse(body ? body.toString('utf8') : 'null'); } catch { /* (said below) */ }
        if (!file || typeof file !== 'object') { json(response, 400, { error: 'A move is {"name", "step_ms", "frames"}.' }); return; }
        const done = await playOnLamp(file as Parameters<typeof playOnLamp>[0]);
        json(response, done.ok ? 200 : 409, done.ok ? { ok: true } : { error: done.why });
        return;
      }
      const told = /^\/api\/chats\/([A-Za-z0-9_-]{6,40})\/say$/.exec(path);
      if (told && method === 'POST') { await say(agent, told[1], request, response); return; }
      json(response, 404, { error: 'The lamp\'s backend has nothing at that address.' });
      return;
    }
    if (method !== 'GET' && method !== 'HEAD') { response.writeHead(405, { Allow: 'GET, HEAD' }); response.end(); return; }
    page(dist, path, request, response);
  }
  return new Promise((done, failed) => {
    server.once('error', failed);
    server.listen(options.port ?? Number(process.env.LAMP_SCHOOL_PORT || 8810), '127.0.0.1', () => {
      const port = (server.address() as AddressInfo).port;
      agent = (options.agent ?? claude)(port);
      done({ server, port, close: () => new Promise<void>((closed) => { server.closeAllConnections(); server.close(() => { void letGo().then(() => closed()); }); }) });
    });
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  serve().then(async ({ port }) => {
    const can = await ready(), mine = usual();
    console.log(`Lamp School's backend is on http://127.0.0.1:${port}  (the lamp thinks with ${mine.model}${mine.kind === 'deepseek' ? ', free' : ''}, effort ${EFFORT})`);
    if (!deepseek.key) console.log('  No free AI here: put a key for the lamp project\'s relay in data/deepseek.key (or set LAMP_SCHOOL_DEEPSEEK_KEY), and DeepSeek is offered in the chat\'s menu.');
    if (!can.ready) console.log(`  ${can.why}`);
  }).catch((error: NodeJS.ErrnoException) => {
    console.error(error.code === 'EADDRINUSE' ? `Port ${process.env.LAMP_SCHOOL_PORT || 8810} is taken: another Lamp School backend may be running. Stop it, or set LAMP_SCHOOL_PORT.` : error);
    process.exit(1);
  });
}
