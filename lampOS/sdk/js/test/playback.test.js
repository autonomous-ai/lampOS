// Joint playback between the body's 12.5 Hz reports (examples/twin/playback.js).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createTrack, LEAST, MOST, STALE } from '../examples/twin/playback.js';

// A joint turning at 100 deg/s, reported every 80 ms, drawn at 60 frames a second.
const drawn = (everyMs = 80, seconds = 2, speed = 100) => {
  const track = createTrack(); const frames = [];
  for (let t = 0, next = 0; t <= seconds * 1000; t += 1000 / 60) {
    while (next <= t) { track.push(next, (speed * next) / 1000); next += everyMs; }
    frames.push(track.at(t));
  }
  return frames;
};
const steps = (x) => x.slice(1).map((b, i) => b - x[i]);

test('too few reports to draw between: null, so the page eases as before', () => {
  const track = createTrack();
  assert.equal(track.at(0), null);
  track.push(0, 5);
  assert.equal(track.at(10), null);
});

test('a steady turn is drawn as a line: every frame moves the joint by the same step, no staircase', () => {
  const frames = drawn().filter((v) => v !== null).slice(30); // after the first reports
  const s = steps(frames);
  const mean = s.reduce((a, b) => a + b, 0) / s.length;
  assert.ok(Math.abs(mean - 100 / 60) < 0.02, `mean step ${mean}`);
  for (const step of s) assert.ok(Math.abs(step - mean) < 0.02, `a frame stepped ${step}, the mean is ${mean}`);
});

test('the old drawing (jump to each report, ease 0.35 a frame) is a staircase by comparison: that is what this replaces', () => {
  let shown = 0; let wanted = 0; const old = []; let next = 0;
  for (let t = 0; t <= 2000; t += 1000 / 60) { while (next <= t) { wanted = (100 * next) / 1000; next += 80; } shown += (wanted - shown) * 0.35; old.push(shown); }
  const spread = (x) => { const s = steps(x.slice(30)); return Math.max(...s) - Math.min(...s); };
  assert.ok(spread(old) > 10 * spread(drawn().filter((v) => v !== null)), `old ${spread(old)}`);
});

test('a bend in the joint is drawn as a curve through the reports, not a corner at each one', () => {
  // A joint that speeds up and slows (a quarter of a sine) reported every 80 ms: the drawn curve stays near the true one between reports.
  const track = createTrack(); const truth = (t) => 20 * Math.sin((t / 1000) * 2);
  let worst = 0; let next = 0;
  for (let t = 0; t <= 2000; t += 5) {
    while (next <= t) { track.push(next, truth(next)); next += 80; }
    if (t > 800) worst = Math.max(worst, Math.abs(track.at(t) - truth(t - track.delay)));
  }
  assert.ok(worst < 0.05, `off by ${worst} deg from the true curve`);
});

test('the delay follows the pace of the reports, within its bounds', () => {
  const slow = createTrack(); const fast = createTrack(); const odd = createTrack();
  for (let i = 0; i < 20; i++) { slow.push(i * 80, i); fast.push(i * 40, i); odd.push(i * 900, i); }
  assert.ok(Math.abs(slow.delay - 168) < 8, `${slow.delay}`);
  assert.ok(Math.abs(fast.delay - 84) < 5, `${fast.delay}`);
  assert.equal(odd.delay, MOST);
  const quick = createTrack(); for (let i = 0; i < 40; i++) quick.push(i * 5, i);
  assert.equal(quick.delay, LEAST);
});

test('a report after a long silence starts the track again, and a silent track holds the last value', () => {
  const track = createTrack();
  track.push(0, 0); track.push(80, 1); track.push(160, 2);
  assert.equal(track.at(160 + STALE + 1), 2);
  track.push(160 + STALE + 100, 50);
  assert.equal(track.at(160 + STALE + 110), null, 'one report is nothing to draw between');
});

test('reset forgets the reports (a slider or a stand-in pose took the joint)', () => {
  const track = createTrack(); track.push(0, 0); track.push(80, 1); track.reset();
  assert.equal(track.at(100), null);
});
