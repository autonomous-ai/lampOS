import test from 'node:test';
import assert from 'node:assert/strict';
import { lookOf } from '../../src/stagepeople.ts';

test('scene people keep one look: their own, the owner for you, else chosen by id', () => {
  const at: [number, number, number] = [0, 0, 0];
  assert.equal(lookOf({ id: 'you', at }), 'owner');
  assert.equal(lookOf({ id: 'ana', at }), 'ana');
  assert.equal(lookOf({ id: 'mia', at, appearance: 'young' }), 'young');
  assert.equal(lookOf({ id: 'mia', name: 'Mia', at }), 'teen', 'the study desk\'s Mia is the youngest look');
  assert.equal(lookOf({ id: 'kid', at, appearance: 'teen' }), 'teen');
  assert.equal(lookOf({ id: 'walker', at }), lookOf({ id: 'walker', at }));
  assert.equal(lookOf({ id: 'kenji', name: 'Kenji', at }), 'ren', 'a Japanese man looks like one');
  assert.equal(lookOf({ id: 'lucia', name: 'Lucía', at }), 'young', 'accents do not matter');
  assert.equal(lookOf({ id: 'guest2', name: 'Priya Shah', at }), 'ana', 'the first name decides');
  assert.equal(lookOf({ id: 'x', at, appearance: 'nobody' }), lookOf({ id: 'x', at }));
});
