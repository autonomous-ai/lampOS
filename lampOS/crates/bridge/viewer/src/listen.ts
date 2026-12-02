// Listen: the lamp's sound played on this computer. A sound topic on the bus (mic1/audio, mic2/audio: lamp_msgs/Audio,
// `json+pcm`, 20 ms blocks) comes from lamp-bridge as {"audio": <the block's header>, "pcm_b64": <its samples>}: the
// header is {sample_rate, channels, sample_format: "S16LE", sequence}, and the samples are signed 16-bit, low byte
// first, the channels interleaved. Each block is played as it comes, a little behind (LEAD), each right after the last;
// a block that arrives too late to follow on starts the line again. A browser lets a page make sound only after a
// press, so start() is called from the Listen button.

export type AudioHeader = { sample_rate: number; channels: number; sample_format: string; sequence: number };

/** How far behind the lamp the sound is played, in seconds: room for the network's unevenness. */
const LEAD = 0.15;
/** A line more than this far ahead is started again (the page was in the background, or blocks bunched up). */
const TOO_FAR = 1.0;

export class Player {
  /** Blocks played, blocks the sequence says were lost, and the last block's header and loudness (RMS, 0 to 1). */
  blocks = 0;
  lost = 0;
  header: AudioHeader | null = null;
  level = 0;
  private context: AudioContext | null = null;
  private gain: GainNode | null = null;
  private next = 0;
  private volume = 0.8;

  get playing(): boolean {
    return this.context !== null;
  }

  /** Sound on: from a press (the browser's rule). */
  async start(): Promise<void> {
    if (this.context) return;
    const context = new AudioContext({ latencyHint: 'interactive' });
    const gain = context.createGain();
    gain.gain.value = this.volume;
    gain.connect(context.destination);
    this.context = context;
    this.gain = gain;
    this.next = 0;
    if (context.state === 'suspended') await context.resume();
  }

  /** Sound off: the device is let go. */
  stop(): void {
    const context = this.context;
    this.context = null;
    this.gain = null;
    this.header = null;
    this.level = 0;
    if (context) void context.close().catch(() => undefined);
  }

  setVolume(volume: number): void {
    this.volume = Math.min(1, Math.max(0, volume));
    if (this.gain) this.gain.gain.value = this.volume;
  }

  /** One block, as lamp-bridge sends it. Anything that is not a block of S16LE samples is passed over. */
  push(message: unknown): void {
    const block = message as { audio?: Partial<AudioHeader>; pcm_b64?: unknown };
    const header = block?.audio;
    if (!header || typeof block.pcm_b64 !== 'string') return;
    const rate = Number(header.sample_rate), channels = Number(header.channels) || 1;
    if (!(rate >= 3000 && rate <= 384000) || channels < 1 || channels > 8 || (header.sample_format && header.sample_format !== 'S16LE')) return;
    if (this.header && typeof header.sequence === 'number' && header.sequence > this.header.sequence + 1) this.lost += header.sequence - this.header.sequence - 1;
    this.header = { sample_rate: rate, channels, sample_format: 'S16LE', sequence: Number(header.sequence) || 0 };
    const bytes = decode(block.pcm_b64);
    const frames = Math.floor(bytes.length / 2 / channels);
    if (frames === 0) return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let sum = 0;
    const context = this.context;
    const buffer = context ? context.createBuffer(channels, frames, rate) : null;
    for (let c = 0; c < channels; c += 1) {
      const out = buffer?.getChannelData(c);
      for (let i = 0; i < frames; i += 1) {
        const sample = view.getInt16((i * channels + c) * 2, true) / 32768;
        sum += sample * sample;
        if (out) out[i] = sample;
      }
    }
    this.level = Math.sqrt(sum / (frames * channels));
    this.blocks += 1;
    if (!context || !buffer || !this.gain) return;
    const now = context.currentTime;
    if (this.next < now + 0.01 || this.next > now + TOO_FAR) this.next = now + LEAD;
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(this.gain);
    source.start(this.next);
    this.next += buffer.duration;
  }
}

function decode(base64: string): Uint8Array {
  const text = atob(base64);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i += 1) bytes[i] = text.charCodeAt(i);
  return bytes;
}
