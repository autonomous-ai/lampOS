// Listen: the lamp's sound played on this computer. A sound topic on the bus (mic1/audio, mic2/audio: lamp_msgs/Audio,
// `json+pcm`, 20 ms blocks) comes from lamp-bridge as {"audio": <the block's header>, "pcm_b64": <its samples>}: the
// header is {sample_rate, channels, sample_format: "S16LE", sequence}, and the samples are signed 16-bit, low byte
// first, the channels interleaved.
//
// Player plays one stream: each block right after the one before, a little behind the lamp (LEAD), so that no two
// blocks ever sound at once. Its line never runs more than MOST_AHEAD ahead: blocks that bunch up past it (a slow
// network, a page in the background) cancel what is queued and the newest starts the line again, so what is heard
// stays near the lamp's now. A line that ran dry starts again LEAD ahead.
//
// Listening is the Listen button: it starts and stops the sound and reads one stream at a time. A browser lets a page
// make sound only after a press, and starting it can take a while: a Stop (or a new start) pressed meanwhile wins, and
// the start that was waited on then does nothing at all. Another stream, or a lost link, forgets the last one: its
// queued sound, its sequence and its loudness.

export type AudioHeader = { sample_rate: number; channels: number; sample_format: string; sequence: number };

/** How far behind the lamp the sound is played, in seconds: room for the network's unevenness. */
export const LEAD = 0.15;
/** The most sound queued ahead of now, in seconds; past it, the queue is cancelled and the newest block starts it again. */
export const MOST_AHEAD = 0.6;
/** No block for this long (ms), and the stream is quiet: its loudness is not shown. */
export const QUIET_MS = 400;

type Queued = { source: AudioBufferSourceNode; end: number };

export class Player {
  /** This stream's blocks played, blocks its sequence says never came, and blocks cancelled to catch up. */
  blocks = 0;
  lost = 0;
  cancelled = 0;
  /** The last block's header, or null before this stream's first. */
  header: AudioHeader | null = null;
  private level = 0;
  private heardAt = 0;
  private context: BaseAudioContext | null = null;
  private gain: GainNode | null = null;
  private next = 0;
  private queued: Queued[] = [];
  private volume = 0.8;
  private makeContext: () => BaseAudioContext;

  /** `makeContext`: where the sound goes, a new AudioContext unless told (a test renders into an OfflineAudioContext). */
  constructor(makeContext?: () => BaseAudioContext) {
    this.makeContext = makeContext ?? (() => new AudioContext({ latencyHint: 'interactive' }));
  }

  get playing(): boolean {
    return this.context !== null;
  }

  /** Blocks queued and not yet over. */
  get pending(): number {
    return this.queued.length;
  }

  /** Sound on, from a press (the browser's rule). True once it is on; false if stop() came while the browser was
      starting it. A start that fails throws, and leaves nothing open. */
  async start(): Promise<boolean> {
    if (this.context) return true;
    const context = this.makeContext();
    const gain = context.createGain();
    gain.gain.value = this.volume;
    gain.connect(context.destination);
    this.context = context;
    this.gain = gain;
    this.forget();
    try {
      // (only a live context is resumed and closed: an offline one renders when it is told to)
      if (isLive(context)) await context.resume();
    } catch (error) {
      if (this.context === context) this.stop();
      throw error;
    }
    return this.context === context;
  }

  /** Sound off: what is queued is cancelled and the device let go. */
  stop(): void {
    const context = this.context;
    this.context = null;
    this.gain = null;
    this.cancel();
    this.forget();
    if (context && isLive(context)) void context.close().catch(() => undefined);
  }

  /** Another stream from now on: the last one's queued sound is cancelled and what was known of it forgotten. */
  restart(): void {
    this.cancel();
    this.forget();
  }

  setVolume(volume: number): void {
    this.volume = Math.min(1, Math.max(0, volume));
    if (this.gain) this.gain.gain.value = this.volume;
  }

  /** The stream's loudness now (RMS, 0 to 1): none once it has been quiet for QUIET_MS. */
  levelAt(nowMs = performance.now()): number {
    return this.heardAt && nowMs - this.heardAt < QUIET_MS ? this.level : 0;
  }

  /** Seconds since this stream's last block; Infinity before its first. */
  quietFor(nowMs = performance.now()): number {
    return this.heardAt ? (nowMs - this.heardAt) / 1000 : Infinity;
  }

  /** One block, as lamp-bridge sends it. Anything that is not a block of S16LE samples is passed over. */
  push(message: unknown, nowMs = performance.now()): void {
    const block = message as { audio?: Partial<AudioHeader>; pcm_b64?: unknown };
    const header = block?.audio;
    if (!header || typeof block.pcm_b64 !== 'string') return;
    const rate = Number(header.sample_rate), channels = Number(header.channels) || 1;
    if (!(rate >= 3000 && rate <= 384000) || channels < 1 || channels > 8 || (header.sample_format && header.sample_format !== 'S16LE')) return;
    const sequence = Number(header.sequence) || 0;
    const was = this.header;
    if (was && (was.sample_rate !== rate || was.channels !== channels)) this.restart();
    else if (was) {
      // (a step back is the stream started again, by its owner: nothing was lost)
      const step = sequence - was.sequence;
      if (step > 1) this.lost += step - 1;
    }
    this.header = { sample_rate: rate, channels, sample_format: 'S16LE', sequence };
    const bytes = decode(block.pcm_b64);
    const frames = Math.floor(bytes.length / 2 / channels);
    if (frames === 0) return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const context = this.context;
    const buffer = context ? context.createBuffer(channels, frames, rate) : null;
    let sum = 0;
    for (let c = 0; c < channels; c += 1) {
      const out = buffer?.getChannelData(c);
      for (let i = 0; i < frames; i += 1) {
        const sample = view.getInt16((i * channels + c) * 2, true) / 32768;
        sum += sample * sample;
        if (out) out[i] = sample;
      }
    }
    this.level = Math.sqrt(sum / (frames * channels));
    this.heardAt = nowMs;
    this.blocks += 1;
    if (!context || !buffer || !this.gain) return;
    const now = context.currentTime, lasts = frames / rate;
    while (this.queued.length && this.queued[0].end <= now) this.queued.shift();
    if (this.next < now + 0.01) {
      // (the line ran dry: everything queued is over by `next`, so the new line starts after all of it)
      this.next = now + LEAD;
    } else if (this.next + lasts > now + MOST_AHEAD) {
      // (bunched up: what is queued is cancelled, never played over, and the newest starts the line again)
      this.cancelled += this.queued.length;
      this.cancel();
      this.next = now + LEAD;
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(this.gain);
    source.start(this.next);
    this.queued.push({ source, end: this.next + lasts });
    this.next += lasts;
  }

  /** Every queued block stopped, played or not. */
  private cancel() {
    for (const { source } of this.queued) {
      try {
        source.stop();
      } catch {
        // (a block already over cannot be stopped again)
      }
      source.disconnect();
    }
    this.queued = [];
    this.next = 0;
  }

  private forget() {
    this.header = null;
    this.level = 0;
    this.heardAt = 0;
    this.blocks = 0;
    this.lost = 0;
    this.cancelled = 0;
  }
}

/** A context that plays now (an AudioContext), not one that renders offline (which Chrome gives a close() too). */
function isLive(context: BaseAudioContext): context is AudioContext {
  if (typeof OfflineAudioContext !== 'undefined' && context instanceof OfflineAudioContext) return false;
  return typeof (context as AudioContext).close === 'function';
}

function decode(base64: string): Uint8Array {
  const text = atob(base64);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i += 1) bytes[i] = text.charCodeAt(i);
  return bytes;
}

/** What Listening needs of a player (Player, or a test's own). */
export type Playing = Pick<Player, 'start' | 'stop' | 'restart' | 'push'>;
export type Phase = 'off' | 'starting' | 'on';

export class Listening {
  phase: Phase = 'off';
  /** The stream listened to, or to be listened to on Listen. */
  topic = '';
  /** Why the last start failed, in words; empty otherwise. */
  note = '';
  private player: Playing;
  private read: (topic: string, listener: (message: unknown) => void) => () => void;
  private changed: () => void;
  private attempt = 0;
  private stopReading: (() => void) | null = null;

  /** `read(topic, listener)`: reads a topic until the answer is called (Link.subscribe). `changed`: the state changed. */
  constructor(player: Playing, read: (topic: string, listener: (message: unknown) => void) => () => void, changed: () => void = () => {}) {
    this.player = player;
    this.read = read;
    this.changed = changed;
  }

  /** The Listen button: on if off, off if on or starting. */
  toggle(): Promise<void> {
    if (this.phase === 'off') return this.start();
    this.stop();
    return Promise.resolve();
  }

  async start(): Promise<void> {
    if (this.phase !== 'off') return;
    const mine = ++this.attempt;
    this.phase = 'starting';
    this.note = '';
    this.changed();
    let on = false, why = '';
    try {
      on = await this.player.start();
    } catch (error) {
      why = error instanceof Error ? error.message : String(error);
    }
    // (a Stop or another start came while the browser was starting the sound: that one decided, and this one does nothing)
    if (mine !== this.attempt) return;
    if (!on) {
      this.player.stop();
      this.phase = 'off';
      this.note = why ? `no sound: ${why}` : '';
      this.changed();
      return;
    }
    this.phase = 'on';
    this.bind();
    this.changed();
  }

  stop(): void {
    this.attempt += 1;
    this.unbind();
    this.player.stop();
    this.phase = 'off';
    this.changed();
  }

  /** Another stream: listened to at once if listening, with nothing of the last one carried over. */
  choose(topic: string): void {
    if (topic === this.topic) return;
    this.topic = topic;
    if (this.phase !== 'on') return;
    this.unbind();
    this.player.restart();
    this.bind();
    this.changed();
  }

  /** The link was lost: what was queued and known of the stream is let go; it is read again when the link is back. */
  lost(): void {
    this.player.restart();
    this.changed();
  }

  private bind() {
    if (this.topic && !this.stopReading) this.stopReading = this.read(this.topic, (message) => this.player.push(message));
  }

  private unbind() {
    this.stopReading?.();
    this.stopReading = null;
  }
}
