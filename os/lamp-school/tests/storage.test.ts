// What a browser kept before (under the page's earlier names, for the first lamp software's body) cannot be read as a
// move on the lamp's own body. The store reads its own names alone: such a browser starts with a new row and no error,
// and what it kept before is neither read nor taken away. (The same in a real browser: tests/e2e/page.spec.ts.)
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FIRST_ROW, lampsOwn, type Move } from '../src/lamp/moves.ts';

// (as the page wrote them then: a move of the player's own in the first slot, its poses in that body's own units and
// under that page's own word for it)
const EARLIER = {
  'lampschool.skills.v1': JSON.stringify([{ id: 'own:old1', name: 'strict_no', label: 'Strict no', title: 'A firm no', mark: 'shake', own: true,
    move: { fps: 30, frames: [[-2.4, 29.8, 27.1, -26.3, 8.2], [40, 29.8, 27.1, -26.3, 8.2], [-2.4, 29.8, 27.1, -26.3, 8.2]], light: [{ t: 0, color: '#ff4d3d', effect: 'solid', speed: 1 }], sounds: [] } }]),
  'lampschool.row.v1': JSON.stringify({ slots: ['own:old1', 'lamp:nod', 'lamp:music_groove', null, null, null, null, null, null], seen: ['own:old1', 'lamp:nod', 'lamp:music_groove'] }),
  'lampschool.sound.v1': 'false',
};

/** A browser's own keeping, as the store finds it: what is in it, and which names were asked for. */
function browser(holding: Record<string, string>) {
  const kept = new Map(Object.entries(holding)), read: string[] = [];
  (globalThis as { window?: unknown }).window = { localStorage: {
    getItem: (key: string) => { read.push(key); return kept.get(key) ?? null; },
    setItem: (key: string, value: string) => { kept.set(key, value); },
    removeItem: (key: string) => { kept.delete(key); },
  } };
  return { kept, read };
}
/** The store as a page that has just loaded has it (a copy of its own for each browser here). */
const loaded = async (which: string) => {
  const from: string = `../src/store.ts?${which}`;
  return (await import(from)) as typeof import('../src/store.ts');
};

test('a browser holding what the page kept under its earlier names starts with a new row and no error; the old is neither read nor taken away', async () => {
  const { kept, read } = browser(EARLIER);
  try {
    const { store } = await loaded('a-browser-from-before');
    assert.deepEqual(store.get().own, []);
    assert.deepEqual(store.get().row.slots, [...FIRST_ROW, null]);
    assert.equal(store.get().sound, false);                                 // (what is not a move is kept as it was: the sound, the AI)
    assert.equal(read.includes('lampschool.skills.v1'), false);
    assert.equal(read.includes('lampschool.row.v1'), false);
    assert.deepEqual(read.filter((key) => key.includes('moves') || key.includes('row')).sort(), ['lampschool.moves.v2', 'lampschool.row.v2']);
    // (a move put into the row, and one kept, are written under the new names; the old ones are as they were)
    store.put(8, 'lamp:dance_waltz');
    assert.equal(JSON.parse(kept.get('lampschool.row.v2')!).slots[8], 'lamp:dance_waltz');
    const mine: Move = { ...lampsOwn()[0], id: 'own:new1', name: 'mine', label: 'Mine', title: 'Mine', own: true };
    store.keep(mine);
    assert.equal((JSON.parse(kept.get('lampschool.moves.v2')!) as Move[])[0].id, 'own:new1');
    assert.equal(JSON.parse(kept.get('lampschool.row.v2')!).slots.includes('own:new1'), true);
    for (const [key, value] of Object.entries(EARLIER)) assert.equal(kept.get(key), value, `${key} is as it was`);
  } finally {
    delete (globalThis as { window?: unknown }).window;
  }
});

test('what is kept under the new names is read back, and one that is not a move there is left out', async () => {
  const good: Move = { ...lampsOwn()[1], id: 'own:kept1', name: 'kept', label: 'Kept', title: 'Kept', own: true };
  // (one with its poses under the earlier word, as a page from before would have written a move)
  const { motion, ...rest } = good;
  const before = { ...rest, id: 'own:kept2', move: motion };
  browser({ 'lampschool.moves.v2': JSON.stringify([good, before, 'not a move', null]),
    'lampschool.row.v2': JSON.stringify({ slots: ['own:kept1', 'own:kept2', 'lamp:nod', null, null, null, null, null, null], seen: ['own:kept1', 'own:kept2', 'lamp:nod'] }) });
  try {
    const { store } = await loaded('a-browser-of-now');
    assert.deepEqual(store.get().own.map((one) => one.id), ['own:kept1']);
    assert.deepEqual(store.get().row.slots.slice(0, 3), ['own:kept1', 'lamp:nod', null]);
  } finally {
    delete (globalThis as { window?: unknown }).window;
  }
});
