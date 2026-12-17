import { test } from 'node:test';
import assert from 'node:assert/strict';
import { runWatcher } from '../../src/rooms/runs.ts';

test('the first stage only records the run, so a room opened mid-moment keeps what it shows', () => {
  const newRun = runWatcher();
  assert.equal(newRun({ run: 4 }), false);
  assert.equal(newRun({ run: 4 }), false);
  assert.equal(newRun({ run: 5 }), true);
  assert.equal(newRun({ run: 5 }), false);
});

test('a missing run number is still a run, and odd messages do not throw', () => {
  const newRun = runWatcher();
  assert.equal(newRun(null), false);
  assert.equal(newRun({ run: 1 }), true);
  assert.equal(newRun({}), true);
});
