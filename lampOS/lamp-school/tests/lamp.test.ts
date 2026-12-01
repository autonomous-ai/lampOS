// The way to a real lamp (server/lamp.ts), with no lamp: a lamp made here that answers as lampOS's does (its web API's
// login and bearer token, the hardware routes passed on to HAL, HAL's own answers and refusals, read from lampOS's
// code), and one that answers as a bare simulator. What a real HAL makes of it all is tried by hand against lampOS's
// own simulator, not here.
import assert from 'node:assert/strict';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { after, afterEach, before, test } from 'node:test';
import { HOME, JOINTS, MAX_COG_MM, cogOffset } from '../src/lamp/body.ts';
import { RESTING, type LightKey } from '../src/lamp/led.ts';
import { made, type Move } from '../src/lamp/moves.ts';
import { lampsOwn } from '../src/lamp/skills.ts';
import { PACE, addressOf, connect, fit, quiet, send, type LampAt } from '../server/lamp.ts';
import { EXAMPLES } from '../server/prompt.ts';

// ---------------------------------------------------------------------------- a lamp, for the tests
const BUILT_IN = ['acknowledge', 'confused', 'curious', 'excited', 'fear', 'goodbye', 'greeting', 'happy_wiggle', 'headshake', 'idle', 'laugh', 'listening',
  'music_chill', 'music_classical', 'music_groove', 'music_hiphop', 'music_hype', 'music_jazz', 'music_rock', 'music_waltz', 'nod', 'playful', 'sad', 'scanning',
  'shock', 'shy', 'sleepy', 'stretching', 'thinking_deep'];
const HAL_EFFECTS = ['breathing', 'breathing_fine', 'candle', 'rainbow', 'notification_flash', 'pulse', 'blink', 'speaking_wave', 'speaking_wave_rainbow'];
const PASSWORD = 'a lamp\'s own password', TOKEN = 'c2Vzc2lvbi10b2tlbi1mb3ItdGhlLXRlc3Rz.9f2c';

type Call = { method: string; path: string; body: any; file?: { filename: string; name: string; text: string }; bearer: string };
type Fake = {
  address: string;
  /** Every request it was sent, in order, as HAL would see it (a lamp's /api/hardware taken off). */
  calls: Call[];
  recordings: Map<string, string>;
  logins: number;
  current: string | null;
  sleeping: boolean;
  mode: 'hold' | 'zero' | null;
  /** HAL hears "play" and answers ok, and the recording never starts: what it does with one it refuses. */
  drops: boolean;
  /** The session is over: which requests answer 401 from now on ("all", or one path). */
  expired: string | null;
  /** It never answers. */
  mute: boolean;
  /** The joints its HAL knows, as a recording's columns. */
  joints: string[];
  starting: boolean;
  close: () => Promise<void>;
};

const read = (request: IncomingMessage): Promise<Buffer> => new Promise((done) => {
  const pieces: Buffer[] = [];
  request.on('data', (piece: Buffer) => pieces.push(piece));
  request.on('end', () => done(Buffer.concat(pieces)));
});
/** A multipart form's fields, as HAL's upload route reads them. */
function fields(type: string, body: Buffer): Map<string, { filename?: string; text: string }> {
  const out = new Map<string, { filename?: string; text: string }>();
  const boundary = /boundary=(?:"([^"]+)"|([^;]+))/.exec(type);
  if (!boundary) return out;
  for (const piece of body.toString('utf8').split(`--${boundary[1] || boundary[2]}`)) {
    const cut = piece.indexOf('\r\n\r\n');
    if (cut < 0) continue;
    const head = piece.slice(0, cut), name = /name="([^"]*)"/.exec(head), filename = /filename="([^"]*)"/.exec(head);
    if (name) out.set(name[1], { ...(filename ? { filename: filename[1] } : {}), text: piece.slice(cut + 4).replace(/\r\n$/, '') });
  }
  return out;
}

/** A lamp on this computer. `web`: a real one, its web API before its HAL (the default); else a bare simulator. */
async function fake(options: { web?: boolean } = {}): Promise<Fake> {
  const web = options.web !== false;
  const lamp: Fake = { address: '', calls: [], recordings: new Map(BUILT_IN.map((name) => [name, `the lamp's own ${name}`])), logins: 0, current: null,
    sleeping: false, mode: null, drops: false, expired: null, mute: false, joints: JOINTS.map((joint) => `${joint}.pos`), starting: false, close: async () => undefined };
  const json = (response: ServerResponse, status: number, body: unknown) => {
    response.writeHead(status, { 'Content-Type': 'application/json' });
    response.end(JSON.stringify(body));
  };
  // HAL's routes (hal/routes/servo.py, led.py), with its own answers.
  const hal = (path: string, method: string, type: string, raw: Buffer, bearer: string, response: ServerResponse) => {
    if (lamp.starting) { json(response, 503, { detail: 'HAL is starting' }); return; }
    const call: Call = { method, path, body: null, bearer };
    lamp.calls.push(call);
    if (path === '/servo' && method === 'GET') { json(response, 200, { available_recordings: [...lamp.recordings.keys()].sort(), current: lamp.current, motion_mode: lamp.mode }); return; }
    if (path === '/servo/upload' && method === 'POST') {
      const form = fields(type, raw), file = form.get('file');
      if (!file) { json(response, 422, { detail: 'file is required' }); return; }
      const name = (form.get('recording_name')?.text || (file.filename || '').replace(/\.csv$/i, '')).replace(/[^a-zA-Z0-9_-]+/g, '_').replace(/^[_\- ]+|[_\- ]+$/g, '').slice(0, 64);
      call.file = { filename: file.filename || '', name, text: file.text };
      if (!/\.csv$/i.test(file.filename || '')) { json(response, 400, { detail: 'upload must be a .csv file' }); return; }
      if (!name) { json(response, 400, { detail: 'empty recording name' }); return; }
      const rows = file.text.trim().split('\n'), columns = rows[0].split(',');
      if (!columns.includes('timestamp')) { json(response, 400, { detail: 'missing required column "timestamp"' }); return; }
      const joints = columns.filter((column) => column !== 'timestamp');
      const unknown = joints.filter((column) => !lamp.joints.includes(column));
      if (!joints.length || unknown.length) { json(response, 400, { detail: `unknown joint columns: ${JSON.stringify(unknown)}. Valid: ${JSON.stringify([...lamp.joints].sort())}` }); return; }
      for (const [n, row] of rows.slice(1).entries()) {
        const values = row.split(',');
        if (values.length !== columns.length || values.some((value) => value === '' || !Number.isFinite(Number(value)))) { json(response, 400, { detail: `invalid float at row ${n + 2}` }); return; }
      }
      lamp.recordings.set(name, file.text);
      json(response, 200, { status: 'ok' });
      return;
    }
    try { call.body = JSON.parse(raw.toString('utf8') || 'null'); } catch { call.body = null; }
    if (path === '/servo/play' && method === 'POST') {
      if (lamp.sleeping) { json(response, 200, { status: 'ignored', reason: 'sleeping' }); return; }
      if (lamp.mode) { json(response, 200, { status: 'ignored', reason: lamp.mode }); return; }
      // (ok says only that it was heard: one that is not there, or that HAL refuses, is dropped in its log)
      if (!lamp.drops && lamp.recordings.has(String(call.body?.recording))) lamp.current = String(call.body.recording);
      json(response, 200, { status: 'ok' });
      return;
    }
    if (path === '/led/effect' && method === 'POST') {
      if (!HAL_EFFECTS.includes(call.body?.effect)) { json(response, 400, { detail: `Unknown effect '${call.body?.effect}'. Available: ${JSON.stringify(HAL_EFFECTS)}` }); return; }
      const speed = call.body.speed ?? 1, duration = call.body.duration_ms;
      if (speed < 0.1 || speed > 5 || (duration != null && (duration < 100 || duration > 60000))) { json(response, 422, { detail: 'out of range' }); return; }
      json(response, 200, { status: 'ok', effect: call.body.effect, speed });
      return;
    }
    if (['/led/solid', '/led/off', '/led/restore'].includes(path) && method === 'POST') { json(response, 200, { status: 'ok' }); return; }
    json(response, 404, { detail: 'Not Found' });
  };
  const server = createServer((request, response) => {
    void (async () => {
      const raw = await read(request);
      if (lamp.mute) return;                               // (heard, and never answered)
      const path = (request.url || '/').split('?')[0], method = request.method || 'GET', type = String(request.headers['content-type'] || '');
      const bearer = String(request.headers.authorization || '').replace(/^Bearer /, '');
      if (!web) {
        if (path.startsWith('/api/')) { json(response, lamp.starting ? 503 : 404, { detail: lamp.starting ? 'HAL is starting' : 'Not Found' }); return; }
        hal(path, method, type, raw, bearer, response);
        return;
      }
      // A lamp's own web API (system/server): login, then /api/hardware/* behind the session's token.
      if (path === '/api/login' && method === 'POST') {
        lamp.logins += 1;
        let password = '';
        try { password = String(JSON.parse(raw.toString('utf8')).password || ''); } catch { password = ''; }
        if (!password) { json(response, 400, { status: 0, data: null, message: 'password required' }); return; }
        if (password !== PASSWORD) { json(response, 401, { status: 0, data: null, message: 'invalid credentials' }); return; }
        json(response, 200, { status: 1, data: { token: TOKEN }, message: null });
        return;
      }
      if (path.startsWith('/api/hardware/')) {
        const inner = path.slice('/api/hardware'.length);
        if (bearer !== TOKEN || lamp.expired === 'all' || lamp.expired === inner) { json(response, 401, { status: 0, data: null, message: 'unauthorized' }); return; }
        hal(inner, method, type, raw, bearer, response);
        return;
      }
      json(response, 404, { status: 0, data: null, message: 'not found' });
    })();
  });
  await new Promise<void>((done) => { server.listen(0, '127.0.0.1', done); });
  lamp.address = `127.0.0.1:${(server.address() as AddressInfo).port}`;
  lamp.close = () => new Promise<void>((done) => { server.closeAllConnections(); server.close(() => done()); });
  return lamp;
}

// ---------------------------------------------------------------------------- the tests' own things
const peek = made(EXAMPLES[1].draft).move!;               // the prompt's "sneaky peek": a candle of blue, a white flash near its end
const SECONDS = Math.round(((peek.frames.length - 1) / peek.fps) * 100) / 100;
const TAUGHT = { id: 'own:abc123', name: 'sneaky_peek', label: 'Sneaky peek' };
const nod = lampsOwn().find((one) => one.name === 'nod')!;
const was = { ...PACE, started: [...PACE.started] };
const lamps: Fake[] = [];
const lampOf = async (options: { web?: boolean } = {}) => { const one = await fake(options); lamps.push(one); return one; };
const at = (lamp: Fake, token: string | null = TOKEN): LampAt => ({ address: lamp.address, kind: 'lamp', ...(token ? { token } : {}) });
const until = async (what: () => boolean, most = 3000) => {
  const from = Date.now();
  while (!what()) {
    if (Date.now() - from > most) throw new Error('waited too long');
    await new Promise((done) => setTimeout(done, 5));
  }
};
const still = (ms: number) => new Promise((done) => setTimeout(done, ms));
const led = (lamp: Fake) => lamp.calls.filter((call) => call.path.startsWith('/led/'));
const words = (answer: { body: unknown }) => (answer.body as { error?: string }).error || '';

before(() => {
  // (a move's clock run 25 times as fast, and the lamp asked sooner, so that a timeline is over in a quarter of a second)
  Object.assign(PACE, { patience: 500, ramp: 80, started: [5, 30], after: 16, second: 40 });
});
afterEach(async () => {
  quiet();
  await Promise.all(lamps.splice(0).map((one) => one.close()));
});
after(() => { Object.assign(PACE, was); });

test('an address is a lamp\'s on the person\'s own network, or it is refused', () => {
  const kept: [string, string][] = [['lamp-52e6.local', 'lamp-52e6.local'], ['192.168.1.20', '192.168.1.20'], ['http://lamp-52e6.local/', 'lamp-52e6.local'],
    ['127.0.0.1:5101', '127.0.0.1:5101'], ['  HTTP://Lamp-52E6.local:80/setup?x=1 ', 'lamp-52e6.local'], ['localhost:5001', 'localhost:5001'], ['10.0.0.7:8080', '10.0.0.7:8080'],
    ['172.20.1.1', '172.20.1.1'], ['169.254.9.9', '169.254.9.9'], ['intern-0a1b.local.', 'intern-0a1b.local']];
  for (const [said, is] of kept) assert.deepEqual(addressOf(said), { address: is }, said);
  for (const said of ['example.com', '8.8.8.8', '172.32.0.1', '192.169.1.1', '2130706433', '0177.0.0.1', '127.1', 'lamp.local@evil.com', 'evil.com/lamp-52e6.local', 'lamp-52e6.local.evil.com',
    '[::1]', 'ftp://lamp-52e6.local', 'lamp-52e6.local:0', 'lamp-52e6.local:70000', 'lamp 52e6.local', '', '   ', '-lamp.local']) {
    assert.match((addressOf(said) as { error: string }).error, /not an address on your own network/, said);
  }
  assert.match((addressOf('https://lamp-52e6.local') as { error: string }).error, /http, not https/);
  for (const said of [null, undefined, 42, {}, ['lamp-52e6.local']]) assert.ok('error' in addressOf(said));
});

test('connect: a lamp asks for its password once, and gives the page a session to keep', async () => {
  const lamp = await lampOf();
  const none = await connect({ address: lamp.address });
  assert.equal(none.status, 401);
  assert.equal(words(none), 'Your lamp asks for its password. Type it, then connect.');
  assert.equal(lamp.logins, 0);
  const wrong = await connect({ address: lamp.address, password: 'not it' });
  assert.equal(wrong.status, 401);
  assert.equal(words(wrong), 'That password was not taken.');
  const right = await connect({ address: `http://${lamp.address}/`, password: PASSWORD });
  assert.equal(right.status, 200);
  assert.deepEqual(right.body, { lamp: { address: lamp.address, kind: 'lamp', token: TOKEN }, recordings: BUILT_IN.length });
  assert.equal(JSON.stringify(right).includes(PASSWORD), false);            // (used once, and said back to nobody)
  assert.equal(lamp.logins, 2);
  assert.deepEqual(lamp.calls.map((call) => `${call.method} ${call.path} ${call.bearer === TOKEN ? 'with its token' : 'bare'}`), ['GET /servo with its token']);
  const far = await connect({ address: 'example.com', password: PASSWORD });
  assert.equal(far.status, 400);
  assert.equal(lamp.logins, 2);
});

test('connect: a simulator asks for nothing; no lamp at the address is said so', async () => {
  const sim = await lampOf({ web: false });
  assert.deepEqual(await connect({ address: sim.address, password: 'whatever is typed' }), { status: 200, body: { lamp: { address: sim.address, kind: 'simulator' }, recordings: BUILT_IN.length } });
  sim.starting = true;
  const early = await connect({ address: sim.address });
  assert.equal(early.status, 502);
  assert.match(words(early), /its arm is not answering just now/);
  // (a port nothing listens on, and something there that is no lamp)
  const gone = await lampOf();
  const where = gone.address;
  await gone.close();
  const nobody = await connect({ address: where, password: PASSWORD });
  assert.deepEqual(nobody, { status: 502, body: { error: 'No lamp answered at that address.' } });
  const other = createServer((_request, response) => { response.writeHead(200, { 'Content-Type': 'text/html' }); response.end('<h1>a printer</h1>'); });
  await new Promise<void>((done) => { other.listen(0, '127.0.0.1', done); });
  try {
    assert.deepEqual(await connect({ address: `127.0.0.1:${(other.address() as AddressInfo).port}` }), { status: 502, body: { error: 'No lamp answered at that address.' } });
  } finally {
    await new Promise<void>((done) => { other.closeAllConnections(); other.close(() => done()); });
  }
});

test('one of the lamp\'s own skills is played by its own name, and nothing is written', async () => {
  const lamp = await lampOf();
  const answer = await send({ lamp: at(lamp), skill: { id: nod.id, name: nod.name, label: nod.label }, move: nod.move });
  assert.deepEqual(answer, { status: 200, body: { as: 'nod', seconds: Math.round(((nod.move.frames.length - 1) / nod.move.fps) * 100) / 100, uploaded: false } });
  assert.deepEqual(lamp.calls.slice(0, 3).map((call) => `${call.method} ${call.path}`), ['GET /servo', 'POST /servo/play', 'GET /servo']);
  assert.deepEqual(lamp.calls[1].body, { recording: 'nod' });
  assert.equal(lamp.recordings.get('nod'), 'the lamp\'s own nod');
  assert.equal(lamp.calls.some((call) => call.path === '/servo/upload'), false);
});

test('a taught skill is written as school_<name>, as a recording HAL takes, and played', async () => {
  const lamp = await lampOf();
  const answer = await send({ lamp: at(lamp), skill: TAUGHT, move: peek });
  assert.deepEqual(answer, { status: 200, body: { as: 'school_sneaky_peek', seconds: SECONDS, uploaded: true } });
  assert.deepEqual(lamp.calls.slice(0, 4).map((call) => `${call.method} ${call.path}`), ['GET /servo', 'POST /servo/upload', 'POST /servo/play', 'GET /servo']);
  assert.ok(lamp.calls.every((call) => call.bearer === TOKEN));
  const file = lamp.calls[1].file!;
  assert.equal(file.filename, 'school_sneaky_peek.csv');
  assert.equal(file.name, 'school_sneaky_peek');
  const rows = file.text.trim().split('\n');
  assert.equal(rows[0], `timestamp,${JOINTS.map((joint) => `${joint}.pos`).join(',')}`);
  assert.equal(rows.length - 1, peek.frames.length);
  assert.deepEqual(rows[1].split(',').map(Number), [0, ...HOME]);
  assert.equal(Number(rows[rows.length - 1].split(',')[0]), Math.round(((peek.frames.length - 1) / peek.fps) * 10000) / 10000);
  assert.deepEqual(lamp.calls[2].body, { recording: 'school_sneaky_peek' });
  assert.equal(lamp.current, 'school_sneaky_peek');
  // (a simulator: the same, at its root, with nothing to show)
  const sim = await lampOf({ web: false });
  const there = await send({ lamp: { address: sim.address, kind: 'simulator' }, skill: TAUGHT, move: peek });
  assert.equal(there.status, 200);
  assert.ok(sim.recordings.has('school_sneaky_peek'));
  assert.ok(sim.calls.every((call) => call.bearer === ''));
});

test('a taught skill never takes a name the lamp has: the lamp\'s own are never written over', async () => {
  const lamp = await lampOf();
  const sent = async (skill: { id: string; name: string; label: string }) => {
    const answer = await send({ lamp: at(lamp), skill, move: peek });
    assert.equal(answer.status, 200, words(answer));
    quiet();
    return (answer.body as { as: string; uploaded: boolean });
  };
  assert.deepEqual(await sent({ id: 'own:1', name: 'nod', label: 'Nod' }), { as: 'school_nod', seconds: SECONDS, uploaded: true });
  assert.equal((await sent({ id: 'own:2', name: '../idle', label: 'Idle' })).as, 'school_idle');
  assert.equal((await sent({ id: 'own:3', name: 'IDLE.csv', label: 'x' })).as, 'school_idle_csv');
  assert.equal((await sent({ id: 'own:4', name: '', label: 'Big sneeze!' })).as, 'school_big_sneeze');
  assert.equal((await sent({ id: 'own:5', name: '', label: '' })).as, 'school_skill');
  // (one of the lamp's own that this lamp does not have, an older lamp: written as the page's own, not as the lamp's)
  lamp.recordings.delete('music_waltz');
  assert.deepEqual(await sent({ id: 'lamp:music_waltz', name: 'music_waltz', label: 'Waltz' }), { as: 'school_music_waltz', seconds: SECONDS, uploaded: true });
  // (a name that only claims to be the lamp's own)
  assert.equal((await sent({ id: 'lamp:Idle', name: 'Idle', label: 'Idle' })).as, 'school_idle');
  for (const name of BUILT_IN.filter((one) => one !== 'music_waltz')) assert.equal(lamp.recordings.get(name), `the lamp's own ${name}`, name);
  for (const call of lamp.calls.filter((one) => one.file)) assert.match(call.file!.name, /^school_[a-z0-9_]+$/);
});

test('a lamp that is asleep or held still says so, and nothing more is done', async () => {
  const lamp = await lampOf();
  lamp.sleeping = true;
  const asleep = await send({ lamp: at(lamp), skill: TAUGHT, move: peek });
  assert.deepEqual(asleep, { status: 409, body: { error: 'Your lamp is asleep. Wake it, then send again.' } });
  lamp.sleeping = false;
  for (const mode of ['hold', 'zero'] as const) {
    lamp.mode = mode;
    assert.deepEqual(await send({ lamp: at(lamp), skill: TAUGHT, move: peek }), { status: 409, body: { error: 'Your lamp is being held still. Let it go, then send again.' } });
  }
  await still(PACE.ramp + 40);
  assert.equal(led(lamp).length, 0);
  assert.equal(lamp.current, null);
});

test('a move the real lamp would not take is refused before anything is sent', async () => {
  const lamp = await lampOf();
  // (the page's own moves all pass: each of the lamp's 28, and what a chat makes)
  for (const skill of lampsOwn()) assert.ok(fit(skill.move), skill.name);
  for (const example of EXAMPLES) assert.ok(fit(made(example.draft).move), example.asked);
  // (a pose every joint may be asked for, which throws the head far forward: 48 mm off the base's axis)
  const leaning = [0, -2, 77, -89, 0];
  assert.ok(cogOffset(leaning) > MAX_COG_MM);
  const bent = (change: (move: Move) => void): Move => { const move = structuredClone(peek); change(move); return move; };
  const bad: [string, unknown][] = [
    ['it leans past the lamp\'s bound', bent((move) => { move.frames = move.frames.map(() => [...leaning]); })],
    ['a joint past its limit', bent((move) => { for (const frame of move.frames) frame[0] = 106; })],
    ['a joint thrown faster than it may turn', bent((move) => { move.frames[40][3] += 30; })],
    ['longer than a move may be', bent((move) => { move.frames = Array.from({ length: 30 * 21 }, () => [...HOME]); })],
    ['a pose that is no number', bent((move) => { (move.frames[3] as unknown[])[1] = 'high'; })],
    ['a pose that is not finite', bent((move) => { move.frames[3][1] = Number.NaN; })],
    ['a pose of four joints', bent((move) => { move.frames[3] = [0, 30, 27, -26]; })],
    ['one pose only', bent((move) => { move.frames = [[...HOME]]; })],
    ['no rate', bent((move) => { (move as { fps: unknown }).fps = 0; })],
    ['a rate that would make it fast', bent((move) => { move.fps = 300; })],
    ['not a move', 'sneaky peek'], ['nothing', null], ['a list', [peek]],
  ];
  for (const [what, move] of bad) {
    assert.equal(fit(move), null, what);
    assert.deepEqual(await send({ lamp: at(lamp), skill: TAUGHT, move }), { status: 400, body: { error: 'This move does not pass the lamp\'s own checks, so it was not sent.' } }, what);
  }
  assert.equal(lamp.calls.length, 0);
  assert.equal(lamp.logins, 0);
});

test('what is sent must say which lamp, as connect gave it', async () => {
  const lamp = await lampOf();
  for (const to of [undefined, null, {}, { address: lamp.address }, { address: 'example.com', kind: 'lamp', token: TOKEN }, { address: lamp.address, kind: 'toaster' },
    { address: lamp.address, kind: 'lamp', token: 'two\nlines' }, { address: lamp.address, kind: 'lamp', token: 42 }]) {
    assert.deepEqual(await send({ lamp: to, skill: TAUGHT, move: peek }), { status: 400, body: { error: 'Connect your lamp again, then send.' } });
  }
  assert.equal(lamp.calls.length, 0);
});

test('the ring\'s light follows the move at the lamp\'s own level, never kept, and is given back at the end', async () => {
  const lamp = await lampOf();
  const answer = await send({ lamp: at(lamp), skill: TAUGHT, move: peek });
  assert.equal(answer.status, 200);
  assert.equal(led(lamp).length, 0);                        // (nothing before the lamp has eased into the move)
  await until(() => led(lamp).some((call) => call.path === '/led/restore'));
  await still(40);
  assert.deepEqual(led(lamp).map((call) => `${call.path} ${call.body?.effect ?? ''}`.trim()), ['/led/effect candle', '/led/effect notification_flash', '/led/solid', '/led/restore']);
  const [candle, flash, lit] = led(lamp);
  assert.deepEqual({ ...candle.body, duration_ms: 0 }, { effect: 'candle', color: [1, 2, 3], speed: 0.3, duration_ms: 0, transient: true });      // #3db4ff, at 3 of 255
  assert.deepEqual({ ...flash.body, duration_ms: 0 }, { effect: 'notification_flash', color: [3, 3, 3], speed: 1, duration_ms: 0, transient: true });
  assert.deepEqual(lit.body, { color: [3, 3, 3], transient: true });     // (HAL's flash ends dark; the page's ends lit)
  for (const call of [candle, flash]) assert.ok(call.body.duration_ms >= 100 && call.body.duration_ms <= 60000);
  assert.ok(led(lamp).every((call) => call.path === '/led/restore' || call.body.transient === true));
});

test('each look of the ring is said in HAL\'s own terms; the page\'s resting look is the lamp\'s own', async () => {
  const lamp = await lampOf();
  const light: LightKey[] = [{ ...RESTING }, { t: 0.5, color: '#ff8a3d', effect: 'rainbow', speed: 1 }, { t: 1, color: '#ff0000', effect: 'blink', speed: 2 }, { t: 1.5, color: '#00ff00', effect: 'pulse', speed: 9 },
    { t: 2, color: '#101010', effect: 'breathing', speed: 0.01 }, { t: 2.5, color: '#000000', effect: 'off', speed: 1 }, { t: 3, color: '#ffb347', effect: 'solid', speed: 1 }, { ...RESTING, t: 3.5 }];
  assert.equal((await send({ lamp: at(lamp), skill: TAUGHT, move: { ...peek, light } })).status, 200);
  await until(() => led(lamp).filter((call) => call.path === '/led/restore').length === 2);
  await still(40);
  const said = led(lamp).map((call) => [call.path, call.body && Object.keys(call.body).length ? { ...call.body, ...(call.body.duration_ms ? { duration_ms: 0 } : {}) } : null]);
  assert.deepEqual(said, [
    ['/led/effect', { effect: 'rainbow', color: [3, 2, 1], speed: 1, duration_ms: 0, transient: true, brightness: 0.012 }],      // (its own colours, at the lamp's level)
    ['/led/effect', { effect: 'blink', color: [3, 0, 0], speed: 0.5, duration_ms: 0, transient: true }],                         // (never faster than lampOS lets a blink go)
    ['/led/effect', { effect: 'pulse', color: [0, 3, 0], speed: 5, duration_ms: 0, transient: true }],
    ['/led/effect', { effect: 'breathing', color: [3, 3, 3], speed: 0.1, duration_ms: 0, transient: true }],
    ['/led/off', { transient: true }],
    ['/led/solid', { color: [3, 2, 1], transient: true }],
    ['/led/restore', null],                                  // (the resting look, after one of the move's own: the lamp's own back)
    ['/led/restore', null],
  ]);
});

test('a move with no light of its own leaves the ring alone', async () => {
  const lamp = await lampOf();
  const plain: Move = { ...peek, light: [{ ...RESTING }] };
  assert.equal((await send({ lamp: at(lamp), skill: TAUGHT, move: plain })).status, 200);
  await still(PACE.ramp + SECONDS * PACE.second + PACE.after + 80);
  assert.equal(led(lamp).length, 0);
});

test('a new send to a lamp ends the light of the one before it', async () => {
  const lamp = await lampOf();
  assert.equal((await send({ lamp: at(lamp), skill: TAUGHT, move: peek })).status, 200);
  await until(() => led(lamp).length === 1);                 // (the first move's candle is on)
  const plain: Move = { ...peek, light: [{ ...RESTING }] };
  assert.equal((await send({ lamp: at(lamp), skill: { ...TAUGHT, name: 'second' }, move: plain })).status, 200);
  await still(PACE.ramp + SECONDS * PACE.second + PACE.after + 80);
  // (the first move's flash never came; the ring was given back once, when the second was sent)
  assert.deepEqual(led(lamp).map((call) => `${call.path} ${call.body?.effect ?? ''}`.trim()), ['/led/effect candle', '/led/restore']);
});

test('a lamp whose session is over asks for its password again, wherever that is found', async () => {
  for (const expired of ['all', '/servo/upload', '/servo/play']) {
    const lamp = await lampOf();
    lamp.expired = expired;
    assert.deepEqual(await send({ lamp: at(lamp), skill: TAUGHT, move: peek }), { status: 401, body: { error: 'Your lamp asks for its password again.' } }, expired);
    assert.equal(lamp.current, null);
  }
  const lamp = await lampOf();
  assert.equal((await send({ lamp: at(lamp, 'a-token-of-another-day'), skill: TAUGHT, move: peek })).status, 401);
  assert.equal((await send({ lamp: at(lamp, null), skill: TAUGHT, move: peek })).status, 401);
  assert.equal(lamp.calls.length, 0);
});

test('a lamp that took a move and did not start it is said, and its ring is left alone', async () => {
  const lamp = await lampOf();
  lamp.drops = true;
  assert.deepEqual(await send({ lamp: at(lamp), skill: TAUGHT, move: peek }), { status: 502, body: { error: 'Your lamp took the move but did not start it.' } });
  assert.equal(lamp.calls.filter((call) => call.method === 'GET' && call.path === '/servo').length, 3);      // (asked before, soon after, and later)
  await still(PACE.ramp + 60);
  assert.equal(led(lamp).length, 0);
});

test('a lamp that does not take the file says why; one that does not answer is said to be away', async () => {
  // (HAL's own refusal of a file, passed on in its words: here, a lamp of another body, whose joints are not these)
  const other = await lampOf();
  other.joints = ['head_pan.pos', 'head_tilt.pos'];
  const refused = await send({ lamp: at(other), skill: TAUGHT, move: peek });
  assert.equal(refused.status, 502);
  assert.match(words(refused), /^Your lamp did not take the move\. It said: unknown joint columns: /);
  assert.equal(other.calls.some((call) => call.path === '/servo/play'), false);
  assert.equal(other.recordings.has('school_sneaky_peek'), false);
  const lamp = await lampOf();
  lamp.mute = true;
  const from = Date.now();
  assert.deepEqual(await send({ lamp: at(lamp), skill: TAUGHT, move: peek }), { status: 504, body: { error: 'Your lamp did not answer. Is it on, and on the same Wi-Fi as this computer?' } });
  assert.ok(Date.now() - from < PACE.patience + 400);
  assert.deepEqual(await connect({ address: lamp.address, password: PASSWORD }), { status: 502, body: { error: 'No lamp answered at that address.' } });
});
