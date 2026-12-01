// The lamp's corner (examples/twin/corner.js): the words of what the lamp heard, said and was touched by, and how a few lines fade.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { PAIR_LINE, visible, wordsOf } from '../examples/twin/corner.js';

test('the lamp\'s messages are worded plainly, and the chatty ones are left out', () => {
  assert.deepEqual(wordsOf({ type: 'event', event: 'lamp.said', frame: { text: 'Good morning' } }), { kind: 'said', text: 'said: Good morning' });
  assert.deepEqual(wordsOf({ type: 'event', event: 'phrase.heard', frame: { phrase: 'good night lamp' } }), { kind: 'heard', text: 'heard: "good night lamp"' });
  assert.deepEqual(wordsOf({ type: 'event', event: 'touch', frame: { kind: 'pet' } }), { kind: 'ev', text: 'touched: pet' });
  assert.deepEqual(wordsOf({ type: 'event', event: 'button', frame: { press: 'long_press' } }), { kind: 'ev', text: 'button: long_press' });
  assert.deepEqual(wordsOf({ type: 'result', call: 'say', ok: true, answer: 'done' }), { kind: 'ok', text: 'say: done' });
  assert.deepEqual(wordsOf({ type: 'result', call: 'move', ok: false, answer: 'not granted' }), { kind: 'no', text: 'move: not granted' });
  for (const event of ['body.state', 'time', 'light.shows.pixels', 'lease', 'done']) assert.equal(wordsOf({ type: 'event', event, frame: {} }), null, `${event} is not shown`);
  assert.equal(wordsOf({ type: 'event', event: 'lamp.said', frame: {} }), null, 'a said with no words is nothing');
  assert.equal(wordsOf({ type: 'picture' }), null);
  assert.equal(wordsOf(null), null);
  assert.ok(wordsOf({ type: 'event', event: 'lamp.said', frame: { text: 'x'.repeat(500) } }).text.length <= 90, 'a long line is cut');
});

test('a few lines show newest first, the old ones fade and go', () => {
  const t0 = 1_000_000;
  const lines = [0, 1, 2, 3, 4, 5, 6].map((i) => ({ kind: 'ev', text: `line ${i}`, at: t0 + i * 1000 }));
  const now = t0 + 6000;
  const shown = visible(lines, now);
  assert.equal(shown.length, 5, 'at most five');
  assert.deepEqual(shown.map((l) => l.text), ['line 6', 'line 5', 'line 4', 'line 3', 'line 2'], 'newest first');
  assert.ok(shown.every((l) => l.opacity === 1), 'young lines are at full strength');
  const later = visible(lines, t0 + 20_000);
  assert.ok(later[0].opacity < 1 && later[0].opacity > 0, 'a line past ten seconds is fading');
  assert.ok(later[0].opacity > later[later.length - 1].opacity || later.length === 1, 'older fades more');
  assert.deepEqual(visible(lines, t0 + 60_000), [], 'after thirty seconds none is left');
});

test('the pairing line is the app templates\' own', () => {
  assert.match(PAIR_LINE, /^lamp pair \d+ --pin \S+ --host \S+$/);
});
