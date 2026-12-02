// The twin server's half of "the browser is the lamp's microphone and speaker": it holds ONE connection to lamp-sim's
// `DIR/page-audio.sock` (crates/sim/src/page_audio.rs) and joins it to the page that asked for the lamp's audio. Frames on the
// socket are one byte of kind, four of length (little endian), the payload: kind 1 = microphone (S16LE, 16 kHz, mono) from the page,
// kind 2 = the voice's sound (S16LE, 24 kHz, mono) to the page. On the page's websocket the same sound goes as BINARY messages:
// microphone as the raw samples, the voice's sound with one byte `2` in front. Text messages stay the twin's JSON.
//
// Only a page that said `{type:'page_audio', on:true}` is the lamp's audio page; one at a time (a second asking is refused in words),
// and when it goes, says `off` or its socket closes, the lamp's microphone is silent again. The page's own token and origin
// checks are the websocket's (server.js): nothing here is reachable without them.
import { createConnection } from 'node:net';

export const MIC = 1;
export const SPEAKER = 2;
export const MOST_MIC_BYTES = 8 * 1024; // the websocket's 16 KiB limit leaves room; 8 KiB is 256 ms
// Bytes a stalled writer may hold, each way, before sound is dropped (a second of microphone is 32 000; the voice 48 000): the sound is live, a
// late block is worse than none, and the queue must not grow without bound behind a peer that has stopped reading.
export const MOST_BACKLOG_BYTES = 64 * 1024;

export const frame = (kind, payload) => {
  const head = Buffer.alloc(5);
  head[0] = kind;
  head.writeUInt32LE(payload.length, 1);
  return Buffer.concat([head, payload]);
};

/** Frames out of a byte stream: `push(chunk)` returns the whole frames it completes. */
export function frames() {
  let pending = Buffer.alloc(0);
  return {
    push(chunk) {
      pending = Buffer.concat([pending, chunk]);
      const out = [];
      while (pending.length >= 5) {
        const length = pending.readUInt32LE(1);
        if (length > 64 * 1024) throw new Error(`a frame of ${length} bytes`);
        if (pending.length < 5 + length) break;
        out.push({ kind: pending[0], payload: pending.subarray(5, 5 + length) });
        pending = pending.subarray(5 + length);
      }
      return out;
    },
  };
}

/** `connect()` gives a socket to lamp-sim (default: the Unix socket at `socketPath`); `tell(page, message)` sends a JSON message. */
export function createBridge({ socketPath, connect = () => createConnection(socketPath), tell = (page, message) => page.send(JSON.stringify(message)), log = () => {}, voice = true }) {
  let active = null; // the page that is the lamp's audio
  let socket = null;
  let connecting = false;
  const dropped = { mic: 0, speaker: 0 }; // blocks dropped for a backlog, each way

  const open = () => {
    if (socket || connecting) return;
    connecting = true;
    const next = connect();
    const parser = frames();
    next.on('connect', () => { socket = next; connecting = false; });
    next.on('data', (chunk) => {
      let got;
      try { got = parser.push(chunk); } catch (error) { log(`the lamp's audio socket sent garbage (${error.message})`); next.destroy(); return; }
      for (const { kind, payload } of got) {
        if (kind !== SPEAKER || !active) continue;
        // The page's own socket queue (ws `bufferedAmount`): past the limit this block is dropped, not queued behind a page that stopped reading.
        if ((active.bufferedAmount ?? 0) > MOST_BACKLOG_BYTES) { dropped.speaker += 1; continue; }
        active.send(Buffer.concat([Buffer.from([SPEAKER]), payload]), { binary: true });
      }
    });
    const gone = () => {
      if (socket === next) socket = null;
      connecting = false;
      if (active) { const page = active; active = null; tell(page, { type: 'page_audio', on: false, why: "the lamp's audio socket closed: the lamp is not taking the page's microphone (start lamp-sim with --page-audio)" }); }
    };
    next.on('error', () => {});
    next.on('close', gone);
  };

  return {
    /** A text message from `page`; true when it was an audio message (handled). */
    onJson(page, message) {
      if (message?.type !== 'page_audio') return false;
      if (message.ask === true) { tell(page, { type: 'page_audio', available: true, voice }); return true; }
      if (message.on === true) {
        if (active && active !== page) { tell(page, { type: 'page_audio', on: false, why: "another page is the lamp's microphone and speaker" }); return true; }
        active = page;
        open();
        tell(page, { type: 'page_audio', on: true });
      } else if (active === page) {
        active = null;
        tell(page, { type: 'page_audio', on: false });
      }
      return true;
    },
    /** A binary message from `page`: its microphone, when it is the audio page and the lamp is there; else dropped. */
    onBinary(page, data) {
      if (page !== active || !socket || !data?.length || data.length % 2 !== 0 || data.length > MOST_MIC_BYTES) return false;
      // The lamp's socket is not reading (write buffer past the limit): the block is dropped, never queued without bound.
      if (socket.writableLength > MOST_BACKLOG_BYTES) { dropped.mic += 1; return false; }
      return socket.write(frame(MIC, Buffer.from(data)));
    },
    /** A page that went away. */
    drop(page) { if (active === page) active = null; },
    active: () => active,
    dropped: () => ({ ...dropped }),
    close() { active = null; socket?.destroy(); socket = null; },
  };
}
