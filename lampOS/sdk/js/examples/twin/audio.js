// The browser as the lamp's microphone and speaker (the page's half; page-audio-bridge.js and crates/sim/src/page_audio.rs are the
// rest). `start()` asks the browser for the microphone (getUserMedia: only the person's yes in the browser's own prompt), sends 16 kHz
// mono samples to the lamp as binary messages, and plays the lamp's voice (24 kHz mono) with WebAudio. Nothing is sent before the
// person's yes, and nothing after `mute()` / `stop()`: the microphone's tracks are STOPPED, so the browser's own recording light
// goes out too. The lamp's own rules still hold over it: the real voice listens only through the lamp's privacy gates.
//
//   start()  -> Promise of the state; `mute()` / `unmute()`; `stop()`; `state()` is the MICROPHONE's mode, one of
//   'off' | 'listening' | 'muted' | 'denied' (playback never changes it), and `speaking()` is whether the lamp's voice plays
// and every change is emitted on `window.twinEvents` as an event of that name (`listening`, `muted`, `denied`, `off` for the mode;
// `speaking` and `idle` for the voice starting and finishing a line), with `detail` { why } when there is a reason in the lamp's words.
//
// The sound code is pure (resampling, whole-sample conversion, the playout clock) and tested in node (test/audio.test.js).

export const MIC_RATE = 16_000;
export const SPEAKER_RATE = 24_000;
/** The most sound scheduled ahead of the audio clock, the END of the last block included: a cut-in or a stop is heard at most this late (the lamp's own rule is 100 ms). */
export const PLAY_AHEAD_S = 0.1;
/** The microphone goes out in messages of this many samples (100 ms at 16 kHz: 3200 bytes, well under the socket's limit). */
export const SEND_SAMPLES = 1600;

/** A downsampler from `inRate` to 16 kHz that keeps its fraction between calls: `push(Float32Array)` gives Int16Array samples. */
export function resampler(inRate, outRate = MIC_RATE) {
  const step = inRate / outRate;
  let position = 0; // where the next output sample sits, in input samples, relative to the start of the next chunk
  let carry = new Float32Array(0);
  return {
    push(input) {
      const data = new Float32Array(carry.length + input.length);
      data.set(carry);
      data.set(input, carry.length);
      const out = [];
      // Each output sample is the mean of the input it spans (a box filter: enough to keep voice free of aliasing from 48 k).
      while (position + step <= data.length) {
        const from = Math.floor(position);
        const to = Math.max(from + 1, Math.floor(position + step));
        let sum = 0;
        for (let i = from; i < to && i < data.length; i += 1) sum += data[i];
        out.push(sum / (to - from));
        position += step;
      }
      const used = Math.floor(position);
      carry = data.slice(used);
      position -= used;
      return toInt16(Float32Array.from(out));
    },
  };
}

/** Float samples (-1..1) as 16-bit, clipped. */
export function toInt16(floats) {
  const out = new Int16Array(floats.length);
  for (let i = 0; i < floats.length; i += 1) {
    const x = Math.max(-1, Math.min(1, floats[i]));
    out[i] = x < 0 ? Math.round(x * 0x8000) : Math.round(x * 0x7fff);
  }
  return out;
}

/** The voice's bytes (S16LE, after the one kind byte) as float samples; an odd trailing byte is ignored. */
export function toFloat(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength - (bytes.byteLength % 2));
  const out = new Float32Array(view.byteLength / 2);
  for (let i = 0; i < out.length; i += 1) out[i] = view.getInt16(i * 2, true) / 0x8000;
  return out;
}

/** Where the next block of the voice's sound starts on the audio clock, or null when it is too far ahead to be heard in time. */
export function playout() {
  let next = 0;
  return {
    /** `now` is the audio clock in seconds, `seconds` the block's length. */
    at(now, seconds) {
      const start = Math.max(next, now);
      // The block's END is held to the bound too (a block starting at the edge would end a block's length past it); one block on an
      // empty queue always plays, however long it is.
      if (start > now && start + seconds > now + PLAY_AHEAD_S) return null;
      next = start + seconds;
      return start;
    },
    /** Seconds of sound still to play at `now`. */
    queued(now) { return Math.max(0, next - now); },
    reset() { next = 0; },
  };
}

/** The microphone's samples as the lamp wants them, in messages of SEND_SAMPLES, from a stream of resampled chunks. */
export function messages() {
  let held = new Int16Array(0);
  return {
    push(samples) {
      const all = new Int16Array(held.length + samples.length);
      all.set(held);
      all.set(samples, held.length);
      const out = [];
      let at = 0;
      for (; at + SEND_SAMPLES <= all.length; at += SEND_SAMPLES) out.push(new Uint8Array(all.slice(at, at + SEND_SAMPLES).buffer));
      held = all.slice(at);
      return out;
    },
    clear() { held = new Int16Array(0); },
  };
}

// ---- in the page --------------------------------------------------------------------------------------------------------

const WORKLET = `class Tap extends AudioWorkletProcessor { process(inputs) { const c = inputs[0]?.[0]; if (c) this.port.postMessage(c.slice(0)); return true; } }
registerProcessor('lamp-mic-tap', Tap);`;

const WORDS = {
  denied: "The browser did not let this page use the microphone, so the lamp cannot hear you. Allow the microphone for this page (the lock beside the address) and press the microphone again.",
  nomic: 'This browser has no microphone to give the lamp.',
  setup: 'The microphone could not be set up for the lamp, so it was let go.',
  insecure: 'A browser gives the microphone only to a page opened as localhost or over https: open the page from the link the terminal printed on this computer.',
};

/** One instance for the page. `send(binary)` puts bytes on the twin's link; `onMessage(fn)` registers for the lamp's binary and JSON messages. */
export function createAudio({ send, sendJson, events = new EventTarget(), media = globalThis.navigator?.mediaDevices, AudioContextClass = globalThis.AudioContext, now = () => performance.now() }) {
  let state = 'off';
  let context = null;
  let stream = null;
  let source = null;
  let node = null;
  let speakTimer = null;
  let resumeOnOpen = false; // the link dropped under a listening page: the microphone comes back when the link does
  const players = new Set(); // the voice's blocks scheduled and not yet ended: stop and a lost link cancel them, not only the clock
  let generation = 0;
  let starting = 0; // starts in flight
  let speakerOn = false; // this page is the lamp's SPEAKER alone (no microphone): the lamp's voice plays here
  let speakerTurn = 0; // an Off, a stop, a lost link or the lamp's refusal moves it on: a speaker() still waiting is then void
  const attempts = new Set(); // the let-go of every start in flight: stop, mute, a lost link and a refusal end them all at once
  let workletLoading = null; // the one registration of the tap's processor, shared by every start
  const ready = () => {
    workletLoading ??= context.audioWorklet.addModule(URL.createObjectURL(new Blob([WORKLET], { type: 'text/javascript' }))).catch((error) => { workletLoading = null; throw error; });
    return workletLoading;
  };
  const clock = playout();
  const resample = { current: null };
  const out = messages();

  // The CAPTURE mode (`state`: off, listening, muted, denied) and the playback activity (`playing`) are two things: the lamp's voice
  // finishing never changes whether the microphone is muted. `speaking` and `idle` are events about playback only.
  let playing = false;
  const emit = (name, detail) => {
    if (name === 'speaking') playing = true;
    else if (name === 'idle') playing = false;
    else state = name;
    events.dispatchEvent(new CustomEvent(name, { detail }));
  };

  const silence = () => {
    for (const player of players) {
      try { player.stop(); player.disconnect(); } catch { /* not started, or gone */ }
    }
    players.clear();
  };

  const release = () => {
    for (const giveUp of attempts) giveUp(); // a granted track is let go now, not when the start's own await (resume, worklet) comes back, if ever
    node?.port && (node.port.onmessage = null);
    try { source?.disconnect(); node?.disconnect(); } catch { /* already gone */ }
    stream?.getTracks().forEach((track) => track.stop()); // the browser's own recording light goes out with them
    stream = null; source = null; node = null;
    out.clear();
  };

  const api = {
    /** The microphone's mode: off, listening, muted or denied (never changed by playback). */
    state: () => state,
    /** Whether the lamp's voice is playing now. */
    speaking: () => playing,
    /** Whether this page is the lamp's speaker without its microphone (`speaker()`). */
    speakerOnly: () => speakerOn,
    /** The lamp's voice plays in this page and the microphone stays off: no getUserMedia, no prompt. For a person who only wants to HEAR the lamp (the dev panel's sound). `start()` later adds the microphone to it. */
    async speaker() {
      const mine = speakerTurn;
      try {
        context ??= new AudioContextClass();
        await context.resume?.();
      } catch (error) { return { ok: false, why: `${error?.message ?? error}` }; }
      if (mine !== speakerTurn) return { ok: false, cancelled: true, why: 'turned off while it was starting' };
      speakerOn = true;
      sendJson({ type: 'page_audio', on: true });
      return { ok: true };
    },
    /** A speaker() still waiting for the browser's audio gives up: it neither takes the lamp's voice nor tells the twin. */
    cancelSpeaker() { speakerTurn += 1; },
    events,
    async start() {
      if (stream) return state;
      if (!media?.getUserMedia) { emit('denied', { why: globalThis.isSecureContext === false ? WORDS.insecure : WORDS.nomic }); return state; }
      const mine = ++generation; // a stop(), mute() or lost() while this start waits (permission prompt, worklet) bumps it: this start is then void
      starting += 1;
      // What THIS attempt acquired stays local: a cancelled attempt lets go of its own track and graph only, never of a newer attempt's.
      let got = null;
      let tap = null;
      let node2 = null;
      const cancelled = () => mine !== generation;
      const giveUp = () => {
        try { tap?.disconnect(); node2?.disconnect(); } catch { /* already gone */ }
        got?.getTracks().forEach((track) => track.stop());
        got = null; tap = null; node2 = null;
      };
      attempts.add(giveUp);
      try {
        try {
          got = await media.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true } });
        } catch {
          if (!cancelled()) emit('denied', { why: WORDS.denied });
          return state;
        }
        if (cancelled()) { giveUp(); return state; } // permission was granted after the person let go (or a newer start began): this track is not kept
        try {
          context ??= new AudioContextClass();
          await context.resume?.();
          await ready(); // the worklet is registered once per context, by whichever attempt gets here first; the others wait for it
          if (cancelled()) { giveUp(); return state; }
          tap = context.createMediaStreamSource(got);
          node2 = new AudioWorkletNode(context, 'lamp-mic-tap');
        } catch (error) {
          giveUp(); // every failure lets the microphone go: its recording light is not left on
          if (!cancelled()) emit('denied', { why: `${WORDS.setup} (${error?.message ?? error})` });
          return state;
        }
        // Success, and still the newest attempt: this one's resources become the page's.
        stream = got; source = tap; node = node2;
        got = null; tap = null; node2 = null;
        resample.current = resampler(context.sampleRate);
        node.port.onmessage = (event) => {
          if (state === 'muted' || state === 'off') return;
          for (const chunk of out.push(resample.current.push(event.data))) send(chunk);
        };
        source.connect(node);
        sendJson({ type: 'page_audio', on: true });
        emit('listening');
        return state;
      } finally {
        attempts.delete(giveUp);
        starting -= 1;
      }
    },
    /** The microphone is let go (its tracks stopped); the lamp's speaker still plays. */
    mute() { resumeOnOpen = false; generation += 1; if (!stream && starting === 0) return state; release(); emit('muted'); return state; },
    unmute() { return state === 'muted' ? api.start() : Promise.resolve(state); },
    stop() { resumeOnOpen = false; speakerOn = false; speakerTurn += 1; generation += 1; release(); silence(); clock.reset(); clearTimeout(speakTimer); if (playing) emit('idle'); sendJson({ type: 'page_audio', on: false }); emit('off'); },
    /** The link to the twin dropped: the server forgot this page as the lamp's audio, so the microphone is let go here too (never left live, never saying listening); the person starts it again. */
    lost() { resumeOnOpen = state === 'listening' || starting > 0; speakerOn = false; speakerTurn += 1; generation += 1; release(); silence(); clock.reset(); clearTimeout(speakTimer); if (playing) emit('idle'); if (state !== 'off') emit('off'); },
    /** The link is up again (the page's websocket reconnected): a microphone the drop took is started again (the browser remembers the permission), so the person need not press it twice. */
    opened() { if (!resumeOnOpen) return Promise.resolve(state); resumeOnOpen = false; return api.start(); },
    /** Whether the microphone is waiting for the link to come back, for the page's label. */
    reconnecting: () => resumeOnOpen,
    /** A binary message from the twin: the lamp's voice, with the kind byte 2 first. */
    hear(bytes) {
      if (!context || bytes[0] !== 2) return;
      const floats = toFloat(bytes.subarray(1));
      if (!floats.length) return;
      const buffer = context.createBuffer(1, floats.length, SPEAKER_RATE);
      buffer.copyToChannel(floats, 0);
      const at = clock.at(context.currentTime, floats.length / SPEAKER_RATE);
      if (at === null) return; // too far ahead of the clock: a stop must not be heard late
      const player = context.createBufferSource();
      player.buffer = buffer;
      player.connect(context.destination);
      players.add(player);
      player.onended = () => { players.delete(player); };
      player.start(at);
      if (!playing) emit('speaking');
      clearTimeout(speakTimer);
      speakTimer = setTimeout(() => { if (playing) emit('idle'); }, Math.max(250, clock.queued(context.currentTime) * 1000 + 250));
    },
    /** A JSON message from the twin about the audio (`{type:'page_audio', on:false, why}`): the lamp is not taking it. */
    told(message) {
      if (message?.type !== 'page_audio') return;
      // The lamp is not taking the page's audio: a start still waiting (permission, worklet) is void too, so it can neither open the
      // microphone nor say on:true after this refusal.
      if (message.on === false) { speakerOn = false; speakerTurn += 1; }
      if (message.on === false && (stream || starting > 0)) { generation += 1; release(); emit('denied', { why: message.why }); }
    },
  };
  return api;
}

/** In the page: the instance on `window`, wired to the twin's link. */
export function install(target = globalThis) {
  const audio = createAudio({
    events: target.twinEvents ?? new EventTarget(),
    send: (bytes) => target.twinSendBinary?.(bytes),
    sendJson: (message) => target.twinSend?.(message),
  });
  target.twinAudio = audio;
  target.addEventListener('twin-binary', (event) => audio.hear(new Uint8Array(event.detail)));
  target.addEventListener('twin-message', (event) => audio.told(event.detail));
  target.addEventListener('twin-close', () => audio.lost());
  target.addEventListener('twin-open', () => { audio.opened(); });
  return audio;
}
