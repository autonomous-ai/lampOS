// Smooth playback of a joint from the body's state reports, which arrive 12.5 times a second (every 80 ms), not once a frame.
// A report is kept with the time it arrived, and the page draws the joint a little in the past (two report intervals and a little), along a
// smooth curve (Catmull-Rom) through the reports around that moment, at its own frame rate: the way a video player buffers a frame or two.
// A page that jumps to each report and eases toward it a fixed share per frame draws a speed sawtooth; a straight line between reports still
// has a kink at each one; a curve through the reports on both sides of the moment is as smooth as the joint itself (measured on the
// MuJoCo body's nod and greeting: rms jerk 2-3k deg/s^3, the physics' own 2.2k; linear 8-11k; the old page 56-72k). The delay is two
// intervals because the curve between two reports needs the next one to be known; it follows how often reports really arrive
// (80 ms today, so 168 ms; a 25 Hz body would be 84 ms).
export const SHARE = 2.1;          // the delay, in report intervals
export const LEAST = 40;           // ms: never nearer than this to now
export const MOST = 300;           // ms: never further than this behind
export const STALE = 1000;         // ms with no report: the joint is where the last one said, at once

export const createTrack = () => {
  let points = []; let every = 80;
  return {
    /** A report arrived at `now` (ms) saying the joint is at `value`. */
    push(now, value) {
      const last = points[points.length - 1];
      if (last) {
        if (now <= last.t) return;
        const gap = now - last.t;
        // (a report after a long silence is not the pace: it starts again from the last one)
        if (gap < STALE) every += (gap - every) * 0.2; else points = [];
      }
      points.push({ t: now, v: value });
      if (points.length > 8) points.shift();
    },
    /** How far behind now the joint is drawn, ms. */
    get delay() { return Math.min(MOST, Math.max(LEAST, SHARE * every)); },
    /** Where the joint is drawn at `now`, or null when there are too few reports to draw between (the caller eases as before). */
    at(now) {
      if (points.length < 2) return null;
      const last = points[points.length - 1];
      if (now - last.t > STALE) return last.v;
      const t = now - this.delay;
      if (t <= points[0].t) return points[0].v;
      if (t >= last.t) return last.v;
      let i = points.length - 2;
      while (i > 0 && points[i].t > t) i -= 1;
      const a = points[i], b = points[i + 1], h = b.t - a.t, u = (t - a.t) / h;
      // The slope at each end of the piece is the slope across its neighbours (the piece's own, where there is no neighbour yet).
      const before = points[i - 1], after = points[i + 2];
      const ma = before ? (b.v - before.v) / (b.t - before.t) : (b.v - a.v) / h;
      const mb = after ? (after.v - a.v) / (after.t - a.t) : (b.v - a.v) / h;
      const u2 = u * u, u3 = u2 * u;
      return (2 * u3 - 3 * u2 + 1) * a.v + (u3 - 2 * u2 + u) * h * ma + (-2 * u3 + 3 * u2) * b.v + (u3 - u2) * h * mb;
    },
    /** The joint is moved by something else (a slider, a stand-in pose): forget the reports. */
    reset() { points = []; },
  };
};
