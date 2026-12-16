// The body's numbers, held to the lamp's own: the vectors here are the ones the lamp's body tests itself with
// (crates/body/src/cog.rs and moves.rs, their `mod tests`), and the figures its documents give (docs/body.md, "Moves
// from files"; docs/lamp.model.json).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CEILING, DEG, FASTEST, FASTEST_DPS, FPS, HOME, JOINTS, LIMITS, LONGEST, MAX_COG_MM, SHORTEST, STAND, TODAY, WIDE, clamped, cogOffset, cogXY, fromCounts, hurry,
  joints, limitsOf, offAxisMm, resampled, speedBetween, stretched, tilt, toCounts, worstFrame } from '../src/lamp/body.ts';
import { CLIPS } from '../src/lamp/motion.ts';

const close = (a: number, b: number, by: number, what: string) => assert.ok(Math.abs(a - b) <= by, `${what}: ${a} is not ${b}`);

test('the centre of gravity is the lamp\'s own, on the motor readings its body is checked on', () => {
  // (cog.rs the_centre_of_gravity_is_v1s_on_the_motor_readings_v1_was_checked_on: lamp-4ace at rest and standing, by the servos' IDs)
  close(offAxisMm([2023, 2052, 2047, 2053, 1950]), 17.851, 0.03, 'at rest');
  close(offAxisMm([2023, 2558, 2503, 2053, 1820]), 1.553, 0.03, 'standing');
  // (a count no servo can be at is infinitely far, never clamped)
  assert.equal(offAxisMm([2023, 2052, 37639, 2053, 1950]), Infinity);
  assert.equal(offAxisMm([2023, 2052, -1, 2053, 1950]), Infinity);
  assert.equal(MAX_COG_MM, 22);
});

test('turning the base or the head moves the lean round and never changes how far it is', () => {
  const pose = [10, 0, 0, 15, -20];
  for (const yaw of [-90, -30, 45, 95]) close(cogOffset([10, 0, yaw, 15, -20]), cogOffset(pose), 1e-9, `at yaw ${yaw}`);
  const [x, y] = cogXY(pose), [turnedX, turnedY] = cogXY([10, 0, 90, 15, -20]);
  close(Math.hypot(turnedX, turnedY), Math.hypot(x, y), 1e-9, 'a quarter turn');
  assert.ok(Math.abs(turnedX - x) > 1 || Math.abs(turnedY - y) > 1, 'the lean went round with the base');
});

test('a pose is degrees from standing, and counts only at the door: the head\'s pitch up is fewer counts', () => {
  assert.equal(DEG, 360 / 4096);
  assert.deepEqual(toCounts(HOME), [0, 0, 0, 0, 0]);
  assert.deepEqual(toCounts([10, 10, 10, 10, 10]), [-114, 114, 114, 114, 114]);
  assert.deepEqual(toCounts(fromCounts([-45, 3, -7, 51, 92])), [-45, 3, -7, 51, 92]);
  // (the lamp standing is the reference lamp's own stand pose: docs/body.md and docs/lamp.model.json)
  assert.deepEqual(STAND, [1900, 2044, 2015, 2639, 2570]);
  assert.ok(cogOffset(HOME) < 5, `standing it leans ${cogOffset(HOME)} mm`);
});

test('the two reaches are the lamp\'s: what any lamp takes today, and what one on its own hardware\'s ranges takes', () => {
  // (moves.rs FARTHEST each side)
  assert.deepEqual(TODAY, { low: [200, 200, 250, 350, 350], high: [200, 200, 250, 350, 350] });
  // (docs/body.md, lamp-75c9: "yaw 1,075 down and 1,127 up ..., roll 1,032 and 998, pitch 398 up and 1,016 down"; for
  // the head's pitch, up is toward fewer counts)
  assert.deepEqual([WIDE.low[0], WIDE.high[0], WIDE.low[1], WIDE.high[1], WIDE.low[2], WIDE.high[2]], [398, 1016, 1032, 998, 1075, 1127]);
  // (the arm as body.rs app_reach_of works it out: 90% of the way from the stand to each end of its window, which is
  // from folded to stood up and 420 either side; lamp-75c9 folds at 2,076 and 2,045 and stands at 2,639 and 2,570)
  const arm = (folded: number, stood: number) => [Math.floor(((stood - (folded - 420)) * 90) / 100), Math.floor((420 * 90) / 100)];
  assert.deepEqual([WIDE.low[3], WIDE.high[3]], arm(2076, 2639));
  assert.deepEqual([WIDE.low[4], WIDE.high[4]], arm(2045, 2570));
  // (and neither is past what the lamp's door lets through for any lamp: moves.rs CEILING)
  for (const reach of [TODAY, WIDE]) reach.low.forEach((_, i) => assert.ok(reach.low[i] <= CEILING[i] && reach.high[i] <= CEILING[i]));
});

test('a reach in degrees is a hair inside it, so a pose inside never rounds to a count outside', () => {
  for (const reach of [TODAY, WIDE]) {
    const limits = limitsOf(reach);
    JOINTS.forEach((joint, i) => {
      const [least, most] = limits[joint];
      const low = [0, 0, 0, 0, 0], high = [0, 0, 0, 0, 0];
      low[i] = least; high[i] = most;
      for (const pose of [low, high]) {
        const count = toCounts(pose)[i];
        assert.ok(count >= -reach.low[i] && count <= reach.high[i], `${joint} at ${pose[i]} is ${count} counts`);
        // (and no further inside than a tenth of a degree and a count's rounding)
        assert.ok(count < 0 ? reach.low[i] + count <= 2 : reach.high[i] - count <= 2, `${joint} at ${pose[i]} is ${count} counts of ${count < 0 ? reach.low[i] : reach.high[i]}`);
      }
    });
  }
  assert.deepEqual(LIMITS, limitsOf(WIDE));
  // (the head's pitch: up is its positive side, and the side with fewer counts)
  assert.ok(LIMITS.pitch[1] < 35 && LIMITS.pitch[1] > 34.5 && LIMITS.pitch[0] > -89.4 && LIMITS.pitch[0] < -89);
  assert.deepEqual(clamped([200, -200, 200, -200, 200]), [LIMITS.pitch[1], LIMITS.roll[0], LIMITS.yaw[1], LIMITS.shoulder[0], LIMITS.elbow[1]]);
});

test('each joint has its own top speed, and a move is slowed only where one is asked for more', () => {
  assert.deepEqual(FASTEST, [900, 1300, 1000, 800, 800]);
  assert.deepEqual(FASTEST_DPS.map((value) => Math.round(value)), [79, 114, 88, 70, 70]);
  // (30 degrees of the elbow in 0.2 s is 150 a second, more than twice what it may: the step is stretched to 30 / 70.3 s)
  const times = [0, 0.2, 0.4], frames = [[0, 0, 0, 0, 0], [0, 0, 0, 0, 30], [0, 0, 0, 0, 30]];
  assert.equal(hurry(frames[0], frames[1], 0.2).joint, 'elbow');
  close(hurry(frames[0], frames[1], 0.2).share, 150 / FASTEST_DPS[4], 1e-9, 'its share');
  const slow = stretched(times, frames);
  close(slow[1], 30 / FASTEST_DPS[4], 1e-9, 'the stretched step');
  close(slow[2] - slow[1], 0.2, 1e-9, 'a step that asks nothing keeps its time');
  // (the same 30 degrees of the head's roll, which may go 114 a second, needs less)
  close(stretched(times, [[0, 0, 0, 0, 0], [0, 30, 0, 0, 0], [0, 30, 0, 0, 0]])[1], 30 / FASTEST_DPS[1], 1e-9, 'the roll');
  close(speedBetween(frames[0], frames[1], 0.2), 150, 1e-9, 'deg/s');
});

test('a move is put on an even grid that ends on its last pose, with nothing asked faster than it was', () => {
  assert.equal(FPS, 25);
  assert.equal(SHORTEST, 1.5);
  assert.equal(LONGEST, 10);
  const times = [0, 0.5, 1.03], frames = [[0, 0, 0, 0, 0], [0, 0, 10, 0, 0], [0, 0, 0, 0, 0]];
  const played = resampled(times, frames, FPS);
  assert.equal(played.length, 27);                                         // (1.03 s is 25.75 steps of 40 ms: 26 steps)
  assert.deepEqual(played[0], [0, 0, 0, 0, 0]);
  assert.deepEqual(played[played.length - 1], [0, 0, 0, 0, 0]);
  close(Math.max(...played.map((frame) => frame[2])), 10, 0.5, 'its peak');
  for (let i = 1; i < played.length; i += 1) assert.ok(speedBetween(played[i - 1], played[i], 1 / FPS) <= 20 + 1e-6, `pose ${i}`);
  // (ten seconds is 251 poses, the most the lamp takes)
  assert.equal(resampled([0, 10], [[0, 0, 0, 0, 0], [0, 0, 0, 0, 0]], FPS).length, 251);
});

test('the face turns with the arm as the lamp is told it does: elbow less shoulder plus pitch', () => {
  for (const pose of [[10, 0, 0, 0, 0], [0, 0, 0, 20, 0], [0, 0, 0, 0, 25], [-15, 30, -40, 12, -30], [20, -10, 60, -25, -10], [5, 0, 0, -60, -60]]) {
    const turned = tilt(pose) - tilt(HOME), told = pose[4] - pose[3] + pose[0];
    close(((turned - told + 540) % 360) - 180, 0, 0.01, `the face at ${pose}`);
  }
  // (and the head is where the arm puts it: standing, a third of a metre up and a little ahead of the base; leaning the
  // shoulder forward takes it forward and down)
  const head = joints(HOME)[4], leaning = joints([0, 0, 0, 20, 0])[4];
  assert.ok(head[2] > 0.3 && head[2] < 0.36 && head[0] > 0.03 && head[0] < 0.09, `the head is at ${head}`);
  assert.ok(leaning[0] > head[0] + 0.05 && leaning[2] < head[2], `leaning, the head is at ${leaning}`);
});

test('the shoulder is what tips the lamp, and the elbow what saves it', () => {
  assert.ok(cogOffset([0, 0, 0, 20, 0]) < MAX_COG_MM && cogOffset([0, 0, 0, 30, 0]) > MAX_COG_MM);
  assert.ok(cogOffset([0, 0, 0, -30, 0]) < MAX_COG_MM && cogOffset([0, 0, 0, -40, 0]) > MAX_COG_MM);
  // (folded: both far down, the arm laid over the base)
  assert.ok(cogOffset([0, 0, 0, -70, -70]) < MAX_COG_MM);
  assert.ok(cogOffset([0, 0, 0, -50, -40]) < MAX_COG_MM && cogOffset([0, 0, 0, -50, 0]) > MAX_COG_MM);
  // (the elbow alone, and the head alone, never do)
  for (let elbow = LIMITS.elbow[0]; elbow <= LIMITS.elbow[1]; elbow += 5) assert.ok(cogOffset([0, 0, 0, 0, elbow]) < MAX_COG_MM, `elbow ${elbow}`);
  for (let pitch = LIMITS.pitch[0]; pitch <= LIMITS.pitch[1]; pitch += 5) assert.ok(cogOffset([pitch, 0, 0, 0, 0]) < MAX_COG_MM, `pitch ${pitch}`);
});

test('every one of the lamp\'s own clips is inside today\'s reach and the tip-over bound, as its body holds them', () => {
  assert.equal(Object.keys(CLIPS).length, 21);
  for (const [name, clip] of Object.entries(CLIPS)) {
    assert.deepEqual(clip.frames[0], [0, 0, 0, 0, 0], `${name} begins at nothing`);
    assert.deepEqual(clip.frames[clip.frames.length - 1], [0, 0, 0, 0, 0], `${name} ends at nothing`);
    assert.ok(clip.step_ms >= 40 && clip.step_ms <= 1000);
    // (crates/body/src/clips.rs tests: no clip takes a joint farther than 200, 200, 150, 350, 350 counts, or faster than FASTEST)
    for (const frame of clip.frames) toCounts(frame).forEach((count, i) => assert.ok(Math.abs(count) <= [200, 200, 150, 350, 350][i], `${name}: ${JOINTS[i]} at ${count} counts`));
    for (let i = 1; i < clip.frames.length; i += 1) {
      assert.ok(hurry(clip.frames[i - 1], clip.frames[i], clip.step_ms / 1000).share <= 1 + 2 / (clip.step_ms / 1000) / 800, `${name} frame ${i}`);
    }
    // (cog.rs every_built_in_clip_passes_v1s_rule: no frame within 85% of the bound on a deployed lamp's stand; the
    // reference lamp's stand here is some counts off those, so only the bound itself is held)
    const worst = worstFrame(clip.frames);
    assert.ok(worst.mm < MAX_COG_MM, `${name} leans ${worst.mm} mm at frame ${worst.index}`);
  }
});
