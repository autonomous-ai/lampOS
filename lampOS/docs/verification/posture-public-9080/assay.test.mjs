import test from 'node:test';
import assert from 'node:assert/strict';
import { loadInputs, inventory, feature, classifyDelta, fitModel, projectionDemo } from './assay.mjs';

const input = loadInputs();

test('frozen inputs match the official checksum, declared schema and partition', () => {
  const inv = inventory(input);
  assert.equal(inv.rows, 4794);
  assert.equal(inv.columns, 102);
  assert.equal(inv.joints.length, 33);
  assert.equal(inv.participants, 13);
  assert.equal(inv.quality.cross_partition_duplicate_row_pairs.length, 0);
  assert.deepEqual(inv.quality.nonfinite_coordinates, {});
});

test('direction survives and strict thresholds do not turn recline into forward', () => {
  assert.equal(classifyDelta(20, 15), 'TLF');
  assert.equal(classifyDelta(-20, 15), 'TLB');
  assert.equal(classifyDelta(-20, 15, true), 'TLF');
  assert.equal(classifyDelta(15, 15), 'TUP');
  assert.equal(classifyDelta(-15, 15), 'TUP');
  assert.equal(classifyDelta(NaN, 15), 'unknown');
});

test('identical frontal orthographic coordinates do not imply equal depth direction', () => {
  const demo = projectionDemo();
  assert.deepEqual(demo.orthographic_xy[0], demo.orthographic_xy[1]);
  assert(Math.abs(demo.signed_tilts_degrees[0] - 20) < 1e-10);
  assert(Math.abs(demo.signed_tilts_degrees[1] + 20) < 1e-10);
});

test('feature rejects absent or inverted torso data and is translation/scale invariant', () => {
  const xyz = {};
  for (const side of ['left', 'right']) {
    for (const a of ['x', 'y', 'z']) {
      xyz[`${side}_hip_${a}`] = a === 'x' ? (side === 'left' ? -0.1 : 0.1) : 0;
      xyz[`${side}_shoulder_${a}`] = a === 'x' ? xyz[`${side}_hip_${a}`] : (a === 'y' ? -0.5 : -0.25);
    }
  }
  const value = feature({ xyz });
  assert(value.raw_theta > 0);
  const moved = Object.fromEntries(Object.entries(xyz).map(([k, v]) => [k, 3 * v + ({ x: 7, y: -2, z: 5 })[k.at(-1)]]));
  assert(Math.abs(value.raw_theta - feature({ xyz: moved }).raw_theta) < 1e-10);
  assert.equal(feature({ xyz: { ...xyz, left_shoulder_z: NaN } }), null);
  assert.equal(feature({ xyz: { ...xyz, left_shoulder_y: 0.5, right_shoulder_y: 0.5 } }), null);
});

test('training and threshold selection do not access any held-out geometry or labels', () => {
  const original = fitModel(input.rows, input.protocol);
  // Throwing accessors catch test leakage more strongly than shuffled labels.
  const guarded = input.rows.map(r => !input.protocol.split.test.includes(r.subject) ? r : {
    subject: r.subject,
    get upper() { throw new Error('Test label accessed during fit'); },
    get lower() { throw new Error('Test label accessed during fit'); },
    get xyz() { throw new Error('Test coordinates accessed during fit'); }
  });
  assert.deepEqual(fitModel(guarded, input.protocol), original);
});
