// WebCodecs timestamps are microseconds. Expire whole groups of pictures,
// never starting an exported movie with a frame that needs an older one.
// A minute's Record plus the keyframe group before it.
export const WINDOW_US = 65_000_000;
// About 60 s of a busy 720p room at 2.5 Mb/s plus AAC, with headroom.
export const BUDGET = 24_000_000;
type Sample = {timestamp: number; duration?: number | null; type: string; byteLength: number};
export class ReplayBuffer<V extends Sample, A extends Sample> {
  video: V[] = [];
  audio: A[] = [];
  bytes = 0;
  private latest = 0;

  expire(now: number) {
    // Audio and video callbacks can arrive seconds apart. A late callback
    // must never move the retention window backwards.
    this.latest = Math.max(this.latest,now);
    const cutoff = this.latest - WINDOW_US;
    // Remove matching audio before checking the budget again. Otherwise
    // one oversized audio packet can evict all the newer video groups.
    while (true) {
      while (this.video.length && (this.video[0].timestamp < cutoff || this.video[0].type !== 'key')) {
        this.bytes -= this.video.shift()!.byteLength;
      }
      // Keep pending AAC until we know which keyframe will open the movie.
      const start = this.video[0]?.timestamp ?? cutoff;
      while (this.audio.length && (this.audio[0].timestamp < start || (!this.video.length && this.bytes > BUDGET))) {
        this.bytes -= this.audio.shift()!.byteLength;
      }
      if (this.bytes <= BUDGET || !this.video.length) break;
      this.bytes -= this.video.shift()!.byteLength;
    }
  }

  pushVideo(frame: V) {
    this.video.push(frame);
    this.bytes += frame.byteLength;
    this.expire(frame.timestamp + (frame.duration ?? 0));
  }

  pushAudio(block: A) {
    this.audio.push(block);
    this.bytes += block.byteLength;
    this.expire(block.timestamp + (block.duration ?? 0));
  }

  clear() {
    this.video.length = this.audio.length = this.bytes = this.latest = 0;
  }
}

export const RATE = 48000;
// Mix both inputs on one monotonic clock. Samples never go to the speakers.
export class Mix {
  private lanes = { mic: new Float32Array(RATE*30), speaker: new Float32Array(RATE*30) };
  private end = { mic: 0, speaker: 0 };
  cursor = 0;

  append(source: keyof Mix['lanes'], values: Float32Array, rate: number, now: number) {
    const lane = this.lanes[source];
    if (!rate) { lane.fill(0); this.end[source] = 0; return; }
    if (rate < 3000 || rate > 384000 || !Number.isFinite(rate)) return;
    let start = Math.max(this.end[source],this.cursor,now);
    const count = Math.min(Math.floor(values.length * RATE/rate),this.cursor+lane.length-start);
    for (let i=0;i<count;i++) lane[start++ % lane.length] = values[Math.floor(i*rate/RATE)];
    this.end[source] = start;
  }

  take(count: number) {
    const out = new Float32Array(count);
    const { mic, speaker } = this.lanes;
    for (let i=0;i<count;i++) {
      const index = this.cursor++ % mic.length;
      out[i] = Math.max(-1,Math.min(1,mic[index]+speaker[index]));
      mic[index] = speaker[index] = 0;
    }
    return out;
  }
}

// A quiet room under a simulated room's clip, so the robot's lines don't drop into digital
// silence between them. Soft brown noise around -50 dBFS, faded in over half a second.
// Nothing tonal or rhythmic: it should read as air, not as a game's ambience.
const BROWN_RMS = 0.0575; // of the leaky integrator below fed with uniform noise in [-1, 1]
export class RoomTone {
  private y = 0;
  private n = 0;
  private level: number;
  private seed: number;
  constructor(level = 0.003, seed = 0x9e3779b9) {
    this.level = level;
    this.seed = seed;
  }
  private random() {
    this.seed = (Math.imul(this.seed, 1664525) + 1013904223) >>> 0;
    return this.seed / 2 ** 31 - 1;
  }
  /** Mix the tone into `samples` in place. */
  addTo(samples: Float32Array) {
    const scale = this.level / BROWN_RMS;
    for (let i = 0; i < samples.length; i++) {
      this.y = (this.y + 0.02 * this.random()) / 1.02;
      const fade = Math.min(1, this.n++ / (RATE / 2));
      samples[i] = Math.max(-1, Math.min(1, samples[i] + this.y * scale * fade));
    }
  }
}
