// Mic capture: the context's rate (usually 48 kHz) down to 16 kHz PCM16 mono, posted in 20 ms frames (640 bytes).
// A simple box filter over each output sample's input span before decimation (enough for speech at 16 kHz).
class MicDown extends AudioWorkletProcessor {
  constructor() {
    super();
    this.ratio = sampleRate / 16000;
    this.pos = 0;          // fractional read position into the pending input
    this.pending = [];     // input samples not yet consumed
    this.out = new Int16Array(320);
    this.n = 0;
  }
  process(inputs) {
    const ch = inputs[0] && inputs[0][0];
    if (!ch) return true;
    for (let i = 0; i < ch.length; i++) this.pending.push(ch[i]);
    while (this.pos + this.ratio <= this.pending.length) {
      const a = Math.floor(this.pos), b = Math.floor(this.pos + this.ratio);
      let sum = 0;
      for (let k = a; k < b; k++) sum += this.pending[k];
      const v = Math.max(-1, Math.min(1, sum / Math.max(1, b - a)));
      this.out[this.n++] = v < 0 ? v * 0x8000 : v * 0x7fff;
      if (this.n === 320) {
        this.port.postMessage(this.out.slice().buffer, []);
        this.n = 0;
      }
      this.pos += this.ratio;
    }
    const drop = Math.floor(this.pos);
    if (drop > 0) { this.pending.splice(0, drop); this.pos -= drop; }
    return true;
  }
}
registerProcessor('mic-down', MicDown);
