// A draft made into a move: what the agent writes in a chat, held to the lamp's own checks; the move as the lamp is
// sent it; and the lamp's own check of that, mirrored and held to the vectors its body tests itself with
// (crates/body/src/moves.rs, `mod tests`).
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { FASTEST_DPS, FPS, HOME, JOINTS, LIMITS, MAX_COG_MM, TODAY, WIDE, cogOffset, hurry, limitsOf, toCounts, type Reach } from '../src/lamp/body.ts';
import { CLIPS, LONGEST, OWN_GESTURES, check, fitted, lampMove, made, moveName, recorded, seconds, type Draft, type LampMove, type Motion } from '../src/lamp/motion.ts';

const near = (a: number[], b: number[], by = 0.05) => a.every((value, i) => Math.abs(value - b[i]) <= by);
/** A move is one the lamp takes at a reach: inside it, no joint faster than its own top speed, never leaning past the
    bound, and passed by the lamp's own check as it would be sent. */
const within = (motion: Motion, reach: Reach = WIDE) => {
  const limits = limitsOf(reach);
  for (const frame of motion.frames) {
    frame.forEach((value, i) => assert.ok(value >= limits[JOINTS[i]][0] - 0.01 && value <= limits[JOINTS[i]][1] + 0.01, `${JOINTS[i]} at ${value}`));
    assert.ok(cogOffset(frame) <= MAX_COG_MM + 0.01, `leans ${cogOffset(frame)} mm`);
  }
  for (let i = 1; i < motion.frames.length; i += 1) {
    const one = hurry(motion.frames[i - 1], motion.frames[i], 1 / motion.fps);
    assert.ok(one.share <= 1.04, `pose ${i} asks the ${one.joint} for ${one.dps} deg/s`);
  }
  assert.equal(check(lampMove(motion, 'a-move'), reach), null);
};

test('key poses become a move that starts and ends standing', () => {
  const { motion, report } = made({ parts: [{ keys: [{ at: 0.5, pitch: 15 }, { at: 1.3, pitch: -20 }, { at: 2, pitch: 10 }, { at: 2.5, pitch: 0 }] }] });
  assert.ok(report.ok, report.problems.join(' '));
  assert.ok(motion);
  assert.deepEqual(motion.frames[0], HOME);
  assert.deepEqual(motion.frames[motion.frames.length - 1], HOME);
  assert.equal(motion.fps, FPS);
  assert.ok(Math.abs(seconds(motion) - 2.5) < 0.1, `${seconds(motion)} s`);
  const pitch = motion.frames.map((frame) => frame[0]);
  assert.ok(Math.min(...pitch) < -19 && Math.max(...pitch) > 14);
  // (only the joint written moves)
  for (const frame of motion.frames) [1, 2, 3, 4].forEach((i) => assert.equal(frame[i], 0));
  within(motion);
  assert.match(report.reads.join('\n'), /pitch: 0 → 15 → -20 → 10 → 0/);
  assert.match(report.reads.join('\n'), /Ends standing/);
});

test('a move left away from standing is brought back: no move ends anywhere else', () => {
  const { motion, report } = made({ parts: [{ keys: [{ at: 1, yaw: 40 }] }] });
  assert.ok(report.ok, report.problems.join(' '));
  assert.deepEqual(motion!.frames[motion!.frames.length - 1], HOME);
  assert.ok(Math.abs(Math.max(...motion!.frames.map((frame) => frame[2])) - 40) < 0.05);
  assert.ok(seconds(motion!) > 1.5);
  within(motion!);
  // (and "ends" is no part of a draft any more: a draft that says it is made as if it did not)
  const held = made({ parts: [{ keys: [{ at: 1, yaw: 40 }] }], ends: 'held' } as Draft);
  assert.deepEqual(held.motion!.frames, motion!.frames);
});

test('a move too fast for a joint is slowed, never refused, and says which joint', () => {
  const { motion, report } = made({ parts: [{ keys: [{ at: 0.1, yaw: 80 }, { at: 0.2, yaw: -80 }] }] });
  assert.ok(report.ok);
  assert.ok(report.asked > FASTEST_DPS[2]);
  assert.ok(seconds(motion!) > 2.5, `${seconds(motion!)} s`);
  assert.match(report.notes.join(' '), /asked the yaw for \d+ degrees a second; it may go 88\. Those parts were slowed/);
  within(motion!);
});

test('a pose past a joint\'s reach is flattened there and said, at whichever reach it is made for', () => {
  const draft: Draft = { parts: [{ keys: [{ at: 1.5, roll: 120 }] }] };
  const wide = made(draft);
  assert.ok(wide.report.ok);
  assert.ok(Math.max(...wide.motion!.frames.map((frame) => frame[1])) <= LIMITS.roll[1] + 0.001);
  assert.match(wide.report.notes.join(' '), /roll was asked 32 degrees past what it may reach \(-90\.7 to 87\.7\) and is flat there/);
  within(wide.motion!);
  const today = made(draft, TODAY);
  assert.ok(today.report.ok);
  assert.ok(Math.max(...today.motion!.frames.map((frame) => frame[1])) <= 17.5 + 0.001);
  assert.match(today.report.notes.join(' '), /roll was asked 103 degrees past what it may reach \(-17\.5 to 17\.5\)/);
  within(today.motion!, TODAY);
});

test('a move that would tip the lamp is refused, with the pose and the way back', () => {
  // (the arm leant far back with the elbow left standing: the lamp drops a move that leans like this)
  assert.ok(cogOffset([0, 0, 0, -45, 0]) > MAX_COG_MM);
  const { motion, report } = made({ parts: [{ keys: [{ at: 1.5, shoulder: -45 }] }] });
  assert.equal(motion, null);
  assert.equal(report.ok, false);
  assert.match(report.problems[0], /leans \d+(\.\d+)? mm off its base, past the 22 mm/);
  assert.match(report.problems[0], /The pose there: pitch 0, roll 0, yaw 0, shoulder -\d+(\.\d)?, elbow 0\./);
  assert.match(report.problems[0], /Taking (pitch|shoulder|elbow) (up|down) by 6 there brings it to \d+(\.\d+)? mm\./);
  // (the same lean with the elbow folded down under it is a fold, and plays)
  assert.ok(made({ parts: [{ keys: [{ at: 2, shoulder: -45, elbow: -50 }] }] }).report.ok);
});

test("one of the lamp's own clips can be bent: a piece of it, slower, bigger, mirrored, again", () => {
  const whole = made({ parts: [{ clip: 'nod' }] });
  assert.ok(whole.report.ok, whole.report.problems.join(' '));
  assert.ok(Math.abs(seconds(whole.motion!) - 3.07) < 0.15, `${seconds(whole.motion!)} s`);
  const slow = made({ parts: [{ clip: 'nod', speed: 0.5 }] });
  assert.ok(seconds(slow.motion!) > seconds(whole.motion!) * 1.8);
  const swing = (frames: number[][], i: number) => Math.max(...frames.map((frame) => frame[i])) - Math.min(...frames.map((frame) => frame[i]));
  const big = made({ parts: [{ clip: 'headshake', from: 1, to: 4, size: 2, speed: 0.5 }] });
  const plain = made({ parts: [{ clip: 'headshake', from: 1, to: 4 }] });
  assert.ok(swing(big.motion!.frames, 1) > swing(plain.motion!.frames, 1) * 1.8);
  const mirrored = made({ parts: [{ clip: 'curious', mirror: true }] });
  const curious = made({ parts: [{ clip: 'curious' }] });
  const peak = (frames: number[][]) => frames.reduce((best, frame) => (Math.abs(frame[2]) > Math.abs(best) ? frame[2] : best), 0);
  assert.ok(Math.abs(peak(curious.motion!.frames)) > 5);
  assert.equal(Math.sign(peak(mirrored.motion!.frames)), -Math.sign(peak(curious.motion!.frames)));
  const twice = made({ parts: [{ clip: 'nod', repeat: 2 }] });
  assert.ok(seconds(twice.motion!) > seconds(whole.motion!) * 1.8);
  const piece = made({ parts: [{ clip: 'shy', from: 0, to: 3.1 }] });
  assert.ok(seconds(piece.motion!) < 4.5);
  for (const one of [whole, slow, big, mirrored, twice, piece]) within(one.motion!);
  assert.match(made({ parts: [{ clip: 'moonwalk' }] }).report.problems[0], /no clip called "moonwalk"/);
});

test('light and sounds are kept on the move, on its own clock', () => {
  const { motion, report } = made({
    parts: [{ keys: [{ at: 0.1, yaw: 80 }, { at: 0.2, yaw: -80 }] }, { hold: 0.5 }],
    light: [{ at: 0, color: '#FFB347', effect: 'breathing', speed: 0.5 }, { at: 0.2, color: '#66d4ff', effect: 'pulse' }],
    sounds: [{ at: 0.2, sound: 'chirp-up' }],
  });
  assert.ok(report.ok, report.problems.join(' '));
  assert.deepEqual(motion!.light[0], { t: 0, color: '#ffb347', effect: 'breathing', speed: 0.5 });
  // (written at 0.2 s, where the fast turn ends: the turn was slowed, so the light changes when it ends on the slowed clock)
  assert.ok(motion!.light[1].t > 2, `the light changes at ${motion!.light[1].t} s`);
  assert.equal(motion!.sounds[0].t, motion!.light[1].t);
  assert.match(made({ parts: [{ hold: 1 }], light: [{ color: 'orange' }] }).report.problems[0], /hex colour/);
  assert.match(made({ parts: [{ hold: 1 }], sounds: [{ at: 0, sound: 'roar' }] }).report.problems[0], /sound is one of/);
});

test('a draft that is not one says what it lacks, and one too long for the lamp is refused', () => {
  assert.match(made({ parts: [] }).report.problems[0], /needs parts/);
  assert.match(made({ parts: [{ clip: 'nod', hold: 1 }] }).report.problems[0], /exactly one of/);
  assert.match(made({ parts: [{ keys: [{ at: 1, neck: 10 } as never] }] }).report.problems[0], /neck is not a joint\. The joints are pitch, roll, yaw, shoulder, elbow\./);
  assert.equal(LONGEST, 10);
  // (too long by its own seconds: refused from its steps alone, before a pose is made; too long only once its joints
  // are slowed to what they may do: refused then, with how long it came to)
  assert.match(made({ parts: [{ clip: 'scanning', repeat: 2 }] }).report.problems[0], /^It lasts 1\d(\.\d+)? s or more\. A move is 10 s at most on the lamp/);
});

test('a move shorter than the lamp takes stands still at its end until it is long enough, and says so', () => {
  const { motion, report } = made({ parts: [{ keys: [{ at: 0.3, pitch: 6 }, { at: 0.6, pitch: 0 }] }] });
  assert.ok(report.ok, report.problems.join(' '));
  assert.equal(seconds(motion!), 1.52);                                    // (38 steps of 40 ms: 37 would be 20 ms short of what the lamp takes)
  assert.match(report.notes.join(' '), /It was 0\.6 s long\. A move is 1\.5 s at least on the lamp, so it stands still at the end until then\./);
  for (const frame of motion!.frames.slice(20)) assert.deepEqual(frame, HOME);
  within(motion!);
  // (stillness alone is a move too: a light and a sound with the lamp standing)
  const still = made({ parts: [{ hold: 2 }], light: [{ at: 0, color: '#3db4ff', effect: 'pulse' }], sounds: [{ at: 0.5, sound: 'purr' }] });
  assert.ok(still.report.ok);
  assert.equal(seconds(still.motion!), 2);
  within(still.motion!);
});

test("the lamp's own clips play as its body plays them, frame for frame", () => {
  const counts = JSON.parse(readFileSync(new URL('../src/lamp/clips.json', import.meta.url), 'utf8')) as Record<string, { step_ms: number; frames: number[][] }>;
  assert.deepEqual(Object.keys(CLIPS), Object.keys(counts));
  for (const name of Object.keys(CLIPS)) {
    const motion = recorded(name, [{ t: 0, color: '#ffd9a8', effect: 'solid', speed: 1 }]);
    assert.equal(Math.round(1000 / motion.fps), counts[name].step_ms);
    // (as the lamp is sent it, it is the body's clip again, count for count; under a name of its own, since a move may
    // not take a gesture's)
    const file = lampMove(motion, name);
    assert.equal(file.name, `school_${name}`);
    assert.equal(file.step_ms, counts[name].step_ms);
    assert.deepEqual(file.frames, counts[name].frames);
    // (the clips that last under 10 s are moves the lamp would take as they are; `idle`, its longest, is a hair under)
    assert.equal(check(file, TODAY), null, name);
  }
});

// ---------------------------------------------------------------------------- the lamp's own check, mirrored
/** moves.rs's own good move: 2 s, up to 40 counts of head pitch and back, 50 ms a step. */
function good(name: string): LampMove {
  const frames = [[0, 0, 0, 0, 0]];
  for (let step = 1; step < 40; step += 1) frames.push([step <= 20 ? step * 2 : (40 - step) * 2, 0, 0, 0, 0]);
  frames.push([0, 0, 0, 0, 0]);
  return { name, step_ms: 50, frames };
}
const bent = (name: string, change: (file: LampMove) => void): LampMove => { const file = good(name); change(file); return file; };

test('the check is the lamp\'s own: what its body takes is taken, and what it refuses is refused in its words', () => {
  assert.equal(good('wiggle').frames.length, 41);
  assert.equal(check(good('wiggle')), null);
  assert.equal(check(good('peek-left')), null);
  // (moves.rs a_move_the_body_cannot_play_is_refused_with_why_and_the_rest_are_taken)
  const refused: [LampMove, RegExp][] = [
    [good('nod'), /"nod" is one of the body's own gestures/],
    [good('called'), /body's own gestures/],
    [good('look_up'), /body's own gestures/],
    [good('Wiggle'), /"Wiggle" is not a name: 1 to 32 of a-z, 0-9, - and _/],
    [bent('slow', (file) => { file.step_ms = 20; }), /^step_ms 20 is not from 40 to 1000$/],
    [{ name: 'short', step_ms: 50, frames: [[0, 0, 0, 0, 0], [0, 0, 0, 0, 0]] }, /^it lasts 50 ms, not 1500 to 10000$/],
    [bent('long', (file) => { file.step_ms = 300; }), /^it lasts 12000 ms, not 1500 to 10000$/],
    [bent('ends', (file) => { file.frames[file.frames.length - 1] = [2, 0, 0, 0, 0]; }), /^it does not begin and end at nothing$/],
    [bent('far', (file) => { file.frames[20] = [201, 0, 0, 0, 0]; }), /^frame 20 takes joint 0 201 counts, farther than 200, this lamp's reach$/],
    [bent('fast', (file) => { file.frames[20] = [40, 0, 0, 0, 90]; }), /^frame 20 asks joint 4 for 1800 counts a second, faster than 800$/],
    [bent('turn', (file) => { for (const frame of file.frames.slice(1, -1)) frame[2] = -251; }), /^frame 1 takes joint 2 -251 counts, farther than 250, this lamp's yaw reach \(--reach\)$/],
    [bent('half', (file) => { file.frames[20] = [40.5, 0, 0, 0, 0]; }), /^not a move$/],
    [bent('four', (file) => { file.frames[20] = [40, 0, 0, 0]; }), /^not a move$/],
  ];
  for (const [file, why] of refused) assert.match(check(file) ?? 'taken', why, file.name);
  // (a count of rounding either way at each end of a step is let through: 800 a second is 40 counts in 50 ms, and 42 pass)
  assert.equal(check(bent('edge', (file) => { file.frames[20] = [40, 0, 0, 0, 42]; file.frames[21] = [38, 0, 0, 0, 0]; })), null);
  assert.match(check(bent('over', (file) => { file.frames[20] = [40, 0, 0, 0, 43]; file.frames[21] = [38, 0, 0, 0, 0]; })) ?? 'taken', /faster than 800/);
  // (the largest move a body takes: 251 frames 40 ms apart)
  const largest: LampMove = { name: 'largest', step_ms: 40, frames: Array.from({ length: 251 }, (_, i) => (i === 125 ? [10, 0, 0, 0, 0] : [0, 0, 0, 0, 0])) };
  assert.equal(check(largest), null);
  assert.match(check({ ...largest, frames: [...largest.frames, [0, 0, 0, 0, 0]] }) ?? 'taken', /^it lasts 10040 ms/);
  // (a lamp whose base was given no reach of its own takes 150; one on its hardware's ranges takes far more, each side its own)
  const narrow: Reach = { low: [200, 200, 150, 350, 350], high: [200, 200, 150, 350, 350] };
  const turned = bent('sway', (file) => { for (const frame of file.frames.slice(1, -1)) frame[2] = 200; });
  for (const frame of [turned.frames[1], turned.frames[turned.frames.length - 2]]) frame[2] = 40;
  for (const frame of [turned.frames[2], turned.frames[turned.frames.length - 3]]) frame[2] = 80;
  for (const frame of [turned.frames[3], turned.frames[turned.frames.length - 4]]) frame[2] = 120;
  for (const frame of [turned.frames[4], turned.frames[turned.frames.length - 5]]) frame[2] = 160;
  assert.equal(check(turned, TODAY), null);
  assert.match(check(turned, narrow) ?? 'taken', /takes joint 2 160 counts, farther than 150, this lamp's yaw reach/);
  const up = bent('up', (file) => { for (const frame of file.frames) frame[0] = -frame[0] * 9; });
  assert.match(check(up, TODAY) ?? 'taken', /takes joint 0 -216 counts, farther than 200/);
  assert.equal(check(up, WIDE), null);
  assert.equal(check(bent('down', (file) => { for (const frame of file.frames) frame[0] *= 9; }), WIDE), null);
  assert.match(check(bent('upper', (file) => { for (const frame of file.frames) frame[0] = -frame[0] * 10; }), WIDE) ?? 'taken', /takes joint 0 -400 counts, farther than 398, this lamp's reach$/);
});

test('a name the lamp takes is made of any name, and never one of its own gestures\'', () => {
  assert.equal(moveName('Big Sneeze!'), 'big_sneeze');
  assert.equal(moveName('nod'), 'school_nod');
  assert.equal(moveName('look_up'), 'school_look_up');
  assert.equal(moveName('  '), 'move');
  assert.equal(moveName('a'.repeat(60)).length, 32);
  for (const name of ['Big Sneeze!', 'nod', 'peek-left', 'ÉTÉ', 'a'.repeat(60), '']) assert.equal(check(good(moveName(name))), null, name);
  for (const own of OWN_GESTURES) assert.match(check(good(own)) ?? 'taken', /body's own gestures/);
});

test('every move the page makes is one the lamp takes, as it is sent', () => {
  const drafts: Draft[] = [
    { parts: [{ clip: 'nod', size: 2, speed: 0.8 }, { hold: 0.2 }, { clip: 'nod', size: 1.3, speed: 0.9 }] },
    { parts: [{ keys: [{ at: 0.3, yaw: 40, roll: 30, ease: 'spring' }, { at: 0.6, yaw: -40, roll: -30, ease: 'in' }, { at: 0.9, elbow: 30, pitch: 30, ease: 'out' }] }, { hold: 0.2 }] },
    { parts: [{ keys: [{ at: 2, shoulder: -60, elbow: -65, pitch: -30 }] }, { hold: 0.5 }, { clip: 'happy', size: 0.5 }] },
    { parts: [{ clip: 'headshake', from: 1, to: 3.5, size: 3 }] },
    { parts: [{ keys: [{ at: 1, pitch: 34.9, roll: 87.7, yaw: 99, elbow: 33.2 }, { at: 2, pitch: -89.2, roll: -90.7, yaw: -94.4, elbow: -74.7 }] }] },
  ];
  for (const draft of drafts) {
    const { motion, report } = made(draft);
    assert.ok(motion && report.ok, `${JSON.stringify(draft).slice(0, 80)}: ${report.problems.join(' ')}`);
    within(motion);
    const file = lampMove(motion, 'made');
    assert.equal(file.step_ms, 40);
    assert.ok(file.frames.length <= 251);
    assert.deepEqual(file.frames[0], [0, 0, 0, 0, 0]);
    assert.deepEqual(file.frames[file.frames.length - 1], [0, 0, 0, 0, 0]);
    assert.ok(file.frames.every((frame) => frame.every(Number.isInteger)));
  }
});

test('a move is fitted to a lamp that reaches less: smaller, whole, and as long as it was', () => {
  const { motion } = made({ parts: [{ keys: [{ at: 1.2, yaw: 80, pitch: 20, elbow: 10 }] }, { hold: 0.4 }] });
  within(motion!);
  assert.match(check(lampMove(motion!, 'turn'), TODAY) ?? 'taken', /farther than 250, this lamp's yaw reach/);
  const small = fitted(motion!, TODAY);
  // (the base's turn asks the most of what today's reach gives: 80 degrees against 21.9)
  assert.ok(Math.abs(small.factor - limitsOf(TODAY).yaw[1] / 80) < 0.001, `${small.factor}`);
  assert.equal(small.motion.frames.length, motion!.frames.length);
  assert.equal(small.motion.fps, motion!.fps);
  assert.deepEqual(small.motion.light, motion!.light);
  // (every joint by the same share: its shape stays)
  motion!.frames.forEach((frame, i) => assert.ok(near(small.motion.frames[i], frame.map((value) => value * small.factor), 0.006)));
  within(small.motion, TODAY);
  assert.deepEqual(toCounts(small.motion.frames[0]), [0, 0, 0, 0, 0]);
  // (one already inside is left as it is)
  const kept = fitted(small.motion, TODAY);
  assert.equal(kept.factor, 1);
  assert.equal(kept.motion, small.motion);
  assert.equal(fitted(motion!, WIDE).motion, motion);
});

// The body works a speed out in single precision (crates/body/src/moves.rs check_reach: `f32::from(step_ms) / 1_000.0`,
// the difference over it, and `FASTEST[joint] + 2.0 / step`), and a speed right on the bound falls on one side or the
// other by that alone. These are the two the reader of #9256 found the mirror on the wrong side of, in doubles, and
// what the body's own check said to each when asked through lamp-sim's door (1 December 2026).
const pulse = (stepMs: number, frames: number, at: number, joint: number, counts: number): LampMove => ({
  name: 'pulse', step_ms: stepMs,
  frames: Array.from({ length: frames }, (_, i) => { const frame = [0, 0, 0, 0, 0]; if (i === at) frame[joint] = counts; return frame; }),
});

test('a speed right on the bound is judged in single precision, as the body judges it', () => {
  // 56 counts of the head's pitch in a 60 ms step: over its 900 a second there, and exactly on it in doubles
  assert.match(check(pulse(60, 26, 13, 0, 56)) || '', /^frame 13 asks joint 0 for 933 counts a second, faster than 900$/);
  // 47 counts of the base's yaw in a 45 ms step: inside its 1,000 a second there, and over it in doubles
  assert.equal(check(pulse(45, 35, 17, 2, 47)), null);
  // (and one count either side of each is as plain in both)
  assert.equal(check(pulse(60, 26, 13, 0, 55)), null);
  assert.match(check(pulse(45, 35, 17, 2, 48)) || '', /asks joint 2 for 1067 counts a second, faster than 1000/);
});
