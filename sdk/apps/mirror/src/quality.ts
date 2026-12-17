export type Quality = 'low' | 'medium' | 'high';

// Measure sustained frame times. A single shader compile or a background tab
// must not take the renderer down a level.
export class FrameBudget {
  private previous = 0;
  private slow = 0;
  private fast = 0;
  sample(now: number, draw: number, level: Quality, idleSkips = 0): Quality {
    const dt = now - this.previous;
    this.previous = now;
    if (dt <= 0 || dt > 500) {
      this.fast = this.slow = 0;
      return level;
    }
    // At rest the stage draws every other refresh on a 60 Hz display.
    // Count that deliberate pause only in wall time, never as GPU pressure.
    const refresh = dt / (1 + idleSkips);
    this.slow = draw > 24 || refresh > 24 ? this.slow + dt : 0;
    this.fast = draw < 9 && refresh < 24 ? this.fast + dt : 0;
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
