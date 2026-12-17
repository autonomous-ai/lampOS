import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FrameBudget, type Quality } from '../../src/quality.ts';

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

test('intentional idle skips preserve detail, but genuine stalls and expensive draws still lower it', () => {
  const budget = new FrameBudget();
  let now = 0, level: Quality = 'high';
  const run = (elapsed:number, cost:number, skipped:number, count:number) => {
    for (let n = 0; n < count; n++) level = budget.sample(now += elapsed, cost, level, skipped);
    return level;
  };
  assert.equal(run(33,4,1,200),'high');
  assert.equal(run(33,4,0,65),'medium');
  assert.equal(run(33,29,1,65),'low');
  assert.equal(run(33,4,1,160),'medium');
  assert.equal(run(33,4,1,160),'high');
  assert.equal(run(55,4,1,40),'medium');
});
