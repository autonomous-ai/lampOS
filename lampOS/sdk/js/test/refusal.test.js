// A refusal the lamp repeats is one line that counts, not a flood; and a lamp that has ended the lease is not asked for a new one by every step.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LEASE_GONE, createRefusals, leaseQuiet } from '../examples/twin/refusal.js';

test('the same refusal said many times in a second is one line, then one counting line', () => {
  let clock = 1_000_000;
  const said = [];
  const refused = createRefusals((m) => said.push(m), { now: () => clock });
  for (let i = 0; i < 30; i += 1) { refused('refused: lease_lost: lease_lost: released'); clock += 30; }
  assert.deepEqual(said, [{ type: 'said', text: 'refused: lease_lost: lease_lost: released' }], 'one line for thirty refusals in under a second');
  clock += 2_000;
  refused('refused: lease_lost: lease_lost: released');
  assert.deepEqual(said[1], { type: 'said', text: 'refused: lease_lost: lease_lost: released x 31', again: true }, 'the count, in one replacing line');
  refused('refused: lease_lost: lease_lost: released');
  assert.equal(said.length, 2, 'not again within two seconds');
  refused('refused: no_lease: none');
  assert.equal(said.at(-1).text, 'refused: no_lease: none', 'a different refusal is its own line');
  clock += 61_000;
  refused('refused: lease_lost: lease_lost: released');
  assert.deepEqual(said.at(-1), { type: 'said', text: 'refused: lease_lost: lease_lost: released' }, 'after a minute of quiet it is news again');
});

test('after the lease is gone the drag steps ask for no new one, the let-go does, and five seconds pass', () => {
  assert.ok(LEASE_GONE.has('lease_lost') && LEASE_GONE.has('no_lease') && !LEASE_GONE.has('busy'));
  assert.equal(leaseQuiet({ goneAt: 0, final: false, at: 10_000 }), false, 'no loss: asks');
  assert.equal(leaseQuiet({ goneAt: 10_000, final: false, at: 10_500 }), true, 'a step right after the loss: quiet');
  assert.equal(leaseQuiet({ goneAt: 10_000, final: true, at: 10_500 }), false, 'the slider let go: asks');
  assert.equal(leaseQuiet({ goneAt: 10_000, final: false, at: 15_001 }), false, 'five seconds on: asks again');
});
