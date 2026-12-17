/** Simulator browser relay from #11328 ecbe132b9a. Only the top bar controls
 * capture. Sending the buffered speech is a separate, deliberate action. */
import { cameraGate } from './capture.ts';
import { firstRun } from './hello.ts';
import { replayAudio } from './replay-audio.ts';
import type { Link } from './link.ts';

const FRAME_EVERY_MS = 200, FRAME_WIDE = 320;
const MIC_RATE = 16000, MIC_MOST_S = 60;
const base64 = (bytes: Uint8Array) => {
  let text = '';
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
};

/** Float samples at `rate` as base64 16-bit mono at MIC_RATE. */
async function recording(parts: Float32Array[], rate: number): Promise<string> {
  const length = parts.reduce((sum, part) => sum + part.length, 0);
  if (!length) return '';
  const offline = new OfflineAudioContext(1, Math.min(MIC_MOST_S * MIC_RATE, Math.ceil((length * MIC_RATE) / rate)), MIC_RATE);
  const buffer = offline.createBuffer(1, length, rate);
  let at = 0;
  for (const part of parts) { buffer.copyToChannel(new Float32Array(part), 0, at); at += part.length; }
  const source = offline.createBufferSource();
  source.buffer = buffer;
  source.connect(offline.destination);
  source.start();
  const samples = (await offline.startRendering()).getChannelData(0);
  const pcm = new DataView(new ArrayBuffer(samples.length * 2));
  samples.forEach((sample, i) => pcm.setInt16(i * 2, Math.round(Math.max(-1, Math.min(1, sample)) * 32767), true));
  return base64(new Uint8Array(pcm.buffer));
}

const TAP = URL.createObjectURL(new Blob([`
  registerProcessor('mirror-tap', class extends AudioWorkletProcessor {
    process(inputs) { const one = inputs[0][0]; if (one) this.port.postMessage(one.slice()); return true; }
  });`], { type: 'text/javascript' }));

export function browserSenses(link: Link, send: HTMLButtonElement, say: (words: string) => void,
  source?: { start(stop: () => void): void; release(): void },
  level?: (rms: number) => void, cameraStatus?: (text: string) => void) {
  const has = (name: string) => [...link.services.values()].some(service => service.name === name);
  const why = (error: unknown) => error instanceof Error ? error.message : String(error);
  // (each device has a turn number: a permission answered after its button was let go opens nothing)
  const turn = { camera: 0, mic: 0, speaker: 0 };

  // ---- camera
  let endCamera = () => {};
  const cameraOff = () => {
    turn.camera += 1;
    source?.release();
    endCamera();
    endCamera = () => {};
  };
  const cameraOn = async () => {
    const mine = (turn.camera += 1);
    let stream: MediaStream | null = null;
    cameraStatus?.('Waiting for camera…');
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { width: 640, height: 480 }, audio: false });
      const granted = stream;
      if (mine !== turn.camera) { granted.getTracks().forEach(track => track.stop()); return; }
      endCamera = () => granted.getTracks().forEach(track => track.stop());
      const video = document.createElement('video');
      video.muted = true;
      video.playsInline = true;
      video.srcObject = stream;
      await video.play();
      if (mine !== turn.camera) { stream.getTracks().forEach((track) => track.stop()); return; }
      const canvas = document.createElement('canvas');
      canvas.width = FRAME_WIDE;
      canvas.height = Math.round((FRAME_WIDE * video.videoHeight) / video.videoWidth) || 240;
      const context = canvas.getContext('2d')!;
      let encoding = false;
      source?.start(cameraOff);
      const timer = window.setInterval(() => {
        context.drawImage(video, 0, 0, canvas.width, canvas.height);
        if (encoding || link.state.phase !== 'open') return;
        encoding = true;
        canvas.toBlob((blob) => {
          void (blob?.arrayBuffer() ?? Promise.resolve(null)).then((bytes) => {
            if (!bytes || mine !== turn.camera || link.state.phase !== 'open') return;
            const now = Date.now();
            link.publish('camera/jpeg', { timestamp: { sec: Math.floor(now / 1000), nsec: (now % 1000) * 1e6 }, frame_id: 'webcam', data: base64(new Uint8Array(bytes)), format: 'jpeg' });
          }).finally(() => { encoding = false; });
        }, 'image/jpeg', 0.7);
      }, FRAME_EVERY_MS);
      const open = stream;
      endCamera = () => {
        window.clearInterval(timer);
        open.getTracks().forEach((track) => track.stop());
        video.srcObject = null;
      };
    } catch (error) {
      stream?.getTracks().forEach((track) => track.stop());
      if (mine !== turn.camera) return;
      cameraOff();
      cameraStatus?.(error instanceof DOMException && error.name === 'NotAllowedError'
        ? 'Camera blocked. Allow it in browser settings, then toggle the camera to retry.'
        : 'Camera unavailable. Check the connection and toggle the camera to retry.');
      say(`No camera: ${why(error)}`);
    }
  };

  const camera = cameraGate(cameraOn, cameraOff);

  // ---- speaker
  let speaker: { context: AudioContext; renew: number; stopLines: () => void; unsubscribe: () => void } | null = null;
  const speakerOff = () => {
    turn.speaker += 1;
    if (speaker) {
      window.clearInterval(speaker.renew);
      speaker.unsubscribe();
      speaker.stopLines();
      void speaker.context.close();
      if (link.state.phase === 'open' && has('sim/speaker')) link.call('sim/speaker', { on: false }).catch(() => {});
    }
    speaker = null;
  };
  const speakerOn = () => {
    const mine = (turn.speaker += 1);
    const context = new AudioContext();
    void context.resume().catch(() => say('Allow sound in this tab to hear the simulator.'));
    let playing: AudioBufferSourceNode | null = null, chain = Promise.resolve(), generation = 0, waiting = 0;
    const line = (text: string) => {
      if (waiting >= 5) return;
      waiting += 1;
      const at = generation;
      chain = chain.then(async () => {
        if (at !== generation || mine !== turn.speaker) return;
        // The simulator made this line's sound. It is played here only once the simulator says it is ours:
        // otherwise it, or another page, is playing it.
        const reply = (await link.call('sim/speech', { text }, 90_000)) as { line: number | null; pcm: string; rate: number };
        if (reply.line === null || at !== generation || mine !== turn.speaker || context.state !== 'running') return;
        const ours = (await link.call('sim/speaker', { play: reply.line }, 5_000)) as { play: boolean };
        if (!ours.play || at !== generation || mine !== turn.speaker) return;
        const bytes = Uint8Array.from(atob(reply.pcm), (one) => one.charCodeAt(0));
        const view = new DataView(bytes.buffer);
        const buffer = context.createBuffer(1, Math.max(1, bytes.length >> 1), reply.rate);
        const samples = buffer.getChannelData(0);
        for (let i = 0; i < bytes.length >> 1; i += 1) samples[i] = view.getInt16(i * 2, true) / 32768;
        await new Promise<void>((over) => {
          playing = context.createBufferSource();
          playing.buffer = buffer;
          playing.connect(context.destination);
          playing.onended = () => over();
          playing.start();
          replayAudio('speaker', samples, reply.rate);
        });
      }).catch((error: unknown) => {
        if (mine === turn.speaker) say(`Could not speak: ${why(error)}`);
      }).finally(() => { waiting -= 1; });
    };
    const stopLines = () => {
      generation += 1;
      replayAudio('speaker', new Float32Array(), 0);
      try { playing?.stop(); } catch { /* over already */ }
    };
    const unsubscribe = link.subscribe('voice/said', (message) => {
      const said = message as { text?: unknown; finished?: unknown };
      if (context.state === 'running' && typeof said?.text === 'string' && said.text.trim() && said.finished !== false) line(said.text);
    });
    // Autoplay may suspend this tab until a user gesture. Leave speech to
    // the simulator host until Web Audio can actually play the line.
    const lend = () => {
      if (mine === turn.speaker && link.state.phase === 'open' && has('sim/speaker')) {
        void link.call('sim/speaker', { on: context.state === 'running' }).catch(() => {});
      }
    };
    context.onstatechange = lend;
    lend();
    speaker = { context, renew: window.setInterval(lend, 2000), stopLines, unsubscribe };
  };

  // Inside a click: a new audio context made there is one the browser lets play.
  const hello = firstRun(link, async () => {
    if (speaker?.context.state !== 'running') { // one that already plays goes on: it may be mid-line
      speakerOff();
      speakerOn();
    }
    const mine = speaker;
    if (!mine) return false;
    await mine.context.resume();
    if (speaker !== mine || mine.context.state !== 'running' || link.state.phase !== 'open') return false;
    await link.call('sim/speaker', { on: true });
    return speaker === mine;
  });

  // Only Send snapshots and clears the rolling buffer for transcription.
  let take: (() => {parts: Float32Array[]; rate: number}) | undefined;
  let releaseMic: (() => void) | undefined;
  const micDrop = () => {
    turn.mic += 1;
    take = undefined;
    level?.(0);
    releaseMic?.();
    releaseMic = undefined;
    send.disabled = true;
    send.hidden = true;
  };
  send.onclick = async () => {
    if (!take || send.disabled) return;
    const mine = turn.mic;
    send.disabled = true;
    try {
      const { parts, rate } = take();
      const pcm = await recording(parts, rate);
      if (mine !== turn.mic) return;
      if (!pcm) { say('No sound came from the microphone.'); return; }
      const reply = (await link.call('sim/listen', { pcm }, 45_000)) as { heard?: string };
      if (mine === turn.mic) say(reply.heard ? 'Heard: ' + reply.heard : 'Heard no words.');
    } catch (error) {
      if (mine === turn.mic) say('Could not hear that: ' + why(error));
    } finally {
      if (mine === turn.mic) send.disabled = false;
    }
  };
  const micOn = async () => {
    const mine = (turn.mic += 1);
    let stream: MediaStream | null = null, context: AudioContext | null = null;
    const letGo = () => {
      stream?.getTracks().forEach((track) => track.stop());
      if (context && context.state !== 'closed') void context.close();
    };
    try {
      stream = await camera.microphone(() => navigator.mediaDevices.getUserMedia({ audio: true, video: false }));
      if (mine !== turn.mic) { letGo(); return; }
      releaseMic = letGo;
      context = new AudioContext();
      await context.audioWorklet.addModule(TAP);
      if (mine !== turn.mic) return;
      await context.resume();
      if (mine !== turn.mic) return;
      let parts: Float32Array[] = [];
      const rate = context.sampleRate;
      let length = 0;
      const tap = new AudioWorkletNode(context, 'mirror-tap');
      tap.port.onmessage = (event: MessageEvent<Float32Array>) => {
        if (mine !== turn.mic) return;
        replayAudio('mic', event.data, rate);
        if (level) {
          let power = 0;
          for (const value of event.data) power += value * value;
          level(Math.sqrt(power / event.data.length));
        }
        if (!has('sim/listen')) return;
        parts.push(event.data);
        length += event.data.length;
        if (length > MIC_MOST_S * rate) {
          // Trim in batches so a long conversation does not shift an array every 128 frames.
          const expired = parts.splice(0, Math.max(1, Math.floor(parts.length / MIC_MOST_S)));
          for (const block of expired) length -= block.length;
        }
      };
      context.createMediaStreamSource(stream).connect(tap);
      tap.connect(context.destination);
      releaseMic = () => {
        tap.port.onmessage = null;
        parts = [];
        letGo();
      };
      take = () => {
        const captured = parts;
        parts = [];
        length = 0;
        return { parts: captured, rate };
      };
      send.hidden = send.disabled = !has('sim/listen');
      hello.heard();
    } catch (error) {
      if (mine !== turn.mic) return;
      micDrop();
      say(`No microphone: ${why(error)}`);
    }
  };

  return {
    discardMic: micDrop,
    startMic() { void micOn(); },
    setCamera: camera.enable,
    setSpeaker(on: boolean) {
      if (!on) speakerOff();
      else if (has('sim/speech')) speakerOn();
      hello.show(on);
    },
  };
}
