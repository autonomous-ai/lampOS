// Draw from the just-rendered GPU frame, never from a screen capture. Only the
// local Download/Share actions pack samples into a movie.
import { ArrayBufferTarget, Muxer } from 'mp4-muxer';
import { FPS, ReplayClock } from './replay-clock.ts';
import { Mix, RATE, ReplayBuffer } from './replay-buffer.ts';
import { setReplaySink, type Source } from './replay-audio.ts';
import type { Link } from './link.ts';

const WIDTH = 1280, HEIGHT = 720;
const VIDEO: VideoEncoderConfig = {
  codec: 'avc1.42001f', width: WIDTH, height: HEIGHT, bitrate: 2_500_000, framerate: FPS,
  latencyMode: 'realtime', avc: { format: 'avc' },
};
const AUDIO: AudioEncoderConfig = {codec:'mp4a.40.2',sampleRate:RATE,numberOfChannels:1,bitrate:96000};
const now = () => Math.round(performance.now()*1000);
let pendingURL = '';
const save = (data:Blob, name:string) => {
  if (pendingURL) URL.revokeObjectURL(pendingURL);
  const a = document.createElement('a');
  const url = URL.createObjectURL(data);
  a.href = pendingURL = url;
  a.download = name;
  a.click();
  window.setTimeout(() => {
    if (pendingURL !== url) return;
    URL.revokeObjectURL(url);
    pendingURL = '';
  }, 10_000);
};

export type Devices = Record<'camera' | Source,boolean>;

export function makeReplay(link: Link, devices: Devices, picture: HTMLImageElement, changed: () => void) {
  const movie = document.createElement('canvas');
  movie.width = WIDTH;
  movie.height = HEIGHT;
  const ctx = movie.getContext('2d', {alpha:false})!;
  const download = document.querySelector<HTMLButtonElement>('#download')!;
  const seconds = document.getElementById('replay-seconds')!;
  const share = document.querySelector<HTMLButtonElement>('#share')!;
  const status = document.getElementById('buffer')!;
  const name = document.getElementById('lamp-name')!;
  // Rasterize the two text shadows only when the display name changes.
  const labels = document.createElement('canvas');
  labels.width = 924;
  labels.height = 128;
  const ink = labels.getContext('2d')!;
  let label = '';
  function branding() {
    const current = name.textContent || 'Robot';
    if (current !== label) {
      label = current;
      ink.clearRect(0,0,labels.width,labels.height);
      ink.shadowColor = '#000a';
      ink.shadowBlur = 7;
      ink.fillStyle = 'white';
      ink.font = '600 28px system-ui';
      ink.fillText(current,20,44,880);
      ink.font = '600 20px system-ui';
      ink.fillText('PhysicalAI',20,104);
    }
    ctx.drawImage(labels,0,0,924,68,12,8,924,68);
    ctx.drawImage(labels,0,68,160,60,12,652,160,60);
  }
  const ring = new ReplayBuffer<EncodedVideoChunk, EncodedAudioChunk>();
  let video: VideoEncoder | undefined, audio: AudioEncoder | undefined;
  let videoMeta: EncodedVideoChunkMetadata | undefined, audioMeta: EncodedAudioChunkMetadata | undefined;
  let timer = 0, epoch = 0, pace = new ReplayClock(), key = -Infinity, origin = 0;
  let words = '', spoken = 0;
  let errorUntil = 0;
  let ready = false, aac = false;
  let syncSources: (() => void) | undefined;
  const stops: (()=>void)[] = [];

  function report(note: string, available = false, length = 0) {
    if (available && now() < errorUntil) return;
    if (status.textContent === note && download.disabled === !available) return;
    download.disabled = share.disabled = !available;
    status.textContent = note;
    seconds.textContent = length ? length+' s' : '';
    download.title = note;
    share.title = available ? 'Download MP4 and open an X draft. Attach the file yourself.' : note;
  }
  function stop() {
    ++epoch;
    errorUntil = 0;
    syncSources = undefined;
    setReplaySink();
    for (const release of stops.splice(0)) release();
    clearInterval(timer);
    if (video?.state === 'configured') video.close();
    if (audio?.state === 'configured') audio.close();
    video = audio = videoMeta = audioMeta = undefined;
    ring.clear();
    ctx.clearRect(0,0,WIDTH,HEIGHT);
    words = '';
    pace = new ReplayClock();
    key = -Infinity;
    report('Replay waiting');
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
    // per input without restarting the movie when unrelated topics change.
    if (link.info?.name !== 'simulated lamp-bridge') {
      const inputs = new Map<Source,{topic:string; release:()=>void}>();
      const follow = (source: Source, topic?: string) => {
        const current = inputs.get(source);
        if (!devices[source] || current?.topic === topic) return;
        current?.release();
        inputs.delete(source);
        if (topic) inputs.set(source,{topic,release:read(source,topic)});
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
      error() { if (ticket === epoch) { aac = false; restart(); } },
    });
    audio.configure(AUDIO);
    const drain = () => {
      if (ticket !== epoch || !audio || audio.state !== 'configured') return;
      const end = clock();
      // Drain a delayed timer in small batches. Never erase the video for a
      // busy main thread or send an unbounded burst to the AAC encoder.
      if (end - mix.cursor > RATE * 30) { restart(); return; }
      let budget = 6 - audio.encodeQueueSize;
      while (budget-- > 0 && mix.cursor + 1024 <= end) {
        const timestamp = origin + Math.round(1e6*mix.cursor/RATE);
        const block = new AudioData({format:'f32',sampleRate:RATE,numberOfFrames:1024,numberOfChannels:1,
          timestamp,data:mix.take(1024)});
        try { audio.encode(block); } finally { block.close(); }
      }
    };
    audio.ondequeue = drain;
    timer = window.setInterval(drain,40);
  }

  function restart() {
    stop();
    if (!ready) { report('Replay needs WebCodecs and H.264 on localhost or HTTPS'); return; }
    if (link.state.phase !== 'open' || document.hidden) return;
    const ticket = epoch;
    origin = now();
    video = new VideoEncoder({
      output(chunk,meta) {
        if (ticket !== epoch) return;
        if (meta?.decoderConfig) videoMeta = meta;
        ring.pushVideo(chunk);
        const first = ring.video[0];
        if (!first || !videoMeta || ring.video.length < 2) {
          report('Waiting for a fresh frame');
        } else {
          const length = Math.ceil((chunk.timestamp-first.timestamp)/1e6);
          report('Last '+length+' s in memory'+(audio ? '' : ' · silent'), true, length);
        }
      },
      error(error) { if (ticket === epoch) { stop(); report(error.message); } },
    });
    video.configure(VIDEO);
    if (aac && (devices.mic || devices.speaker)) sound(ticket);
    stops.push(link.subscribe('voice/said', msg => {
      const line = (msg as {text?:string})?.text;
      if (typeof line === 'string') { words = line; spoken = now(); }
    }));
  }
  function frame(canvas:HTMLCanvasElement) {
    const time = now();
    if (video?.state !== 'configured' || !canvas.width || !canvas.height) return;
    const timing = pace.next(time,video.encodeQueueSize);
    if (!timing) return;
    const scale = Math.max(WIDTH/canvas.width,HEIGHT/canvas.height);
    const w = canvas.width*scale, h = canvas.height*scale;
    ctx.drawImage(canvas,(WIDTH-w)/2,(HEIGHT-h)/2,w,h);
    if (devices.camera && picture.complete && picture.naturalWidth && picture.dataset.stale === 'false') {
      ctx.save();
      ctx.beginPath();
      ctx.roundRect(1024,26,224,168,16);
      ctx.clip();
      ctx.drawImage(picture,1024,26,224,168);
      ctx.restore();
    }
    branding();
    if (words && time-spoken<4_800_000) {
      ctx.font = '500 30px system-ui';
      ctx.textAlign = 'center';
      const width = Math.min(960,ctx.measureText(words).width+44);
      ctx.fillStyle = '#111820cd';
      ctx.beginPath(); ctx.roundRect((WIDTH-width)/2,608,width,64,18); ctx.fill();
      ctx.fillStyle = '#fff4de';
      ctx.fillText(words,WIDTH/2,650,width-36);
    }
    const sample = new VideoFrame(movie,timing);
    const keyFrame = timing.timestamp-key>=1e6;
    try { video.encode(sample,{keyFrame}); } finally { sample.close(); }
    if (keyFrame) key = timing.timestamp;
  }
  function exportClip(post:boolean) {
    ring.expire(now());
    if (ring.video.length<2 || !videoMeta) { report('Waiting for a fresh frame'); return; }
    const first = ring.video[0].timestamp;
    const last = ring.video.at(-1)!;
    const end = last.timestamp + (last.duration ?? 0);
    const blocks = ring.audio.filter(c=>c.timestamp>=first && c.timestamp<end);
    const withAudio = blocks.length>0 && !!audioMeta;
    const target = new ArrayBufferTarget();
    // Known sample counts let the muxer reserve its index and write directly
    // into the target without buffering a second copy of every sample.
    const fastStart = {expectedVideoChunks:ring.video.length,expectedAudioChunks:blocks.length};
    // Submit video first. Both tracks use the opening keyframe as zero,
    // preserving the AAC packet's offset instead of moving its cue earlier.
    const mux = new Muxer({target,fastStart,firstTimestampBehavior:'cross-track-offset',
      video:{codec:'avc',width:WIDTH,height:HEIGHT},
      audio:withAudio ? {codec:'aac',numberOfChannels:1,sampleRate:RATE} : undefined});
    ring.video.forEach((chunk,i)=>mux.addVideoChunk(chunk,i===0 ? videoMeta : undefined,chunk.timestamp-first));
    if (withAudio) blocks.forEach((chunk,i)=>mux.addAudioChunk(chunk,i===0 ? audioMeta : undefined,chunk.timestamp-first));
    mux.finalize();
    save(new Blob([target.buffer],{type:'video/mp4'}),'physicalai-replay.mp4');
    if (post) {
      const url = new URL('https://x.com/intent/post');
      url.searchParams.set('text','I taught '+name.textContent+' a trick with PhysicalAI! #LampHackathon');
      window.open(url,'_blank','noopener,noreferrer');
    }
  }
  function attempt(post: boolean) {
    errorUntil = 0;
    try { exportClip(post); }
    catch {
      report('Could not save the MP4. Try again.',true);
      errorUntil = now() + 3e6;
    }
  }
  download.onclick = () => attempt(false);
  share.onclick = () => attempt(true);
  document.addEventListener('visibilitychange',restart);
  window.addEventListener('pagehide',stop);
  if (typeof VideoEncoder !== 'undefined') void Promise.all([
    VideoEncoder.isConfigSupported(VIDEO),
    typeof AudioEncoder === 'undefined' ? undefined : AudioEncoder.isConfigSupported(AUDIO).catch(()=>undefined),
  ]).then(([v,a])=>{ ready=!!v.supported; aac=!!a?.supported; restart(); }).catch(()=>report('MP4 unavailable'));
  restart();
  return {frame,restart,channels:()=>syncSources?.(),active:()=>video?.state==='configured'};
}
