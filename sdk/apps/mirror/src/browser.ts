/** Camera, Mic and Speaker on `pai sim`: this browser is the simulated lamp's webcam, microphone and speaker. The
    webcam's frames are published on camera/jpeg and shown on the 3D room's wall; the microphone and the speaker go
    through the simulator's sim/listen and sim/speech, so the relay's key never reaches the page. Every device is off
    until its button is pressed, and let go when the link is. */
import type { Link } from './link.ts';

type Wall = (picture: HTMLCanvasElement | null) => void;
type Which = 'camera' | 'mic' | 'speaker';

const FRAME_EVERY_MS = 200, FRAME_WIDE = 320;
const MIC_RATE = 16000, MIC_MOST_S = 60;
const NEEDS_KEY = 'Needs a relay key: set PAI_RELAY_KEY and start pai sim again';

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

export function browserSenses(link: Link, host: HTMLElement, wall: Wall, onSpeaker: () => void) {
  const panel = document.createElement('div');
  panel.id = 'sim-media';
  panel.hidden = true;
  panel.innerHTML = `<div>
      <button type="button" data-media="camera" aria-pressed="false">Camera</button>
      <button type="button" data-media="mic" aria-pressed="false">Mic</button>
      <button type="button" data-media="speaker" aria-pressed="false">Speaker</button>
    </div><p role="status" aria-live="polite"></p>`;
  host.append(panel);
  const button = (which: Which) => panel.querySelector<HTMLButtonElement>(`[data-media="${which}"]`)!;
  const note = panel.querySelector('p')!;
  const say = (words: string) => { note.textContent = words; };
  const has = (name: string) => [...link.services.values()].some((service) => service.name === name);
  const why = (error: unknown) => (error instanceof Error ? error.message : String(error));
  const show = (which: Which, on: boolean, label: string) => {
    button(which).setAttribute('aria-pressed', String(on));
    button(which).textContent = label;
  };
  // (each device has a turn number: a permission answered after its button was let go opens nothing)
  const turn: Record<Which, number> = { camera: 0, mic: 0, speaker: 0 };

  // ---- camera
  let endCamera = () => {};
  const cameraOff = () => {
    turn.camera += 1;
    endCamera();
    endCamera = () => {};
    show('camera', false, 'Camera');
  };
  const cameraOn = async () => {
    const mine = (turn.camera += 1);
    show('camera', true, 'Camera…');
    let stream: MediaStream | null = null;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { width: 640, height: 480 }, audio: false });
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
      const timer = window.setInterval(() => {
        context.drawImage(video, 0, 0, canvas.width, canvas.height);
        wall(canvas);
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
        wall(null);
      };
      show('camera', true, 'Camera on');
      say('Your webcam is on camera/jpeg: programs on this simulator can read it.');
    } catch (error) {
      stream?.getTracks().forEach((track) => track.stop());
      if (mine !== turn.camera) return;
      cameraOff();
      say(`No camera: ${why(error)}`);
    }
  };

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
    show('speaker', false, 'Speaker');
  };
  const speakerOn = () => {
    const mine = (turn.speaker += 1);
    onSpeaker();
    const context = new AudioContext();
    void context.resume();
    let playing: AudioBufferSourceNode | null = null, chain = Promise.resolve(), generation = 0, waiting = 0;
    const line = (text: string) => {
      if (waiting >= 5) return;
      waiting += 1;
      const at = generation;
      chain = chain.then(async () => {
        if (at !== generation || mine !== turn.speaker) return;
        const reply = (await link.call('sim/speech', { text }, 30_000)) as { pcm: string; rate: number };
        if (at !== generation || mine !== turn.speaker) return;
        const bytes = Uint8Array.from(atob(reply.pcm), (one) => one.charCodeAt(0));
        const view = new DataView(bytes.buffer);
        const buffer = context.createBuffer(1, Math.max(1, bytes.length >> 1), reply.rate);
        const samples = buffer.getChannelData(0);
        for (let i = 0; i < bytes.length >> 1; i += 1) samples[i] = view.getInt16(i * 2, true) / 32768;
        panel.dataset.played = String(Number(panel.dataset.played ?? 0) + 1);
        await new Promise<void>((over) => {
          playing = context.createBufferSource();
          playing.buffer = buffer;
          playing.connect(context.destination);
          playing.onended = () => over();
          playing.start();
        });
      }).catch((error: unknown) => {
        if (mine === turn.speaker) say(`Could not speak: ${why(error)}`);
      }).finally(() => { waiting -= 1; });
    };
    const stopLines = () => {
      generation += 1;
      try { playing?.stop(); } catch { /* over already */ }
    };
    const unsubscribe = link.subscribe('voice/said', (message) => {
      const said = message as { text?: unknown; finished?: unknown };
      if (typeof said?.text === 'string' && said.text.trim() && said.finished !== false) line(said.text);
    });
    const lend = () => { if (link.state.phase === 'open') link.call('sim/speaker', { on: true }).catch(() => {}); };
    lend();
    speaker = { context, renew: window.setInterval(lend, 2000), stopLines, unsubscribe };
    show('speaker', true, 'Speaker on');
    say('What the lamp says plays here.');
  };

  // ---- mic: press, speak, press again
  let endMic: (() => Promise<{ parts: Float32Array[]; rate: number }>) | null = null;
  const micIdle = () => show('mic', false, 'Mic');
  const micDrop = () => {
    turn.mic += 1;
    void endMic?.();
    endMic = null;
    micIdle();
  };
  const micSend = async () => {
    const end = endMic;
    if (!end) return;
    endMic = null;
    const mine = turn.mic;
    show('mic', false, 'Hearing…');
    button('mic').disabled = true;
    say('');
    try {
      const { parts, rate } = await end();
      const pcm = await recording(parts, rate);
      if (mine !== turn.mic) return;
      if (!pcm) { say('No sound came from the microphone.'); return; }
      const reply = (await link.call('sim/listen', { pcm }, 45_000)) as { heard?: string };
      if (mine !== turn.mic) return;
      say(reply.heard ? `Heard: ${reply.heard}` : 'Heard no words. Press Mic and try again.');
    } catch (error) {
      if (mine === turn.mic) say(`Could not hear that: ${why(error)}`);
    } finally {
      micIdle();
      button('mic').disabled = !has('sim/listen');
    }
  };
  const micOn = async () => {
    const mine = (turn.mic += 1);
    speaker?.stopLines();
    show('mic', true, 'Mic…');
    let stream: MediaStream | null = null, context: AudioContext | null = null;
    const letGo = () => {
      stream?.getTracks().forEach((track) => track.stop());
      if (context && context.state !== 'closed') void context.close();
    };
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
      context = new AudioContext();
      await context.audioWorklet.addModule(TAP);
      await context.resume();
      if (mine !== turn.mic) { letGo(); return; }
      const parts: Float32Array[] = [];
      const rate = context.sampleRate;
      let length = 0;
      const tap = new AudioWorkletNode(context, 'mirror-tap');
      tap.port.onmessage = (event: MessageEvent<Float32Array>) => {
        parts.push(event.data);
        length += event.data.length;
        if (length >= MIC_MOST_S * rate && endMic) void micSend();
      };
      context.createMediaStreamSource(stream).connect(tap);
      tap.connect(context.destination); // (it writes nothing: connected so that it is run)
      endMic = async () => {
        tap.port.onmessage = null;
        letGo();
        return { parts, rate };
      };
      show('mic', true, 'Stop and send');
      say('Listening. Press again when you have finished.');
    } catch (error) {
      letGo();
      if (mine !== turn.mic) return;
      micDrop();
      say(`No microphone: ${why(error)}`);
    }
  };

  const pressed = (which: Which) => button(which).getAttribute('aria-pressed') === 'true';
  button('camera').onclick = () => { if (pressed('camera')) cameraOff(); else void cameraOn(); };
  button('speaker').onclick = () => { if (pressed('speaker')) { speakerOff(); say(''); } else speakerOn(); };
  button('mic').onclick = () => { if (endMic) void micSend(); else if (pressed('mic')) micDrop(); else void micOn(); };

  const services = () => {
    for (const [which, name] of [['mic', 'sim/listen'], ['speaker', 'sim/speech']] as const) {
      const there = has(name);
      button(which).disabled = !there;
      button(which).title = there ? '' : NEEDS_KEY;
    }
  };
  return {
    services,
    show(active: boolean) {
      panel.hidden = !active;
      if (active) { services(); return; }
      cameraOff();
      micDrop();
      speakerOff();
      say('');
    },
  };
}
