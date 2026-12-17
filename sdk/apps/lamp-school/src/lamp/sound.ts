// The lamp's small sounds (motion.ts SOUNDS): each made here from a tone or two and a breath of noise, with no sound
// file. Soft and short, a second at most, as a small thing on a desk would sound. Nothing can play before the person
// has pressed or typed something on the page (a browser lets no page make a sound before that), and nothing plays
// while the sound is switched off.

import type { Sound } from './motion.ts';

type Tone = { at: number; lasts: number; from: number; to: number; via?: number; wave?: OscillatorType; loud?: number; wobble?: number };
type Hiss = { at: number; lasts: number; from: number; to: number; loud?: number; sharp?: number };
type Cue = { tones?: Tone[]; hiss?: Hiss[]; purr?: { at: number; lasts: number } };

// What each sound is: tones that glide from one pitch to another (through `via` on the way), and breaths of noise
// through a band that moves. Times in seconds, pitches in Hz.
const CUES: Record<Sound, Cue> = {
  chirp: { tones: [{ at: 0, lasts: 0.09, from: 900, to: 1350, wave: 'triangle' }, { at: 0.08, lasts: 0.07, from: 1350, to: 1150, wave: 'triangle', loud: 0.6 }] },
  'chirp-up': { tones: [{ at: 0, lasts: 0.1, from: 640, to: 960, wave: 'triangle' }, { at: 0.12, lasts: 0.15, from: 880, to: 1500, wave: 'triangle' }] },
  'chirp-down': { tones: [{ at: 0, lasts: 0.12, from: 1250, to: 820, wave: 'triangle' }, { at: 0.14, lasts: 0.18, from: 900, to: 500, wave: 'triangle' }] },
  hmm: { tones: [{ at: 0, lasts: 0.55, from: 215, to: 232, via: 262, wave: 'sine', loud: 1.3, wobble: 5 }] },
  giggle: { tones: [0, 1, 2, 3, 4].map((i) => ({ at: i * 0.085, lasts: 0.06, from: [1180, 940, 1240, 980, 1080][i], to: [1320, 1040, 1380, 1060, 900][i], wave: 'triangle' as OscillatorType, loud: 0.8 })) },
  gasp: { hiss: [{ at: 0, lasts: 0.2, from: 700, to: 3200, loud: 0.9 }], tones: [{ at: 0.04, lasts: 0.14, from: 980, to: 1750, wave: 'sine', loud: 0.7 }] },
  sigh: { hiss: [{ at: 0, lasts: 0.7, from: 1900, to: 480, loud: 0.8, sharp: 0.7 }], tones: [{ at: 0.02, lasts: 0.6, from: 520, to: 320, wave: 'sine', loud: 0.45 }] },
  purr: { purr: { at: 0, lasts: 0.85 } },
  beeps: { tones: [{ at: 0, lasts: 0.085, from: 1040, to: 1040, wave: 'sine' }, { at: 0.17, lasts: 0.085, from: 1040, to: 1040, wave: 'sine' }] },
  whee: { tones: [{ at: 0, lasts: 0.62, from: 520, to: 1120, via: 1560, wave: 'sine', wobble: 9 }] },
  yawn: { tones: [{ at: 0, lasts: 0.95, from: 300, to: 235, via: 540, wave: 'sine', loud: 1.1 }], hiss: [{ at: 0.3, lasts: 0.6, from: 900, to: 400, loud: 0.35, sharp: 0.6 }] },
  'uh-oh': { tones: [{ at: 0, lasts: 0.15, from: 660, to: 650, wave: 'triangle' }, { at: 0.21, lasts: 0.24, from: 470, to: 430, wave: 'triangle' }] },
};
const LOUD = 0.16;         // the whole of it: quiet beside a voice

export class Sounds {
  private audio: AudioContext | null = null;
  private out: GainNode | null = null;
  private noise: AudioBuffer | null = null;
  private on = true;

  constructor() {
    if (typeof window === 'undefined') return;
    window.addEventListener('pointerdown', this.unlock, true);
    window.addEventListener('keydown', this.unlock, true);
  }

  /** The person's first press or key: from now on a sound can play. */
  private unlock = () => {
    if (!this.on) return;
    try {
      if (!this.audio) {
        const Audio = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
        if (!Audio) return;
        this.audio = new Audio();
        this.out = this.audio.createGain();
        this.out.gain.value = LOUD;
        this.out.connect(this.audio.destination);
      }
      if (this.audio.state === 'suspended') void this.audio.resume();
    } catch { /* (no sound on this browser: the lamp moves all the same) */ }
  };

  setOn(on: boolean) { this.on = on; }

  play(name: Sound) {
    const audio = this.audio, out = this.out, cue = CUES[name];
    // (just unlocked and not yet running: it is set going all the same, and is heard as soon as the browser lets it be)
    if (!this.on || !audio || !out || !cue || audio.state === 'closed') return;
    const start = audio.currentTime + 0.01;
    for (const tone of cue.tones || []) {
      const osc = audio.createOscillator(), gain = audio.createGain();
      const at = start + tone.at, end = at + tone.lasts, loud = tone.loud ?? 1;
      osc.type = tone.wave || 'sine';
      osc.frequency.setValueAtTime(tone.from, at);
      if (tone.via) {
        osc.frequency.exponentialRampToValueAtTime(tone.via, at + tone.lasts * 0.45);
        osc.frequency.exponentialRampToValueAtTime(tone.to, end);
      } else osc.frequency.exponentialRampToValueAtTime(Math.max(1, tone.to), end);
      if (tone.wobble) {
        const slow = audio.createOscillator(), depth = audio.createGain();
        slow.frequency.value = tone.wobble;
        depth.gain.value = tone.from * 0.025;
        slow.connect(depth).connect(osc.frequency);
        slow.start(at);
        slow.stop(end + 0.05);
      }
      // (in quickly, out to nothing: no click at either end)
      gain.gain.setValueAtTime(0.0001, at);
      gain.gain.exponentialRampToValueAtTime(loud, at + Math.min(0.012, tone.lasts * 0.25));
      gain.gain.setValueAtTime(loud, at + tone.lasts * 0.55);
      gain.gain.exponentialRampToValueAtTime(0.0001, end + 0.04);
      osc.connect(gain).connect(out);
      osc.start(at);
      osc.stop(end + 0.06);
    }
    for (const hiss of cue.hiss || []) {
      const source = audio.createBufferSource(), band = audio.createBiquadFilter(), gain = audio.createGain();
      const at = start + hiss.at, end = at + hiss.lasts, loud = (hiss.loud ?? 1) * 0.7;
      source.buffer = this.breath(audio);
      band.type = 'bandpass';
      band.Q.value = 1.4 * (hiss.sharp ?? 1);
      band.frequency.setValueAtTime(hiss.from, at);
      band.frequency.exponentialRampToValueAtTime(hiss.to, end);
      gain.gain.setValueAtTime(0.0001, at);
      gain.gain.exponentialRampToValueAtTime(loud, at + hiss.lasts * 0.25);
      gain.gain.exponentialRampToValueAtTime(0.0001, end);
      source.connect(band).connect(gain).connect(out);
      source.start(at);
      source.stop(end + 0.02);
    }
    if (cue.purr) {
      // (a low rattle, as a cat's: a rough low tone let through twenty-odd times a second)
      const osc = audio.createOscillator(), low = audio.createBiquadFilter(), gain = audio.createGain(), beat = audio.createOscillator(), depth = audio.createGain();
      const at = start + cue.purr.at, end = at + cue.purr.lasts;
      osc.type = 'sawtooth';
      osc.frequency.setValueAtTime(74, at);
      osc.frequency.linearRampToValueAtTime(66, end);
      low.type = 'lowpass';
      low.frequency.value = 420;
      beat.frequency.value = 23;
      depth.gain.value = 0.45;
      gain.gain.setValueAtTime(0.0001, at);
      gain.gain.exponentialRampToValueAtTime(0.5, at + 0.12);
      gain.gain.setValueAtTime(0.5, end - 0.2);
      gain.gain.exponentialRampToValueAtTime(0.0001, end);
      beat.connect(depth).connect(gain.gain);
      osc.connect(low).connect(gain).connect(out);
      osc.start(at);
      beat.start(at);
      osc.stop(end + 0.02);
      beat.stop(end + 0.02);
    }
  }

  /** A second of noise, made once: what a breath is cut from. */
  private breath(audio: AudioContext): AudioBuffer {
    if (!this.noise) {
      this.noise = audio.createBuffer(1, audio.sampleRate, audio.sampleRate);
      const data = this.noise.getChannelData(0);
      let seed = 22222;
      for (let i = 0; i < data.length; i += 1) {
        seed = (seed * 16807) % 2147483647;
        data[i] = (seed / 2147483647) * 2 - 1;
      }
    }
    return this.noise;
  }

  dispose() {
    if (typeof window !== 'undefined') {
      window.removeEventListener('pointerdown', this.unlock, true);
      window.removeEventListener('keydown', this.unlock, true);
    }
    void this.audio?.close().catch(() => undefined);
    this.audio = null;
    this.out = null;
  }
}
