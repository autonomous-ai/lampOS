// hotspots.js: what a hand on the lamp in the picture sends, with the real inputs' thresholds, against a fake link and clock.
import assert from 'node:assert/strict';
import test from 'node:test';
import { STIMULI } from '../examples/twin/controls.js';
import { BUTTON_LONG_MS, HEAD_PET_MS, SPOTS, createHotspots } from '../examples/twin/hotspots.js';

function rig() {
  let at = 1000;
  const timers = [];
  const sent = [];
  const deps = {
    now: () => at,
    send: (m) => { sent.push(m); return true; },
    after: (fn, ms) => { const t = { fn, due: at + ms, live: true }; timers.push(t); return t; },
    cancel: (t) => { t.live = false; },
  };
  const advance = (ms) => { at += ms; for (const t of timers) if (t.live && t.due <= at) { t.live = false; t.fn(); } };
  return { hot: createHotspots(deps), sent, advance };
}

test('every spot gesture names a stimulus the try-it table has', () => {
  const ids = new Set(STIMULI.map((s) => s.id));
  for (const spot of Object.values(SPOTS)) for (const [name] of Object.values(spot)) assert.ok(ids.has(name), name);
  for (const name of ['arrive', 'leave', 'hand', 'hear', 'sound', 'air']) assert.ok(ids.has(name), name);
});

test('the head: a quick press is a tap, a hold of 0.6 s is one pet, and release after a pet adds nothing', async () => {
  const { hot, sent, advance } = rig();
  assert.ok(hot.press('head', 1));
  advance(200);
  hot.release(1);
  assert.deepEqual(sent.map((m) => [m.name, m.args]), [['touch', { kind: 'tap' }]]);
  advance(1000);
  hot.press('head', 2);
  advance(HEAD_PET_MS);
  assert.deepEqual(sent.at(-1).args, { kind: 'pet' });
  hot.release(2);
  assert.equal(sent.length, 2);
});

test('the button: a press is a press, 2 s is a long press; under 2 s is never one', () => {
  const { hot, sent, advance } = rig();
  hot.press('button', 1);
  advance(BUTTON_LONG_MS - 100);
  hot.release(1);
  assert.deepEqual(sent.map((m) => [m.name, m.args]), [['button', { press: 'press' }]]);
  advance(1000);
  hot.press('button', 2);
  advance(BUTTON_LONG_MS);
  assert.deepEqual(sent.at(-1).args, { press: 'long_press' });
});

test('a drag, a second finger, a blur and a repeat within 0.8 s send no touch', () => {
  const { hot, sent, advance } = rig();
  hot.press('head', 1);
  assert.equal(hot.press('head', 2), false);
  assert.ok(hot.move(1, 40, 0));
  advance(HEAD_PET_MS * 2);
  hot.release(1);
  assert.equal(sent.length, 0);
  hot.press('head', 3);
  hot.abort();
  advance(HEAD_PET_MS * 2);
  assert.equal(sent.length, 0);
  hot.press('head', 4); advance(100); hot.release(4);
  hot.press('head', 5); advance(100); hot.release(5);
  assert.equal(sent.length, 1, 'the second tap within 0.8 s is the same touch');
});

test('the lamp answers: a result resolves the call; a dead link and a refusal speak, never a silent drop', async () => {
  const { hot, sent } = rig();
  const answer = hot.hear('good night lamp');
  hot.onMessage({ type: 'result', id: sent[0].id, ok: false, answer: 'no_grant: not granted: hear' });
  assert.deepEqual(await answer, { ok: false, answer: 'no_grant: not granted: hear' });
  const down = createHotspots({ send: () => false, after: () => 0, cancel: () => {} });
  assert.match((await down.person(true)).answer, /not connected/);
  assert.equal((await hot.hear('   ')).ok, false);
  assert.equal((await hot.sound('thunder')).ok, false);
  assert.equal((await hot.air('foggy')).ok, false);
});

test('a result with an id that is not the hotspot\'s own (the panel\'s 1, another page\'s hotspot) does not answer it', async () => {
  const sent = [];
  const one = createHotspots({ send: (m) => { sent.push(m); return true; }, after: () => 0 });
  const other = createHotspots({ send: () => true, after: () => 0 });
  const answer = one.hotspot('touch', { kind: 'tap' });
  // The panel's own call 1 refused, and another page's hotspot call 1, broadcast to every page:
  one.onMessage({ type: 'result', id: 1, ok: false, answer: 'refused: the panel\'s' });
  one.onMessage({ type: 'result', id: 'h-someone-else-1', ok: false, answer: 'refused: another page\'s' });
  let settled = false;
  answer.then(() => { settled = true; });
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(settled, false, 'still waiting for its own answer');
  one.onMessage({ type: 'result', id: sent[0].id, ok: true, answer: 'taken' });
  assert.deepEqual(await answer, { ok: true, answer: 'taken' });
  // Two hotspot instances (two pages) never share an id.
  const aid = [];
  const two = createHotspots({ send: (m) => { aid.push(m.id); return true; }, after: () => 0 });
  one.hotspot('touch', {}); two.hotspot('touch', {}); other.hotspot('touch', {});
  assert.notEqual(sent[1].id, aid[0]);
});
