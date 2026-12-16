// dock.js: the words for an answer and which controls the lamp's grants allow.
import assert from 'node:assert/strict';
import test from 'node:test';
import { createDock, escapeInDock, wordsFor, availability, SOUNDS, AIRS } from '../examples/twin/dock.js';
import { STIMULI, describe } from '../examples/twin/controls.js';

test('an answer is shown in the lamp\'s words, a plain "done" as "sent to the lamp", a refusal as it came, and silence never', () => {
  assert.deepEqual(wordsFor({ ok: true, answer: 'done' }), { text: 'sent to the lamp', ok: true });
  assert.deepEqual(wordsFor({ ok: true, answer: 'ignored: the same stroke (one touch per 0.8 s)' }), { text: 'ignored: the same stroke (one touch per 0.8 s)', ok: true });
  assert.deepEqual(wordsFor({ ok: false, answer: 'no_grant: not granted: hear' }), { text: 'no_grant: not granted: hear', ok: false });
  assert.deepEqual(wordsFor({ ok: false, answer: '' }), { text: 'the lamp did not answer', ok: false });
  assert.deepEqual(wordsFor(undefined), { text: 'the lamp did not answer', ok: false });
});

test('a stimulus the grants do not allow is off with its reason; a missing one says so', () => {
  const table = describe('lamp-sim', { grants: ['body', 'light'] });
  const off = availability(table, ['arrive', 'hear', 'sound', 'nothing']);
  assert.equal(off.arrive, undefined);
  assert.match(off.hear, /did not grant hear/);
  assert.equal(off.sound, undefined);
  assert.match(off.nothing, /no such stimulus/);
});

test('every dock control names a stimulus the try-it table has, and a real lamp (no stimuli) gets no dock', () => {
  const ids = new Set(STIMULI.map((s) => s.id));
  for (const id of ['arrive', 'leave', 'hand', 'hear', 'sound', 'air']) assert.ok(ids.has(id), id);
  const sound = STIMULI.find((s) => s.id === 'sound').fields[0].options ?? [];
  for (const [id] of SOUNDS) assert.ok(sound.length === 0 || sound.includes(id), id);
  const air = STIMULI.find((s) => s.id === 'air').fields[0].options ?? [];
  for (const [id] of AIRS) assert.ok(air.length === 0 || air.includes(id), id);
  assert.equal(createDock({ view: {}, hot: {}, table: describe('real', { grants: [] }) }), null);
  assert.equal(createDock({ view: {}, hot: null, table: describe('lamp-sim', { grants: ['hear'] }) }), null);
});

test('Escape inside the dock closes the menus and stops there, so the page\'s Escape-is-STOP never sees it; other keys pass', () => {
  let closed = 0;
  const handler = escapeInDock(() => { closed += 1; });
  const escape = { key: 'Escape', stopped: false, stopPropagation() { this.stopped = true; } };
  handler(escape);
  assert.equal(closed, 1);
  assert.equal(escape.stopped, true, 'the Escape went on to the document, which presses STOP');
  const other = { key: 'a', stopped: false, stopPropagation() { this.stopped = true; } };
  handler(other);
  assert.equal(closed, 1);
  assert.equal(other.stopped, false);
});
