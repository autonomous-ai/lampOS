// The twin draws a joint turned about its axis by sign * (deg - zero) from the CAD's upright pose (README, "The model"): for an arm joint the
// zero is the lamp's own stand, so a stood lamp is drawn upright and a folded one (deg 0 from the fold) the stand's angle below it.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { drawnZero, limitsOf } from '../examples/twin/reach.js';

const model = JSON.parse(readFileSync(new URL('../src/lamp.model.json', import.meta.url), 'utf8'));
const joint = (name) => model.joints.find((j) => j.name === name);
const turn = (name, zero, deg) => joint(name).sign * (deg - zero);
// `get body` of a lamp whose arm stands 52.7 and 48.6 degrees from its fold (600 and 553 counts).
const BODY = { stands: true, joints: {
  shoulder: { min_deg: 0, max_deg: 60, folded_counts: 2048, stand_counts: 2648 }, elbow: { min_deg: 0, max_deg: 56, folded_counts: 2048, stand_counts: 2601 },
  yaw: { min_deg: -3, max_deg: 3 },
} };

test('a stood arm is drawn at the CAD upright and a folded one the stand angle below it, for the lamp\'s own stand', () => {
  const limits = limitsOf(BODY);
  for (const name of ['shoulder', 'elbow']) {
    const zero = drawnZero(limits[name], joint(name).zero_deg, undefined);
    assert.equal(zero, limits[name].pose.stand, `${name}: the zero is this lamp's stand`);
    assert.equal(Math.abs(turn(name, zero, limits[name].pose.stand)), 0, `${name}: at its stand the bone is at the CAD's upright (the rest)`);
    assert.equal(Math.abs(turn(name, zero, 0)), Math.abs(limits[name].pose.stand), `${name}: folded is the stand's angle from upright`);
  }
  assert.ok(Math.abs(limits.shoulder.pose.stand - 52.7) < 0.1 && Math.abs(limits.elbow.pose.stand - 48.6) < 0.1);
});

test('a zero set by hand wins, and a joint with no stand keeps the model\'s', () => {
  const limits = limitsOf(BODY);
  assert.equal(drawnZero(limits.shoulder, 49.5, 12), 12, 'the hand-set zero');
  assert.equal(drawnZero(limits.shoulder, 49.5, 0), 0, 'a hand-set zero of 0 is a zero');
  assert.equal(drawnZero(limits.yaw, 0, undefined), 0, 'yaw does not stand');
  assert.equal(drawnZero(undefined, 49.5, undefined), 49.5, 'a lamp that says nothing keeps the model\'s zero');
  assert.equal(drawnZero(limitsOf({ stands: false, joints: BODY.joints }).shoulder, 49.5, undefined), 49.5, 'a lamp that does not stand');
});
