// A draft made into a move: what the agent writes in a chat, held to the lamp's own checks.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FPS, HOME, JOINTS, LIMITS, MAX_COG_MM, MAX_SPEED, cogOffset, speedBetween } from '../src/lamp/body.ts';
import { CLIPS, LONGEST, made, recorded, seconds, toCSV, type Draft } from '../src/lamp/moves.ts';

const near = (a: number[], b: number[], by = 0.05) => a.every((value, i) => Math.abs(value - b[i]) <= by);
const within = (frames: number[][]) => {
  for (const frame of frames) {
    frame.forEach((value, i) => assert.ok(value >= LIMITS[JOINTS[i]][0] - 0.01 && value <= LIMITS[JOINTS[i]][1] + 0.01, `${JOINTS[i]} at ${value}`));
    assert.ok(cogOffset(frame) <= MAX_COG_MM + 0.01, `leans ${cogOffset(frame)} mm`);
  }
  for (let i = 1; i < frames.length; i += 1) assert.ok(speedBetween(frames[i - 1], frames[i], 1 / FPS) <= MAX_SPEED * 1.03, `pose ${i} asks ${speedBetween(frames[i - 1], frames[i], 1 / FPS)} deg/s`);
};

test('key poses become a move that starts and ends sitting at home', () => {
  const { move, report } = made({ parts: [{ keys: [{ at: 0.4, wrist_pitch: -5 }, { at: 0.8, wrist_pitch: -45 }, { at: 1.2, wrist_pitch: -5 }, { at: 1.6, wrist_pitch: -26.3 }] }] });
  assert.ok(report.ok, report.problems.join(' '));
  assert.ok(move);
  assert.ok(near(move.frames[0], HOME) && near(move.frames[move.frames.length - 1], HOME));
  assert.ok(Math.abs(seconds(move) - 1.6) < 0.1, `${seconds(move)} s`);
  const pitch = move.frames.map((frame) => frame[3]);
  assert.ok(Math.min(...pitch) < -44 && Math.max(...pitch) > -6);
  // (only the joint written moves)
  for (const frame of move.frames) [0, 1, 2, 4].forEach((i) => assert.ok(Math.abs(frame[i] - HOME[i]) < 0.01));
  within(move.frames);
  assert.match(report.reads.join('\n'), /wrist_pitch: -26 → -5 → -45 → -5 → -26/);
  assert.match(report.reads.join('\n'), /Ends sitting at home/);
});

test('a move left away from home is brought back, and one that says it is held stays', () => {
  const away: Draft = { parts: [{ keys: [{ at: 0.6, base_yaw: 40 }] }] };
  const back = made(away).move!;
  assert.ok(near(back.frames[back.frames.length - 1], HOME));
  const held = made({ ...away, ends: 'held' });
  assert.ok(held.move!.held);
  assert.ok(Math.abs(held.move!.frames[held.move!.frames.length - 1][0] - 40) < 0.05);
  assert.match(held.report.reads.join('\n'), /Ends held at base_yaw 40/);
});

test('a move too fast for the servo is slowed, never refused, and says so', () => {
  const { move, report } = made({ parts: [{ keys: [{ at: 0.1, base_yaw: 80 }, { at: 0.2, base_yaw: -80 }] }] });
  assert.ok(report.ok);
  assert.ok(report.asked > MAX_SPEED);
  assert.ok(seconds(move!) > 1.5, `${seconds(move!)} s`);
  assert.match(report.notes.join(' '), /slowed/);
  within(move!.frames);
});

test('a pose past a joint limit is flattened there and said', () => {
  const { move, report } = made({ parts: [{ keys: [{ at: 1, wrist_roll: 85 }] }] });
  assert.ok(report.ok);
  assert.ok(Math.max(...move!.frames.map((frame) => frame[4])) <= 60.01);
  assert.match(report.notes.join(' '), /wrist_roll was asked 25 degrees past its limit/);
});

test('a move that would tip the lamp is refused, with the pose and the way back', () => {
  // (the arm as far forward and down as its joints go: the real lamp refuses a recording that leans like this)
  const poses = [[0, 67, -11, 57, 8], [0, 67, 77, -89, 8], [0, -2, -11, 57, 8], [0, -2, 77, 57, 8], [0, 67, -11, -89, 8]];
  const far = poses.map((pose) => ({ pose, mm: cogOffset(pose) })).sort((a, b) => b.mm - a.mm)[0];
  assert.ok(far.mm > MAX_COG_MM, `the furthest of these leans only ${far.mm} mm`);
  const [, base_pitch, elbow_pitch, wrist_pitch] = far.pose;
  const { move, report } = made({ parts: [{ keys: [{ at: 1.5, base_pitch, elbow_pitch, wrist_pitch }] }] });
  assert.equal(move, null);
  assert.equal(report.ok, false);
  assert.match(report.problems[0], /leans \d+(\.\d+)? mm off its base, past the 22 mm/);
  assert.match(report.problems[0], /Taking (base_pitch|elbow_pitch|wrist_pitch|wrist_roll) (up|down) by 6 there brings it to \d+(\.\d+)? mm\./);
});

test("one of the lamp's own moves can be bent: a piece of it, slower, bigger, mirrored, again", () => {
  const whole = made({ parts: [{ clip: 'nod' }] });
  assert.ok(whole.report.ok, whole.report.problems.join(' '));
  assert.ok(Math.abs(seconds(whole.move!) - 2.95) < 0.2, `${seconds(whole.move!)} s`);
  const slow = made({ parts: [{ clip: 'nod', speed: 0.5 }] });
  assert.ok(seconds(slow.move!) > seconds(whole.move!) * 1.8);
  const swing = (frames: number[][], i: number) => Math.max(...frames.map((frame) => frame[i])) - Math.min(...frames.map((frame) => frame[i]));
  const big = made({ parts: [{ clip: 'headshake', size: 1.5 }] });
  const plain = made({ parts: [{ clip: 'headshake' }] });
  assert.ok(swing(big.move!.frames, 0) > swing(plain.move!.frames, 0) * 1.3);
  const mirrored = made({ parts: [{ clip: 'shy', mirror: true }] });
  const shy = made({ parts: [{ clip: 'shy' }] });
  const peak = (frames: number[][]) => frames.reduce((best, frame) => (Math.abs(frame[0] - HOME[0]) > Math.abs(best - HOME[0]) ? frame[0] : best), HOME[0]);
  assert.ok(Math.sign(peak(mirrored.move!.frames) - HOME[0]) === -Math.sign(peak(shy.move!.frames) - HOME[0]) || swing(shy.move!.frames, 0) < 3);
  const twice = made({ parts: [{ clip: 'nod', repeat: 2 }] });
  assert.ok(seconds(twice.move!) > seconds(whole.move!) * 1.8);
  for (const one of [whole, slow, big, mirrored, twice]) within(one.move!.frames);
  assert.match(made({ parts: [{ clip: 'moonwalk' }] }).report.problems[0], /no recorded move called "moonwalk"/);
});

test('light and sounds are kept on the move, on its own clock', () => {
  const { move, report } = made({
    parts: [{ keys: [{ at: 0.1, base_yaw: 80 }, { at: 0.2, base_yaw: -80 }] }, { hold: 0.5 }],
    light: [{ at: 0, color: '#FFB347', effect: 'breathing', speed: 0.5 }, { at: 0.2, color: '#66d4ff', effect: 'pulse' }],
    sounds: [{ at: 0.2, sound: 'chirp-up' }],
  });
  assert.ok(report.ok, report.problems.join(' '));
  assert.deepEqual(move!.light[0], { t: 0, color: '#ffb347', effect: 'breathing', speed: 0.5 });
  // (written at 0.2 s, where the fast turn ends: the turn was slowed, so the light changes when it ends on the slowed clock)
  assert.ok(move!.light[1].t > 1.5, `the light changes at ${move!.light[1].t} s`);
  assert.equal(move!.sounds[0].t, move!.light[1].t);
  assert.match(made({ parts: [{ hold: 1 }], light: [{ color: 'orange' }] }).report.problems[0], /hex colour/);
  assert.match(made({ parts: [{ hold: 1 }], sounds: [{ at: 0, sound: 'roar' }] }).report.problems[0], /sound is one of/);
});

test('a draft that is not one says what it lacks', () => {
  assert.match(made({ parts: [] }).report.problems[0], /needs parts/);
  assert.match(made({ parts: [{ clip: 'nod', hold: 1 }] }).report.problems[0], /exactly one of/);
  assert.match(made({ parts: [{ keys: [{ at: 1, neck: 10 } as never] }] }).report.problems[0], /neck is not a joint/);
  assert.match(made({ parts: [{ clip: 'scanning', repeat: 2 }] }).report.problems[0], new RegExp(`${LONGEST} s at most`));
});

test("the lamp's own moves play as the lamp plays them, and go out as a recording HAL takes", () => {
  for (const name of Object.keys(CLIPS)) {
    const move = recorded(name, [{ t: 0, color: '#ffd9a8', effect: 'solid', speed: 1 }]);
    assert.equal(move.fps, 30);
    within(move.frames);
  }
  const csv = toCSV(recorded('nod', []));
  const [head, first, ...rest] = csv.trim().split('\n');
  assert.equal(head, 'timestamp,base_yaw.pos,base_pitch.pos,elbow_pitch.pos,wrist_pitch.pos,wrist_roll.pos');
  assert.equal(first.split(',').length, 6);
  assert.equal(first.split(',')[0], '0');
  assert.ok(rest.length > 80);
});
