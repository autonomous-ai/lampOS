// The backend, without a model: the tool endpoint's protocol, the three tools, a turn's stream of events with the agent
// replaced by a scripted one, who may call the backend at all, and the built page as it is served. What the real agent
// does with all this is tried by hand (scripts/try-agent.mjs), not here.
import assert from 'node:assert/strict';
import { execSync } from 'node:child_process';
import { request as plain } from 'node:http';
import { after, before, test } from 'node:test';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { HOME, JOINTS, cogOffset, MAX_COG_MM } from '../src/lamp/body.ts';
import { CLIPS, made } from '../src/lamp/motion.ts';
import { MARKS } from '../src/lamp/moves.ts';
import type { ChatEvent, Health } from '../src/lamp/wire.ts';
import type { Agent } from '../server/agent.ts';
import type { Chat } from '../server/chats.ts';
import type { Served } from '../server/index.ts';

// A Claude Code that is no model: a program that takes Claude Code's arguments and input and writes what Claude Code
// writes (its stream of JSON lines), a different story for each thing said to it. It calls the lamp's tools over HTTP
// with the token it was given, as the real one does. The backend is told to run it before any of the backend is loaded.
const FAKE = String.raw`#!/usr/bin/env node
const args = process.argv.slice(2);
if (args[0] === 'auth') { console.log(JSON.stringify({ loggedIn: true })); process.exit(0); }
let said = '';
process.stdin.on('data', (piece) => { said += piece; });
process.stdin.on('end', async () => {
  const out = (line) => console.log(JSON.stringify(line));
  const event = (inner) => out({ type: 'stream_event', event: inner });
  const resuming = args.includes('--resume');
  const text = (whole, pieces) => {
    event({ type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } });
    for (const piece of pieces || [whole]) event({ type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: piece } });
    out({ type: 'assistant', message: { model: 'fake', content: [{ type: 'text', text: whole }] } });
    event({ type: 'content_block_stop', index: 0 });
  };
  const tool = async (name, input) => {
    event({ type: 'content_block_start', index: 1, content_block: { type: 'tool_use', name: 'mcp__lamp__' + name, input: {} } });
    out({ type: 'assistant', message: { model: 'fake', content: [{ type: 'tool_use', name: 'mcp__lamp__' + name, input }] } });
    const lamp = JSON.parse(args[args.indexOf('--mcp-config') + 1]).mcpServers.lamp;
    await fetch(lamp.url, { method: 'POST', headers: { 'Content-Type': 'application/json', ...lamp.headers },
      body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: input } }) }).then((r) => r.json());
    out({ type: 'user', message: { content: [{ type: 'tool_result' }] } });
  };
  const over = (code = 0) => { out({ type: 'result', subtype: 'success', is_error: false, result: '' }); process.exit(code); };
  if (/in use/.test(said) && !resuming) { console.error('Error: Session ID 1234 is already in use.'); process.exit(1); }
  if (/is lost/.test(said) && resuming) {
    console.error('No conversation found with session ID: 1234');
    out({ type: 'result', subtype: 'error_during_execution', is_error: true, result: null, errors: ['No conversation found with session ID: 1234'] });
    process.exit(1);
  }
  out({ type: 'system', subtype: 'init', session_id: '1234', mcp_servers: [{ name: 'lamp', status: /tools down/.test(said) ? 'failed' : 'connected' }] });
  out({ type: 'system', subtype: 'status', status: 'requesting' });
  console.log('not json at all');
  if (/^hang/.test(said)) { event({ type: 'content_block_start', index: 0, content_block: { type: 'thinking' } }); setInterval(() => undefined, 1000); return; }
  if (/signed/.test(said)) {
    out({ type: 'assistant', error: 'authentication_failed', message: { model: '<synthetic>', content: [{ type: 'text', text: 'Not logged in · Please run /login' }] } });
    out({ type: 'result', subtype: 'success', is_error: true, result: 'Not logged in · Please run /login' });
    process.exit(1);
  }
  if (/limit/.test(said)) { out({ type: 'result', subtype: 'error', is_error: true, result: 'Claude usage limit reached. Your limit will reset at 3pm.' }); process.exit(1); }
  if (/crash/.test(said)) { console.error('first line'); console.error('boom: it fell over'); process.exit(3); }
  event({ type: 'message_start', message: {} });
  if (/preamble/.test(said)) {
    event({ type: 'content_block_start', index: 0, content_block: { type: 'thinking' } });
    text('Plan: one nod, then another.');
    await tool('try_move', { parts: [{ clip: 'nod' }] });
    event({ type: 'message_stop' });
    event({ type: 'message_start', message: {} });
    text('A big nod. Bigger?', ['A big ', 'nod. ', 'Bigger?']);
  } else if (/how do you work/.test(said)) {
    const pieces = Array.from({ length: 12 }, (_, i) => 'I have five joints, piece ' + (i + 1) + ' of twelve. ');
    text(pieces.join(''), pieces);
  } else if (/is lost/.test(said)) text(said.startsWith('This chat is being continued') && /The person: hello there/.test(said) && /You: Hello\./.test(said) ? 'Carried on.' : 'Lost: ' + said);
  else if (/in use/.test(said)) text('Resumed.');
  else text('Hello.');
  event({ type: 'message_stop' });
  over();
});
`;
const house = mkdtempSync(join(tmpdir(), 'lamp-school-fake-'));
writeFileSync(join(house, 'claude'), FAKE, { mode: 0o755 });
process.env.LAMP_SCHOOL_CLAUDE = join(house, 'claude');
const { argumentsOf, plainly } = await import('../server/agent.ts');
const { chatOf, forgetAll, open } = await import('../server/chats.ts');
const { serve, turnsRunning } = await import('../server/index.ts');
const { TOOLS, TOOL_NAMES, VERSIONS } = await import('../server/mcp.ts');
const { EXAMPLES, catalogue, clipLines, elbowFor, prompt, shoulderAlone, timedTurns } = await import('../server/prompt.ts');

// A pose that leans past the tip-over bound: the arm leant far back from the shoulder, the elbow left as it stands.
const TIPPING = { shoulder: -45 };
assert.ok(cogOffset([0, 0, 0, TIPPING.shoulder, 0]) > MAX_COG_MM);

let served: Served, real: Served, at = '', dist = '';
// What the scripted agent does in a turn, set by each test: it is given the chat, what was said, and a way to call a
// tool as Claude Code does (over HTTP, with the chat's token).
type Script = (the: { chat: Chat; text: string; send: (event: ChatEvent) => void; tool: (name: string, args: unknown) => Promise<{ text: string; isError: boolean }>; stopped: () => boolean }) => Promise<void>;
let script: Script = async () => undefined;
const stops: string[] = [];
const rpc = (token: string | null, message: unknown, raw?: string) => fetch(`${at}/mcp`, { method: 'POST',
  headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: `Bearer ${token}` } : {}) }, body: raw ?? JSON.stringify(message) });
const scripted = (): Agent => (chat, text, send) => {
  let stopped = false, release: () => void = () => undefined;
  const gone = new Promise<void>((done) => { release = done; });
  const tool = async (name: string, args: unknown) => {
    const answer = await rpc(chat.token, { jsonrpc: '2.0', id: 7, method: 'tools/call', params: { name, arguments: args } }).then((r) => r.json()) as { result: { content: { text: string }[]; isError?: boolean } };
    return { text: answer.result.content[0].text, isError: Boolean(answer.result.isError) };
  };
  const done = Promise.race([script({ chat, text, send, tool, stopped: () => stopped }), gone]);
  return { done, stop: () => { stopped = true; stops.push(chat.id); release(); } };
};
const post = (path: string, body: unknown, headers: Record<string, string> = {}) => fetch(at + path, { method: 'POST', headers: { 'Content-Type': 'application/json', ...headers }, body: JSON.stringify(body) });
const newChat = async (): Promise<Chat> => chatOf(((await post('/api/chats', {}).then((r) => r.json())) as { id: string }).id)!;
/** A whole turn: every event the page is sent, in order. `where`: which backend (the one whose agent is scripted, or
    the one that runs the Claude Code that is no model). */
async function turn(chat: Chat, text: string, where = at): Promise<ChatEvent[]> {
  const response = await fetch(`${where}/api/chats/${chat.id}/say`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ text }) });
  assert.equal(response.status, 200);
  assert.match(response.headers.get('content-type') || '', /^text\/event-stream/);
  return (await response.text()).split('\n\n').filter((block) => block.startsWith('data: ')).map((block) => JSON.parse(block.slice(6)) as ChatEvent);
}

before(async () => {
  dist = mkdtempSync(join(tmpdir(), 'lamp-school-test-'));
  mkdirSync(join(dist, 'assets'));
  writeFileSync(join(dist, 'index.html'), '<!doctype html><title>Lamp School</title>');
  writeFileSync(join(dist, 'assets', 'app-1a2b.js'), 'console.log("lamp")');
  served = await serve({ port: 0, agent: scripted, dist });
  at = `http://127.0.0.1:${served.port}`;
  real = await serve({ port: 0, dist });
});
after(async () => {
  await served.close();
  await real.close();
  rmSync(dist, { recursive: true, force: true });
  rmSync(house, { recursive: true, force: true });
  forgetAll();
});

test('the tool endpoint speaks the protocol Claude Code speaks, and only to a chat\'s own token', async () => {
  const chat = await newChat();
  assert.equal((await rpc(null, { jsonrpc: '2.0', id: 1, method: 'tools/list' })).status, 401);
  const stranger = await rpc('not-a-token', { jsonrpc: '2.0', id: 1, method: 'tools/list' });
  assert.equal(stranger.status, 401);
  assert.deepEqual(await stranger.json(), { jsonrpc: '2.0', id: null, error: { code: -32001, message: 'not authorised' } });
  for (const [asked, given] of [[VERSIONS[1], VERSIONS[1]], ['1999-01-01', VERSIONS[0]]]) {
    const hello = await rpc(chat.token, { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: asked, capabilities: {}, clientInfo: { name: 'claude-code', version: '2' } } }).then((r) => r.json()) as any;
    assert.equal(hello.id, 1);
    assert.equal(hello.result.protocolVersion, given);
    assert.deepEqual(hello.result.capabilities, { tools: { listChanged: false } });
    assert.equal(hello.result.serverInfo.name, 'lamp');
  }
  const noted = await rpc(chat.token, { jsonrpc: '2.0', method: 'notifications/initialized' });
  assert.equal(noted.status, 202);
  assert.equal(await noted.text(), '');
  assert.deepEqual(await rpc(chat.token, { jsonrpc: '2.0', id: 'p', method: 'ping' }).then((r) => r.json()), { jsonrpc: '2.0', id: 'p', result: {} });
  const listed = await rpc(chat.token, { jsonrpc: '2.0', id: 2, method: 'tools/list' }).then((r) => r.json()) as any;
  assert.deepEqual(listed.result.tools.map((tool: { name: string }) => tool.name), ['try_move', 'keep_move', 'look_at']);
  for (const tool of listed.result.tools) {
    assert.equal(tool.inputSchema.type, 'object');
    assert.equal(tool.inputSchema.additionalProperties, false);
    assert.ok(tool.description.length > 40);
  }
  const part = listed.result.tools[0].inputSchema.properties.parts.items;
  assert.deepEqual(Object.keys(part.properties), ['clip', 'from', 'to', 'speed', 'size', 'mirror', 'repeat', 'keys', 'hold']);
  assert.equal(part.additionalProperties, false);
  assert.deepEqual(Object.keys(part.properties.keys.items.properties), ['at', ...JOINTS, 'ease']);
  assert.deepEqual(part.properties.clip.enum, Object.keys(CLIPS));
  assert.deepEqual(listed.result.tools[1].inputSchema.properties.mark.enum, [...MARKS]);
  const unknown = await rpc(chat.token, { jsonrpc: '2.0', id: 3, method: 'resources/list' }).then((r) => r.json()) as any;
  assert.equal(unknown.error.code, -32601);
  assert.equal((await rpc(chat.token, null, '{not json')).status, 400);
  assert.equal((await rpc(chat.token, null, JSON.stringify({ jsonrpc: '2.0', id: 4, method: 'ping', pad: 'x'.repeat(1_000_001) }))).status, 413);
  const stream = await fetch(`${at}/mcp`, { headers: { Authorization: `Bearer ${chat.token}` } });
  assert.equal(stream.status, 405);
  assert.equal(stream.headers.get('allow'), 'POST');
  assert.deepEqual(TOOL_NAMES, ['mcp__lamp__try_move', 'mcp__lamp__keep_move', 'mcp__lamp__look_at']);
  assert.equal(TOOLS.length, 3);
});

test('a turn is said to the page as it happens: what the lamp is doing, its try, its words, then done', async () => {
  const chat = await newChat();
  let answer = { text: '', isError: true };
  script = async ({ send, tool, text }) => {
    assert.equal(text, 'nod like you mean it');
    send({ type: 'doing', what: 'trying it' });
    answer = await tool('try_move', { parts: [{ clip: 'nod', size: 1.3 }], light: [{ color: '#b4ff5c', effect: 'breathing', speed: 0.8 }], sounds: [{ at: 1, sound: 'chirp-up' }] });
    send({ type: 'delta', text: 'A big ' });
    send({ type: 'delta', text: 'nod.' });
    send({ type: 'text', text: 'A big nod. Bigger?' });
  };
  const events = await turn(chat, '  nod like you mean it  ');
  assert.deepEqual(events.map((event) => event.type), ['doing', 'attempt', 'delta', 'delta', 'text', 'done']);
  const attempt = events[1] as Extract<ChatEvent, { type: 'attempt' }>;
  assert.equal(attempt.n, 1);
  assert.equal(attempt.motion.fps, 25);
  assert.ok(attempt.motion.frames.length > 60 && attempt.motion.frames[0].length === 5);
  assert.deepEqual(attempt.motion.light, [{ t: 0, color: '#b4ff5c', effect: 'breathing', speed: 0.8 }]);
  assert.equal(attempt.motion.sounds[0].sound, 'chirp-up');
  assert.ok(attempt.report.ok && attempt.report.reads.length > 2);
  assert.equal(answer.isError, false);
  assert.match(answer.text, /^Try 1 is playing on their screen now/);
  assert.match(answer.text, /pitch: /);
  assert.match(answer.text, /leans \d+(\.\d+)? mm off the base/);
  assert.equal(chat.busy, false);
  assert.equal(chat.send, null);
  assert.equal(chat.count, 1);
});

test('a move the lamp would refuse is not played: the agent is told why and fixes it in the same turn', async () => {
  const chat = await newChat();
  const answers: { text: string; isError: boolean }[] = [];
  script = async ({ tool, send }) => {
    answers.push(await tool('try_move', { parts: [{ keys: [{ at: 1.5, ...TIPPING }] }] }));
    answers.push(await tool('try_move', { parts: [{ clip: 'moonwalk' }] }));
    answers.push(await tool('try_move', { parts: 'a dance' }));
    answers.push(await tool('try_move', { parts: [null] }));
    answers.push(await tool('try_move', { parts: [{ keys: [{ at: 1.5, shoulder: -25, elbow: -10, pitch: 20 }] }, { hold: 0.5 }] }));
    send({ type: 'text', text: 'I leaned back as far as I can without falling over.' });
  };
  const events = await turn(chat, 'lean right back');
  assert.deepEqual(events.map((event) => event.type), ['refused', 'refused', 'refused', 'refused', 'attempt', 'text', 'done']);
  assert.match((events[0] as Extract<ChatEvent, { type: 'refused' }>).problems[0], /leans \d+(\.\d+)? mm off its base, past the 22 mm/);
  assert.ok(answers.slice(0, 4).every((answer) => answer.isError));
  assert.match(answers[0].text, /^Not played\. .*Fix the move and call try_move again\.$/s);
  assert.match(answers[1].text, /no clip called "moonwalk"/);
  assert.match(answers[2].text, /parts is a list/);
  assert.match(answers[3].text, /parts is a list/);
  assert.equal(answers[4].isError, false);
  assert.equal((events[4] as Extract<ChatEvent, { type: 'attempt' }>).n, 1);      // (a refused draft is no try: the first that plays is try 1)
});

test('a try the person liked is kept under a name that fits the row', async () => {
  const chat = await newChat();
  const answers: { text: string; isError: boolean }[] = [];
  script = async ({ tool }) => {
    answers.push(await tool('keep_move', { label: 'Too soon', title: 'Nothing yet', mark: 'spark' }));
    await tool('try_move', { parts: [{ clip: 'shy', to: 3 }] });
    await tool('try_move', { parts: [{ clip: 'shy', to: 3, size: 1.2 }] });
    answers.push(await tool('keep_move', { label: 'A very shy little peek', title: 'Hides, then peeks', mark: 'shy' }));
    answers.push(await tool('keep_move', { label: 'shy peek', title: '  Hides,  then peeks  ', mark: 'not-a-mark' }));
    answers.push(await tool('keep_move', { label: 'First go', title: 'The first try', mark: 'peek', try: 1 }));
    answers.push(await tool('keep_move', { label: 'Ghost', title: 'Never made', mark: 'peek', try: 9 }));
  };
  const events = await turn(chat, 'keep it');
  assert.deepEqual(events.map((event) => event.type), ['attempt', 'attempt', 'kept', 'kept', 'done']);
  assert.deepEqual(events[2], { type: 'kept', n: 2, name: 'shy_peek', label: 'Shy peek', title: 'Hides, then peeks', mark: 'spark' });
  assert.deepEqual(events[3], { type: 'kept', n: 1, name: 'first_go', label: 'First go', title: 'The first try', mark: 'peek' });
  assert.match(answers[0].text, /Nothing has been tried/);
  assert.ok(answers[0].isError);
  assert.match(answers[1].text, /is 22 letters\. A label is 11 at most.*"[^"]{1,11}" fits/);
  assert.ok(answers[1].isError);
  assert.match(answers[2].text, /^Kept try 2 as "Shy peek"/);
  assert.equal(answers[2].isError, false);
  assert.match(answers[4].text, /There is no try 9\. This chat has tries 1 to 2/);
});

test('one of the lamp\'s own moves can be looked at, whole or a piece', async () => {
  const chat = await newChat();
  const answers: { text: string; isError: boolean }[] = [];
  script = async ({ tool }) => {
    answers.push(await tool('look_at', { clip: 'nod' }));
    answers.push(await tool('look_at', { clip: 'scanning', from: 2, to: 4 }));
    answers.push(await tool('look_at', { clip: 'moonwalk' }));
    answers.push(await tool('polish', {}));
  };
  assert.deepEqual((await turn(chat, 'what is your nod?')).map((event) => event.type), ['done']);
  assert.match(answers[0].text, /^nod: 3\.1 s\. In the row it is "Yes": nods\./);
  assert.match(answers[0].text, /pitch 0@0 4@1 -6@2 0@2\.5/);
  assert.match(answers[0].text, /pitch: 0 → /);
  assert.match(answers[1].text, /turning points from 2 s to 4 s/);
  assert.ok(!/@[01]\.\d/.test(answers[1].text.split('turning points')[1]), 'a piece from 2 s names no second before it');
  assert.ok(answers[2].isError && /no clip called "moonwalk"/.test(answers[2].text));
  assert.ok(answers[3].isError && /no tool called "polish"/.test(answers[3].text));
});

test('a chat takes one turn at a time, a message with something in it, and is gone when it is not known', async () => {
  const chat = await newChat();
  let release: () => void = () => undefined;
  script = () => new Promise<void>((done) => { release = done; });
  const first = post(`/api/chats/${chat.id}/say`, { text: 'slowly now' });
  while (!chat.busy) await new Promise((wait) => setTimeout(wait, 5));
  const second = await post(`/api/chats/${chat.id}/say`, { text: 'faster' });
  assert.equal(second.status, 409);
  assert.match(((await second.json()) as { error: string }).error, /still answering/);
  release();
  assert.match(await (await first).text(), /"type":"done"/);
  assert.equal((await post(`/api/chats/${chat.id}/say`, { text: '   ' })).status, 400);
  assert.equal((await post(`/api/chats/${chat.id}/say`, { text: 'x'.repeat(4001) })).status, 413);
  assert.equal((await post(`/api/chats/${chat.id}/say`, { text: 'x'.repeat(70_000) })).status, 400);
  assert.equal((await fetch(`${at}/api/chats/${chat.id}/say`, { method: 'POST', body: 'not json' })).status, 400);
  assert.equal((await post('/api/chats/nobody-here/say', { text: 'hello' })).status, 404);
  assert.equal((await fetch(`${at}/api/nothing`)).status, 404);
});

test('the page hanging up ends the lamp\'s turn', async () => {
  const chat = await newChat();
  script = ({ send }) => new Promise<void>(() => { send({ type: 'doing', what: 'working it out' }); });
  const hung = new AbortController();
  const response = await fetch(`${at}/api/chats/${chat.id}/say`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ text: 'a long one' }), signal: hung.signal });
  const reader = response.body!.getReader();
  assert.match(new TextDecoder().decode((await reader.read()).value), /working it out/);
  hung.abort();
  await reader.read().catch(() => undefined);
  for (let waited = 0; chat.busy && waited < 200; waited += 1) await new Promise((wait) => setTimeout(wait, 10));
  assert.equal(chat.busy, false);
  assert.ok(stops.includes(chat.id));
});

test('only this computer\'s own page may call the backend', async () => {
  const health = await fetch(`${at}/api/health`);
  assert.equal(health.status, 200);
  const said = (await health.json()) as Health;
  assert.equal(said.ok, true);
  assert.equal(typeof said.ready, 'boolean');
  assert.ok(said.model && said.effort);
  assert.ok(said.ready || said.why);
  // (the page in development is on another port of this computer: Vite passes its calls through under its own name)
  assert.equal((await post('/api/chats', {}, { Origin: 'http://localhost:5273' })).status, 200);
  assert.equal((await post('/api/chats', {}, { Origin: 'http://127.0.0.1:5273' })).status, 200);
  assert.equal((await post('/api/chats', {}, { Origin: 'https://evil.example' })).status, 403);
  assert.equal((await post('/api/chats', {}, { Origin: 'null' })).status, 403);
  // (a name pointed at 127.0.0.1 from outside: the request says whose name it came under)
  const { request } = await import('node:http');
  const rebound = await new Promise<number>((done) => {
    const call = request({ host: '127.0.0.1', port: served.port, path: '/api/chats', method: 'POST', headers: { Host: 'lamp.evil.example', 'Content-Type': 'application/json' } }, (answer) => { answer.resume(); done(answer.statusCode || 0); });
    call.end('{}');
  });
  assert.equal(rebound, 403);
});

test('the built page is served, its own places with it, and nothing outside it', async () => {
  const home = await fetch(`${at}/`);
  assert.equal(home.status, 200);
  assert.match(home.headers.get('content-type') || '', /^text\/html/);
  assert.equal(home.headers.get('cache-control'), 'no-cache');
  assert.match(await home.text(), /Lamp School/);
  const asset = await fetch(`${at}/assets/app-1a2b.js`);
  assert.match(asset.headers.get('content-type') || '', /^text\/javascript/);
  assert.match(asset.headers.get('cache-control') || '', /immutable/);
  assert.match(await (await fetch(`${at}/moves/sneaky`)).text(), /Lamp School/);
  assert.equal((await fetch(`${at}/missing.png`)).status, 404);
  const { request } = await import('node:http');
  const outside = await new Promise<{ status: number; body: string }>((done) => {
    request({ host: '127.0.0.1', port: served.port, path: '/../server/index.ts', method: 'GET' }, (answer) => {
      let body = '';
      answer.on('data', (piece) => { body += piece; });
      answer.on('end', () => done({ status: answer.statusCode || 0, body }));
    }).end();
  });
  assert.ok(outside.status === 404 || /Lamp School/.test(outside.body));
  assert.ok(!/createServer/.test(outside.body));
  assert.equal((await fetch(`${at}/`, { method: 'DELETE' })).status, 405);
});

// From here to the next mark: the real agent's own code (agent.ts), run against the Claude Code that is no model.
const there = () => `http://127.0.0.1:${real.port}`;
const chatThere = async (): Promise<Chat> => chatOf(((await fetch(`${there()}/api/chats`, { method: 'POST' }).then((r) => r.json())) as { id: string }).id)!;
const kinds = (events: ChatEvent[]) => events.map((event) => (event.type === 'text' ? `text:${event.text}` : event.type === 'doing' ? `doing:${event.what}` : event.type));

test('the lamp shows, then says: what the model writes before a tool call is never said as the lamp\'s words', async () => {
  const chat = await chatThere();
  const events = await turn(chat, 'preamble, then a nod', there());
  assert.deepEqual(kinds(events), ['doing:working it out', 'doing:trying it', 'attempt', 'text:A big nod. Bigger?', 'done']);
  assert.ok(!JSON.stringify(events).includes('Plan:'));
  assert.equal(chat.begun, true);
  assert.deepEqual(chat.said, [{ who: 'person', text: 'preamble, then a nod' }, { who: 'lamp', text: 'A big nod. Bigger?' }]);
  assert.deepEqual(kinds(await turn(chat, 'hello again', there())), ['text:Hello.', 'done']);
});

test('a long answer is said as it comes, and whole at its end', async () => {
  const events = await turn(await chatThere(), 'how do you work?', there());
  const pieces = events.filter((event) => event.type === 'delta') as Extract<ChatEvent, { type: 'delta' }>[];
  assert.ok(pieces.length >= 5 && pieces.length < 12, `${pieces.length} pieces`);
  assert.ok(pieces[0].text.length > 220);                 // (what was held while it could still have been a note)
  const whole = events.find((event) => event.type === 'text') as Extract<ChatEvent, { type: 'text' }>;
  assert.equal(pieces.map((piece) => piece.text).join(''), whole.text);
  assert.deepEqual(events.slice(-2).map((event) => event.type), ['text', 'done']);
});

test('Claude Code\'s own failures are said in plain words, never as the lamp\'s', async () => {
  const told = async (text: string) => kinds(await turn(await chatThere(), text, there()));
  const error = async (text: string) => {
    const events = await turn(await chatThere(), text, there());
    assert.deepEqual(events.map((event) => event.type), ['error', 'done'], text);
    return (events[0] as Extract<ChatEvent, { type: 'error' }>).message;
  };
  assert.match(await error('not signed in'), /^Claude Code on this computer is not signed in\./);
  assert.match(await error('over the limit'), /reached its limit for now/);
  assert.match(await error('crash please'), /^I could not answer just now\. Send your message again\. Claude Code said: boom: it fell over\.$/);
  assert.match(await error('tools down today'), /^I could not reach my own tools just now \(failed\), so I cannot try a move\./);
  assert.deepEqual(await told('just hello'), ['text:Hello.', 'done']);
});

test('a chat whose session is lost carries on in a new one that is told what was said; one that is there after all is resumed', async () => {
  const chat = await chatThere();
  assert.deepEqual(kinds(await turn(chat, 'hello there', there())), ['text:Hello.', 'done']);
  const first = chat.session;
  assert.deepEqual(kinds(await turn(chat, 'my session is lost', there())), ['text:Carried on.', 'done']);
  assert.notEqual(chat.session, first);
  assert.equal(chat.begun, true);
  const other = await chatThere();
  assert.deepEqual(kinds(await turn(other, 'in use, they say', there())), ['text:Resumed.', 'done']);
  assert.equal(other.begun, true);
});

test('hanging up ends the Claude Code of that turn', async () => {
  const chat = await chatThere();
  const running = () => Number(execSync(`pgrep -f "${join(house, 'claude')}" | wc -l`).toString().trim());
  const hung = new AbortController();
  const response = await fetch(`${there()}/api/chats/${chat.id}/say`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ text: 'hang on' }), signal: hung.signal });
  const reader = response.body!.getReader();
  assert.match(new TextDecoder().decode((await reader.read()).value), /working it out/);
  assert.equal(running(), 1);
  hung.abort();
  await reader.read().catch(() => undefined);
  for (let waited = 0; (chat.busy || running()) && waited < 300; waited += 1) await new Promise((wait) => setTimeout(wait, 10));
  assert.equal(chat.busy, false);
  assert.equal(running(), 0);
});
// (the mark: the rest is as before)

test('a turn is Claude Code run headless, with nothing of the person\'s among its arguments', () => {
  const chat = open()!;
  const first = argumentsOf(chat, 8810);
  for (const flag of ['-p', '--verbose', '--include-partial-messages', '--strict-mcp-config', '--disable-slash-commands']) assert.ok(first.includes(flag), flag);
  assert.equal(first[first.indexOf('--output-format') + 1], 'stream-json');
  assert.equal(first[first.indexOf('--tools') + 1], '');
  assert.deepEqual(first.slice(first.indexOf('--allowedTools') + 1, first.indexOf('--allowedTools') + 4), TOOL_NAMES);
  assert.equal(first[first.indexOf('--setting-sources') + 1], '');
  assert.match(first[first.indexOf('--system-prompt-file') + 1], /lamp\.md$/);
  assert.deepEqual(first.slice(-2), ['--session-id', chat.session]);
  const servers = JSON.parse(first[first.indexOf('--mcp-config') + 1]);
  assert.deepEqual(servers, { mcpServers: { lamp: { type: 'http', url: 'http://127.0.0.1:8810/mcp', headers: { Authorization: `Bearer ${chat.token}` } } } });
  chat.begun = true;
  assert.deepEqual(argumentsOf(chat, 8810).slice(-2), ['--resume', chat.session]);
  assert.match(plainly('Invalid API key · Please run /login', false), /not signed in/);
  assert.match(plainly('Claude usage limit reached. Your limit will reset at 3pm', true), /reached its limit/);
  assert.match(plainly('API Error: 529 overloaded', false), /could not be reached/);
  assert.match(plainly('something odd', true), /^I stopped before I finished\. .*Claude Code said: something odd\.$/);
  assert.match(plainly('', false), /^I could not answer just now\. Send your message again\.$/);
});

test('what the lamp is told is its own body and its own moves, and its examples are moves it can make', () => {
  const told = prompt();
  assert.equal(prompt(), told);
  assert.ok(told.length > 8000 && told.length < 40_000, `${told.length} letters`);
  for (const name of Object.keys(CLIPS)) assert.ok(told.includes(`\n${name} (`), `${name} is not in what the lamp is told`);
  for (const joint of JOINTS) assert.ok(told.includes(`- ${joint} (`));
  for (const mark of MARKS) assert.ok(told.includes(mark));
  assert.match(told, /Standing at rest you are at\n {2}pitch 0, roll 0, yaw 0, shoulder 0, elbow 0\n/);
  assert.match(told, /more than 22 mm/);
  assert.match(told, /in degrees a second: pitch 79, roll 114, yaw 88, shoulder 70, elbow 70\./);
  assert.match(told, /A move lasts 1\.5 to 10 s\./);
  assert.match(told, /Every move ends standing/);
  assert.match(told, /A lamp that reaches less plays your move smaller/);
  assert.ok(!/^#{1,6} .*\n\n#{1,6} /m.test(told));
  for (const one of EXAMPLES) {
    const { motion, report } = made(one.draft);
    assert.ok(motion && report.ok, `"${one.asked}": ${report.problems.join(' ')}`);
    assert.ok(report.seconds > 2 && report.seconds < 8);
    assert.ok(told.includes(JSON.stringify(one.draft)));
  }
  // (the numbers it is told of its own body are the body's: how far the shoulder goes alone before it would tip, and
  // what the elbow must do past that)
  const [back, forward] = shoulderAlone();
  assert.ok(told.includes(`it is safe from ${back} (back) to ${forward} (forward)`));
  assert.ok(back < -20 && forward > 15 && cogOffset(HOME) < MAX_COG_MM);
  assert.ok(cogOffset([0, 0, 0, back, 0]) <= MAX_COG_MM && cogOffset([0, 0, 0, back - 1, 0]) > MAX_COG_MM);
  assert.ok(cogOffset([0, 0, 0, forward, 0]) <= MAX_COG_MM && cogOffset([0, 0, 0, forward + 1, 0]) > MAX_COG_MM);
  const folded = elbowFor(-50, -1)!, lifted = elbowFor(28, 1)!;
  assert.ok(told.includes(`with the shoulder at -50 the elbow must be at ${folded} or lower`) && told.includes(`with the shoulder at 28, to ${lifted} or higher`));
  assert.ok(cogOffset([0, 0, 0, -50, folded]) <= MAX_COG_MM && cogOffset([0, 0, 0, -50, folded + 1]) > MAX_COG_MM);
  assert.ok(cogOffset([0, 0, 0, 28, lifted]) <= MAX_COG_MM && cogOffset([0, 0, 0, 28, lifted - 1]) > MAX_COG_MM);
  // (and how its face turns with its arm: tests/body.test.ts holds the body to the same words)
  assert.match(told, /is elbow - shoulder \+ pitch degrees/);
  assert.deepEqual(timedTurns([0, 5, 10, 5, 0, -6, 0], 2, 4), [[0, 0], [1, 10], [2.5, -6], [3, 0]]);
  assert.deepEqual(clipLines('nod').map((line) => line.split(' ')[0]), ['pitch', 'shoulder', 'elbow']);
  assert.match(catalogue(), /laugh \(4\.3 s; "Laugh": laughs\)\n {2}pitch swings between -3 and 12, about every \d(\.\d)? s \(\d+ times\), from 0 to 0\n/);
  assert.match(catalogue(), /dance_groove \(8 s; "Groove": dances to a groove\)\n/);
  assert.equal(catalogue().includes('hardly moves'), false);
});

/** A message to a chat sent slowly: its first bytes now, the rest when `finish` is called. Answered with a turn's
    stream, it is known by its status alone (a turn's stream ends only with the turn). */
function slowly(id: string, text: string): { finish: () => Promise<{ status: number; body: string }> } {
  const whole = JSON.stringify({ text });
  const request = plain(`${at}/api/chats/${id}/say`, { method: 'POST', headers: { 'Content-Type': 'application/json', 'Content-Length': String(Buffer.byteLength(whole)) } });
  const answered = new Promise<{ status: number; body: string }>((done, failed) => {
    request.on('response', (response) => {
      if (response.statusCode === 200) { response.resume(); done({ status: 200, body: '' }); return; }
      let body = '';
      response.on('data', (piece) => { body += piece; });
      response.on('end', () => done({ status: response.statusCode || 0, body }));
    });
    request.on('error', failed);
  });
  request.write(whole.slice(0, 8));
  return { finish: () => { request.end(whole.slice(8)); return answered; } };
}

test('a chat let go while its message was still coming in gets no turn, and four turns at most run at once whatever becomes of the chats held', async () => {
  const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
  let begun = 0, now = 0, most = 0;
  const releases: (() => void)[] = [];
  script = () => new Promise<void>((done) => { begun += 1; now += 1; most = Math.max(most, now); releases.push(() => { now -= 1; done(); }); });
  // Eight chats, each with a message on its way in and not yet all there.
  const slow: Chat[] = [];
  for (let i = 0; i < 8; i += 1) slow.push(await newChat());
  const coming = slow.map((chat) => slowly(chat.id, 'hello there'));
  await wait(100);                    // (their first bytes are in, and the backend is waiting for the rest of each)
  // So many new chats that the backend lets every one nobody is using go, the eight among them.
  for (let i = 0; i < 260; i += 1) open();
  for (const chat of slow) assert.equal(chatOf(chat.id), undefined);
  // The eight messages arrive in full. None begins a turn. (Each did, before: a turn for a chat the backend no longer
  // held, which nothing counted, so that four more could begin beside them.)
  const late = await Promise.all(coming.map((one) => one.finish()));
  assert.deepEqual(late.map((one) => one.status), Array.from({ length: 8 }, () => 404));
  assert.match(late[0].body, /This chat is gone/);
  assert.deepEqual([begun, turnsRunning()], [0, 0]);
  // Four turns, each on a chat of its own: as many as run at once.
  const tracked: Chat[] = [];
  for (let i = 0; i < 4; i += 1) tracked.push(await newChat());
  const turns = tracked.map((chat) => post(`/api/chats/${chat.id}/say`, { text: 'think about it' }));
  while (begun < 4) await wait(5);
  assert.deepEqual([most, turnsRunning()], [4, 4]);
  // A chat in a turn is never let go, however many new ones come.
  for (let i = 0; i < 260; i += 1) open();
  for (const chat of tracked) assert.equal(chatOf(chat.id), chat);
  // A fifth turn is turned away...
  const fifth = await newChat();
  const full = await post(`/api/chats/${fifth.id}/say`, { text: 'me too' });
  assert.equal(full.status, 429);
  assert.match(((await full.json()) as { error: string }).error, /Too many lamps are thinking at once/);
  // ...and still is when the backend holds none of the chats whose turns are running: the turns are counted, not the chats.
  forgetAll();
  const sixth = await newChat();
  assert.equal((await post(`/api/chats/${sixth.id}/say`, { text: 'and me' })).status, 429);
  assert.deepEqual([begun, most, turnsRunning()], [4, 4, 4]);
  // The four end, and there is room again.
  for (const release of releases.splice(0)) release();
  for (const one of turns) assert.match(await (await one).text(), /"type":"done"/);
  assert.equal(turnsRunning(), 0);
  script = async ({ send }) => { send({ type: 'text', text: 'Hello.' }); };
  assert.deepEqual((await turn(sixth, 'now?')).map((event) => event.type), ['text', 'done']);
  assert.equal(turnsRunning(), 0);
});

test('what the tools are given is held to bounds before anything is done with it, and the backend goes on answering', async () => {
  const chat = await newChat();
  const call = async (name: string, raw: string) => {
    const began = performance.now();
    const answer = await rpc(chat.token, null, `{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"${name}","arguments":${raw}}}`).then((r) => r.json()) as { result: { content: { text: string }[]; isError?: boolean } };
    return { text: answer.result.content[0].text, isError: Boolean(answer.result.isError), took: performance.now() - began };
  };
  // (as they come over the wire: 1e999 is a number to JSON, and one without end once read)
  const drafts = [
    '{"parts":[{"keys":[{"at":1000000,"pitch":5}]}]}',
    '{"parts":[{"keys":[{"at":1e308,"pitch":5}]}]}',
    '{"parts":[{"keys":[{"at":1e999,"pitch":5}]}]}',
    '{"parts":[{"keys":[{"at":0,"yaw":1e999}]}]}',
    '{"parts":[{"hold":1e999}]}',
    '{"parts":[{"clip":"nod","repeat":1000000000}]}',
    `{"parts":[${Array.from({ length: 10_000 }, () => '{"hold":0.001}').join(',')}]}`,
    `{"parts":[{"keys":[${Array.from({ length: 10_000 }, (_, i) => `{"at":${i / 1000},"pitch":1}`).join(',')}]}]}`,
  ];
  for (const raw of drafts) {
    const answer = await call('try_move', raw);
    assert.ok(answer.isError, raw.slice(0, 60));
    assert.match(answer.text, /^Not played\. .*Fix the move and call try_move again\.$/s);
    assert.ok(answer.text.length < 4000, raw.slice(0, 60));
    assert.ok(answer.took < 1000, `${raw.slice(0, 60)}: answered in ${answer.took.toFixed(0)} ms`);
  }
  assert.equal(chat.count, 0);
  assert.equal((await fetch(`${at}/api/health`)).status, 200);
  // A try, so that there is one to keep; then what keep_move and look_at are given.
  assert.equal((await call('try_move', '{"parts":[{"clip":"nod"}]}')).isError, false);
  const asks: [string, string, RegExp][] = [
    ['keep_move', '{"label":"Fine","title":"A nod","mark":"nod","try":1e999}', /^try is the number of one of your tries: 1 to 1\./],
    ['keep_move', '{"label":"Fine","title":"A nod","mark":"nod","try":1.5}', /^try is the number of one of your tries/],
    ['keep_move', '{"label":"Fine","title":"A nod","mark":"nod","try":"1"}', /^try is the number of one of your tries/],
    ['keep_move', '{"label":7,"title":"A nod","mark":"nod"}', /^A move needs a label/],
    ['keep_move', `{"label":"${'x'.repeat(100_000)}","title":"A nod","mark":"nod"}`, /^That label is 100000 letters\. A label is 11 at most/],
    ['look_at', '{"clip":"nod","from":1e999}', /^from is a number of seconds into the clip, which is 3\.1 s long\./],
    ['look_at', '{"clip":"nod","to":-1}', /^to is a number of seconds into the clip/],
    ['look_at', '{"clip":"nod","from":"1"}', /^from is a number of seconds into the clip/],
    ['look_at', '{"clip":"constructor"}', /^The lamp has no clip called "constructor"/],
  ];
  for (const [name, raw, why] of asks) {
    const answer = await call(name, raw);
    assert.ok(answer.isError, raw.slice(0, 60));
    assert.match(answer.text, why);
    assert.ok(answer.took < 1000, raw.slice(0, 60));
  }
  // What is sound is taken as before.
  assert.match((await call('keep_move', `{"label":"Fine","title":"${'A nod. '.repeat(200)}","mark":"nod"}`)).text, /^Kept try 1 as "Fine"/);
  assert.equal((await call('look_at', '{"clip":"nod","from":1,"to":2}')).isError, false);
});
