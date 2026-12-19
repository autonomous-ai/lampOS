// Which AI answers as the lamp (server/ais.ts), the free AI's way to its model (server/llm.ts) and a turn's own
// surroundings for each (server/agent.ts), with no model and no DeepSeek: Claude Code here is a program that says what
// it was run with and asks the backend's way to the model as the real one would, and what that way asks (the lamp
// project's relay to DeepSeek) is a server in this file. What the real Claude Code does through it is tried by hand
// (scripts/try-free.mjs). Nothing here asks the real relay: there is no key for it here.
import assert from 'node:assert/strict';
import { createServer, request as plain } from 'node:http';
import type { AddressInfo } from 'node:net';
import { after, before, test } from 'node:test';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { ChatEvent, Health } from '../src/lamp/wire.ts';
import type { Served } from '../server/index.ts';

const FAKE = String.raw`#!/usr/bin/env node
const args = process.argv.slice(2);
const school = () => Object.keys(process.env).filter((name) => /^(PAI|LAMP)_SCHOOL_/.test(name));
if (args[0] === 'auth') {
  // (asked whether it is signed in: what it was given of the backend's own settings is written where the tests say)
  if (process.env.FAKE_SAW) require('node:fs').appendFileSync(process.env.FAKE_SAW, JSON.stringify(school()) + '\n');
  console.log(JSON.stringify({ loggedIn: true })); process.exit(0);
}
let said = '';
process.stdin.on('data', (piece) => { said += piece; });
process.stdin.on('end', async () => {
  const out = (line) => console.log(JSON.stringify(line));
  const env = process.env;
  out({ type: 'system', subtype: 'init', session_id: 's', mcp_servers: [{ name: 'lamp', status: 'connected' }] });
  const ask = (body) => fetch(env.ANTHROPIC_BASE_URL + '/v1/messages', { method: 'POST',
    headers: { 'content-type': 'application/json', authorization: 'Bearer ' + env.ANTHROPIC_AUTH_TOKEN }, body: JSON.stringify(body) })
    .then(async (r) => ({ status: r.status, kind: r.headers.get('content-type'), body: await r.text() }));
  if (/balance/.test(said)) { out({ type: 'result', subtype: 'error', is_error: true, result: 'API Error: 402 {"error":{"message":"Insufficient Balance"}}' }); process.exit(1); }
  // (what was asked says no: reported as Claude Code reports its request failing, the status and what came with it)
  const no = /^refused (\d+)/.exec(said);
  if (no) { const r = await ask({ model: 'x', messages: [], refuse: Number(no[1]) }); out({ type: 'result', subtype: 'error', is_error: true, result: 'API Error: ' + r.status + ' ' + r.body }); process.exit(1); }
  let reply = null;
  if (/^ask/.test(said)) reply = await ask({ model: 'claude-haiku-5-5', max_tokens: 5, messages: [{ role: 'user', content: 'hello' }] });
  else if (/^flood/.test(said)) reply = (await Promise.all([1, 2, 3, 4].map(() => ask({ model: 'x', slow: true, messages: [] })))).map((one) => one.status).sort();
  const whole = JSON.stringify({ model: args[args.indexOf('--model') + 1], resume: args.includes('--resume'), base: env.ANTHROPIC_BASE_URL || '', token: env.ANTHROPIC_AUTH_TOKEN || '',
    models: [env.ANTHROPIC_MODEL, env.ANTHROPIC_DEFAULT_OPUS_MODEL, env.ANTHROPIC_DEFAULT_SONNET_MODEL, env.ANTHROPIC_DEFAULT_HAIKU_MODEL, env.ANTHROPIC_SMALL_FAST_MODEL],
    quiet: env.CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC || '', key: env.ANTHROPIC_API_KEY || '', oauth: env.CLAUDE_CODE_OAUTH_TOKEN || '', said, reply,
    school: school(), carried: Object.values(env).includes('a-relay-key-only-the-backend-holds') });
  out({ type: 'stream_event', event: { type: 'message_start', message: {} } });
  out({ type: 'stream_event', event: { type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } } });
  out({ type: 'assistant', message: { model: 'fake', content: [{ type: 'text', text: whole }] } });
  out({ type: 'stream_event', event: { type: 'message_stop' } });
  out({ type: 'result', subtype: 'success', is_error: false, result: '' });
  process.exit(0);
});
`;
const house = mkdtempSync(join(tmpdir(), 'lamp-school-ai-'));
writeFileSync(join(house, 'claude'), FAKE, { mode: 0o755 });
process.env.PAI_SCHOOL_CLAUDE = join(house, 'claude');
// (what the person signed in to Claude Code with on this computer: theirs on a turn of their own, never on a free one)
process.env.ANTHROPIC_API_KEY = 'sk-the-persons-own';
process.env.CLAUDE_CODE_OAUTH_TOKEN = 'the-persons-own-login';
delete process.env.PAI_SCHOOL_DEEPSEEK_KEY;
delete process.env.PAI_SCHOOL_DEEPSEEK_URL;
delete process.env.PAI_SCHOOL_MODEL;
const { plainly, environment, forgetReady } = await import('../server/agent.ts');
const { OVER, RELAY, chosen, deepseek, forgetFree, free, offered, usual } = await import('../server/ais.ts');
const usualAddress = deepseek.url;          // (where the free AI is asked when nothing says otherwise: before the tests' own is set)
const { chatOf } = await import('../server/chats.ts');
const { serve } = await import('../server/index.ts');
const { AT_ONCE, LARGEST, deepseeks, keyed, opened, shut, shutAll } = await import('../server/llm.ts');

// The relay's stand-in: it answers a request as a stream, and keeps what it was sent. Asked to (`refuse`), it says no
// with that status, as the relay does to a key it does not take (401) and to one past its limit (429).
type Seen = { key: string; version: string; auth: string; model: string; path: string };
const seen: Seen[] = [];
// (asked to `hang`, it never answers, or begins a stream and never ends it: what the backend does when a turn ends is
// seen here as the request breaking off)
let hanging = 0, broken = 0;
const standIn = createServer((request, response) => {
  let raw = '';
  request.on('data', (piece) => { raw += piece; });
  request.on('end', () => {
    const body = JSON.parse(raw || '{}') as { model?: string; slow?: boolean; refuse?: number; hang?: 'whole' | 'stream' };
    seen.push({ key: String(request.headers['x-api-key'] || ''), version: String(request.headers['anthropic-version'] || ''), auth: String(request.headers.authorization || ''),
      model: String(body.model), path: request.url || '' });
    const answer = () => {
      response.writeHead(200, { 'content-type': 'text/event-stream; charset=utf-8' });
      response.write('event: message_start\ndata: {"type":"message_start"}\n\n');
      response.end('event: message_stop\ndata: {"type":"message_stop"}\n\n');
    };
    if (body.refuse) { response.writeHead(body.refuse, { 'content-type': 'text/html' }); response.end('<html>no</html>'); return; }
    if (body.hang) {
      hanging += 1;
      response.on('close', () => { if (!response.writableFinished) broken += 1; });
      if (body.hang === 'stream') { response.writeHead(200, { 'content-type': 'text/event-stream; charset=utf-8' }); response.write('event: message_start\ndata: {"type":"message_start"}\n\n'); }
      return;
    }
    if (body.slow) setTimeout(answer, 250); else answer();
  });
});

let served: Served, at = '';
type Echo = { model: string; resume: boolean; base: string; token: string; models: (string | null)[]; quiet: string; key: string; oauth: string; said: string; school: string[]; carried: boolean;
  reply: { status: number; kind: string; body: string } | number[] | null };
const newChat = async (): Promise<string> => ((await fetch(`${at}/api/chats`, { method: 'POST' }).then((r) => r.json())) as { id: string }).id;
/** A whole turn on an AI: its events, and what the Claude Code that is no model said it was run with. */
async function turn(chat: string, text: string, ai?: string): Promise<{ status: number; error: string; events: ChatEvent[]; echo: Echo | null }> {
  const response = await fetch(`${at}/api/chats/${chat}/say`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(ai ? { text, ai } : { text }) });
  if (response.status !== 200) return { status: response.status, error: ((await response.json()) as { error: string }).error, events: [], echo: null };
  const events = (await response.text()).split('\n\n').filter((block) => block.startsWith('data: ')).map((block) => JSON.parse(block.slice(6)) as ChatEvent);
  const words = events.find((event) => event.type === 'text');
  return { status: 200, error: '', events, echo: words && words.type === 'text' ? JSON.parse(words.text) as Echo : null };
}
const ask = (token: string | null, body: string | Uint8Array<ArrayBuffer>, path = '/v1/messages', more: Record<string, string> = {}) => fetch(`${at}/llm/deepseek${path}`, { method: 'POST',
  headers: { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}), ...more }, body });

before(async () => {
  await new Promise<void>((done) => standIn.listen(0, '127.0.0.1', done));
  served = await serve({ port: 0, dist: house, deepseek: { key: 'the-backends-own-key', url: `http://127.0.0.1:${(standIn.address() as AddressInfo).port}`, model: 'deepseek-test' } });
  at = `http://127.0.0.1:${served.port}`;
});
after(async () => {
  await served.close();
  standIn.closeAllConnections();
  await new Promise<void>((done) => standIn.close(() => done()));
  rmSync(house, { recursive: true, force: true });
});

test('what is offered: the free AI first where there is a key, then Claude\'s models; without a key the free AI is not named', async () => {
  const health = await fetch(`${at}/api/health`).then((r) => r.json()) as Health;
  assert.deepEqual(health.ais!.map((one) => [one.id, one.name, one.note, one.ready]), [
    ['deepseek', 'DeepSeek', 'free', true],
    ['claude:claude-fable-5-2', 'Fable 5.2', 'your Claude plan', true], ['claude:claude-opus-5-5', 'Opus 5.5', 'your Claude plan', true],
    ['claude:claude-sonnet-5-5', 'Sonnet 5.5', 'your Claude plan', true], ['claude:claude-haiku-5-5', 'Haiku 5.5', 'your Claude plan', true]]);
  assert.equal(health.ai, 'deepseek');
  assert.equal(health.model, 'deepseek-test');
  assert.equal(chosen('claude:claude-haiku-5-5').model, 'claude-haiku-5-5');
  assert.equal(chosen('gpt-anything').id, 'deepseek');                    // (one that is not offered: the usual one)
  const key = deepseek.key;
  deepseek.key = '';
  try {
    const without = await fetch(`${at}/api/health`).then((r) => r.json()) as Health;
    assert.equal(without.ais!.some((one) => one.id === 'deepseek'), false);
    assert.equal(without.ai, 'claude:claude-opus-5-5');
    assert.equal(usual().model, 'claude-opus-5-5');
    assert.equal(chosen('deepseek').kind, 'claude');                      // (asked for where it is not offered: Claude answers)
    assert.equal(offered().length, 4);
  } finally {
    deepseek.key = key;
  }
});

test('a turn on the free AI is Claude Code pointed at the backend\'s own way to DeepSeek, with a token of its own and none of the person\'s keys', async () => {
  const { echo } = await turn(await newChat(), 'hello', 'deepseek');
  assert.ok(echo);
  assert.equal(echo.model, 'deepseek-test');
  assert.equal(echo.base, `${at}/llm/deepseek`);
  assert.ok(echo.token.length >= 24);
  assert.deepEqual(echo.models, Array(5).fill('deepseek-test'));          // (whichever model Claude Code would ask for, the small one included)
  assert.equal(echo.quiet, '1');
  assert.equal(echo.key, '');
  assert.equal(echo.oauth, '');
  // (the token is not the backend's key, and is nowhere in what the page is sent but the echo this test asked for)
  assert.notEqual(echo.token, 'the-backends-own-key');
});

test('a turn on one of Claude\'s models is the person\'s own: that model, their own sign-in, nothing pointed anywhere', async () => {
  const { echo } = await turn(await newChat(), 'hello', 'claude:claude-sonnet-5-5');
  assert.ok(echo);
  assert.equal(echo.model, 'claude-sonnet-5-5');
  assert.equal(echo.base, '');
  assert.equal(echo.token, '');
  assert.equal(echo.key, 'sk-the-persons-own');
  assert.equal(echo.oauth, 'the-persons-own-login');
  const free = environment(chosen('deepseek'), 8810, 'pass');
  assert.equal(free.ANTHROPIC_API_KEY, undefined);
  assert.equal(free.ANTHROPIC_AUTH_TOKEN, 'pass');
  assert.equal(environment(chosen('claude:claude-opus-5-5'), 8810, '').ANTHROPIC_BASE_URL, undefined);
});

test('the way through: the backend\'s key, as a bearer, and its model go to the relay, the answer comes back as it is, and the token dies with its turn', async () => {
  seen.length = 0;
  const { echo } = await turn(await newChat(), 'ask the model', 'deepseek');
  const reply = echo!.reply as { status: number; kind: string; body: string };
  assert.equal(reply.status, 200);
  assert.equal(reply.kind, 'text/event-stream');
  assert.match(reply.body, /message_start[\s\S]*message_stop/);
  assert.deepEqual(seen, [{ key: '', version: '2023-06-01', auth: 'Bearer the-backends-own-key', model: 'deepseek-test', path: '/v1/messages' }]);
  const late = await ask(echo!.token, '{"model":"x","messages":[]}');
  assert.equal(late.status, 401);
  assert.deepEqual(await late.json(), { type: 'error', error: { type: 'authentication_error', message: 'This is open only to a lamp\'s turn that is running.' } });
  assert.equal(seen.length, 1);
});

test('who is let through: a running turn\'s own token, as a bearer token or an x-api-key; never the tools\' token, never nobody', async () => {
  const chat = chatOf(await newChat())!;
  seen.length = 0;
  assert.equal((await ask(null, '{}')).status, 401);
  assert.equal((await ask(chat.token, '{}')).status, 401);                // (the tools' token is on Claude Code's command line)
  assert.equal((await ask('the-backends-own-key', '{}')).status, 401);
  assert.equal(seen.length, 0);
  const pass = opened(chat.id);
  try {
    assert.equal((await ask(pass, '{"messages":[]}')).status, 200);
    assert.equal((await ask(null, '{"messages":[]}', '/v1/messages', { 'x-api-key': pass })).status, 200);
    assert.deepEqual(await (await ask(pass, '{"messages":[{"role":"user","content":"abcdefgh"}]}', '/v1/messages/count_tokens')).json(), { input_tokens: 12 });
    assert.equal((await ask(pass, '{}', '/v1/models')).status, 404);
    assert.equal((await ask(pass, 'not json')).status, 400);
    assert.equal((await ask(pass, '[1, 2]')).status, 400);
    const big = await ask(pass, new Uint8Array(LARGEST + 1).fill(97));
    assert.equal(big.status, 400);
    assert.match(((await big.json()) as { error: { message: string } }).error.message, /at most 16 MB/);
    assert.equal((await fetch(`${at}/llm/deepseek/v1/messages`, { headers: { authorization: `Bearer ${pass}` } })).status, 405);
    assert.equal((await fetch(`${at}/llm/openai/v1/messages`, { method: 'POST', headers: { authorization: `Bearer ${pass}` }, body: '{}' })).status, 404);
    // (asked under a name that is not this computer's, as a page elsewhere on the web would make a browser ask)
    const elsewhere = await new Promise<number>((done, failed) => {
      const asked = plain({ host: '127.0.0.1', port: served.port, path: '/llm/deepseek/v1/messages', method: 'POST',
        headers: { Host: 'lamp.example.com', authorization: `Bearer ${pass}`, 'content-type': 'application/json' } }, (answer) => { answer.resume(); done(answer.statusCode || 0); });
      asked.on('error', failed);
      asked.end('{"messages":[]}');
    });
    assert.equal(elsewhere, 404);
  } finally {
    shut(pass);
  }
  assert.equal((await ask(pass, '{"messages":[]}')).status, 401);
});

test(`a turn has ${AT_ONCE} requests running at once at most`, async () => {
  const { echo } = await turn(await newChat(), 'flood the model', 'deepseek');
  assert.deepEqual(echo!.reply, [200, 200, 200, 429]);
});

test('no key, or the relay not reached: said in Anthropic\'s form, which Claude Code reports', async () => {
  const chat = await newChat(), pass = opened(chat), was = { ...deepseek };
  try {
    deepseek.url = 'http://127.0.0.1:9';                                   // (nothing listens there)
    const unreached = await ask(pass, '{"messages":[]}');
    assert.equal(unreached.status, 502);
    assert.equal(((await unreached.json()) as { error: { type: string } }).error.type, 'api_error');
    deepseek.key = '';
    const keyless = await ask(pass, '{"messages":[]}');
    assert.equal(keyless.status, 503);
    assert.match(((await keyless.json()) as { error: { message: string } }).error.message, /no DeepSeek key/);
  } finally {
    Object.assign(deepseek, was);
    shut(pass);
  }
});

test('where the free AI is asked: the lamp project\'s own relay with the key as a bearer; DeepSeek\'s own host, where the address is set so, with the key as its API key', () => {
  assert.equal(RELAY, 'https://campaign-api.autonomous.ai/api/v1/ai/v1/deepseek/anthropic');
  assert.equal(usualAddress, RELAY);
  assert.deepEqual(keyed(RELAY, 'k'), { authorization: 'Bearer k' });
  assert.deepEqual(keyed('https://api.deepseek.com/anthropic', 'k'), { 'x-api-key': 'k' });
  assert.deepEqual(keyed('http://127.0.0.1:9000', 'k'), { authorization: 'Bearer k' });
  assert.equal(deepseeks('https://api.deepseek.com/anthropic'), true);
  assert.equal(deepseeks(RELAY), false);
  assert.equal(deepseeks('https://api.deepseek.com.example.org/anthropic'), false);      // (a name that only begins like DeepSeek's)
  assert.equal(deepseeks('not an address'), false);
});

test('the relay\'s no is said plainly: a key it does not take, and this key\'s limit for the day, which is not asked again and again', async () => {
  const chat = await newChat(), pass = opened(chat);
  try {
    const untaken = await ask(pass, '{"messages":[],"refuse":401}');
    assert.equal(untaken.status, 403);                                     // (not 401 or 429: Claude Code would ask those again and again)
    assert.deepEqual(await untaken.json(), { type: 'error', error: { type: 'permission_error', message: 'The free AI\'s key was not taken where it is asked.' } });
    const spent = await ask(pass, '{"messages":[],"refuse":429}');
    assert.equal(spent.status, 403);
    assert.deepEqual(await spent.json(), { type: 'error', error: { type: 'permission_error', message: 'The free AI has reached its limit for today where it is asked.' } });
    // (any other no goes on as it came: Claude Code knows what to do with it)
    assert.equal((await ask(pass, '{"messages":[],"refuse":500}')).status, 500);
  } finally {
    shut(pass);
  }
  // (and to the person, through a turn: Claude Code reports the status and what came with it)
  const noKey = (await turn(await newChat(), 'refused 401', 'deepseek')).events.find((event) => event.type === 'error');
  assert.deepEqual(noKey, { type: 'error', message: 'The free AI has no key that works on this computer just now. Pick Claude in the chat\'s menu, then send your message again.' });
  const noMore = (await turn(await newChat(), 'refused 429', 'deepseek')).events.find((event) => event.type === 'error');
  assert.deepEqual(noMore, { type: 'error', message: 'The free AI has reached its limit for today. Come back tomorrow, or pick Claude in the chat\'s menu.' });
});

test('free messages are so many a day: the one over is refused before a turn begins, Claude\'s are never counted, and tomorrow starts again', async () => {
  const turns = free.turns, clock = free.now;
  forgetFree();
  free.turns = 2;
  try {
    const chat = await newChat();
    assert.equal((await turn(chat, 'one', 'deepseek')).status, 200);
    assert.equal((await turn(chat, 'two', 'deepseek')).status, 200);
    const over = await turn(chat, 'three', 'deepseek');
    assert.equal(over.status, 429);
    assert.equal(over.error, 'That is today\'s 2 free messages. Come back tomorrow, or pick Claude with your own plan in the chat\'s menu.');
    assert.equal(over.error, OVER());
    assert.equal((await turn(chat, 'three', 'claude:claude-haiku-5-5')).status, 200);
    assert.equal((await turn(await newChat(), 'another chat', 'deepseek')).status, 429);      // (the visitor's count, not the chat's)
    free.now = () => new Date(Date.now() + 26 * 3600 * 1000);
    assert.equal((await turn(await newChat(), 'tomorrow', 'deepseek')).status, 200);
  } finally {
    free.turns = turns;
    free.now = clock;
    forgetFree();
  }
});

test('another AI chosen in a chat: it goes on in a conversation of its own, told what was said; the same one again resumes', async () => {
  const chat = await newChat();
  const first = (await turn(chat, 'hello there', 'deepseek')).echo!;
  assert.deepEqual([first.model, first.resume, first.said], ['deepseek-test', false, 'hello there']);
  const second = (await turn(chat, 'and now', 'claude:claude-sonnet-5-5')).echo!;
  assert.equal(second.model, 'claude-sonnet-5-5');
  assert.equal(second.resume, false);
  assert.match(second.said, /^This chat is being continued\./);
  assert.match(second.said, /The person: hello there/);
  assert.match(second.said, /The person now says:\nand now$/);
  const third = (await turn(chat, 'again', 'claude:claude-sonnet-5-5')).echo!;
  assert.deepEqual([third.model, third.resume, third.said], ['claude-sonnet-5-5', true, 'again']);
  // (no AI named by the page: the usual one, which is the free one here, so the conversation changes again)
  const fourth = (await turn(chat, 'whoever is usual')).echo!;
  assert.deepEqual([fourth.model, fourth.resume], ['deepseek-test', false]);
});

test('what went wrong is said of the AI that was answering, and names the other one only where there is one', async () => {
  const free = chosen('deepseek'), own = chosen('claude:claude-opus-5-5');
  const said = (await turn(await newChat(), 'the balance is gone', 'deepseek')).events.find((event) => event.type === 'error');
  assert.deepEqual(said, { type: 'error', message: 'DeepSeek is busy or at its limit just now. Try again in a moment, or pick another AI in the chat\'s menu.' });
  assert.match(plainly('API Error: 429 rate limit', false, free), /^DeepSeek is busy or at its limit/);
  assert.match(plainly('API Error: 503 This Lamp School has no DeepSeek key.', false, free), /^The free AI is not set up on this computer/);
  assert.match(plainly('fetch failed', false, free), /^DeepSeek could not be reached/);
  assert.match(plainly('Not logged in · Please run /login', false, own), /not signed in\. Open a terminal, run "claude" and sign in, or pick the free AI in the chat's menu, then/);
  assert.match(plainly('Claude usage limit reached', false, own), /^The Claude plan on this computer has reached its limit for now\. Try again later, or pick the free AI/);
  const key = deepseek.key;
  deepseek.key = '';
  try {
    assert.equal(plainly('Not logged in', false, own), 'Claude Code on this computer is not signed in. Open a terminal, run "claude" and sign in, then send your message again.');
    assert.equal(plainly('Claude usage limit reached', false), 'The Claude plan on this computer has reached its limit for now. Try again later.');
  } finally {
    deepseek.key = key;
  }
});

test('the backend\'s own settings stay in the backend: no Claude Code it runs is given its relay key, on either kind of turn, nor when it is asked whether it is signed in', async () => {
  const SECRET = 'a-relay-key-only-the-backend-holds', saw = join(house, 'saw.txt');
  // (the key set the documented way, in the backend's environment, and another of its settings beside it)
  process.env.PAI_SCHOOL_DEEPSEEK_KEY = SECRET;
  process.env.PAI_SCHOOL_ANOTHER_SETTING = 'the-backends-own';
  process.env.LAMP_SCHOOL_AN_OLDER_ONE = 'the-backends-own-too';
  process.env.FAKE_SAW = saw;
  forgetFree();
  try {
    for (const ai of ['deepseek', 'claude:claude-opus-5-5']) {
      const given = environment(chosen(ai), 8810, 'a-pass');
      assert.deepEqual(Object.keys(given).filter((name) => /^(PAI|LAMP)_SCHOOL_/.test(name)), [], ai);
      assert.ok(!Object.values(given).includes(SECRET), ai);
      // (and the Claude Code that was run says the same of what it was given)
      const { echo } = await turn(await newChat(), 'hello', ai);
      assert.deepEqual(echo!.school, [], ai);
      assert.equal(echo!.carried, false, ai);
    }
    // (what a turn is meant to have is still there: the person's own sign-in on a turn of theirs, the turn's token on a free one)
    assert.equal(environment(chosen('claude:claude-opus-5-5'), 8810, '').ANTHROPIC_API_KEY, 'sk-the-persons-own');
    assert.equal(environment(chosen('deepseek'), 8810, 'a-pass').ANTHROPIC_AUTH_TOKEN, 'a-pass');
    forgetReady();
    assert.equal((await fetch(`${at}/api/health`)).status, 200);
    const asked = readFileSync(saw, 'utf8').trim().split('\n');
    assert.ok(asked.length >= 1);
    for (const line of asked) assert.deepEqual(JSON.parse(line), []);
  } finally {
    delete process.env.PAI_SCHOOL_DEEPSEEK_KEY;
    delete process.env.PAI_SCHOOL_ANOTHER_SETTING;
    delete process.env.LAMP_SCHOOL_AN_OLDER_ONE;
    delete process.env.FAKE_SAW;
    forgetFree();
  }
});

test('a turn\'s end ends its work where the free AI is asked: a request still coming in is refused and never sent on, and one already sent on is broken off', async () => {
  const until = async (what: () => boolean) => { for (const began = Date.now(); !what();) { if (Date.now() - began > 3000) throw new Error('waited three seconds for it'); await new Promise((wait) => setTimeout(wait, 5)); } };
  const hang = (how: 'whole' | 'stream') => JSON.stringify({ model: 'x', hang: how, messages: [] });
  // Still coming in when its turn ends: its first bytes are in and the backend is waiting for the rest.
  const late = opened('a-chat'), body = JSON.stringify({ model: 'x', max_tokens: 5, messages: [{ role: 'user', content: 'hello' }] }), before = seen.length;
  const coming = plain(`${at}/llm/deepseek/v1/messages`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${late}`, 'content-length': String(Buffer.byteLength(body)) } });
  const answered = new Promise<number>((done, failed) => { coming.on('response', (response) => { response.resume(); done(response.statusCode || 0); }); coming.on('error', failed); });
  coming.write(body.slice(0, 10));
  await new Promise((wait) => setTimeout(wait, 100));
  shut(late);
  coming.end(body.slice(10));
  assert.equal(await answered, 401);
  assert.equal(seen.length, before, 'nothing was sent on');
  // Sent on and not yet answered: broken off where it was asked, and whoever asked is told at once.
  const whole = opened('b-chat');
  let was = { hanging, broken };
  const asked = ask(whole, hang('whole'));
  await until(() => hanging === was.hanging + 1);
  shut(whole);
  await until(() => broken === was.broken + 1);
  assert.equal((await asked).status, 401);
  // Being answered as a stream: the stream ends for whoever reads it, and is broken off where it came from.
  const streamed = opened('c-chat');
  was = { hanging, broken };
  const reply = await ask(streamed, hang('stream'));
  assert.equal(reply.status, 200);
  const reader = reply.body!.getReader();
  assert.match(new TextDecoder().decode((await reader.read()).value), /message_start/);
  shut(streamed);
  await until(() => broken === was.broken + 1);
  assert.equal((await reader.read()).done, true);
  // Every way through shut at once does the same for each.
  const one = opened('d-chat'), two = opened('e-chat');
  was = { hanging, broken };
  const both = [ask(one, hang('whole')), ask(two, hang('whole'))];
  await until(() => hanging === was.hanging + 2);
  shutAll();
  await until(() => broken === was.broken + 2);
  assert.deepEqual((await Promise.all(both)).map((each) => each.status), [401, 401]);
  assert.equal((await ask(one, body)).status, 401);
});
