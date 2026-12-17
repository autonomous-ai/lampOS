import assert from 'node:assert/strict';
import { test } from 'node:test';
import { look } from '../../src/customize/look.ts';

test('a name and skin that arrive before the panel are applied once it is there', () => {
  const shown: unknown[] = [];
  look.set({ name: 'Pip', skin: 'walnut' });
  look.attach({ set: (value) => shown.push(value), skins: () => [] });
  look.set({ name: 'Dot', skin: 'tide' });
  assert.deepEqual(shown, [{ name: 'Pip', skin: 'walnut' }, { name: 'Dot', skin: 'tide' }]);
});

test('only what the person changes is told to the keeper', () => {
  const kept: unknown[] = [];
  look.onChange((value) => kept.push(value));
  look.set({ name: 'From disk', skin: 'tide' });
  look.changed({ name: 'Typed', skin: 'loom' });
  assert.deepEqual(kept, [{ name: 'Typed', skin: 'loom' }]);
});
