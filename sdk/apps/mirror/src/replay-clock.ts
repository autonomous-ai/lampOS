// The room may render at 60 Hz, 120 Hz or irregularly. Advancing a deadline
// instead of measuring from the last draw avoids losing a refresh to jitter.
export const FPS = 30;
const rates = [FPS, 24, 20, 15, 10];

export class ReplayClock {
  private level = 0;
  private due = -Infinity;
  private pressure = 0;
  private healthySince = 0;
  private previousDraw = -Infinity;

  get interval() { return 1e6 / rates[this.level]; }

  next(time: number, queued: number) {
    const draw = time - this.previousDraw;
    this.previousDraw = time;
    // Use the nearest draw to each deadline. Waiting for the first draw
    // *after* it can halve the capture rate on a 12 or 24 Hz renderer.
    const lead = Math.min(draw / 2, this.interval * .45);
    if (time + lead < this.due) return;
    const blocked = queued >= 2;
    const late = Number.isFinite(this.due) && time - this.due > this.interval * .8;
    const stressed = blocked || late || draw > this.interval * 1.08;
    this.pressure = stressed ? this.pressure + 2 : Math.max(0, this.pressure - 1);
    if (stressed || queued || draw > 1e6 / rates[Math.max(0, this.level-1)] * 1.03) {
      this.healthySince = time;
    }
    if (this.pressure >= 6) {
      this.level = Math.min(rates.length-1, this.level+1);
      this.pressure = 0;
    } else if (this.level && time - this.healthySince >= 4e6) {
      this.level--;
      this.healthySince = time;
    }
    if (blocked) {
      this.due = time + this.interval;
      return;
    }
    // Hold the previous picture over a stall. Keep both tracks on wall time.
    const stamp = Math.abs(time - this.due) <= this.interval / 2 ? this.due : time;
    this.due = stamp + this.interval;
    return { timestamp: Math.round(stamp), duration: Math.round(this.interval) };
  }
}
