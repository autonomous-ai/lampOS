import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FrameBudget, idlePause, type Quality } from '../../src/quality.ts';

test('sustained pressure steps down twice and sustained fast drawing steps back up', () => {
  const budget = new FrameBudget();
  let now = 1000, level: Quality = budget.sample(now, 3, 'high');
  function frames(count: number, elapsed: number, draw: number) {
    for (let i = 0; i < count; i++) level = budget.sample(now += elapsed, draw, level);
    return level;
  }
  assert.equal(frames(79,25,25),'high');
  assert.equal(frames(1,25,25),'medium');
  assert.equal(frames(80,25,25),'low');
  assert.equal(frames(249,20,8),'low');
  assert.equal(frames(1,20,8),'medium');
  assert.equal(frames(250,20,8),'high');
  assert.equal(frames(79,25,25),'high');
  assert.equal(frames(1,60_000,3),'high');
  assert.equal(frames(1,25,25),'high');
});

test('the stage pausing at rest is not a slow frame, but a long gap or a slow draw is', () => {
  assert.equal(idlePause(33, 2), true);
  assert.equal(idlePause(40, 8), true);
  assert.equal(idlePause(16, 2), false);
  assert.equal(idlePause(60, 2), false);
  assert.equal(idlePause(33, 20), false);
});

test('quick frames between rest pauses never step quality down, but slow frames still do', () => {
  // Reviewer 4's probe: gaps alternate 33 and 16 ms with 3 ms draws; the 33 ms ones are the stage resting.
  const budget = new FrameBudget();
  let now = 1000, level: Quality = budget.sample(now, 3, 'high');
  for (let i = 0; i < 600; i++) {
    const gap = i % 2 ? 16 : 33;
    now += gap;
    if (idlePause(gap, 3)) budget.skip(now);
    else level = budget.sample(now, 3, level);
  }
  assert.equal(level, 'high');
  // The control: sustained slow drawing between the same pauses still steps down.
  for (let i = 0; i < 400; i++) {
    const gap = i % 2 ? 30 : 33;
    now += gap;
    if (idlePause(gap, 30)) budget.skip(now);
    else level = budget.sample(now, 30, level);
  }
  assert.equal(level, 'low');
});
