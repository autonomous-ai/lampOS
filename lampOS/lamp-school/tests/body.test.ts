// The body's checks, held to lampOS's own: tests/fixtures/hal.json is what hal/drivers/motors/recording_stability.py and
// recording_timing.py answer for the same poses and recordings (scripts/make-fixtures.py writes it).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { FPS, HOME, JOINTS, LIMITS, MAX_COG_MM, MAX_SPEED, clamped, cogOffset, cogXY, joints, resampled, speedBetween, stretched, worstFrame } from '../src/lamp/body.ts';
import { CLIPS } from '../src/lamp/moves.ts';

type Fixture = {
  max_dps: number;
  cog: { pose: number[]; xy: [number, number]; mm: number }[];
  recordings: Record<string, { worst: number; worst_index: number; played: number; stretched: number; first: number[]; middle: number[]; last: number[] }>;
};
const hal: Fixture = JSON.parse(readFileSync(new URL('./fixtures/hal.json', import.meta.url), 'utf8'));
const close = (a: number, b: number, by: number, what: string) => assert.ok(Math.abs(a - b) <= by, `${what}: ${a} is not ${b}`);

test('the centre of gravity is where HAL puts it, for 66 poses', () => {
  for (const one of hal.cog) {
    const [x, y] = cogXY(one.pose);
    close(x, one.xy[0], 1e-6, `x of ${one.pose}`);
    close(y, one.xy[1], 1e-6, `y of ${one.pose}`);
    close(cogOffset(one.pose), one.mm, 1e-6, `offset of ${one.pose}`);
  }
});

test('turning the base moves the lean round and never changes how far it is', () => {
  const pose = [0, 40, 20, 10, 0];
  for (const yaw of [-90, -30, 45, 100]) close(cogOffset([yaw, ...pose.slice(1)]), cogOffset(pose), 1e-9, `at yaw ${yaw}`);
});

test("every one of the lamp's own recordings is inside the limits and the tip-over bound, as on the lamp", () => {
  assert.equal(Object.keys(CLIPS).length, 29);
  for (const [name, clip] of Object.entries(CLIPS)) {
    for (const frame of clip.frames) assert.deepEqual(clamped(frame), frame, `${name} has a pose outside the joint limits`);
    const worst = worstFrame(clip.frames);
    assert.ok(worst.mm <= MAX_COG_MM, `${name} leans ${worst.mm} mm`);
    // (the recordings are kept to 2 decimals here: a hundredth of a degree moves the lean by under a hundredth of a mm)
    close(worst.mm, hal.recordings[name].worst, 0.02, `${name}'s worst lean`);
  }
});

test('a recording is slowed and put on 30 a second as HAL does it', () => {
  assert.equal(hal.max_dps, MAX_SPEED);
  for (const [name, clip] of Object.entries(CLIPS)) {
    const times = clip.frames.map((_, i) => i / (clip.hz || 20));
    const slow = stretched(times, clip.frames, MAX_SPEED);
    const want = hal.recordings[name];
    close(slow[slow.length - 1] - slow[0], want.stretched, 0.02, `${name}'s length once slowed`);
    const played = resampled(slow, clip.frames, FPS);
    assert.ok(Math.abs(played.length - want.played) <= 1, `${name}: ${played.length} poses, HAL plays ${want.played}`);
    // (its first, middle and last pose; where the count differs by the one a rounded time gives, the middle is a pose along)
    played[0].forEach((value, i) => close(value, want.first[i], 0.02, `${name} first ${JOINTS[i]}`));
    if (played.length === want.played) {
      played[played.length - 1].forEach((value, i) => close(value, want.last[i], 0.02, `${name} last ${JOINTS[i]}`));
      played[Math.floor(played.length / 2)].forEach((value, i) => close(value, want.middle[i], 0.6, `${name} middle ${JOINTS[i]}`));
    }
    for (let i = 1; i < played.length; i += 1) assert.ok(speedBetween(played[i - 1], played[i], 1 / FPS) <= MAX_SPEED * 1.02, `${name} turns a joint faster than ${MAX_SPEED} at pose ${i}`);
  }
});

test('the head is where the arm puts it', () => {
  const at = joints(HOME);
  assert.equal(at.length, 5);
  const head = at[4];
  // (sitting: the head is over the base's front, a third of a metre up)
  assert.ok(head[2] > 0.28 && head[2] < 0.38, `head ${head[2]} m up`);
  assert.ok(Math.abs(head[1]) < 0.02, `head ${head[1]} m to the side`);
  // (the base turned a quarter to the lamp's right: the head goes to its right, which is -y)
  const right = joints([90, ...HOME.slice(1)])[4];
  assert.ok(right[1] < -0.01 || Math.abs(head[0]) < 0.02, `turned right the head is at y ${right[1]}`);
  close(Math.hypot(right[0], right[1]), Math.hypot(joints([0, ...HOME.slice(1)])[4][0], joints([0, ...HOME.slice(1)])[4][1]), 1e-9, 'its reach');
});

test('a pose past a limit is brought to it', () => {
  assert.deepEqual(clamped([200, -50, 100, -120, 90]), JOINTS.map((joint, i) => LIMITS[joint][i === 0 || i === 2 || i === 4 ? 1 : 0]));
});
