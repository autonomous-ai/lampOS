// The moves taught at the school itself (src/lamp/taught.json), which every visitor starts with: each is a draft, and
// must go on making a move the lamp takes: as it is written at the wide reach, and fitted to what any lamp takes today.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { HOME, JOINTS, LIMITS, MAX_COG_MM, TODAY, WIDE, hurry, worstFrame } from '../src/lamp/body.ts';
import { CLIPS, OWN_GESTURES, check, fitted, lampMove, made, seconds, type Draft } from '../src/lamp/motion.ts';
import { FITS, GESTURE_MOVES, MARKS, lampsOwn, wordOf } from '../src/lamp/moves.ts';

const taught = JSON.parse(readFileSync(new URL('../src/lamp/taught.json', import.meta.url), 'utf8')) as { name: string; label: string; title: string; mark: string; draft: Draft }[];

test('every move taught at the school is among the moves, under a name of its own that fits the row', () => {
  const all = lampsOwn();
  assert.equal(taught.length, 15);
  assert.equal(all.length, GESTURE_MOVES + taught.length);
  assert.equal(new Set(all.map((one) => one.id)).size, all.length);
  for (const one of taught) {
    const move = all.find((other) => other.id === `lamp:${one.name}`);
    assert.ok(move, `${one.label} is among the moves`);
    assert.equal(one.name, wordOf(one.label));
    assert.equal(CLIPS[one.name], undefined, `${one.name} is not the name of one of the lamp's own clips`);
    assert.equal(OWN_GESTURES.includes(one.name), false, `${one.name} is not the name of one of the lamp's own gestures`);
    assert.ok(one.label.length <= FITS, `"${one.label}" fits the row`);
    assert.ok((MARKS as readonly string[]).includes(one.mark), `${one.label}: "${one.mark}" is a drawing there is`);
    assert.ok(one.title.length > 8 && one.title.length <= 110, `${one.label} says what it is`);
  }
});

test('each one makes a move the lamp takes as it is written: inside the wide reach, no joint faster than it may go, never leaning past the base', () => {
  for (const one of taught) {
    const { motion, report } = made(one.draft);
    assert.ok(motion && report.ok, `${one.label}: ${report.problems.join(' ')}`);
    // (nothing of it is flattened at a reach: it plays as it is written)
    assert.equal(report.notes.some((note) => /past what it may reach/.test(note)), false, `${one.label}: ${report.notes.join(' ')}`);
    for (const frame of motion.frames) JOINTS.forEach((joint, i) => assert.ok(frame[i] >= LIMITS[joint][0] - 1e-6 && frame[i] <= LIMITS[joint][1] + 1e-6, `${one.label}: ${joint} at ${frame[i]}`));
    for (let i = 1; i < motion.frames.length; i += 1) {
      const asked = hurry(motion.frames[i - 1], motion.frames[i], 1 / motion.fps);
      assert.ok(asked.share <= 1.04, `${one.label}: the ${asked.joint} at ${asked.dps.toFixed(1)} degrees a second`);
    }
    assert.ok(worstFrame(motion.frames).mm <= MAX_COG_MM, `${one.label} leans ${worstFrame(motion.frames).mm.toFixed(1)} mm`);
    assert.ok(seconds(motion) >= 2.5 && seconds(motion) <= 10, `${one.label} lasts ${seconds(motion)} s`);
    assert.deepEqual(motion.frames[0], HOME, `${one.label} begins standing`);
    assert.deepEqual(motion.frames[motion.frames.length - 1], HOME, `${one.label} ends standing`);
    // (and the lamp's own check takes it, as it would be sent to a lamp on its hardware's ranges)
    assert.equal(check(lampMove(motion, one.name), WIDE), null, one.label);
  }
});

test('every move a visitor starts with, fitted to what any lamp takes today, is one that lamp takes', () => {
  const smaller: string[] = [];
  for (const move of lampsOwn()) {
    assert.equal(check(lampMove(move.motion, move.name), WIDE), null, `${move.label} as it is`);
    const { motion, factor } = fitted(move.motion, TODAY);
    assert.ok(factor > 0.2 && factor <= 1, `${move.label} is fitted by ${factor}`);
    assert.equal(motion.frames.length, move.motion.frames.length);
    assert.equal(check(lampMove(motion, move.name), TODAY), null, `${move.label} fitted to today's reach`);
    assert.ok(worstFrame(motion.frames).mm <= MAX_COG_MM, `${move.label} fitted leans ${worstFrame(motion.frames).mm.toFixed(1)} mm`);
    if (factor < 1) smaller.push(move.name);
  }
  // (the lamp's own gestures are inside today's reach as they are; the ones made smaller are among those taught here)
  for (const name of smaller) assert.ok(taught.some((one) => one.name === name), `${name} is made smaller`);
  assert.ok(smaller.length > 0);
});
