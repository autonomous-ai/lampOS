// The lamp's corner (examples/twin/corner.js): the words of what the lamp heard, said and was touched by, and how a few lines fade.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { PAIR_LINE, createCorner, grantsNote, pairHint, visible, wordsOf } from '../examples/twin/corner.js';
import { PAIR_GRANTS } from '../examples/twin/virtual-lamp.js';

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

test('a virtual lamp\'s pairing hint names its own door on this computer, any other lamp the templates\' line', () => {
  const virtual = pairHint({ doorPort: 7741, addComputer: true });
  assert.equal(virtual.line, 'lamp pair CODE --pin PIN --host 127.0.0.1 --port 7741');
  assert.match(virtual.lead, /add a computer/);
  for (const table of [{}, { doorPort: null }, { doorPort: 0 }, { doorPort: 70000 }, { doorPort: 'x' }, null]) {
    assert.equal(pairHint(table).line, PAIR_LINE, JSON.stringify(table));
  }
});

// A small stand-in for the page's elements: what createCorner touches, nothing more.
const fakeDoc = () => {
  const make = () => {
    const node = { hidden: false, src: '', handlers: {}, children: [], classList: { toggle: () => true, add() {}, remove() {} } };
    node.append = (...c) => node.children.push(...c);
    node.insertBefore = (child, ref) => { const at = node.children.indexOf(ref); node.children.splice(at < 0 ? node.children.length : at, 0, child); };
    node.replaceChildren = (...c) => { node.children = c; };
    node.remove = () => {};
    node.addEventListener = (type, fn) => { node.handlers[type] = fn; };
    return node;
  };
  return { createElement: make, head: make() };
};

test('"camera off" while a picture is on its way leaves the picture off', async () => {
  const doc = fakeDoc();
  let answer;
  const ask = () => new Promise((resolve) => { answer = resolve; });
  const win = { addEventListener() {} };
  const corner = createCorner({ view: doc.createElement(), table: { camera: true }, ask, doc, win });
  const img = corner.root.children[0]; const bar = corner.root.children.at(-1);   // the add-a-computer box sits between
  const [cam] = bar.children;
  cam.handlers.click();            // on: the first ask is out
  cam.handlers.click();            // off while it is away
  assert.equal(img.hidden, true);
  answer({ blob: new Blob(['x']) });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(img.hidden, true, 'the late picture is not drawn');
  assert.equal(cam.textContent, 'camera');
  corner.stop();
});

test('with the camera on, a picture is drawn', async () => {
  const doc = fakeDoc();
  const ask = async () => ({ blob: new Blob(['x']) });
  const corner = createCorner({ view: doc.createElement(), table: { camera: true }, ask, doc, win: { addEventListener() {} } });
  const img = corner.root.children[0]; const bar = corner.root.children.at(-1);   // the add-a-computer box sits between
  bar.children[0].handlers.click();
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(img.hidden, false);
  bar.children[0].handlers.click();
  corner.stop();
});

test('a code from "add a computer" says what it gives and how to ask for the camera, microphone or speaker', () => {
  const note = grantsNote(PAIR_GRANTS);
  assert.match(note, /^It gives body, light, speak, speech, look, hear, sound, air, device, notes, skills, bus\./);
  assert.match(note, /No camera, microphone or speaker/);
  assert.match(note, /pair --grants body,light,camera/);
  assert.match(grantsNote(undefined), /^It gives the default grants\./);
  // On the page: shown with the code, gone with it.
  const doc = fakeDoc();
  const handlers = {};
  const win = { addEventListener: (type, fn) => { handlers[type] = fn; } };
  const corner = createCorner({ view: doc.createElement(), table: { addComputer: true, doorPort: 7741 }, ask: async () => ({}), doc, win, now: () => 0 });
  const codeBox = corner.root.children.find((child) => child.children.length === 3);
  const [, , grants] = codeBox.children;
  assert.equal(grants.hidden, true, 'nothing before a code');
  handlers['twin-pairing']({ detail: { line: 'lamp pair 1 --pin p --host 127.0.0.1 --port 7741 --name my-computer', valid_ms: 300000, grants: PAIR_GRANTS } });
  assert.equal(grants.hidden, false);
  assert.equal(grants.textContent, note);
  handlers['twin-pairing']({ detail: { error: 'one a moment: wait two seconds' } });
  assert.equal(grants.hidden, true, 'no code, no grants note');
  corner.stop();
});
