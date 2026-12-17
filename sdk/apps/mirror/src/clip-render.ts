// Pack replay samples into MP4s. The preview copies the encoded samples as they
// are. A saved clip decodes its range once, draws the title card, captions and
// mark on each picture and encodes it again, so trimming is frame-accurate.
import { ArrayBufferTarget, Muxer } from 'mp4-muxer';
import { HEIGHT, WIDTH } from './clip-card.ts';
import { RATE } from './replay-buffer.ts';
import { FPS } from './replay-clock.ts';
import type { Cue, Span } from './clip-pick.ts';

export type Snapshot = {
  video: EncodedVideoChunk[]; audio: EncodedAudioChunk[];
  videoMeta: EncodedVideoChunkMetadata; audioMeta?: EncodedAudioChunkMetadata;
  span: Span; cues: Cue[];
  /** The frame rate the clip was recorded at, and is saved at. */
  fps?: number;
  /** When sound reached the recording (µs, at most one per quarter second). Empty: none did. */
  audible?: number[];
};

// In Chrome on a Mac, 'quality' without a hardware preference picked a software
// encoder about eight times slower than the hardware one. Ask for hardware first,
// then fall back to the realtime encoder the live replay already uses.
type Size = [number, number];
const base = (fps: number, [width, height]: Size): VideoEncoderConfig => ({
  codec: fps > FPS ? 'avc1.420028' : 'avc1.42001f', width, height,
  bitrate: fps > FPS ? 6_000_000 : 4_000_000, framerate: fps, avc: { format: 'avc' },
});
export const encoders = (fps = FPS, size: Size = [WIDTH, HEIGHT]): VideoEncoderConfig[] => [
  { ...base(fps, size), latencyMode: 'quality', hardwareAcceleration: 'prefer-hardware' },
  { ...base(fps, size), latencyMode: 'realtime' },
];

function muxer(target: ArrayBufferTarget, audio: boolean, fps = FPS, [width, height]: Size = [WIDTH, HEIGHT]) {
  // Both tracks share the replay clock: offset them together to keep their sync.
  return new Muxer({
    target, fastStart: 'in-memory', firstTimestampBehavior: 'cross-track-offset',
    video: { codec: 'avc', width, height, frameRate: fps },
    audio: audio ? { codec: 'aac', numberOfChannels: 1, sampleRate: RATE } : undefined,
  });
}

function addAudio(mux: Muxer<ArrayBufferTarget>, snap: Snapshot, from: number, to: number) {
  if (!snap.audioMeta) return;
  let first = true, previous = -Infinity;
  for (const chunk of snap.audio) {
    // A flush can repeat the last AAC packet. The muxer needs rising times.
    if (chunk.timestamp < from || chunk.timestamp >= to || chunk.timestamp <= previous) continue;
    mux.addAudioChunk(chunk, first ? snap.audioMeta : undefined, chunk.timestamp - from);
    previous = chunk.timestamp;
    first = false;
  }
}

const hasAudio = (snap: Snapshot, from: number, to: number) =>
  !!snap.audioMeta && snap.audio.some(c => c.timestamp >= from && c.timestamp < to);
const endOf = (chunk: EncodedVideoChunk) => chunk.timestamp + (chunk.duration ?? 0);

/** Copy samples from the keyframe at or before `range.start` to `range.end`, unchanged. */
export function copyRange(snap: Snapshot, range: Span = snap.span) {
  let first = 0;
  snap.video.forEach((chunk, i) => { if (chunk.type === 'key' && chunk.timestamp <= range.start) first = i; });
  const frames = snap.video.slice(first).filter(c => c.timestamp < range.end);
  const from = frames[0].timestamp, to = endOf(frames.at(-1)!);
  const target = new ArrayBufferTarget();
  const mux = muxer(target, hasAudio(snap, from, to), snap.fps);
  frames.forEach((chunk, i) => mux.addVideoChunk(chunk, i ? undefined : snap.videoMeta, chunk.timestamp - from));
  addAudio(mux, snap, from, to);
  mux.finalize();
  return new Blob([target.buffer], { type: 'video/mp4' });
}

const abortError = () => new DOMException('The clip was replaced', 'AbortError');

/** Re-encode `range` at a steady frame rate. `draw` paints each finished picture from the
    newest captured one (a 1280×720 canvas) and the second into the clip, so a stall in
    the room holds its picture while the card still moves. `config` sets the output size. */
export async function renderRange(snap: Snapshot, range: Span,
  draw: (ctx: CanvasRenderingContext2D, picture: HTMLCanvasElement, t: number) => void,
  progress: (done: number) => void, signal: AbortSignal, config = encoders(snap.fps)[0]) {
  let key = 0, last = -1;
  snap.video.forEach((chunk, i) => {
    if (chunk.type === 'key' && chunk.timestamp <= range.start) key = i;
    if (chunk.timestamp < range.end) last = i;
  });
  if (last < key) throw new Error('Nothing in this range');
  const fps = snap.fps ?? FPS;
  const step = 1e6 / fps;
  const total = Math.max(1, Math.round((range.end - range.start) / step));
  const size: Size = [config.width, config.height];
  const canvas = document.createElement('canvas');
  [canvas.width, canvas.height] = size;
  const ctx = canvas.getContext('2d', { alpha: false })!;
  // The newest captured picture, decoded once. A held picture is copied from
  // here, not read from the decoder again for every output frame.
  const still = document.createElement('canvas');
  still.width = WIDTH;
  still.height = HEIGHT;
  const stillCtx = still.getContext('2d', { alpha: false })!;
  const target = new ArrayBufferTarget();
  const mux = muxer(target, hasAudio(snap, range.start, range.end), fps, size);
  let failure: unknown, tick = 0, latest = false;
  const decoded: VideoFrame[] = [];
  const encoder = new VideoEncoder({
    output: (chunk, meta) => { if (!failure) mux.addVideoChunk(chunk, meta); },
    error: error => { failure ??= error; },
  });
  encoder.configure(config);
  const decoder = new VideoDecoder({
    output: frame => { if (failure || signal.aborted || frame.timestamp >= range.end) frame.close(); else decoded.push(frame); },
    error: error => { failure ??= error; },
  });
  // Wake when either queue moves, or after a short while in case neither reports.
  const settle = () => new Promise<void>(resolve => {
    const done = () => {
      clearTimeout(timer);
      decoder.removeEventListener('dequeue', done);
      encoder.removeEventListener('dequeue', done);
      resolve();
    };
    const timer = setTimeout(done, 30);
    decoder.addEventListener('dequeue', done);
    encoder.addEventListener('dequeue', done);
  });
  const check = () => {
    if (signal.aborted) throw abortError();
    if (failure) throw failure;
  };
  async function emit() {
    // Bound the queue: a slower computer takes longer, never more memory.
    while (encoder.encodeQueueSize > 4) { check(); await settle(); }
    // Let the preview and the page breathe between pictures.
    if (tick % 4 === 3) await new Promise(resolve => setTimeout(resolve));
    check();
    const stamp = Math.round(tick * step);
    draw(ctx, still, stamp / 1e6);
    const picture = new VideoFrame(canvas, { timestamp: stamp, duration: Math.round(step) });
    // A keyframe every two seconds keeps scrubbing in players responsive.
    try { encoder.encode(picture, { keyFrame: tick % (2 * fps) === 0 }); } finally { picture.close(); }
    progress(++tick / total);
  }
  async function pump(final: boolean) {
    while (decoded.length) {
      const frame = decoded.shift()!;
      // Until the clip starts, only the newest picture matters.
      try {
        if (latest && frame.timestamp > range.start) {
          while (tick < total && range.start + tick * step < frame.timestamp) await emit();
        }
        stillCtx.drawImage(frame, 0, 0, WIDTH, HEIGHT);
        latest = true;
      } finally { frame.close(); }
    }
    if (final && latest) while (tick < total) await emit();
  }
  try {
    decoder.configure(snap.videoMeta.decoderConfig!);
    for (let i = key; i <= last; i++) {
      while (decoder.decodeQueueSize > 4) { check(); await settle(); await pump(false); }
      check();
      decoder.decode(snap.video[i]);
      await pump(false);
    }
    await decoder.flush();
    await pump(true);
    await encoder.flush();
    check();
    if (!tick) throw new Error('No pictures decoded');
    addAudio(mux, snap, range.start, range.end);
    mux.finalize();
    return new Blob([target.buffer], { type: 'video/mp4' });
  } finally {
    for (const frame of decoded.splice(0)) frame.close();
    if (decoder.state !== 'closed') decoder.close();
    if (encoder.state !== 'closed') encoder.close();
  }
}
