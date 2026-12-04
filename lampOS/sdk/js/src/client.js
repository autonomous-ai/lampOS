// The lamp, from a developer's computer: pair once, then connect, listen and act.
//
//   const lamp = await Lamp.connect();
//   lamp.on('person.arrived', () => lamp.gesture('greeting'));
//
// Every message is docs/control.schema.json's. Names the schema enumerates are
// checked before sending, and a refusal rejects with its typed error.
import { createHash } from 'node:crypto';
import { statSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { hostname } from 'node:os';
import { WebSocket } from './ws.js';
import * as debug from './debug.js';
import * as schema from './schema.js';
import { LampError, NotPaired, Unreachable, WrongLamp, byCode, fromReply } from './errors.js';
import { Keyring, b64, isPin, pinOf, proof, unb64 } from './keys.js';
import { POSES_STEP_MS, posesToFrames } from './moves.js';

/** A binary frame, a fast stream's `camera.frame` or a microphone stream's
 * `microphone.audio`: its header, with the JPEG or the samples as `data`. */
export function binaryFrame(message) {
  const length = message.readUInt32BE(0);
  const frame = JSON.parse(message.subarray(4, 4 + length).toString());
  frame.data = message.subarray(4 + length);
  return frame;
}

// Events that come with a request, never subscribed to: a camera stream's,
// a microphone stream's, and a speaker stream's.
const CAMERA_EVENTS = ['camera.frame', 'camera.ended'];
const MICROPHONE_EVENTS = ['microphone.audio', 'microphone.ended'];
export const SPEAKER_EVENTS = ['speaker.stats', 'speaker.ended'];

// A speaker stream's frames (docs/control.md, "The speaker"): at most 9,600 bytes of samples a message, 10 to 100 ms
// each; this client sends 20 ms.
export const SPEAKER_FRAME_MAX = 9600;
export const SPEAKER_RATES = Object.freeze([16000, 24000]);
const SPEAKER_FRAME_MS = 20;
// How far ahead of real time a paced WAV is sent: the lamp buffers 300 ms before it plays, so it never runs dry.
const SPEAKER_LEAD_MS = 100;

// `keepConnected`'s pauses before connecting again, in seconds: the first after
// a closed connection, then longer while the lamp can't be reached (a restart
// takes a few seconds; an update about a minute).
export const RECONNECT_PAUSES = Object.freeze([1, 2, 5, 10]);

// The actions lamp-control answers `{"to":"body"}` with no `done` after
// (docs/control.md): a wait for them ends at that answer. `say` and
// `turn.start` answer `{"to":"voice"}` and their `done` does follow.
// Ended at their answer by a lamp-control that doesn't say `motion_done` in
// hello's limits (from before #4209): it hands them to the body and says
// nothing back.
export const ENDS_AT_REPLY = new Set(['gesture', 'move', 'express', 'play']);
// A phrase's floor in letters and digits, lamp-control's PHRASE_MIN_LETTERS.
// The SDK's check is a pre-check: it may let through what the lamp refuses,
// never the other way.
export const PHRASE_MIN_LETTERS = 8;

// The lamp's refusal of a phrase under the floor, or undefined; the lamp
// checks it again.
function shortPhrase(phrases) {
  const short = (phrases ?? []).find((p) => (p.match(/[\p{Alphabetic}\p{N}]/gu) ?? []).length < PHRASE_MIN_LETTERS);
  if (short === undefined) return undefined;
  return new byCode.bad_request(`phrases: ${JSON.stringify(short)} is too short: ${PHRASE_MIN_LETTERS} letters at least`);
}

// lamp-control's control socket for a skill's run (docs/control.md, "The control socket"), not the local agent's.
const LOCAL_SOCKET = '/run/lampos-control/control.sock';

// The local agent's socket (docs/control.md, "The local agent"): where a program of
// the user the owner named, on the lamp itself, reaches the door with no pairing.
// `LAMPOS_AGENT_SOCKET` names another place.
export const AGENT_SOCKET = '/run/lampos-agent/agent.sock';

// An installed app's socket (#7415): the lamp makes one for each Store app and names it in the app's own
// `LAMP_APP_SOCKET`; the kernel's word on who connects is the trust, so no pairing, key or token.
export const APP_SOCKET = '/run/lampos-apps/apps.sock';

// The id lamp-control gives a connection named by `text`: `c_` and 16 hex of its SHA-256.
const namedClient = (text) => `c_${createHash('sha256').update(text).digest('hex').slice(0, 16)}`;
// An installed app's client id, as lamp-control makes it from the app's name (app_socket.rs `app_client`): what its
// `app/<id>/` bus topics are named with.
export const appClient = (name) => namedClient(`app:${name}`);
// A skill run's client id, as lamp-control makes it from the run (runs.rs `run_client`).
export const runClient = (run) => namedClient(`skill-run:${run}`);
// What an app's panel takes (lamp-control checks them again).
const PANEL_TITLE_MAX = 40;
const PANEL_LINES_MAX = 6;
const PANEL_LINE_MAX = 80;
// How long an app's context line lasts unless it says (`context`): a minute. The lamp judges the line and its time
// (at most 120 characters, 1 ms to 10 minutes), as it judges a fact's words (`remember`, 280 once tidied).
const CONTEXT_FOR_MS = 60_000;

function agentSocket() {
  const path = process.env.LAMPOS_AGENT_SOCKET || AGENT_SOCKET;
  try { return statSync(path).isSocket() ? path : null; } catch { return null; }
}

// One connection: its frames as they come, and the first frame, which must be
// the lamp's welcome. The certificate is checked against `pin` before any
// frame is sent.
// With `socketPath`: a unix socket, no TLS and no pin. The agent socket's own check (the kernel's word on
// who connects) is what lets this program in; the control socket's is its owner check and the run's token.
const UNREACHABLE = new Set(['ECONNREFUSED', 'ENOTFOUND', 'EHOSTUNREACH', 'ENETUNREACH', 'ETIMEDOUT', 'ECONNRESET', 'EAI_AGAIN']);

function open(host, port, pin, socketPath) {
  return new Promise((resolve, reject) => {
    if (!socketPath && !isPin(pin)) {
      reject(new WrongLamp("no pin to check the lamp by: the 64 hex the owner's app shows with the code"));
      return;
    }
    // The lamp's certificate is its own, self-signed: it is checked against its
    // pin (the full SHA-256 the owner's app shows), not a CA.
    // With `socketPath` (lamp-control's control socket on the lamp itself) the door is a unix socket: no TLS, no
    // pin; the socket's owner check and the run's token are the trust.
    const ws = socketPath
      ? new WebSocket(`ws+unix://${socketPath}:/v${schema.VERSION}`, { maxPayload: 1 << 20 })
      : new WebSocket(`wss://${host}:${port}/v${schema.VERSION}`, { rejectUnauthorized: false, maxPayload: 1 << 20 });
    const frames = [];
    let wake = null;
    let seen = null;
    ws.on('upgrade', (response) => {
      if (socketPath) return;
      seen = pinOf(response.socket.getPeerCertificate(true).raw);
      if (seen !== pin) {
        ws.terminate();
        reject(new WrongLamp(`the certificate at ${host} is not the lamp's: ${seen.slice(0, 16)}..., not ${pin.slice(0, 16)}...`));
      }
    });
    ws.on('message', (data) => {
      const frame = JSON.parse(data.toString());
      debug.frame('<-', frame);
      frames.push(frame);
      wake?.();
    });
    ws.on('close', () => wake?.());
    ws.on('error', (error) => {
      // Nothing answered at the address: say where, why, and what to check (as the Python SDK does), not a bare errno.
      if (!socketPath && UNREACHABLE.has(error.code)) {
        reject(new Unreachable(`no answer from ${host}:${port} (${error.code}): check the lamp's address, that the owner turned developer access on in the app, and that this computer is on the lamp's network; for a \`lamp fake\`, it ends when you stop it and a new run has a new address, so start it again and \`lamp pair\` again (or use the LAMPOS_HOME it printed)`));
      } else reject(error);
    });
    const next = async (ms = 10_000) => {
      const until = Date.now() + ms;
      while (!frames.length) {
        if (ws.readyState >= WebSocket.CLOSING || Date.now() > until) {
          throw new LampError('the lamp did not answer', { code: 'closed' });
        }
        await new Promise((r) => { wake = r; setTimeout(r, 50); });
      }
      return frames.shift();
    };
    ws.on('open', async () => {
      try {
        const welcome = await next(5_000);
        if (welcome.ev !== 'welcome' || !welcome.nonce) throw new LampError("the lamp's first frame was not a welcome", { code: 'bad_welcome' });
        try {
          welcome.nonceBytes = unb64(welcome.nonce, 32);
        } catch (error) {
          throw new LampError(`the welcome's nonce is not 32 bytes of base64: ${error.message}`, { code: 'bad_welcome' });
        }
        resolve({ ws, seen, welcome, next, frames });
      } catch (error) { ws.close(); reject(error); }
    });
  });
}

// '#rrggbb' from '#rrggbb' or [r, g, b], each 0-255.
function hex(colour) {
  if (typeof colour === 'string') return colour;
  if (!Array.isArray(colour) || colour.length !== 3 || !colour.every((c) => Number.isInteger(c) && c >= 0 && c <= 255)) {
    throw new LampError(`a colour's channels are 0 to 255: ${JSON.stringify(colour)}`, { code: 'bad_request' });
  }
  return `#${colour.map((c) => c.toString(16).padStart(2, '0')).join('')}`;
}

// The longest say's text in UTF-8 bytes: the voice's own cap, which
// lamp-control holds too (protocol.rs SAY_MAX_BYTES, lamp-voice's
// MOST_WORDS_BYTES), checked here at the same bytes, never stricter.
export const SAY_MAX_BYTES = 900;

// A `pose` request's longest JPEG: 204800 characters of base64 (protocol.rs
// POSE_JPEG_MAX_CHARS), 150 KiB of picture, so the frame stays under 256 KiB.
export const POSE_JPEG_MAX_CHARS = 204800;
export const POSE_JPEG_MAX_BYTES = (POSE_JPEG_MAX_CHARS / 4) * 3;
// The 17 COCO keypoints a pose's `keypoints` come in, in this order.
export const POSE_KEYPOINTS = Object.freeze([
  'nose', 'left_eye', 'right_eye', 'left_ear', 'right_ear',
  'left_shoulder', 'right_shoulder', 'left_elbow', 'right_elbow',
  'left_wrist', 'right_wrist', 'left_hip', 'right_hip',
  'left_knee', 'right_knee', 'left_ankle', 'right_ankle',
]);

// The refusal for a name that is no event, with the event the name was meant
// for when it is a lease's or a look's end (`lease.ended` is `lease`, state
// `lost`); `lease` and `done` come with no subscription.
function noEvent(name, on = false) {
  if (name === 'lease' || name === 'done') {
    return new LampError(`no event '${name}' to subscribe to: it comes without subscribing, hear it with lamp.on('${name}', handler)`, { code: 'bad_request' });
  }
  let hint;
  if (name.startsWith('lease')) {
    hint = "a lease's changes come as the event 'lease' (state held, suspended or lost, and why): lamp.on('lease', handler)";
  } else if (name.startsWith('done')) {
    hint = "the end of a look or a move comes as the event 'done': lamp.on('done', handler)";
  } else {
    // With `on`: what it takes: the schema's, the streams' and the two that come unasked.
    hint = on
      ? `one of ${[...new Set([...schema.events, ...CAMERA_EVENTS, ...MICROPHONE_EVENTS, ...SPEAKER_EVENTS])].sort().join(', ')}, or 'lease' or 'done'`
      : `one of ${[...schema.events].sort().join(', ')}`;
  }
  return new LampError(`no event '${name}': ${hint}`, { code: 'bad_request' });
}

function check(op, fields) {
  if (!schema.ops.includes(op) && !schema.appOps.includes(op)) throw new LampError(`no op ${op} in v${schema.VERSION}`, { code: 'bad_request' });
  if (op === 'say' && typeof fields.text === 'string') {
    // Any control character (Unicode Cc, as Rust's char::is_control), a newline
    // or tab too: the door and the voice refuse them.
    if (/\p{Cc}/u.test(fields.text)) throw new LampError('text: words, no control characters', { code: 'bad_request' });
    if (Buffer.byteLength(fields.text, 'utf8') > SAY_MAX_BYTES) {
      throw new LampError(`text: at most ${SAY_MAX_BYTES} bytes as the voice takes it`, { code: 'bad_request' });
    }
  }
  // A gesture's name is held to its shape only, as the door holds it: any body
  // clip, `idle` and `scanning` too (never stricter than the lamp).
  if (op === 'gesture' && fields.name !== undefined && !(typeof fields.name === 'string' && schema.gesturePattern.test(fields.name))) {
    throw new LampError(`name ${fields.name}: a lowercase letter, then lowercase letters, digits, _ or -, at most 64`, { code: 'bad_request' });
  }
  const allowed = { colour: schema.colours, pattern: schema.patterns };
  for (const [field, names] of Object.entries(allowed)) {
    const value = fields[field];
    if (names && value !== undefined && !names.includes(value)) {
      throw new LampError(`${field} ${value}: one of ${names.join(', ')}`, { code: 'bad_request' });
    }
  }
  for (const event of fields.events ?? []) {
    if (!schema.events.includes(event)) throw noEvent(event);
  }
  // A lease's parts; a `sound.upload`'s or `skill.push`'s `parts` is a count.
  for (const part of op === 'lease.take' ? fields.parts ?? [] : []) {
    if (!schema.parts.includes(part)) throw new LampError(`no part ${part}`, { code: 'bad_request' });
  }
}

// The samples of a WAV of PCM16 mono at 16000 or 24000 Hz, and its rate; anything else is refused in words.
export function wavSamples(wav) {
  const bad = (why) => new LampError(`wav: ${why}`, { code: 'bad_request' });
  if (wav.length < 12 || wav.toString('latin1', 0, 4) !== 'RIFF' || wav.toString('latin1', 8, 12) !== 'WAVE') throw bad('not a WAV file');
  let format = null;
  for (let at = 12; at + 8 <= wav.length;) {
    const id = wav.toString('latin1', at, at + 4);
    const size = wav.readUInt32LE(at + 4);
    const body = at + 8;
    if (id === 'fmt ' && size >= 16 && body + 16 <= wav.length) {
      format = { tag: wav.readUInt16LE(body), channels: wav.readUInt16LE(body + 2), rate: wav.readUInt32LE(body + 4), bits: wav.readUInt16LE(body + 14) };
    } else if (id === 'data') {
      if (!format) throw bad('no fmt chunk before the sound');
      if (format.tag !== 1 || format.bits !== 16 || format.channels !== 1) throw bad('16-bit mono PCM only');
      if (!SPEAKER_RATES.includes(format.rate)) throw bad(`${format.rate} Hz: the speaker takes ${SPEAKER_RATES.join(' or ')} Hz`);
      // A data chunk may claim more than the file holds (a stream's WAV): take what is there, whole samples.
      const end = Math.min(body + size, wav.length);
      return { rate: format.rate, samples: wav.subarray(body, end - ((end - body) % 2)) };
    }
    at = body + size + (size % 2);
  }
  throw bad('no sound in it');
}

/** A speaker stream's handle (`lamp.speakerStream()`). */
export class SpeakerStream {
  constructor(lamp, reply) {
    this.lamp = lamp;
    this.sampleRate = reply.sample_rate;
    this.turn = reply.turn;
    this.frameMs = reply.frame_ms;
    this.bufferMs = reply.buffer_ms;
    this.reply = reply;
    this.sequence = 0;
    this.endedWhy = null; // why the lamp ended it, once it has
    this.stats = null; // the last `speaker.stats`
    this.over = false;
    // Only this stream's own end: a `speaker.ended` of another turn (an older stream's) is not it.
    this.onEnded = (event) => { if (event.turn === this.turn) this.endedWhy = event.why ?? 'ended'; };
    this.onStats = (event) => { if (event.turn === undefined || event.turn === this.turn) this.stats = event; };
    lamp.on('speaker.ended', this.onEnded);
    lamp.on('speaker.stats', this.onStats);
  }

  /** Whether the lamp (or `stop`) has ended it. */
  get ended() { return this.over || this.endedWhy !== null; }

  /** Send `pcm`, mono signed 16-bit little-endian samples at `sampleRate` (a Buffer or Uint8Array), as 20 ms frames
   * of at most 9,600 bytes each. Resolves when sent, not when played. */
  async speakerWrite(pcm) {
    const data = Buffer.from(pcm);
    if (data.length % 2) throw new LampError('speakerWrite: whole 16-bit samples', { code: 'bad_request' });
    const step = Math.min(((this.sampleRate * SPEAKER_FRAME_MS) / 1000) * 2, SPEAKER_FRAME_MAX);
    for (let at = 0; at < data.length; at += step) await this.frame(data.subarray(at, at + step));
  }

  async frame(samples) {
    if (this.endedWhy !== null) throw new LampError(`the speaker stream ended: ${this.endedWhy}`, { code: 'closed' });
    if (this.over) throw new LampError('the speaker stream was stopped', { code: 'closed' });
    const ws = this.lamp.ws;
    if (ws.readyState !== WebSocket.OPEN) throw new LampError('the connection to the lamp closed', { code: 'closed' });
    const header = Buffer.from(JSON.stringify({ ev: 'speaker.audio', sequence: this.sequence }));
    const length = Buffer.alloc(4);
    length.writeUInt32BE(header.length);
    this.sequence += 1;
    debug.frame('->', { ev: 'speaker.audio', sequence: this.sequence - 1 });
    await new Promise((resolve, reject) => ws.send(Buffer.concat([length, header, samples]), (error) => (error ? reject(new LampError(`the connection to the lamp closed: ${error.message}`, { code: 'closed' })) : resolve())));
  }

  /** Play a WAV file (PCM16 mono at this stream's rate, 16000 or 24000 Hz) in real time. Resolves to
   * `{ ms, ended }`: the sound sent, and why the lamp ended the stream before the end of the file (else null). */
  async playWav(path) {
    const { rate, samples } = wavSamples(await readFile(path));
    if (rate !== this.sampleRate) {
      throw new LampError(`wav: ${rate} Hz, but this stream is ${this.sampleRate} Hz: open it with speakerStream(${rate})`, { code: 'bad_request' });
    }
    return this.playPcm(samples);
  }

  /** `speakerWrite` paced in real time (a little ahead, inside the lamp's 300 ms buffer), as `playWav` sends a file:
   * resolves to `{ ms, ended }` as it does, once the sound has played (the stream's own count of it, then the lamp's
   * buffer), so `stop()` right after does not cut its tail. */
  async playPcm(pcm) {
    const samples = Buffer.from(pcm);
    if (samples.length % 2) throw new LampError('playPcm: whole 16-bit samples', { code: 'bad_request' });
    const step = ((this.sampleRate * SPEAKER_FRAME_MS) / 1000) * 2;
    const start = Date.now();
    let sent = 0;
    for (let at = 0; at < samples.length && this.endedWhy === null; at += step, sent += 1) {
      // Frame k is due at its play time less the lead.
      const wait = start + sent * SPEAKER_FRAME_MS - SPEAKER_LEAD_MS - Date.now();
      if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
      if (this.endedWhy !== null) break;
      await this.frame(samples.subarray(at, at + step));
    }
    // Sent a little ahead of real time: wait for the last of it to play, then for the lamp's own buffer.
    if (this.endedWhy === null) {
      const playsUntil = start + (samples.length / 2 / this.sampleRate) * 1000 + (this.bufferMs ?? 0);
      const wait = playsUntil - Date.now();
      if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
    }
    return { ms: (sent * SPEAKER_FRAME_MS), ended: this.endedWhy };
  }

  /** End the stream (`on: false`); safe after the lamp has ended it. */
  async stop() {
    if (this.over) return;
    this.over = true;
    this.lamp.off('speaker.ended', this.onEnded);
    this.lamp.off('speaker.stats', this.onStats);
    if (this.lamp.ws.readyState === WebSocket.OPEN) await this.lamp.request('speaker.stream', { on: false }).catch(() => {});
  }
}

// A lease on some of the lamp's parts, renewed at half its time until it is
// released or the lamp takes it back; `state` follows the lamp's lease events.
export class Lease {
  constructor(lamp, parts, forMs, why) {
    Object.assign(this, { lamp, parts, forMs, why, id: null, state: 'none', lostWhy: null, timer: null });
  }

  async take() {
    const reply = await this.lamp.request('lease.take', { parts: this.parts, for_ms: this.forMs, ...(this.why ? { why: this.why } : {}) });
    this.id = reply.lease;
    this.state = 'held';
    this.lamp.leases.set(this.id, this);
    this.timer = setInterval(() => this.renew(), this.forMs / 2);
    return this;
  }

  async renew() {
    if (this.state !== 'held' && this.state !== 'suspended') return clearInterval(this.timer);
    try {
      await this.lamp.request('lease.renew', { lease: this.id, for_ms: this.forMs });
    } catch (error) {
      this.state = 'lost';
      this.lostWhy = error.why;
      clearInterval(this.timer);
    }
  }

  event(event) {
    this.state = event.state;
    if (event.state === 'lost') { this.lostWhy = event.why ?? null; clearInterval(this.timer); }
  }

  get held() { return this.state === 'held'; }

  async release() {
    clearInterval(this.timer);
    if (this.id && (this.state === 'held' || this.state === 'suspended')) {
      this.state = 'released';
      await this.lamp.request('lease.release', { lease: this.id }).catch(() => {});
    }
  }
}

// The head following a hand (`look` at `'hand'`), under a body lease of its
// own. lamp-body follows on the lamp, waiting while the hand is gone, until
// `stop()`, the client's `stop`, another look, or the lamp taking the body
// back (a hand on the head, a conversation). lamp-control answers
// `{"to":"body","follow":"hand"}` and says no `done`, so `ended` is told
// here: `{ how: 'finished', why: 'stopped' }`, or `{ how: 'cut_short', why:
// 'stop' | 'another look' | the lease's why }`. The client's `stop` lets go of
// its lease too. After another look the lease stays held, since that look runs
// under it, and the lamp's own life stands back until `stop()`; a new
// `followHand()` lets go of it first. Where the hand is comes as `hand` events:
// `seen` with `x`, `y`, `size`, `open`, `confidence`, and `seen: false` once
// it's gone. Needs the `body` and `look` grants.
export class Following {
  constructor(lamp, forMs, why) {
    this.lamp = lamp;
    this.lease = new Lease(lamp, ['body'], forMs, why);
    this.result = null;
    this.ended = new Promise((resolve) => { this.resolveEnded = resolve; });
    this.onLease = (event) => {
      if (event.lease === this.lease.id && event.state === 'lost') this.end('cut_short', event.why ?? null);
    };
  }

  end(how, why) {
    if (!this.result) {
      this.result = { how, why };
      this.resolveEnded(this.result);
    }
  }

  async start() {
    // One following a connection: the one before it ends, and its lease is let
    // go, or this one's take would be refused `busy`.
    const before = this.lamp.following;
    if (before) {
      before.end('cut_short', 'another look');
      await before.finish();
    }
    await this.lease.take();
    this.lamp.on('lease', this.onLease);
    let reply;
    try {
      reply = await this.lamp.request('look', { at: 'hand' });
    } catch (error) {
      await this.finish();
      throw error;
    }
    if (reply.follow !== 'hand') {
      // A lamp that took the look but doesn't say it follows (a lamp-control
      // from before #4183): let go rather than claim it does.
      await this.finish();
      throw new byCode.refused("this lamp doesn't follow a hand yet");
    }
    // Another look or a stop from this client ends it (`look`, `stop`).
    this.lamp.following = this;
    return this;
  }

  get following() { return !this.result && this.lease.held; }

  // Until it ends: how, and why.
  wait() { return this.ended; }

  // Stop following: the lease is let go, and the head goes back to the lamp's
  // own pose. Says how it ended (`finished`, 'stopped', if still following).
  async stop() {
    this.end('finished', 'stopped');
    await this.finish();
    return this.result;
  }

  async finish() {
    // The lamp keeps it while its lease is held, so a new following can let go
    // of it.
    if (this.lamp.following === this) this.lamp.following = null;
    await this.lamp.off('lease', this.onLease);
    await this.lease.release();
  }
}

export class Lamp {
  // A ping this often keeps a connection that only listens open: the lamp
  // closes one quiet for 2 minutes (lamp-control's QUIET_MAX, #3778). A ping
  // with no pong by the next one means the lamp is gone without a close (off
  // its Wi-Fi): the connection is ended, as Python's `websockets` does.
  static KEEPALIVE_MS = 20_000;

  constructor(ws, welcome, hello, frames) {
    this.ws = ws;
    this.welcome = welcome;
    this.info = hello.lamp ?? welcome.lamp;
    this.grants = hello.grants ?? [];
    this.limits = hello.limits ?? {};
    // The run this connection is for, when the lamp says (a token's `hello`).
    this.run = hello.run ?? null;
    this.skill = hello.skill ?? null; // and the skill it runs for
    // The installed app this connection is and its version, when the lamp says (an app socket's hello or welcome).
    this.app = hello.app ?? welcome.app ?? null;
    this.appVersion = hello.version ?? welcome.version ?? null;
    // Whether the lamp sends this app the model's tool calls (`app.call`): an app socket's hello says `tools: true` only
    // with LAMP_APP_TOOLS on (#8406); false otherwise, and from a lamp built before it.
    this.tools = hello.tools === true;
    // This connection's client id, the one lamp-control names its `app/<id>/` bus topics with: as hello says it (a
    // lamp since 4 Dec says it for every connection); from a lamp whose hello says none, a pairing's own id (set by
    // `connect`), an app's or a run's by lamp-control's rule for its name, else null (the local agent).
    this.clientId = hello.client ?? (this.app !== null ? appClient(this.app) : this.run !== null ? runClient(this.run) : null);
    this.nextId = 1;
    // The hand this connection's head follows, if any (`followHand`).
    this.following = null;
    this.closeReason = null; // why the lamp closed the connection, when it said
    this.keepaliveEnded = false; // this client ended it: no answer to its keepalive ping
    this.waiting = new Map();
    this.done = new Map();
    this.handlers = new Map();
    this.phrases = [];
    this.leases = new Map();
    ws.removeAllListeners('message');
    for (const frame of frames.splice(0)) this.frame(frame);
    ws.on('message', (data, isBinary) => {
      // A fast camera frame or a microphone block: the header's length, the
      // header, then the JPEG or the samples, given as `data` (a Buffer).
      // Never logged.
      if (isBinary) return this.frame(binaryFrame(data));
      const frame = JSON.parse(data.toString());
      debug.frame('<-', frame);
      this.frame(frame);
    });
    let answered = true;
    ws.on('pong', () => { answered = true; });
    this.keepalive = setInterval(() => {
      if (!answered) {
        // Said, not silent: with no pong the connection is ended here, and nothing else would say why (`endedWhy`).
        this.keepaliveEnded = true;
        console.error(`lampos: no answer to the keepalive ping for ${Lamp.KEEPALIVE_MS / 1000} s: the connection is ended`);
        ws.terminate();
        return;
      }
      answered = false;
      ws.ping();
    }, Lamp.KEEPALIVE_MS);
    this.keepalive.unref?.();
    ws.on('close', (code, reason) => {
      // When the lamp said why it closed ("grants changed by the owner", "this computer was revoked by the
      // owner", "the lamp restarts"), one line says it, so a developer is not left guessing.
      const why = reason?.toString();
      if (why) {
        this.closeReason = why;
        console.error(`lampos: the lamp closed the connection: ${why}`);
      }
      clearInterval(this.keepalive);
      for (const { reject } of [...this.waiting.values(), ...this.done.values()]) {
        reject(new LampError('the connection to the lamp closed', { code: 'closed' }));
      }
      // The lamp ends a computer's leases when its last connection closes
      // and tells nobody: none of ours is held any more.
      for (const lease of this.leases.values()) {
        clearInterval(lease.timer);
        if (lease.state === 'held' || lease.state === 'suspended') {
          lease.state = 'lost';
          lease.lostWhy = 'the connection closed';
        }
      }
    });
  }

  // Pair this computer with the lamp at `host`, with the owner's one-time code
  // and the pin the app shows with it (the certificate's full SHA-256, 64 hex).
  // The certificate is checked against the pin before any frame is sent (only
  // the TLS handshake and the WebSocket's upgrade request go first), so the
  // code's proof never reaches another host; there is no pairing without a pin.
  static async pair(code, host, { pin, port = schema.PORT, name, keyring = new Keyring() } = {}) {
    pin = String(pin ?? '').replaceAll(' ', '').replaceAll(':', '').toLowerCase();
    code = String(code).replaceAll(' ', '');
    if (!/^\d{8}$/.test(code)) throw new LampError('the code is the 8 digits the app shows or the lamp says', { code: 'bad_request' });
    const { ws, welcome, next } = await open(host, port, pin);
    let reply;
    try {
      const key = keyring.public();
      const ask = {
        id: 1, op: 'pair', name: (name ?? hostname()).slice(0, 64),
        key: b64(key), proof: b64(proof(code, Buffer.from(pin, 'hex'), key, welcome.nonceBytes)),
      };
      debug.frame('->', ask);
      ws.send(JSON.stringify(ask));
      reply = await next();
    } finally { ws.close(); }
    if (!reply.ok) throw fromReply(reply.error);
    const pairing = {
      lamp: welcome.lamp.id, name: welcome.lamp.name ?? '', client: reply.client,
      grants: reply.grants ?? [], fp: pin, host, port,
    };
    keyring.remember(pairing);
    return pairing;
  }

  // Connect to lamp-control's control socket on the lamp itself, as a skill's run: the same door as a paired
  // computer's, over a unix socket, let in by the run's one-run `token` (default `LAMP_CONTROL_TOKEN`) with exactly
  // the grants the owner's yes for that skill named. `path` defaults to `LAMP_CONTROL_SOCKET`, then
  // `/run/lampos-control/control.sock`. No pairing and no pin. A missing, wrong or ended token is refused
  // `no_grant`; `lamp.run` is the run the lamp says this is.
  static async local(token, { path } = {}) {
    token ??= process.env.LAMP_CONTROL_TOKEN;
    if (!token) throw new byCode.no_grant('no token for this run: pass one, or set LAMP_CONTROL_TOKEN');
    path ??= process.env.LAMP_CONTROL_SOCKET || LOCAL_SOCKET;
    const { ws, welcome, next, frames } = await open(undefined, undefined, undefined, path);
    let reply;
    try {
      // The usual hello with no key: client c_0, a zero signature, and the token.
      const hello = { id: 0, op: 'hello', client: 'c_0', sig: b64(Buffer.alloc(64)), token };
      debug.frame('->', hello);
      ws.send(JSON.stringify(hello));
      reply = await next();
    } catch (error) { ws.close(); throw error; }
    if (!reply.ok) { ws.close(); throw fromReply(reply.error); }
    return new Lamp(ws, welcome, reply, frames);
  }

  // Connect, as an app the owner installed from the Store, to the socket the lamp made for it: `path`, or
  // `LAMP_APP_SOCKET`, or `/run/lampos-apps/apps.sock`. No pairing, key or token: the lamp knows the app by its
  // cgroup, so hello is client c_0 and a zero signature, neither read, and the grants are the installed manifest's.
  // `lamp.app` and `lamp.appVersion` are the app's name and version. No socket is `no_app_socket`.
  static async connectApp({ path } = {}) {
    path ??= process.env.LAMP_APP_SOCKET || APP_SOCKET;
    let isSocket = false;
    try { isSocket = statSync(path).isSocket(); } catch { /* none */ }
    if (!isSocket) {
      throw new LampError(`no app socket at ${path}: pass \`path\`, or set LAMP_APP_SOCKET (the lamp sets it for an installed app)`, { code: 'no_app_socket' });
    }
    const { ws, welcome, next, frames } = await open(undefined, undefined, undefined, path);
    let reply;
    try {
      const hello = { id: 0, op: 'hello', client: 'c_0', sig: b64(Buffer.alloc(64)) };
      debug.frame('->', hello);
      ws.send(JSON.stringify(hello));
      reply = await next();
    } catch (error) { ws.close(); throw error; }
    if (!reply.ok) { ws.close(); throw fromReply(reply.error); }
    return new Lamp(ws, welcome, reply, frames);
  }

  // Connect to a paired lamp (by its id, or the only one paired) and say hello. With no pairing and no `host`,
  // inside a skill's run on the lamp (`LAMP_CONTROL_TOKEN` set and not empty) it is `Lamp.local(token)`: the run's
  // own grants. A pairing, when there is one, wins as before.
  static async connect(lamp, { host, keyring = new Keyring() } = {}) {
    const pairing = keyring.pairing(lamp);
    if (!pairing && !host) {
      const token = (process.env.LAMP_CONTROL_TOKEN ?? '').trim();
      if (token) return Lamp.local(token);
    }
    // With no pairing, on the lamp itself, as the user the owner turned on: the
    // agent socket. Never when a `host` was asked for.
    const local = pairing || host ? null : agentSocket();
    if (!pairing && !local) throw new NotPaired('no pairing here for that lamp: run `lamp pair` first');
    const { ws, welcome, next, frames } = local
      ? await open(null, null, null, local)
      : await open(host ?? pairing.host, pairing.port, pairing.fp);
    let reply;
    try {
      // On the agent socket the peer check has already said who this is: a
      // well-formed client and signature, neither read.
      const hello = local
        ? { id: 0, op: 'hello', client: 'c_0', sig: b64(Buffer.alloc(64)) }
        : { id: 0, op: 'hello', client: pairing.client, sig: b64(keyring.hello(welcome.nonceBytes)) };
      debug.frame('->', hello);
      ws.send(JSON.stringify(hello));
      reply = await next();
    } catch (error) { ws.close(); throw error; }
    if (!reply.ok) { ws.close(); throw fromReply(reply.error); }
    const connection = new Lamp(ws, welcome, reply, frames);
    if (!local) connection.clientId = reply.client ?? pairing.client;
    return connection;
  }

  /**
   * Run a long-running program across the lamp's restarts (every update
   * restarts it, and the connection closes). Connects, runs
   * `await setup(lamp)` (subscribe, ask for leases, as after `connect`), and
   * waits until the connection ends; then connects again and runs `setup`
   * again on the new connection, after a pause that grows along `pauses`
   * (seconds) while the lamp can't be reached and starts over once it can.
   *
   * Never resolves by itself: pass `signal` (an AbortSignal) to stop it.
   * Rejects at once with what connecting again can't mend: no pairing
   * (`NotPaired`), another lamp at the address (`WrongLamp`), a refusal of
   * the hello (`unpaired`, revoked), and anything `setup` throws, a refused
   * subscription it awaited (`no_grant`) included.
   */
  static async keepConnected(setup, { lamp, host, keyring, pauses = RECONNECT_PAUSES, signal } = {}) {
    // An abort already fired doesn't fire again for a listener added later,
    // so each step checks `signal.aborted` first (Second's P2 on #5833).
    const pause = (seconds) => new Promise((resolve) => {
      if (signal?.aborted) { resolve(); return; }
      const timer = setTimeout(done, seconds * 1000);
      function done() { clearTimeout(timer); signal?.removeEventListener('abort', done); resolve(); }
      signal?.addEventListener('abort', done, { once: true });
    });
    let failures = 0;
    while (!signal?.aborted) {
      let connection;
      try {
        connection = await Lamp.connect(lamp, { host, keyring });
      } catch (error) {
        // `closed`: the lamp went while saying hello, as a restart does.
        if (error instanceof LampError && error.code !== 'closed') throw error;
        const wait = pauses[Math.min(failures, pauses.length - 1)];
        if (debug.on()) process.stderr.write(`lampos .. not reached (${error.code ?? error.name}), again in ${wait} s\n`);
        failures += 1;
        await pause(wait);
        continue;
      }
      failures = 0;
      if (signal?.aborted) {
        // Aborted while it connected: closed again, setup never run.
        await connection.close().catch(() => {});
        break;
      }
      const stop = () => connection.close();
      signal?.addEventListener('abort', stop, { once: true });
      try {
        await setup(connection);
        await connection.closed();
      } catch (error) {
        // The lamp went in the middle of setup: connect again.
        if (!(error instanceof LampError) || error.code !== 'closed') throw error;
      } finally {
        signal?.removeEventListener('abort', stop);
        await connection.close().catch(() => {});
      }
      if (!signal?.aborted) await pause(pauses[0]);
    }
  }

  async close() {
    for (const lease of [...this.leases.values()]) await lease.release();
    this.ws.close();
  }

  // Why the connection ended, in words, once it has: what the lamp said, else that this client ended it for want of a pong, else that
  // it dropped with no reason given (a reset, the Wi-Fi). Undefined while it is open.
  get endedWhy() {
    if (this.ws.readyState !== WebSocket.CLOSED) return undefined;
    return this.closeReason ?? (this.keepaliveEnded ? `no answer to the keepalive ping for ${Lamp.KEEPALIVE_MS / 1000} s` : 'the connection dropped, with no reason given');
  }

  closed() { return new Promise((resolve) => (this.ws.readyState === WebSocket.CLOSED ? resolve() : this.ws.once('close', resolve))); }

  // Send one request; resolves with its reply, rejects with its typed error.
  request(op, fields = {}) {
    try { check(op, fields); } catch (error) { return Promise.reject(error); }
    return this.send(this.nextId++, op, fields);
  }

  // Send a checked request under its own id.
  send(id, op, fields) {
    // A socket no longer open drops a frame without a word, and its reply
    // would never come: so a request after the lamp has gone is refused here.
    if (this.ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(new LampError('the connection to the lamp closed', { code: 'closed' }));
    }
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      const sent = { id, op, ...fields };
      debug.frame('->', sent);
      this.ws.send(JSON.stringify(sent), (error) => {
        if (error && this.waiting.get(id)?.reject === reject) {
          this.waiting.delete(id);
          reject(new LampError(`the connection to the lamp closed: ${error.message}`, { code: 'closed' }));
        }
      });
    }).then((reply) => {
      if (!reply.ok) throw fromReply(reply.error);
      return reply;
    });
  }

  // An action: its reply when taken, or with `wait` its `done` event; for the
  // actions no `done` follows yet (`ENDS_AT_REPLY`), the reply.
  // `onTaken` runs once the lamp has taken the action, before any wait for its
  // `done`, and never for a refusal: what the lamp ends on taking it ends here
  // then, even if the wait is abandoned (Reviewer-two's P2 on #5837).
  act(op, fields, wait = false, onTaken = undefined) {
    const clean = Object.fromEntries(Object.entries(fields).filter(([, v]) => v !== undefined));
    // Checked before an id is taken, so an action refused here has no id,
    // and every id is this call's own.
    try { check(op, clean); } catch (error) { return Promise.reject(error); }
    const id = this.nextId++;
    // A lamp that says `motion_done` ends `gesture`, `move`, `play` (a move, by another
    // name) and an express's move with a `done` once the body says what became of them; on one that
    // doesn't, their wait ends at the answer, so none is kept for them.
    const atReply = ENDS_AT_REPLY.has(op) && !this.limits?.motion_done;
    const done = wait && !atReply
      ? new Promise((resolve, reject) => this.done.set(id, { resolve, reject }))
      : null;
    // A close rejects every `done`; when it comes before the reply, `taken`
    // carries the rejection to the caller and this one has no listener, which
    // Node would end the program for.
    done?.catch(() => {});
    const sent = this.send(id, op, clean);
    const taken = onTaken ? sent.then((reply) => { onTaken(); return reply; }) : sent;
    if (!done) return taken;
    // A refused action takes its `done` back, so nothing is left to reject,
    // unheard, when the connection closes.
    // An express too slight to move (`"move": null`) sends the body nothing,
    // so no `done` follows: its wait ends at the answer.
    return taken.then(
      (reply) => {
        if (op === 'express' && reply.move == null) { this.done.delete(id); return reply; }
        return done;
      },
      (error) => { this.done.delete(id); throw error; },
    );
  }

  frame(frame) {
    if ('re' in frame && 'ok' in frame) {
      const waiting = this.waiting.get(frame.re);
      if (waiting) { this.waiting.delete(frame.re); waiting.resolve(frame); }
      return;
    }
    if (!frame.ev) return;
    if (frame.ev === 'lease') this.leases.get(frame.lease)?.event(frame);
    if (frame.ev === 'done') {
      const done = this.done.get(frame.re);
      if (done) { this.done.delete(frame.re); done.resolve(frame); }
    }
    for (const handler of this.handlers.get(frame.ev) ?? []) {
      Promise.resolve().then(() => handler(frame)).catch((error) => {
        // Said, not swallowed: a handler that throws (a refused `light` inside `person.arrived`, say) must not vanish
        // silently. Listen for 'handlerError' on `lamp.ws` to take it over.
        if (this.ws.listenerCount('handlerError') > 0) this.ws.emit('handlerError', error);
        else console.error(`lampos: your handler for ${frame.ev} threw: ${error?.stack ?? error}`);
      });
    }
  }

  // Call `handler(event)` for each `event` the lamp says; subscribes at once.
  on(event, handler, { phrases } = {}) {
    const appEvent = this.app !== null && schema.appEvents.includes(event);
    if (!schema.events.includes(event) && !appEvent && event !== 'lease' && event !== 'done' && !CAMERA_EVENTS.includes(event)
      && !MICROPHONE_EVENTS.includes(event) && !SPEAKER_EVENTS.includes(event)) {
      throw noEvent(event, true);
    }
    const short = shortPhrase(phrases);
    if (short) throw short;
    if (this.app !== null && phrases?.length && event === 'phrase.heard') {
      // On an app's socket the phrases are the app's whole list, replaced as one (`phrases.set`): a filter here would
      // never be sent to the lamp, and the handler would never fire.
      throw new LampError("on an app's socket the phrases are the app's own list: use `await lamp.listenFor(phrases, handler)`", { code: 'bad_request' });
    }
    // A handler given `phrases` hears only those; with none it hears every `phrase.heard`. The lamp is asked for
    // all the connection's phrases once, so the filter is here.
    let registered = handler;
    if (phrases?.length && event === 'phrase.heard') {
      const own = new Set(phrases.map((p) => p.toLowerCase()));
      registered = (frame) => (typeof frame.phrase === 'string' && !own.has(frame.phrase.toLowerCase()) ? undefined : handler(frame));
      registered.original = handler;
    }
    this.handlers.set(event, [...(this.handlers.get(event) ?? []), registered]);
    if (phrases) this.phrases = [...new Set([...this.phrases, ...phrases])].sort();
    // On an app's socket nothing is subscribed: `listenFor` turns `phrase.heard` on, and the app's own events come unasked.
    if (!schema.events.includes(event) || (this.app !== null && event === 'phrase.heard')) return Promise.resolve();
    // A refused subscription takes its handler back off, so a later `on()`
    // for the event, once granted, doesn't call both.
    return this.subscribe([event]).catch((error) => {
      // Only the copy this call added: the same function may be there
      // already for a granted subscription.
      const left = [...(this.handlers.get(event) ?? [])];
      const at = left.lastIndexOf(registered);
      if (at >= 0) left.splice(at, 1);
      if (left.length) this.handlers.set(event, left);
      else this.handlers.delete(event);
      throw error;
    });
  }

  // Stop calling `handler` for `event`; with none left for an event the lamp
  // says, unsubscribe from it.
  off(event, handler) {
    const left = (this.handlers.get(event) ?? []).filter((h) => h !== handler && h.original !== handler);
    if (left.length) {
      this.handlers.set(event, left);
      return Promise.resolve();
    }
    this.handlers.delete(event);
    // On an app's socket `phrase.heard` was never subscribed (`listenFor` turns it on): nothing to take back; a door event
    // `on()` did subscribe is unsubscribed as anywhere.
    return schema.events.includes(event) && !(this.app !== null && event === 'phrase.heard') ? this.request('unsubscribe', { events: [event] }) : Promise.resolve();
  }

  subscribe(events, phrases) {
    const short = shortPhrase(phrases);
    if (short) return Promise.reject(short);
    const wanted = phrases ?? (events.includes('phrase.heard') && this.phrases.length ? this.phrases : undefined);
    return this.request('subscribe', { events, ...(wanted ? { phrases: wanted } : {}) });
  }

  unsubscribe(events) {
    for (const event of events) this.handlers.delete(event);
    return this.request('unsubscribe', { events });
  }

  // The states asked for (presence, light, mood, lamp), by name: the reply's `state`.
  // An installed app's own calls (#7415; `connectApp`).

  // The phrases this app listens for, replaced whole (`[]` clears them): at most 16, each 8 letters at least, the
  // `hear` grant. `handler(event)`, when given, is called for each `phrase.heard`: the phrase matched, never what
  // was said. The manifest's triggers (`app.trigger`) are matched whether or not this is ever called.
  async listenFor(phrases, handler) {
    const short = shortPhrase(phrases);
    if (short) throw short;
    const answer = await this.request('phrases.set', { phrases: [...phrases] });
    // After the lamp took it, so a refusal (`no_grant`, `bad_request`) leaves no handler behind.
    if (handler) this.handlers.set('phrase.heard', [...(this.handlers.get('phrase.heard') ?? []), handler]);
    return answer;
  }

  // Take the turn an `app.trigger` named (its `turn`): the voice keeps quiet. A say, gesture or light within 3 s
  // counts as well; with neither, the voice answers itself.
  took(turn) { return this.request('app.took', { turn }); }

  // Answer the model's call of one of the app's tools: an `app.call` event's `call` (`lamp.on('app.call', ...)`, with
  // `name` and `args`), and exactly one of `result`, a JSON object of at most 2,048 bytes, or `error`, one line of the
  // app's own words (at most 200 characters, never one of the lamp's: `timeout`, `too_long`, `busy`, `private`,
  // `stopped`, `unknown tool`, `not running`). Answer within 4.5 s: after that the lamp sends `app.call.stopped` and
  // takes no answer. Resolves true when the lamp took it, false when the call was not in flight (late, stopped,
  // answered already). Only when `lamp.tools` is true; a lamp with app tools off refuses it `off`.
  async answer(call, { result, error } = {}) {
    const bad = (why) => new LampError(`answer: ${why}`, { code: 'bad_request' });
    if ((result === undefined) === (error === undefined)) throw bad('exactly one of result (an object) or error (one line)');
    if (result !== undefined && (result === null || typeof result !== 'object' || Array.isArray(result))) throw bad('result is a JSON object');
    if (error !== undefined && (typeof error !== 'string' || error === '' || /\p{Cc}/u.test(error))) throw bad('error is one line of text, no control characters');
    const fields = result !== undefined ? { call, result } : { call, error };
    return Boolean((await this.request('app.answer', fields)).taken);
  }

  // The owner's value for every key of the manifest's settings, by key. A change comes as the event `app.settings`
  // (`changed`, and every value now); lamp-control checked each value against the schema first.
  async settings() { return (await this.request('app.settings.get')).settings ?? {}; }

  // The app's panel in the owner's app: a title (40 characters at most) and up to 6 lines of 80, plain text, no
  // control characters. One a minute: over it, `rate` with `retry_ms`. Resolves to the panel's revision.
  async panel(title, lines) {
    lines ??= [];
    const bad = (why) => new LampError(`panel: ${why}`, { code: 'bad_request' });
    if (typeof title !== 'string' || title.length < 1 || [...title].length > PANEL_TITLE_MAX
      || lines.length > PANEL_LINES_MAX || lines.some((line) => [...line].length > PANEL_LINE_MAX)) {
      throw bad(`a title of 1 to ${PANEL_TITLE_MAX} characters and at most ${PANEL_LINES_MAX} lines of ${PANEL_LINE_MAX}`);
    }
    if (/\p{Cc}/u.test(title) || lines.some((line) => /\p{Cc}/u.test(line))) throw bad('text, no control characters');
    if (lines.some((line) => line === '')) throw bad('a line is text, never empty (leave it out)');
    return (await this.request('app.panel.set', { title, lines: [...lines] })).rev;
  }

  // Keep one fact for the lamp's known person, marked with this app as its source (the manifest's `remember` grant).
  // The lamp tidies the words first (links, markup and double quotes left out) and refuses, never cuts, what is left
  // over 280 characters (`BadRequestError`). True once memory kept it. Refused `off`, `no_grant`, `private`,
  // `unavailable`, `rate` (three a minute an app; `retryMs`) or `refused` (memory did not keep it).
  async remember(text) { return Boolean((await this.request('apps.remember', { text })).kept); }

  // Tell the voice a live line beside what the person says, for `forMs` (1 ms to 10 minutes), never kept: renew it
  // while it holds ('set 2 of 3, 7 squats'). An empty line clears it (`clearContext`). The `remember` grant, as
  // `remember`'s refusals, and `bad_request` for a line over 120 characters. Needs a lamp build with `apps.context`;
  // an older one refuses it.
  async context(line, { forMs = CONTEXT_FOR_MS } = {}) {
    if (line === '') return this.clearContext();
    await this.request('apps.context', { line, for_ms: forMs });
    return undefined;
  }

  // Take this app's context line back at once (it goes by itself after its `forMs`).
  async clearContext() {
    await this.request('apps.context', { line: '' });
    return undefined;
  }

  async get(...states) { return (await this.request('get', { state: states })).state ?? {}; }
  // The air sensor's newest reading (the `air` grant), and `known`; only
  // `{ known: false }` with no reading. Each change past a step comes as
  // `lamp.on('air.changed', ...)`.
  async air() { return (await this.get('air')).air; }
  // The lamp's own computer (the `device` grant): `cpu_load`, `memory_used`,
  // `disk_free`, `uptime_s`, `temperature_c`, and `known`.
  async device() { return (await this.get('device')).device; }

  /** What the body may do, joint by joint, and where each joint is now:
   * `get('body')`'s `body` (`yaw`, `pitch`, `roll`, `shoulder`, `elbow`, each
   * with `deg` from its home, `min_deg`, `max_deg` and its counts; the speed,
   * load and heat limits), or `known: false` when the body has said nothing
   * in the last 15 s. The head's and base's bounds are a folded lamp's: a
   * standing lamp's head may sit outside them, so don't clamp a target to
   * them; the body holds every look to its own. */
  async bodyInfo() { return (await this.get('body')).body ?? {}; }

  // `const lease = await lamp.lease('body').take()` ... `await lease.release()`,
  // or `await lamp.withLease(['body'], async (lease) => ...)`.
  lease(...parts) { return new Lease(this, parts, 30_000, undefined); }

  async withLease(parts, body, { forMs = 30_000, why } = {}) {
    const lease = await new Lease(this, parts, forMs, why).take();
    try { return await body(lease); } finally { await lease.release(); }
  }

  express(feeling, strength, { wait = false } = {}) { return this.act('express', { feeling, strength }, wait); }
  gesture(name, { wait = false } = {}) { return this.act('gesture', { name }, wait); }
  // Turn the head (`at`, or `{ yaw, pitch }` in degrees). Its answer when the
  // door takes it; with `wait`, the body's `done` instead: `finished` with
  // where the head got to, or `dropped` with why ('the body is not held' while
  // a conversation suspends your lease). A look at 'hand' has no `done`
  // (followHand). Taken, another look ends a following (lamp-control's rule).
  async look(at, { wait = false } = {}) {
    if (wait && at === 'hand') throw new LampError('a look at hand is followed until it ends, with no done: use followHand', { code: 'bad_request' });
    // Taken, another look ends a following (lamp-control's own rule), at
    // once, not after its `done`.
    return this.act('look', { at }, wait, () => this.#anotherLook());
  }
  #anotherLook() { this.following?.end('cut_short', 'another look'); }
  // `const following = await lamp.followHand().start()` ... `await
  // following.stop()`, or `await lamp.withHand(async (following) => ...)`:
  // the head turns after the hand the lamp sees. Listen with
  // `lamp.on('hand', ...)` for where the hand is.
  followHand({ forMs = 10_000, why } = {}) { return new Following(this, forMs, why); }
  async withHand(body, options) {
    const following = await this.followHand(options).start();
    try { return await body(following); } finally { await following.stop(); }
  }
  // `queue`: wait for this computer's own move playing and start on the step it ends, no ease back between (the lamp's
  // LAMP_BODY_MOVE_QUEUE; without it, or behind anything else, a move as before).
  move(frames, stepMs, { wait = false, queue = false } = {}) {
    // Only `true` waits: any other value (a string 'no', 1) is a move as before.
    return this.act('move', queue === true ? { step_ms: stepMs, frames, queue: true } : { step_ms: stepMs, frames }, wait);
  }
  // A move through `poses`, each the degrees of the joints it turns from the
  // standing pose ({ pitch: 10, yaw: -8 }), eased there and back
  // (`posesToFrames`). A LampError (code 'bad_request'), before sending, for poses a move can't make.
  movePoses(poses, { holdMs = 400, wait = false } = {}) {
    let frames;
    try { frames = posesToFrames(poses, { stepMs: POSES_STEP_MS, holdMs }); } catch (error) { return Promise.reject(error); }
    return this.move(frames, POSES_STEP_MS, { wait });
  }
  // Play a move recorded in a skill this computer pushed (its `moves/NAME.json`, kept when `pushSkill` installed it), as
  // a `move` of the same frames is played: the same body lease, caps and answer. `skill` says which when two of your
  // skills have the name; the lamp refuses an ambiguous name, naming them.
  play(name, { skill, wait = false } = {}) { return this.act('play', { name, ...(skill !== undefined ? { skill } : {}) }, wait); }
  // Aim the joints named, in degrees, under `lease`. Its answer when the door
  // takes it; with `wait`, the body's `done`, as look's.
  // lamp-control sends yaw and pitch as the holder's look, so taking it ends a
  // following too (parts.rs `joints`).
  joints(lease, withinMs, targets, { wait = false } = {}) { return this.act('joints', { lease: lease.id, targets, within_ms: withinMs }, wait, () => this.#anotherLook()); }
  // A named colour ('yellow', 'red', 'green', 'blue', 'cyan', 'purple', 'orange', 'pink', 'white', 'warm') at `level` 1-5
  // (3 by default) for `forMs` (5 s by default, 30 s at most).
  light(colour, level = 3, forMs = 5_000, pattern) { return this.act('light', { colour, level, pattern, for_ms: forMs }); }
  // Keep a light on past the 30 s a single ask lasts: asks it now and again at half of the lamp's hold limit
  // (`limits.hold_max_ms`) until `stop()`. `ask` is one of light()'s argument lists: `holdLight('warm', 3, 'breathe')`.
  // A later ask that the lamp refuses ends the holding and is passed to `onError` (else logged), as a lease's loss.
  async holdLight(colour, level, pattern, { onError } = {}) {
    const holdMs = this.limits.hold_max_ms ?? 30_000;
    const every = Math.max(1000, holdMs / 2);
    const ask = () => this.light(colour, level, holdMs, pattern);
    await ask();
    let timer = setInterval(() => {
      ask().catch((error) => {
        clearInterval(timer);
        if (onError) onError(error); else console.error(`lampos: holdLight ended: ${error?.message ?? error}`);
      });
    }, every);
    return { stop: () => clearInterval(timer) };
  }
  // How many pixels the ring has, from hello's limits (undefined from a lamp before pixel lights).
  // The owner's language, from hello: 'en', 'vi', 'ja', 'zh', 'ko' or 'fr', so a program's own lines can follow it. 'en' from a lamp
  // that says none (one from before this), and from a code this SDK does not know.
  get language() { return ['en', 'vi', 'ja', 'zh', 'ko', 'fr'].includes(this.info.language) ? this.info.language : 'en'; }
  // The lamp's build, from hello: the text the owner's app shows (143+ab12cd34ef56), to quote in a bug report. null from a lamp that says none.
  get build() { return typeof this.info.build === 'string' && this.info.build ? this.info.build : null; }

  get ringPixels() { return this.limits.ring?.pixels; }
  // Light the ring pixel by pixel for `forMs` (30 s at most): one colour per pixel, from pixel 0 around the ring,
  // each '#rrggbb' or [r, g, b] from 0 to 255, exactly `ringPixels` of them, at `brightness` 0-100 (100 by default).
  // One colour alone fills the whole ring: '#rrggbb' or [r, g, b] as `lightRgb`, or one of `light`'s names ('red') as `light` at level 3; `forMs` is 5 s by default.
  ring(pixels, { forMs = 5_000, brightness, fadeMs } = {}) {
    if (typeof pixels === 'string' && !pixels.startsWith('#')) return this.light(pixels, 3, forMs); // a named colour, as `light`
    if (typeof pixels === 'string' || (Array.isArray(pixels) && pixels.length === 3 && pixels.every(Number.isInteger))) {
      return this.lightRgb(pixels, { forMs, brightness, fadeMs });
    }
    if (this.ringPixels !== undefined && pixels.length !== this.ringPixels) {
      return Promise.reject(new LampError(`pixels: ${this.ringPixels} of them, one per pixel of the ring`, { code: 'bad_request' }));
    }
    let hexed;
    try { hexed = pixels.map(hex); } catch (error) { return Promise.reject(error); }
    return this.act('light', { pixels: hexed, brightness, fade_ms: fadeMs, for_ms: forMs });
  }
  // The whole ring in one colour of your own, '#rrggbb' or [r, g, b], for `forMs`, at `brightness` 0-100.
  lightRgb(rgb, { forMs, brightness, fadeMs } = {}) {
    let colour;
    try { colour = hex(rgb); } catch (error) { return Promise.reject(error); }
    return this.act('light', { rgb: colour, brightness, fade_ms: fadeMs, for_ms: forMs });
  }
  // Put the lamp's light out for `forMs` (30 s at most), as a black ring: there is no level 0 for `light`, and a ring
  // of black pixels is how a program turns the light off. The lamp's own light comes back when it lapses or at
  // `stop()`; ask again before it lapses to keep it out. Needs a lamp with a pixel ring (`ringPixels`).
  lightOff({ forMs = 30_000 } = {}) {
    if (this.ringPixels === undefined) {
      return Promise.reject(new LampError('light_off needs a lamp with a pixel ring: this one has none', { code: 'bad_request' }));
    }
    return this.ring(Array(this.ringPixels).fill('#000000'), { forMs });
  }
  // Say `text` in the lamp's voice, exactly as written, once the person isn't talking; `{ rephrase: true }` lets the
  // lamp's model say it in its own words instead, as before.
  say(text, { rephrase, wait = false } = {}) { return this.act('say', { text, rephrase: rephrase ? true : undefined }, wait); }
  // The grant is `speak`, the op is `say`: both names work.
  speak(text, options) { return this.say(text, options); }
  // The speaker's volume, the person's own: one of `to` (0-100), `step` ('up' or 'down'), or `mute` (true or
  // false). Resolves to the level it left, `{ level, muted }`.
  async volume({ to, step, mute } = {}) {
    // Exactly one, as the lamp holds it (control.schema.json's `volume`).
    if ([to, step, mute].filter((v) => v !== undefined).length !== 1) {
      throw new LampError('volume: one of to, step or mute', { code: 'bad_request' });
    }
    const { level, muted } = await this.act('volume', { to, step, mute });
    return { level, muted };
  }

  // The camera (the `camera` grant): the eyes' own newest picture, never
  // while the lamp is private.

  /** The camera's newest picture, a JPEG about 320 across, as a Buffer. */
  async cameraSnapshot() {
    const reply = await this.request('camera.snapshot');
    return unb64(reply.jpeg);
  }

  /** One person's pose in `jpeg`, a JPEG of this computer's own (a Buffer or
   * Uint8Array; a camera frame it has), from the lamp's NPU: `{ pose, width,
   * height, model, ms }`. `pose` is `{ score, keypoints }`, the 17 COCO
   * keypoints in COCO order (`POSE_KEYPOINTS`), each `{ x, y, score }` in the
   * picture's own pixels, or null with no person. At most 150 KiB of JPEG
   * (`POSE_JPEG_MAX_BYTES`, so the request stays under the 256 KiB frame): a
   * 640x480 frame at high quality fits. Needs the camera grant and the
   * lamp's own network; off unless the lamp's LAMP_NPU is on. `preparing`
   * (with `retryMs`) while the lamp fetches its model on first use;
   * `unavailable` with no model or no NPU. */
  async pose(jpeg) {
    if (!(jpeg instanceof Uint8Array)) throw new LampError('jpeg: the JPEG as a Buffer or Uint8Array', { code: 'bad_request' });
    if (jpeg.length === 0) throw new LampError('jpeg: an empty picture, send one JPEG', { code: 'bad_request' });
    if (jpeg.length > POSE_JPEG_MAX_BYTES) {
      throw new LampError(
        `jpeg: ${jpeg.length} bytes, over the ${POSE_JPEG_MAX_BYTES} (150 KiB) a pose takes: `
          + 'send a smaller or more compressed frame (a 640x480 one at ordinary quality fits)',
        { code: 'bad_request' },
      );
    }
    const reply = await this.request('pose', { jpeg: Buffer.from(jpeg.buffer, jpeg.byteOffset, jpeg.length).toString('base64') });
    return { pose: reply.pose ?? null, width: reply.width, height: reply.height, model: reply.model, ms: reply.ms };
  }

  /** Pictures as `camera.frame` events (`lamp.on('camera.frame', ...)`, each
   * with its `jpeg` in base64), `fps` a second at most (1 to 30; each new frame once as it comes, about 1 to 2 a second today: the answer and each frame carry `fps_now`), until
   * `cameraStream(false)`, `stop`, or a `camera.ended` event. */
  cameraStream(on = true, fps = undefined, size = undefined) {
    const fields = { on };
    if (fps !== undefined) fields.fps = fps;
    if (size !== undefined) fields.size = size;
    return this.request('camera.stream', fields);
  }

  // The microphone (the `microphone` grant): the ears' own sound, never while
  // the lamp is private, only on the lamp's own network.

  /** The room's sound as `microphone.audio` events (`lamp.on('microphone.audio', ...)`),
   * one each 20 ms block: mono, 16 kHz, signed 16-bit little-endian samples as
   * `data` (a Buffer, 640 bytes a block), with `sequence` and `lost` (blocks
   * lost since the last one sent). Until `microphoneStream(false)`, `stop`, or
   * a `microphone.ended` event: the lamp turned private, someone else came
   * into view, the room went unseen, the ring didn't show its mark, or no sound came for 2 s (the
   * lamp doesn't share its microphone, `LAMP_BUS_AUDIO`). */
  microphoneStream(on = true) {
    return this.request('microphone.stream', { on });
  }
  // The speaker (the `speaker` grant, a new one, never ticked for you): any sound through the lamp's speaker, not only
  // its own voice, so a program can sound like a person. Never while the lamp is private or muted, only on the lamp's
  // own network, and the ring shows a mark while it plays.

  /** Open a speaker stream at `sampleRate` (16000, the default, or 24000; mono signed 16-bit little-endian) and give
   * its handle: `speakerWrite(pcm)` sends sound (a Buffer of samples, cut into 20 ms frames), `playWav(path)` plays a
   * PCM16 mono WAV in real time, `stop()` ends it. The lamp says `speaker.stats` every 2 s and `speaker.ended` with
   * `why` (`lamp.on('speaker.stats', ...)`). Needs the `speaker` grant. The plain request is
   * `lamp.request('speaker.stream', { on, sample_rate })`. */
  async speakerStream(sampleRate = 16000) {
    if (!SPEAKER_RATES.includes(sampleRate)) {
      throw new LampError(`sample_rate: one of ${SPEAKER_RATES.join(', ')}`, { code: 'bad_request' });
    }
    const reply = await this.request('speaker.stream', { on: true, sample_rate: sampleRate });
    return new SpeakerStream(this, reply);
  }

  // `hum`, the lamp's own, or one of this computer's clips by name (`uploadSound`), once the person isn't talking.
  sound(name) { return this.act('sound', { name }); }
  // Keep a clip on the lamp as `name`, over one of the same name, to play with `sound(name)`: a WAV of 16-bit mono PCM
  // at 24 kHz, at most 30 s, within the voice's loudness cap: no sample past -12 dBFS and no 10 ms past -30 dBFS RMS (so a
  // steady tone peaks near -27 dBFS at most). `wav` is its bytes (a Buffer or Uint8Array) or a path.
  // Sent in parts, as the lamp takes them; the lamp checks it whole and refuses it with why. Resolves to the clip as
  // kept: name, bytes, ms.
  async uploadSound(name, wav) {
    const data = typeof wav === 'string' ? await readFile(wav) : Buffer.from(wav);
    const sha256 = createHash('sha256').update(data).digest('hex');
    // 36 KiB a part: 48 Ki characters of base64, a part's most.
    const step = 36 * 1024;
    const parts = Math.max(1, Math.ceil(data.length / step));
    let reply = {};
    for (let part = 0; part < parts; part += 1) {
      const piece = data.subarray(part * step, (part + 1) * step);
      reply = await this.request('sound.upload', {
        name, sha256, size: data.length, part, parts, data: piece.toString('base64'),
      });
    }
    return reply.sound ?? {};
  }
  // This computer's clips on the lamp: each its name, bytes and ms.
  async sounds() { return (await this.request('sound.list', {})).sounds ?? []; }
  // Delete one of this computer's clips from the lamp.
  removeSound(name) { return this.request('sound.remove', { name }); }
  // Notes (the `notes` grant, docs/control.md "Notes"): this computer's own small key/value memory on the lamp. It
  // outlives the program and the lamp's restart, belongs to this computer alone, and goes when the owner lets it go.
  // `lamp.notes.get/set/delete/list` are the same as `notesGet/notesSet/notesDelete/notesList`.
  get notes() {
    return {
      get: (key, fallback) => this.notesGet(key, fallback),
      set: (key, value) => this.notesSet(key, value),
      delete: (key) => this.notesDelete(key),
      list: (prefix) => this.notesList(prefix),
    };
  }
  // Keep `value` (any JSON, at most 16384 bytes serialized) under `key` (up to 64 of letters, digits and `. _ : -`):
  // `{ key, bytes }`. A computer keeps 256 keys and 256 KiB at most (`lamp.limits.notes`).
  async notesSet(key, value) {
    const reply = await this.request('notes.set', { key, value });
    return { key: reply.key, bytes: reply.bytes };
  }
  // The value under `key`, or `fallback` (undefined) when none is kept; a stored null comes back as null.
  async notesGet(key, fallback = undefined) {
    const reply = await this.request('notes.get', { key });
    return reply.found ? reply.value : fallback;
  }
  // Drop `key`; whether it was kept.
  async notesDelete(key) { return Boolean((await this.request('notes.delete', { key })).deleted); }
  // This computer's keys that start with `prefix`, sorted: `keys` (each `{ key, bytes }`), `count`, `total`, `bytes`,
  // `keys_max` and `bytes_max`.
  async notesList(prefix = '') {
    const { re: _re, ok: _ok, ...rest } = await this.request('notes.list', prefix ? { prefix } : {});
    return rest;
  }
  // A skill run's linked services (the control socket only, #6432): one read of `service` (a lamp-services code,
  // such as `gmail`) with `service_read`'s own `args`; lamp-services' `result`. Needs `<service>-read`.
  async serviceRead(service, args = {}) { return (await this.request('service.read', { service, args })).result; }
  // A write to `service`, only prepared: `result` holds its `read_back` and `held: true`, and the person's spoken
  // yes sends it, never the run. Needs `<service>-write`.
  async serviceWrite(service, args = {}) { return (await this.request('service.write', { service, args })).result; }
  // Turns and listening (docs/control.md): the person wins over each.
  // Opens a conversation turn, as a tap on the head does: the person's next
  // line is answered as spoken to the lamp; with `prompt`, the lamp says it
  // first, as a `say`. The reply is `{ to: 'voice' }`; with `wait`, its
  // `done`: `finished` once the answer has sounded, else `dropped` with the
  // voice's why. Needs speak and hear.
  startTurn(prompt, { wait = false } = {}) { return this.act('turn.start', { prompt }, wait); }
  // Ends the turn this computer started, never another's: `{ turn: 'ended',
  // started: <the turn.start's id> }`. With none of this computer's, `busy`.
  endTurn() { return this.act('turn.end', {}); }
  // `false` holds this computer's mute (`{ mute: 'held' }`) until
  // `setListening(true)` (`{ mute: 'lifted' }`, or `'nothing_held'`), this
  // computer goes, or a hand on the head lifts it: then a `done` `cut_short`,
  // "a hand on the head", names the request that held it
  // (`lamp.on('done', ...)`). A `stop` doesn't lift it. Needs hear.
  setListening(on) { return this.act('listen.set', { on }); }
  // A task for the lamp's own agent (docs/control.md, "A task for the lamp's agent"): starts it, in `text`'s words
  // (1 to 2000 characters), on the lamp's own agent (OpenClaw only). Resolves `{ task, engine: 'openclaw' }` once the
  // task has started; its steps come as `task.progress` and its end as `task.done`, to this computer alone
  // (`lamp.on('task.done', ...)`). Needs agent, which only the owner gives in the app. Refused `off` unless the
  // lamp's LAMP_TASKS_COMPUTER_TASKS is on; at most one a minute and 20 a day. `task.done` carries `result`, the agent's
  // last reply (untrusted), when one was seen. The real agent runs only on a lamp with LAMP_TASKS_COMPUTER_TASKS=on in
  // lamp-tasks and OpenClaw as its agent; the virtual lamp (`lamp-sim --tasks`) runs a stand-in brain that only shows
  // the event shape, and its answers say "stand-in brain on the virtual lamp: no real agent ran".
  async agentTask(text) {
    const { task, engine } = await this.act('agent.task', { text });
    return { task, engine };
  }
  // A short answer from the lamp's chat model (`think.fast`): `text` is what to ask (1 to 8192 bytes), `system` how to
  // answer (at most 4096 bytes); resolves the answer's text. Needs agent, which only the owner gives in the app; refused
  // `off` when the lamp has no think socket (LAMP_TASKS_THINK), `busy`, `refused` when the model won't answer,
  // `unavailable` when it can't be reached; at most 6 a minute and 200 a day. The model, key and endpoint are the lamp's.
  async thinkFast(text, system) {
    const reply = await this.act('think.fast', system === undefined ? { text } : { text, system });
    return reply.text;
  }
  // The ROS-style session (docs/ros-door.md, "Connecting"): asks the lamp to switch THIS connection to it. Resolves
  // `{ protocol: 'foxglove.websocket.v1', grants, caps }` (`topics` and `services`, counts, when the lamp says them).
  // After it the connection carries Foxglove's WebSocket frames and no door op, so this `Lamp` is not used for door
  // ops again (open a second connection for them). Needs bus, which only the owner gives in the app (an app's
  // manifest asks it). Refused `no_grant` without it, `off` unless the lamp has LAMP_CONTROL_ROS=on, `rate` with a
  // `retry_ms` when this pairing already holds as many ros connections as the door allows one computer (16).
  async ros() {
    const reply = await this.act('ros', {});
    return { ...(reply.ros ?? {}) };
  }
  async stop() {
    const reply = await this.act('stop', {});
    const following = this.following;
    if (following) {
      // A stop ends what this client asked for; its lease goes too.
      following.end('cut_short', 'stop');
      await following.finish();
    }
    return reply;
  }

  // Skills of this computer's own, put on the lamp (the `skills` grant;
  // docs/control.md, "Skills pushed from a computer"). `pushSkill(folder)`
  // packs the folder and sends it in parts, and resolves with the lamp's
  // `skill`: what it asks, and whether it's on or held for the owner's yes.
  async pushSkill(folder) {
    if (!this.grants.includes('skills')) throw new byCode.no_grant('not granted: skills');
    const { pack } = await import('./push.js');
    const pkg = pack(folder);
    let reply = {};
    for (const [part, data] of pkg.parts.entries()) {
      reply = await this.request('skill.push', {
        name: pkg.name, sha256: pkg.sha256, size: pkg.data.length, part, parts: pkg.parts.length, data,
      });
    }
    // What the lamp kept of the package's `moves/` for `play`, when it has it: { kept: [...], left_out: [{ name, why }] }.
    return reply.moves ? { ...(reply.skill ?? {}), moves: reply.moves } : reply.skill ?? {};
  }

  async skills() { return (await this.request('skill.list')).skills ?? []; }

  removeSkill(name) { return this.request('skill.remove', { name }); }

  // Apps of this computer's own (the `skills` grant too; docs/apps.md): a Store-format package, unsigned, with the
  // pairing as the owner's yes. `pushApp(path)` sends the format 2 `.tar` at `path` in parts and resolves with the
  // lamp's `app` once installed (name, title, version, sha256, grants, net, logs, updated, started, from); a re-push of
  // the name replaces this computer's app of it. A package over 4 MiB, not format 2 kind app, signed, or asking a grant
  // this pairing lacks (or `remember`) is refused here, before any byte is sent.
  async pushApp(path) {
    const { appAsksBeyond, readApp } = await import('./push.js');
    const pkg = readApp(path);
    if (!this.grants.includes('skills')) throw new byCode.no_grant('not granted: skills');
    const beyond = appAsksBeyond(pkg.manifest, this.grants);
    if (beyond) throw new byCode[beyond[0]](beyond[1]);
    let reply = {};
    for (const [part, data] of pkg.parts.entries()) {
      reply = await this.request('app.push', {
        name: pkg.name, sha256: pkg.sha256, size: pkg.data.length, part, parts: pkg.parts.length, data,
      });
    }
    return reply.app ?? {};
  }

  async apps() { return (await this.request('app.list')).apps ?? []; }

  removeApp(name) { return this.request('app.remove', { name }); }
}
