import test from 'node:test';
import assert from 'node:assert/strict';
import { lookOf } from '../../src/stagepeople.ts';

test('scene people keep one look: their own, the owner for you, else chosen by id', () => {
  const at: [number, number, number] = [0, 0, 0];
  assert.equal(lookOf({ id: 'you', at }), 'owner');
  assert.equal(lookOf({ id: 'ana', at }), 'ana');
  assert.equal(lookOf({ id: 'mia', at, appearance: 'young' }), 'young');
  assert.equal(lookOf({ id: 'walker', at }), lookOf({ id: 'walker', at }));
  assert.equal(lookOf({ id: 'x', at, appearance: 'nobody' }), lookOf({ id: 'x', at }));
});
