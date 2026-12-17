import assert from 'node:assert/strict';
import { test } from 'node:test';
import { People, type Person } from '../../src/people.ts';

test('a paused visit stays at the script midpoint and switching clears the cast', () => {
  const group = new People();
  const visitor: Person = { id: 'mai', at: [-2, -1, 0], move: { from: [-2,-1,0], to: [0,-1,90], t0: 2, takes: 4 } };
  group.update([visitor], 4, 0);
  group.draw();
  const root = group.children[0];
  assert.equal(root.position.x, -1);
  assert.equal(root.position.z, -1);
  assert.equal(root.rotation.y, Math.PI / 4);
  group.update([], 4, 0);
  assert.equal(root.visible, false);
});

test('the cast is bounded and only a supplied position can draw a person', () => {
  const group = new People();
  group.update([{ id: 'nobody', at: [0, NaN, 0] }], 0, 0);
  assert.equal(group.children.length, 0);
  group.update(Array.from({length: 20}, (_,i) => ({id: String(i), at: [i,0,0]})), 0, 0);
  assert.equal(group.children.length, 6);
});
