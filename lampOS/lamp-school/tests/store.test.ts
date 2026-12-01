// The row's rules (src/store.ts): what a new row holds, where a new skill drops, what happens to
// the row when a skill goes.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FIRST_ROW, RECORDED, lampsOwn, type Skill } from '../src/lamp/skills.ts';
import { LEARN, SLOTS, rowNow, store } from '../src/store.ts';

const mine = (n: number): Skill => ({ ...lampsOwn()[0], id: `own:${n}`, name: `mine_${n}`, label: `Mine ${n}`, title: `Mine ${n}`, own: true });

test('a new row holds eight of the lamp\'s own and leaves the ninth free', () => {
  const row = rowNow(undefined, [], false);
  assert.equal(row.slots.length, SLOTS);
  assert.deepEqual(row.slots.slice(0, 8), FIRST_ROW);
  assert.equal(row.slots[8], null);
  assert.equal(RECORDED, 28);                                              // (the lamp's own recorded moves; the ones taught at the school come after them)
  assert.ok(lampsOwn().length >= RECORDED);
  for (const id of FIRST_ROW) assert.ok(lampsOwn().some((one) => one.id === id), `${id} is one of the lamp's own`);
});

test('a skill just taught drops into the first free slot, once; put elsewhere or taken out, it is not dropped in again', () => {
  const first = rowNow(undefined, [mine(1)], false);
  assert.equal(first.slots[8], 'own:1');
  const moved = { ...first, slots: first.slots.map((one) => (one === 'own:1' ? null : one)) };
  assert.equal(rowNow(moved, [mine(1)], false).slots.includes('own:1'), false);
});

test('with no free slot a new skill takes the place of the last of the lamp\'s own, never of the player\'s', () => {
  const full = rowNow({ slots: [...FIRST_ROW.slice(0, 7), 'own:1', 'own:2'], seen: [...lampsOwn().map((one) => one.id), 'own:1', 'own:2'] }, [mine(1), mine(2), mine(3)], false);
  assert.equal(full.slots[6], 'own:3');
  assert.deepEqual(full.slots.slice(7), ['own:1', 'own:2']);
  const all = Array.from({ length: 9 }, (_, i) => `own:${i + 1}`);
  const kept = rowNow({ slots: all, seen: [...lampsOwn().map((one) => one.id), ...all] }, [...all.map((_, i) => mine(i + 1)), mine(10)], false);
  assert.deepEqual(kept.slots, all);
});

test('a skill that is gone leaves the row, and the ones after it move up: never an empty slot before a skill', () => {
  const row = rowNow({ slots: ['lamp:nod', 'own:1', 'lamp:sad', null, 'lamp:shy', null, null, null, null], seen: ['own:1'] }, [], false);
  assert.deepEqual(row.slots, ['lamp:nod', 'lamp:sad', 'lamp:shy', null, null, null, null, null, null]);
});

test('the skill being taught has a free slot while there is one, and none when the row is full', () => {
  assert.equal(rowNow(undefined, [], true).slots[8], LEARN);
  const full = rowNow({ slots: [...FIRST_ROW, 'lamp:sad'], seen: lampsOwn().map((one) => one.id) }, [], true);
  assert.equal(full.slots.includes(LEARN), false);
});

test('the store: a try has its slot, is kept there under its name, can be moved, and is forgotten', () => {
  assert.deepEqual(store.get().row.slots.slice(0, 8), FIRST_ROW);
  store.learning(true);
  assert.equal(store.get().row.slots[8], LEARN);
  assert.equal(store.keep(mine(1)), 9);
  assert.equal(store.get().row.slots[8], 'own:1');
  assert.equal(store.get().learning, false);
  store.put(0, 'own:1');
  assert.equal(store.get().row.slots[0], 'own:1');
  assert.equal(store.get().row.slots.filter((one) => one === 'own:1').length, 1);
  assert.equal(store.get().row.slots.includes('lamp:greeting'), false);      // (what was in the slot is out of the row, and still among every skill)
  store.forget('own:1');
  assert.equal(store.get().own.length, 0);
  assert.equal(store.get().row.slots.includes('own:1'), false);
  assert.equal(store.get().row.slots[0], 'lamp:nod');
  // (a chat closed with its try not kept: the slot is free again)
  store.learning(true);
  store.learning(false);
  assert.equal(store.get().row.slots.includes(LEARN), false);
});
