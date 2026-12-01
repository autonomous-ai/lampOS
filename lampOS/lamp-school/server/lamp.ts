// The way to a real lamp: "send this skill to my lamp". A lamp on the same network takes a move through its own web
// API, the one its own settings page uses (lampOS system/server: POST /api/login gives a session's token; with it,
// /api/hardware/* is passed on to HAL, the lamp's hardware service). So a skill is sent as HAL's own recording file
// (moves.ts toCSV) and played there by name, and the ring's light is said to HAL as the move goes, since a recording
// has no light of its own. A lampOS simulator, or a HAL in developer mode, answers the same routes at its own root
// with no login, and is spoken to in the same way.
//
// What lampOS itself does and does not do, which is why this file does what it does:
//   - HAL takes any CSV that is well formed. It checks a recording's lean when it is PLAYED, refuses it in its own log
//     only, and still answers "ok" (hal/routes/servo.py, hal/drivers/motors/animation_service.py). So the move is
//     checked here before anything is sent, and the lamp is asked afterwards whether it is playing it.
//   - An upload replaces whatever has its name, the lamp's own "idle" and "nod" included. So a taught skill is only
//     ever written as school_<name>.
//   - An upload is lost when the lamp updates HAL. So it is sent again every time it is played.
//   - The lamp shows a feeling at 3 of 255 on its ring (robots/lamp/presets.json: "capped at 3 per channel"), and
//     keeps a blink under 1.5 a second. A colour from the page is the colour seen, so it is brought down to that.
//
// The backend is the one that calls the lamp, so the address it is given is held to the person's own network: it must
// never be a way to reach anything else.

import { lookup } from 'node:dns/promises';
import { JOINTS, LIMITS, MAX_COG_MM, MAX_SPEED, speedBetween, worstFrame, type Pose } from '../src/lamp/body.ts';
import { EFFECTS, RESTING, hex, isHex, type Effect, type LightKey } from '../src/lamp/led.ts';
import { LONGEST, seconds, toCSV, type Move } from '../src/lamp/moves.ts';
import { wordOf } from '../src/lamp/skills.ts';

/** A lamp the page is connected to: where it is, whether it is a real one (its own web API, behind its password) or
    a simulator (HAL alone, asking for nothing), and the session's token a real one gave. The page keeps it. */
export type LampAt = { address: string; kind: 'lamp' | 'simulator'; token?: string };
export type Answer<T> = { status: number; body: T | { error: string } };

/** How long things take, in ms. The tests shorten them. */
export const PACE = {
  patience: 6000,          // a lamp that has not answered by then has not answered
  ramp: 2000,              // HAL eases from where the arm is into a recording's first pose (hal/config.py SERVO_PLAY_RAMP_S)
  started: [250, 700],     // when, after play, the lamp is asked what it is playing
  after: 300,              // the ring goes back to the lamp's own look this long after the move ends
  second: 1000,            // one second of a move's own clock
};
const RING_PEAK = 3;       // of 255: what the lamp shows a feeling at (robots/lamp/presets.json)
const BLINK_MOST = 0.5;    // HAL's speed for a blink, about 1.5 a second: the fastest lampOS lets one go (hal/presets.py)
const OWN_NAME = 'school_';

const NOT_NEAR = 'That is not an address on your own network. A lamp\'s looks like lamp-xxxx.local, or numbers such as 192.168.1.20.';
const NOBODY = 'No lamp answered at that address.';
const ASKS = 'Your lamp asks for its password. Type it, then connect.';
const NOT_TAKEN = 'That password was not taken.';
const AGAIN = 'Your lamp asks for its password again.';
const SILENT = 'Your lamp did not answer. Is it on, and on the same Wi-Fi as this computer?';
const NOT_READY = 'Your lamp is on, but its arm is not answering just now. Try again in a moment.';
const UNFIT = 'This move does not pass the lamp\'s own checks, so it was not sent.';
const ASLEEP = 'Your lamp is asleep. Wake it, then send again.';
const HELD = 'Your lamp is being held still. Let it go, then send again.';
const NOT_STARTED = 'Your lamp took the move but did not start it.';

const no = (status: number, error: string) => ({ status, body: { error } });
const round2 = (value: number) => Math.round(value * 100) / 100;

// ---------------------------------------------------------------------------- where a lamp is
type Place = { address: string; host: string; port: number };

/** An IPv4 address written out in full that is on this computer or this network: loopback, private or link-local. */
function near(ip: string): boolean {
  const parts = ip.split('.');
  if (parts.length !== 4 || parts.some((part) => !/^\d{1,3}$/.test(part) || String(Number(part)) !== part || Number(part) > 255)) return false;
  const [a, b] = parts.map(Number);
  return a === 127 || a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168) || (a === 169 && b === 254);
}
const LOCAL_NAME = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*\.local$/;

/** A lamp's address as a person writes it ("lamp-52e6.local", "192.168.1.20", "http://lamp-52e6.local/",
    "127.0.0.1:5101"), or the sentence that says why it is not one. Only a name ending .local, localhost, or numbers
    of this computer's own network: nothing else is ever called. */
function placeOf(raw: unknown): Place | string {
  if (typeof raw !== 'string') return NOT_NEAR;
  let text = raw.trim().toLowerCase();
  if (!text || text.length > 200) return NOT_NEAR;
  const scheme = /^([a-z][a-z0-9+.-]*):\/\//.exec(text);
  if (scheme) {
    if (scheme[1] === 'https') return 'A lamp\'s own page is http, not https. Write its address without the https.';
    if (scheme[1] !== 'http') return NOT_NEAR;
    text = text.slice(scheme[0].length);
  }
  text = text.split(/[/?#]/)[0];
  const parts = /^([^:@\s]+)(?::(\d{1,5}))?$/.exec(text);
  if (!parts) return NOT_NEAR;
  const host = parts[1].replace(/\.$/, ''), port = parts[2] ? Number(parts[2]) : 80;
  if (port < 1 || port > 65535) return NOT_NEAR;
  if (host !== 'localhost' && !LOCAL_NAME.test(host) && !near(host)) return NOT_NEAR;
  return { address: port === 80 ? host : `${host}:${port}`, host, port };
}
/** The same, for whoever only wants to know: the address as it is kept (host, and its port where it is not 80). */
export function addressOf(raw: unknown): { address: string } | { error: string } {
  const place = placeOf(raw);
  return typeof place === 'string' ? { error: place } : { address: place.address };
}

/** Where to call a lamp: its name looked up once, and the numbers it leads to held to this network as well (a name
    that leads anywhere else is no lamp). None: the name leads nowhere. */
async function whereIs(place: Place): Promise<string | null> {
  let ip = place.host === 'localhost' ? '127.0.0.1' : place.host;
  if (!near(ip)) {
    try {
      const found = await Promise.race([
        lookup(place.host, { family: 4 }),
        new Promise<null>((done) => { setTimeout(() => done(null), PACE.patience).unref(); }),
      ]);
      if (!found) return null;
      ip = found.address;
    } catch {
      return null;
    }
    if (!near(ip)) return null;
  }
  return `http://${ip}:${place.port}`;
}

// ---------------------------------------------------------------------------- asking a lamp
/** Nothing answered in time. */
class Silent extends Error {}
type Got = { status: number; json: any };       // json: null where what came back was not JSON

async function ask(url: string, init: { method?: string; headers?: Record<string, string>; body?: string | FormData } = {}): Promise<Got> {
  try {
    // (a lamp never sends its caller elsewhere: an answer that tries is taken as it is, and is no lamp's)
    const answer = await fetch(url, { method: init.method || 'GET', headers: init.headers, body: init.body, redirect: 'manual', signal: AbortSignal.timeout(PACE.patience) });
    const text = (await answer.text()).slice(0, 2_000_000);
    let json: unknown = null;
    try { json = JSON.parse(text); } catch { json = null; }
    return { status: answer.status, json };
  } catch {
    throw new Silent();
  }
}

/** How one lamp is spoken to: where, under which root its hardware routes are, and what it is shown. */
type Line = { base: string; root: string; headers: Record<string, string> };
const lineTo = (base: string, lamp: LampAt): Line => ({ base, root: lamp.kind === 'lamp' ? '/api/hardware' : '',
  headers: lamp.kind === 'lamp' && lamp.token ? { Authorization: `Bearer ${lamp.token}` } : {} });
const get = (line: Line, path: string) => ask(`${line.base}${line.root}${path}`, { headers: line.headers });
const post = (line: Line, path: string, body?: unknown) => ask(`${line.base}${line.root}${path}`, { method: 'POST',
  headers: { ...line.headers, 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) });
/** The recordings a lamp says it has (GET /servo), or none where the answer is not HAL's. */
const listed = (json: any): string[] | null => (json && Array.isArray(json.available_recordings) ? json.available_recordings.filter((name: unknown) => typeof name === 'string') : null);
/** A session's token as a lamp gives one: one line of plain characters, since it goes out again in a header. */
const tokenLike = (value: unknown): value is string => typeof value === 'string' && /^[\x21-\x7e]{8,4096}$/.test(value);

// ---------------------------------------------------------------------------- connect
/** POST /api/lamp/connect {address, password?}: finds the lamp, signs in where it asks, and answers what the page is
    to keep. The password is used once, here, and is never kept, logged or said back. */
export async function connect(given: unknown): Promise<Answer<{ lamp: LampAt; recordings: number }>> {
  const asked = given && typeof given === 'object' && !Array.isArray(given) ? (given as Record<string, unknown>) : {};
  const place = placeOf(asked.address);
  if (typeof place === 'string') return no(400, place);
  const base = await whereIs(place);
  if (!base) return no(502, NOBODY);
  // A lamp: its own web API. Without a session it answers 401 (503 where it has no key of its own yet), and its
  // password gets one.
  let first: Got;
  try { first = await ask(`${base}/api/hardware/servo`); } catch { return no(502, NOBODY); }
  const open = first.status === 200 ? listed(first.json) : null;
  if (open) return { status: 200, body: { lamp: { address: place.address, kind: 'lamp' }, recordings: open.length } };
  // (a 503 in HAL's own form, {"detail": ...}, is a HAL that is still starting, with no lamp's web API before it)
  const starting = (got: Got) => got.status === 503 && typeof got.json?.detail === 'string';
  if (first.status === 401 || (first.status === 503 && !starting(first))) {
    const password = typeof asked.password === 'string' ? asked.password : '';
    if (!password) return no(401, ASKS);
    if (password.length > 512) return no(401, NOT_TAKEN);
    try {
      const login = await ask(`${base}/api/login`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ password }) });
      if (login.status === 400 || login.status === 401) return no(401, NOT_TAKEN);
      const token = login.status === 200 ? login.json?.data?.token : null;
      if (!tokenLike(token)) return no(502, 'Your lamp is on, but it is not ready just now. Try again in a moment.');
      const lamp: LampAt = { address: place.address, kind: 'lamp', token };
      const has = await get(lineTo(base, lamp), '/servo');
      const names = has.status === 200 ? listed(has.json) : null;
      if (!names) return no(502, has.status === 401 ? 'Your lamp did not finish signing in. Try again.' : NOT_READY);
      return { status: 200, body: { lamp, recordings: names.length } };
    } catch {
      return no(504, SILENT);
    }
  }
  // A simulator, or a lamp's HAL in developer mode: the same routes at its root.
  try {
    const bare = await ask(`${base}/servo`);
    const names = bare.status === 200 ? listed(bare.json) : null;
    if (names) return { status: 200, body: { lamp: { address: place.address, kind: 'simulator' }, recordings: names.length } };
    if (starting(bare)) return no(502, NOT_READY);
  } catch { /* (nothing there either) */ }
  return no(502, NOBODY);
}

// ---------------------------------------------------------------------------- a move, checked again
/** The ring's looks of a move as the page sent them: only what is well formed, in their order. */
function lights(given: unknown, until: number): LightKey[] {
  if (!Array.isArray(given)) return [];
  const out: LightKey[] = [];
  for (const one of given.slice(0, 16)) {
    if (!one || typeof one !== 'object') continue;
    const { t, color, effect, speed } = one as Record<string, unknown>;
    if (typeof t !== 'number' || !Number.isFinite(t) || t < 0 || t > until) continue;
    if (!isHex(color) || !EFFECTS.includes(effect as Effect)) continue;
    out.push({ t, color: color.trim().toLowerCase(), effect: effect as Effect, speed: typeof speed === 'number' && Number.isFinite(speed) ? speed : 1 });
  }
  return out.sort((a, b) => a.t - b.t);
}

/** A move as the page sent it, if it is one the real lamp would take: well formed, no longer than a move may be,
    every joint inside its limits, none faster than it may turn, the body never leaning past its bound. The page
    makes only such moves (moves.ts made), but what reaches a real arm is never taken on the page's word. */
export function fit(given: unknown): Move | null {
  if (!given || typeof given !== 'object' || Array.isArray(given)) return null;
  const { fps, frames, light, held } = given as Record<string, unknown>;
  if (typeof fps !== 'number' || !Number.isFinite(fps) || fps < 10 || fps > 60) return null;
  if (!Array.isArray(frames) || frames.length < 2 || (frames.length - 1) / fps > LONGEST + 0.05) return null;
  const poses: Pose[] = [];
  for (const frame of frames) {
    if (!Array.isArray(frame) || frame.length !== JOINTS.length) return null;
    for (let i = 0; i < JOINTS.length; i += 1) {
      const value: unknown = frame[i];
      if (typeof value !== 'number' || !Number.isFinite(value)) return null;
      if (value < LIMITS[JOINTS[i]][0] - 0.01 || value > LIMITS[JOINTS[i]][1] + 0.01) return null;
    }
    poses.push(frame as number[]);
  }
  // (the lamp would slow a faster step, never refuse it; but the page has slowed its own already, so a faster one
  // here is not the page's move)
  for (let i = 1; i < poses.length; i += 1) if (speedBetween(poses[i - 1], poses[i], 1 / fps) > MAX_SPEED * 1.05) return null;
  if (worstFrame(poses).mm > MAX_COG_MM) return null;
  const move: Move = { fps, frames: poses, light: [], sounds: [], ...(held === true ? { held: true } : {}) };
  move.light = lights(light, seconds(move));
  return move;
}

// ---------------------------------------------------------------------------- the ring's light, as the move goes
/** A colour as the lamp's ring is given one: its hue, at the level the lamp shows a feeling at. */
function ringColor(color: string): [number, number, number] {
  const [r, g, b] = hex(color), top = Math.max(r, g, b);
  if (!(top > 0)) return [0, 0, 0];
  return [r, g, b].map((channel) => Math.round((channel / top) * RING_PEAK)) as [number, number, number];
}
const restingLook = (key: LightKey) => key.effect === RESTING.effect && key.color === RESTING.color;

/** What HAL is told for one look of the ring that lasts `ms`: the route and its body. Always transient, so the
    person's own light is left as they set it, and timed where HAL can time it, so that a look ends by itself if this
    backend is not there to end it. */
function lookCall(key: LightKey, ms: number): [string, Record<string, unknown>] {
  if (key.effect === 'off') return ['/led/off', { transient: true }];
  const color = ringColor(key.color);
  if (key.effect === 'solid') return ['/led/solid', { color, transient: true }];
  const speed = Math.min(key.effect === 'blink' ? BLINK_MOST : 5, Math.max(0.1, key.speed || 1));
  const body: Record<string, unknown> = { effect: key.effect === 'flash' ? 'notification_flash' : key.effect, color, speed,
    duration_ms: Math.min(60_000, Math.max(100, Math.round(ms))), transient: true };
  if (key.effect === 'rainbow') body.brightness = Math.round((RING_PEAK / 255) * 1000) / 1000;      // (it makes its own colours: its level is this)
  return ['/led/effect', body];
}
/** How long HAL's flash takes: three flashes of 0.15 s with 0.1 s between, at speed 1 (hal/drivers/rgb/effects.py). It
    ends dark, where the page's ends lit, so the colour is put on once it is over. */
const flashLasts = (key: LightKey): number => (3 * 0.25) / Math.min(5, Math.max(0.1, key.speed || 1)) + 0.06;

type Show = { timers: ReturnType<typeof setTimeout>[]; line: Line; lit: boolean; over: boolean };
const shows = new Map<string, Show>();          // by a lamp's address: one lamp, one light timeline

/** A lamp's light timeline stopped. `restore`: its ring is given back to the lamp's own look, if the timeline had
    changed it and not yet given it back. */
function hush(address: string, restore: boolean): void {
  const show = shows.get(address);
  if (!show) return;
  for (const timer of show.timers) clearTimeout(timer);
  shows.delete(address);
  if (restore && show.lit && !show.over) void post(show.line, '/led/restore').catch(() => undefined);
}
/** Every light timeline under way stopped (the tests' own, and the backend's on its way out). Nothing is said to
    any lamp: a look that was timed ends by itself. */
export function quiet(): void {
  for (const address of [...shows.keys()]) hush(address, false);
}

/** The ring's looks said to the lamp as its move goes, on timers: each at the lamp's ramp into the recording plus its
    own time, counted from `played` (when the lamp was told to play), and the lamp's own look back just after the end.
    A move with no light of its own leaves the ring alone. */
function light(address: string, line: Line, move: Move, played: number): void {
  const keys = move.light, length = seconds(move);
  if (!keys.some((key) => !restingLook(key))) return;
  const show: Show = { timers: [], line, lit: false, over: false };
  shows.set(address, show);
  const gone = Date.now() - played;
  const at = (ms: number, what: () => void) => { const timer = setTimeout(what, Math.max(0, ms - gone)); timer.unref(); show.timers.push(timer); };
  const told = (path: string, body?: unknown) => void post(line, path, body).catch(() => undefined);      // (the light is best effort)
  keys.forEach((key, i) => {
    const until = i + 1 < keys.length ? keys[i + 1].t : length;
    at(PACE.ramp + key.t * PACE.second, () => {
      // (the page's resting look is the lamp's own: nothing to say before the first look, the lamp's own back after one)
      if (restingLook(key)) { if (show.lit) told('/led/restore'); return; }
      show.lit = true;
      told(...lookCall(key, (until - key.t) * PACE.second + PACE.after + 400));
    });
    if (key.effect === 'flash' && key.t + flashLasts(key) < until) {
      at(PACE.ramp + (key.t + flashLasts(key)) * PACE.second, () => told('/led/solid', { color: ringColor(key.color), transient: true }));
    }
  });
  at(PACE.ramp + length * PACE.second + PACE.after, () => {
    show.over = true;
    if (shows.get(address) === show) shows.delete(address);
    if (show.lit) told('/led/restore');
  });
}

// ---------------------------------------------------------------------------- send
const pause = (ms: number) => new Promise<void>((done) => { setTimeout(done, Math.max(0, ms)); });

/** POST /api/lamp/send {lamp, skill: {id, name, label}, move}: the move checked, put on the lamp and played there,
    the ring's light following it. One of the lamp's own skills is played by its own name; anything else is written
    as school_<name>, every time. */
export async function send(given: unknown): Promise<Answer<{ as: string; seconds: number; uploaded: boolean }>> {
  const asked = given && typeof given === 'object' && !Array.isArray(given) ? (given as Record<string, unknown>) : {};
  const to = asked.lamp && typeof asked.lamp === 'object' ? (asked.lamp as Record<string, unknown>) : {};
  const place = placeOf(to.address);
  if (typeof place === 'string' || (to.kind !== 'lamp' && to.kind !== 'simulator') || (to.token !== undefined && !tokenLike(to.token))) return no(400, 'Connect your lamp again, then send.');
  const lamp: LampAt = { address: place.address, kind: to.kind, ...(to.token ? { token: to.token as string } : {}) };
  const skill = asked.skill && typeof asked.skill === 'object' ? (asked.skill as Record<string, unknown>) : {};
  const id = typeof skill.id === 'string' ? skill.id : '', name = typeof skill.name === 'string' ? skill.name : '', label = typeof skill.label === 'string' ? skill.label : '';
  const move = fit(asked.move);
  if (!move) return no(400, UNFIT);
  hush(lamp.address, true);                                 // (a new send to a lamp ends the light of the one before)
  const base = await whereIs(place);
  if (!base) return no(504, SILENT);
  const line = lineTo(base, lamp);
  try {
    const has = await get(line, '/servo');
    if (has.status === 401) return no(401, AGAIN);
    const names = has.status === 200 ? listed(has.json) : null;
    if (!names) return no(502, NOT_READY);
    // One of the lamp's own, which this lamp has: played by its own name, and nothing is written. Anything else goes
    // under a name of this page's own, which can only ever replace what this page wrote before.
    const own = id.startsWith('lamp:') && /^[a-z0-9_]{1,64}$/.test(name) && names.includes(name);
    const as = own ? name : `${OWN_NAME}${wordOf(name || label)}`.slice(0, 64);
    if (!own) {
      const file = new FormData();
      file.set('file', new Blob([toCSV(move)], { type: 'text/csv' }), `${as}.csv`);
      file.set('recording_name', as);
      const put = await ask(`${line.base}${line.root}/servo/upload`, { method: 'POST', headers: line.headers, body: file });
      if (put.status === 401) return no(401, AGAIN);
      if (put.status !== 200 || put.json?.status !== 'ok') {
        const why = typeof put.json?.detail === 'string' ? ` It said: ${put.json.detail.slice(0, 160)}.` : '';
        return no(502, `Your lamp did not take the move.${why}`);
      }
    }
    const play = await post(line, '/servo/play', { recording: as });
    const from = Date.now();
    if (play.status === 401) return no(401, AGAIN);
    if (play.status === 200 && play.json?.status === 'ignored') return no(409, play.json.reason === 'sleeping' ? ASLEEP : HELD);
    if (play.status !== 200 || play.json?.status !== 'ok') return no(502, 'Your lamp did not play the move. Try again in a moment.');
    // HAL's "ok" says only that it heard: a recording it refuses (it leans too far, it is not there) is dropped in its
    // own log. So the lamp is asked what it is playing: once soon, for a move that is short, and once later, for a
    // lamp that is slow to begin. (A move sent a second time while it still plays is the one case this cannot tell.)
    let going = false;
    for (const when of PACE.started) {
      await pause(when - (Date.now() - from));
      const now = await get(line, '/servo');
      if (now.status === 401) return no(401, AGAIN);
      if (now.status === 200 && now.json?.current === as) { going = true; break; }
    }
    if (!going) return no(502, NOT_STARTED);
    light(lamp.address, line, move, from);
    return { status: 200, body: { as, seconds: round2(seconds(move)), uploaded: !own } };
  } catch (error) {
    if (error instanceof Silent) return no(504, SILENT);
    throw error;
  }
}
