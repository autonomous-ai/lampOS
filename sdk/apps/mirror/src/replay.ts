// Record a clip of the room. Nothing is captured until the person presses
// ● Record or a moment's run plays. Pictures come from the just-rendered GPU
// frame, never from a screen capture, and stay in memory until the clip panel
// saves or shares them, or the person discards them.
import { FPS, ReplayClock } from './replay-clock.ts';
import { Mix, RATE, ReplayBuffer } from './replay-buffer.ts';
import { setReplaySink, type Source } from './replay-audio.ts';
import { HEIGHT, WIDTH } from './clip-card.ts';
import { addCue, type Cue, type Run, type Span } from './clip-pick.ts';
import type { Snapshot } from './clip-render.ts';
import { checklist, momentCaption, score, spokenWords, type Rule, type Status } from './moment-text.ts';
import type { Link } from './link.ts';

// Level 3.1 carries 720p at 30 fps, level 4.0 at 60.
const VIDEO = (fps: number): VideoEncoderConfig => ({
  codec: fps > FPS ? 'avc1.420028' : 'avc1.42001f', width: WIDTH, height: HEIGHT,
  bitrate: fps > FPS ? 4_000_000 : 2_500_000, framerate: fps, latencyMode: 'realtime', avc: { format: 'avc' },
});
const AUDIO: AudioEncoderConfig = {codec:'mp4a.40.2',sampleRate:RATE,numberOfChannels:1,bitrate:96000};
const now = () => Math.round(performance.now()*1000);
const AUDIBLE_STEP_US = 250_000;
export const RECORD_US = 60_000_000;
// Keep capturing briefly after a moment ends, so its clip holds the reaction.
const TAIL_US = 1_500_000;
type Stage = { scene?: string; moment?: string | null; run?: number; playing?: boolean; elapsed_s?: number; speed?: number;
  duration_s?: number; caption?: string; goals?: { say: string; status: Status }[] };
type Moment = { name: string; title?: string; lasts?: number; goals?: Rule[] };

export type Devices = Record<'camera' | Source,boolean>;
/** Where finished captures go: the panel for a Record, the offer for a moment's run. */
export type Clips = {
  show(snap: Snapshot, range: Span, run?: Run): void;
  /** `announce` false keeps the clip for the player's card without a toast (a newer run began). */
  offer(snap: Snapshot, run: Run, announce?: boolean): void;
  /** A new run or room: an earlier offer's toast should not cover it. */
  quiet?(): void;
};

// Room changes so far, so a late offer from an earlier room stays quiet.
let rooms = 0;
window.addEventListener('mirror:place', () => { rooms++; });

export function makeReplay(link: Link, devices: Devices, picture: HTMLImageElement, changed: () => void) {
  const movie = document.createElement('canvas');
  movie.width = WIDTH;
  movie.height = HEIGHT;
  const ctx = movie.getContext('2d', {alpha:false})!;
  const button = document.querySelector<HTMLButtonElement>('#record')!;
  // The simulator's colour-bar test card says "no camera here": leave it out of clips.
  const testCard = document.getElementById('camera-simulated');
  const ring = new ReplayBuffer<EncodedVideoChunk, EncodedAudioChunk>();
  let video: VideoEncoder | undefined, audio: AudioEncoder | undefined;
  let videoMeta: EncodedVideoChunkMetadata | undefined, audioMeta: EncodedAudioChunkMetadata | undefined;
  let timer = 0, epoch = 0, pace = new ReplayClock(), key = -Infinity, origin = 0;
  let cues: Cue[] = [], story = '';
  let ready = false, aac = false, sixty = false, failed = '';
  // When sound reached the recording: one time per audible quarter second at most.
  let audible: number[] = [];
  // The room's smoothed draw interval, measured even while nothing records.
  let lastDraw = 0, drawEvery = 0, warmed = false, fps = FPS;
  let syncSources: (() => void) | undefined;
  const stops: (()=>void)[] = [];
  let clips: Clips | undefined;
  // Why the encoder runs: a Record from `recording`, and/or a moment's run.
  let recording: number | undefined, ticking = 0, autoStop = 0;
  let current: Run | undefined, tail = 0;
  let runRooms = 0;
  const moments = new Map<string, Moment>();

  function label() {
    const available = ready && link.state.phase === 'open';
    button.disabled = !available && recording === undefined;
    if (recording !== undefined) {
      const s = Math.floor((now()-recording)/1e6);
      button.textContent = '■ Stop ' + Math.floor(s/60) + ':' + String(s%60).padStart(2,'0');
      button.title = 'Stop recording (R). It stops by itself at 1:00.';
      button.setAttribute('aria-pressed','true');
      return;
    }
    button.textContent = '● Record';
    button.removeAttribute('aria-pressed');
    button.title = failed || (!ready ? 'Recording needs WebCodecs and H.264 on localhost or HTTPS'
      : available ? 'Record a clip of the room, up to a minute (R)' : 'Recording starts once the robot is connected');
  }
  const capturing = () => recording !== undefined || (current !== undefined && current.end === undefined) || !!tail;

  /** Stop the encoders and forget every sample. */
  function stop() {
    ++epoch;
    syncSources = undefined;
    setReplaySink();
    for (const release of stops.splice(0)) release();
    clearInterval(timer);
    if (video?.state === 'configured') video.close();
    if (audio?.state === 'configured') audio.close();
    video = audio = videoMeta = audioMeta = undefined;
    ring.clear();
    cues = [];
    story = '';
    pace = new ReplayClock();
    key = -Infinity;
    audible = [];
    queueMicrotask(changed);
  }

  function sound(ticket: number) {
    const mix = new Mix();
    const clock = () => Math.max(0,Math.round((now()-origin)*RATE/1e6));
    const feed = (source:Source, samples:Float32Array, rate:number) => {
      if (ticket === epoch && devices[source]) mix.append(source,samples,rate,clock());
    };
    setReplaySink(feed);
    function read(source:Source,topic:string) {
      return link.subscribe(topic, msg => {
        const {audio: header,pcm_b64} = (msg ?? {}) as {audio?:{channels:number;sample_rate:number;sample_format:string};pcm_b64?:string};
        if (header?.sample_format !== 'S16LE' || !pcm_b64 || !(header.channels>=1 && header.channels<=8)) return;
        let bytes;
        try { bytes = atob(pcm_b64); } catch { return; }
        const samples = new Float32Array(Math.floor(bytes.length / (2*header.channels)));
        for (let i=0;i<samples.length;i++) {
          const j = i*2*header.channels;
          samples[i] = ((bytes.charCodeAt(j+1)<<24 | bytes.charCodeAt(j)<<16)>>16)/32768;
        }
        feed(source,samples,header.sample_rate);
      });
    }
    // Advertisements may arrive after serverInfo. Follow one declared stream
    // per input, and the person's device choices, without restarting the movie.
    if (link.info?.name !== 'simulated lamp-bridge') {
      const inputs = new Map<Source,{topic:string; release:()=>void}>();
      const follow = (source: Source, topic?: string) => {
        const current = inputs.get(source);
        const wanted = devices[source] ? topic : undefined;
        if (current?.topic === wanted) return;
        current?.release();
        inputs.delete(source);
        if (wanted) inputs.set(source,{topic:wanted,release:read(source,wanted)});
      };
      syncSources = () => {
        const topics = [...link.channels.values()].filter(c => c.schemaName?.endsWith('/Audio'))
          .map(c => c.topic).sort();
        follow('mic',topics.find(t => /(^|\/)mic(rophone)?\d*\/audio$/.test(t)));
        follow('speaker',topics.find(t => /(^|\/)speaker\d*\/play$/.test(t)));
      };
      syncSources();
      stops.push(() => { for (const input of inputs.values()) input.release(); });
    }
    audio = new AudioEncoder({
      output(chunk,meta) {
        if (ticket !== epoch) return;
        if (meta?.decoderConfig) audioMeta = meta;
        ring.pushAudio(chunk);
      },
      // Keep the pictures: the clip goes on without sound.
      error() { if (ticket === epoch) { aac = false; clearInterval(timer); setReplaySink(); audio = audioMeta = undefined; } },
    });
    audio.configure(AUDIO);
    const drain = () => {
      if (ticket !== epoch || !audio || audio.state !== 'configured') return;
      const end = clock();
      // Drain a delayed timer in small batches. Never send an unbounded burst to
      // the AAC encoder; after a very long stall, skip the silence it missed.
      if (end - mix.cursor > RATE * 30) mix.cursor = end - 1024;
      let budget = 6 - audio.encodeQueueSize;
      while (budget-- > 0 && mix.cursor + 1024 <= end) {
        const timestamp = origin + Math.round(1e6*mix.cursor/RATE);
        const samples = mix.take(1024);
        if (!(audible.length && timestamp - audible.at(-1)! < AUDIBLE_STEP_US) && samples.some(x => Math.abs(x) > 1e-3)) audible.push(timestamp);
        const block = new AudioData({format:'f32',sampleRate:RATE,numberOfFrames:1024,numberOfChannels:1,
          timestamp,data:samples});
        try { audio.encode(block); } finally { block.close(); }
      }
    };
    audio.ondequeue = drain;
    timer = window.setInterval(drain,40);
  }

  /** Start the encoders if they are not running yet. */
  function begin() {
    if (video || !ready || link.state.phase !== 'open' || document.hidden) return !!video;
    stop();
    failed = '';
    const ticket = epoch;
    origin = now();
    video = new VideoEncoder({
      output(chunk,meta) {
        if (ticket !== epoch) return;
        if (meta?.decoderConfig) videoMeta = meta;
        ring.pushVideo(chunk);
      },
      error(error) {
        if (ticket !== epoch) return;
        failed = 'Recording stopped: ' + error.message;
        recording = undefined; current = undefined; tail = 0;
        stop();
        label();
      },
    });
    // 60 fps where the room itself runs at its best at 60 Hz (Apple silicon), else 30.
    const stage = document.getElementById('stage');
    fps = sixty && stage?.dataset.quality === 'high' && drawEvery > 0 && drawEvery < 18_200 ? 60 : FPS;
    pace = new ReplayClock(fps);
    video.configure(VIDEO(fps));
    if (aac) sound(ticket);
    for (const [topic,who] of [['voice/said','robot'],['voice/heard','person']] as const) {
      stops.push(link.subscribe(topic, msg => {
        const text = (msg as {text?:string})?.text;
        if (typeof text === 'string' && text.trim()) addCue(cues, {t:now(),text:text.trim(),who}, topic === 'voice/heard');
      }));
    }
    queueMicrotask(changed);
    return true;
  }

  /** Wait for the last pictures, freeze them, and stop if nothing else needs the encoder. */
  async function finish(): Promise<Snapshot | undefined> {
    const ticket = epoch;
    await Promise.all([video?.flush(), audio?.flush()].map(p => p?.catch(() => {})));
    if (ticket !== epoch) return;
    const snap = snapshot();
    if (!capturing()) stop();
    return snap;
  }
  function snapshot(): Snapshot | undefined {
    ring.expire(now());
    if (!ring.video.length || !videoMeta) return;
    const first = ring.video[0].timestamp;
    const last = ring.video.at(-1)!;
    return {
      video: ring.video.slice(), audio: ring.audio.filter(c => c.timestamp >= first), videoMeta, audioMeta,
      span: {start:first,end:last.timestamp+(last.duration ?? 0)}, cues: cues.slice(), fps, audible: audible.filter(t => t >= first - AUDIBLE_STEP_US),
    };
  }

  function record() {
    if (recording !== undefined) { void end(); return; }
    if (!begin()) { label(); return; }
    recording = now();
    clearInterval(ticking);
    ticking = window.setInterval(label,250);
    autoStop = window.setTimeout(() => void end(), RECORD_US/1000);
    label();
  }
  async function end() {
    if (recording === undefined) return;
    const from = recording;
    recording = undefined;
    clearInterval(ticking);
    clearTimeout(autoStop);
    label();
    const until = now();
    const snap = await finish();
    if (!snap) {
      failed = 'Nothing was recorded: the room had not drawn yet. Try again.';
      label();
      return;
    }
    // The last picture holds until Stop, as it did on screen.
    snap.span.end = Math.max(snap.span.end, until);
    clips?.show(snap, {start: Math.max(snap.span.start,from), end: snap.span.end});
  }
  button.onclick = record;

  // Moment runs come from the simulator's stage, whichever page or CLI starts them.
  link.subscribe('sim/scene', msg => {
    const scene = msg as {name?: string; moments?: Moment[]};
    if (!Array.isArray(scene?.moments)) return;
    moments.clear();
    for (const m of scene.moments) if (m?.name) moments.set(`${scene.name}/${m.name}`, m);
  });
  link.subscribe('sim/stage', msg => follow(msg as Stage));
  function goals(run: Run, stage: Stage) {
    if (!Array.isArray(stage.goals)) return;
    const moment = moments.get(`${stage.scene}/${stage.moment}`);
    if (Array.isArray(moment?.goals)) {
      // The card, toast, video and share text all score the same visible goals.
      const result = score(checklist(moment.goals, stage.goals, moment.lasts ?? stage.duration_s ?? 0));
      run.total = result.total;
      run.met = result.met;
      return;
    }
    // Older simulators may supply only the stage results.
    run.total = stage.goals.length;
    run.met = stage.goals.filter(g => g?.status === 'met').length;
  }
  function follow(stage: Stage) {
    if (!stage || typeof stage !== 'object') return;
    const t = now();
    const id = stage.moment ? [stage.scene,stage.moment,stage.run].join('/') : '';
    if (current?.id === id) goals(current, stage);
    if (current && current.end === undefined && (current.id !== id || !stage.playing)) {
      const run = current;
      const startedIn = runRooms;
      run.end = t;
      clearTimeout(tail);
      tail = window.setTimeout(async () => {
        tail = 0;
        const snap = await finish();
        // Announce only in the room the run played in, and only if no newer run began.
        if (snap && run.end! > snap.span.start) clips?.offer(snap, run, current === run && rooms === startedIn);
      }, TAIL_US/1000);
    }
    if (id && stage.playing && current?.id !== id) {
      clips?.quiet?.();
      runRooms = rooms;
      const elapsed = Math.max(0,Number(stage.elapsed_s) || 0) / Math.max(.25,Number(stage.speed) || 1);
      const moment = stage.moment!;
      current = {id, title: moments.get(`${stage.scene}/${moment}`)?.title ?? moment.replace(/[-_]/g,' ').replace(/^./,c => c.toUpperCase()),
        start: t - Math.round(elapsed*1e6), met: 0, total: 0};
      goals(current, stage);
      begin();
    }
    // The moment's story, filtered as the player shows it, goes into the clip's captions.
    // After a new run has started its capture, so the run's opening line is kept.
    if (video && typeof stage.caption === 'string' && stage.caption !== story) {
      story = stage.caption;
      const line = momentCaption(story);
      const said = spokenWords(story);
      if (line) addCue(cues, said ? {t, text: line, who: 'person', said} : {t, text: line, who: 'story'});
    }
  }

  function frame(canvas:HTMLCanvasElement) {
    const time = now();
    const gap = time - lastDraw;
    lastDraw = time;
    if (gap > 0 && gap < 250_000) drawEvery = drawEvery ? drawEvery * .9 + gap * .1 : gap;
    if (video?.state !== 'configured' || !canvas.width || !canvas.height) return;
    const timing = pace.next(time,video.encodeQueueSize);
    if (!timing) return;
    const scale = Math.max(WIDTH/canvas.width,HEIGHT/canvas.height);
    const w = canvas.width*scale, h = canvas.height*scale;
    ctx.drawImage(canvas,(WIDTH-w)/2,(HEIGHT-h)/2,w,h);
    if (devices.camera && picture.complete && picture.naturalWidth && picture.dataset.stale === 'false' && testCard?.hidden !== false) {
      ctx.save();
      ctx.beginPath();
      ctx.roundRect(1024,26,224,168,16);
      ctx.clip();
      ctx.drawImage(picture,1024,26,224,168);
      ctx.restore();
    }
    const still = new VideoFrame(movie,timing);
    const keyFrame = timing.timestamp-key>=1e6;
    try { video.encode(still,{keyFrame}); } finally { still.close(); }
    if (keyFrame) key = timing.timestamp;
  }

  /** The connection or the page changed: a Record ends and opens its panel, a run is dropped. */
  function sync() {
    if (video && (link.state.phase !== 'open' || document.hidden)) {
      const wasRecording = recording !== undefined;
      current = undefined;
      clearTimeout(tail);
      tail = 0;
      if (wasRecording) void end(); else stop();
    }
    label();
  }
  document.addEventListener('visibilitychange',sync);
  window.addEventListener('pagehide',() => { recording = undefined; stop(); });
  // Starting a hardware encoder can take seconds the first time. Do it once,
  // on one blank picture, before the person presses Record. Nothing of the room is used.
  function warm() {
    if (warmed || !ready || document.hidden || video) return;
    warmed = true;
    const blank = document.createElement('canvas');
    blank.width = WIDTH;
    blank.height = HEIGHT;
    blank.getContext('2d')!.fillRect(0,0,WIDTH,HEIGHT);
    const encoder = new VideoEncoder({output() {}, error() {}});
    try {
      encoder.configure(VIDEO(sixty ? 60 : FPS));
      const picture = new VideoFrame(blank,{timestamp:0});
      try { encoder.encode(picture,{keyFrame:true}); } finally { picture.close(); }
      void encoder.flush().catch(() => {}).finally(() => { if (encoder.state !== 'closed') encoder.close(); });
    } catch { if (encoder.state !== 'closed') encoder.close(); }
  }
  if (typeof VideoEncoder !== 'undefined') void Promise.all([
    VideoEncoder.isConfigSupported(VIDEO(FPS)),
    VideoEncoder.isConfigSupported(VIDEO(60)).catch(()=>undefined),
    typeof AudioEncoder === 'undefined' ? undefined : AudioEncoder.isConfigSupported(AUDIO).catch(()=>undefined),
  ]).then(([v,v60,a])=>{
    ready=!!v.supported; sixty=!!v60?.supported; aac=!!a?.supported; label();
    // At the first quiet moment: it runs beside the room without holding up its drawing.
    if (window.requestIdleCallback) window.requestIdleCallback(warm, {timeout:1500}); else window.setTimeout(warm, 500);
  }).catch(()=>label());
  label();
  return {
    frame, restart: sync, channels: () => syncSources?.(), devices: () => syncSources?.(),
    active: () => video?.state === 'configured', recording: () => recording !== undefined, fps: () => fps,
    connect: (target: Clips) => { clips = target; },
  };
}
