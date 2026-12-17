export type Quality = 'low' | 'medium' | 'high';

// Measure sustained frame times. A single shader compile or a background tab
// must not take the renderer down a level.
export class FrameBudget {
  private previous = 0;
  private slow = 0;
  private fast = 0;
  /** A frame left out (the stage's pause at rest, a room settling): move the clock on without counting it, so the
      next sample measures only its own gap, not the pause before it. */
  skip(now: number) {
    this.previous = now;
  }
  sample(now: number, draw: number, level: Quality): Quality {
    const dt = now - this.previous;
    this.previous = now;
    if (dt <= 0 || dt > 500) {
      this.fast = this.slow = 0;
      return level;
    }
    this.slow = draw > 24 || dt > 24 ? this.slow + dt : 0;
    this.fast = draw < 9 && dt < 24 ? this.fast + dt : 0;
    if (this.slow >= 2000) {
      this.slow = 0;
      return level === 'high' ? 'medium' : 'low';
    }
    if (this.fast >= 5000) {
      this.fast = 0;
      return level === 'low' ? 'medium' : 'high';
    }
    return level;
  }
}

/** A frame drawn quickly after the stage's on-purpose pause at rest (about 32 ms between pictures): not a sign of a
    slow computer, so the budget leaves it out. A longer gap, or a slow draw, still counts. */
export function idlePause(gapMs: number, drawMs: number) {
  return gapMs > 24 && gapMs <= 45 && drawMs < 9;
}
