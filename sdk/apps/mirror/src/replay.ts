// Draw from the just-rendered GPU frame, never from a screen capture. Only the
// local Download/Share actions pack samples into a movie.
import { ArrayBufferTarget, Muxer } from 'mp4-muxer';
import { Mix, RATE, ReplayBuffer } from './replay-buffer.ts';
import { setReplaySink, type Source } from './replay-audio.ts';
import type { Link } from './link.ts';

const WIDTH = 1280, HEIGHT = 720, FPS = 15;
const VIDEO: VideoEncoderConfig = {
  codec: 'avc1.42001f', width: WIDTH, height: HEIGHT, bitrate: 2_500_000, framerate: FPS,
  latencyMode: 'realtime', avc: { format: 'avc' },
};
const AUDIO: AudioEncoderConfig = {codec:'mp4a.40.2',sampleRate:RATE,numberOfChannels:1,bitrate:96000};
const now = () => Math.round(performance.now()*1000);
const save = (data:Blob, name:string) => {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(data);
  a.download = name;
  a.click();
  window.setTimeout(() => URL.revokeObjectURL(a.href), 60_000);
};

export type Devices = Record<'camera' | Source,boolean>;

export function makeReplay(link: Link, devices: Devices, picture: HTMLImageElement, changed: () => void) {
  const movie = document.createElement('canvas');
  movie.width = WIDTH;
  movie.height = HEIGHT;
  const ctx = movie.getContext('2d', {alpha:false})!;
  const download = document.querySelector<HTMLButtonElement>('#download')!;
  const share = document.querySelector<HTMLButtonElement>('#share')!;
  const status = document.getElementById('buffer')!;
  const name = document.getElementById('lamp-name')!;
  const ring = new ReplayBuffer<EncodedVideoChunk, EncodedAudioChunk>();
  let video: VideoEncoder | undefined, audio: AudioEncoder | undefined;
  let videoMeta: EncodedVideoChunkMetadata | undefined, audioMeta: EncodedAudioChunkMetadata | undefined;
  let timer = 0, epoch = 0, last = -Infinity, key = -Infinity, origin = 0;
  let words = '', spoken = 0;
  let ready = false, aac = false;
  const stops: (()=>void)[] = [];

  function report(note: string, available = false) {
    download.disabled = share.disabled = !available;
    status.textContent = note;
    download.title = share.title = note;
  }
  function stop() {
    ++epoch;
    setReplaySink();
    for (const release of stops.splice(0)) release();
    clearInterval(timer);
    if (video?.state === 'configured') video.close();
    if (audio?.state === 'configured') audio.close();
    video = audio = videoMeta = audioMeta = undefined;
    ring.clear();
    ctx.clearRect(0,0,WIDTH,HEIGHT);
    words = '';
    last = key = -Infinity;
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
      if (!devices[source]) return;
      stops.push(link.subscribe(topic, msg => {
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
      }));
    }
    if (link.info?.name !== 'simulated lamp-bridge') {
      read('mic','mic1/audio');
      read('speaker','speaker1/play');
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
    timer = window.setInterval(() => {
      if (!audio || audio.state !== 'configured' || audio.encodeQueueSize>5) return;
      const end = clock();
      if (end - mix.cursor > RATE) { restart(); return; }
      while (mix.cursor + 1024 <= end) {
        const timestamp = origin + Math.round(1e6*mix.cursor/RATE);
        const block = new AudioData({format:'f32',sampleRate:RATE,numberOfFrames:1024,numberOfChannels:1,
          timestamp,data:mix.take(1024)});
        try { audio.encode(block); } finally { block.close(); }
      }
    },40);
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
        if (first && videoMeta && ring.video.length > 1) {
          const length = Math.ceil((chunk.timestamp-first.timestamp)/1e6);
          report('Last '+length+' s in memory'+(audio ? '' : ' · silent'), true);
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
    if (video?.state !== 'configured' || video.encodeQueueSize>2 || time-last<1e6/FPS || !canvas.width || !canvas.height) return;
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
    ctx.shadowColor = '#000a';
    ctx.shadowBlur = 7;
    ctx.textAlign = 'left';
    ctx.fillStyle = 'white';
    ctx.font = '600 28px system-ui';
    ctx.fillText(name.textContent || 'Robot',32,52,880);
    ctx.font = '600 20px system-ui';
    ctx.fillText('PhysicalAI',32,688);
    ctx.shadowBlur = 0;
    if (words && time-spoken<4_800_000) {
      ctx.font = '500 30px system-ui';
      ctx.textAlign = 'center';
      const width = Math.min(960,ctx.measureText(words).width+44);
      ctx.fillStyle = '#111820cd';
      ctx.beginPath(); ctx.roundRect((WIDTH-width)/2,608,width,64,18); ctx.fill();
      ctx.fillStyle = '#fff4de';
      ctx.fillText(words,WIDTH/2,650,width-36);
    }
    const sample = new VideoFrame(movie,{timestamp:time,duration:Math.round(1e6/FPS)});
    const keyFrame = time-key>=1e6;
    try { video.encode(sample,{keyFrame}); } finally { sample.close(); }
    if (keyFrame) key = time;
    last = time;
  }
  function exportClip(post:boolean) {
    ring.expire(now());
    if (ring.video.length<2 || !videoMeta) { report('Waiting for a fresh frame'); return; }
    const first = ring.video[0].timestamp;
    const end = ring.video.at(-1)!.timestamp;
    const blocks = ring.audio.filter(c=>c.timestamp>=first && c.timestamp<=end);
    const withAudio = blocks.length>0 && !!audioMeta;
    const target = new ArrayBufferTarget();
    const mux = new Muxer({target,fastStart:'in-memory',video:{codec:'avc',width:WIDTH,height:HEIGHT},
      audio:withAudio ? {codec:'aac',numberOfChannels:1,sampleRate:RATE} : undefined});
    ring.video.forEach((chunk,i)=>mux.addVideoChunk(chunk,i===0 ? videoMeta : undefined,chunk.timestamp-first));
    if (withAudio) blocks.forEach((chunk,i)=>mux.addAudioChunk(chunk,i===0 ? audioMeta : undefined,chunk.timestamp-blocks[0].timestamp));
    mux.finalize();
    save(new Blob([target.buffer],{type:'video/mp4'}),'physicalai-replay.mp4');
    if (post) {
      const url = new URL('https://x.com/intent/post');
      url.searchParams.set('text','I taught '+name.textContent+' a trick with PhysicalAI! #LampHackathon');
      window.open(url,'_blank','noopener,noreferrer');
    }
  }
  download.onclick = () => exportClip(false);
  share.onclick = () => exportClip(true);
  document.addEventListener('visibilitychange',restart);
  window.addEventListener('pagehide',stop);
  if (typeof VideoEncoder !== 'undefined') void Promise.all([
    VideoEncoder.isConfigSupported(VIDEO),
    typeof AudioEncoder === 'undefined' ? undefined : AudioEncoder.isConfigSupported(AUDIO).catch(()=>undefined),
  ]).then(([v,a])=>{ ready=!!v.supported; aac=!!a?.supported; restart(); }).catch(()=>report('MP4 unavailable'));
  restart();
  return {frame,restart,active:()=>video?.state==='configured'};
}
