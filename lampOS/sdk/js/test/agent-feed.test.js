// agent-feed.js: the lamp's journal line as a caption of what a program asked.
import assert from 'node:assert/strict';
import test from 'node:test';
import { captionOf, parseJournalLine } from '../examples/twin/agent-feed.js';

test('an action line says who asked, what and how the lamp answered', () => {
  const ok = parseJournalLine('lamp-control: c_90b1 (openclaw): light (warm, level 3, steady, for_ms 10000): ok, to the ring, 0.2 ms', 'c_other');
  assert.deepEqual(ok, { client: 'c_90b1', name: 'openclaw', op: 'light', fields: 'warm, level 3, steady, for_ms 10000', ok: true, own: false });
  assert.equal(captionOf(ok), 'OpenClaw: light (warm, level 3, steady, for_ms 10000)');
  const refused = parseJournalLine('lamp-control: c_90b1 (openclaw): gesture (nod): refused: no_grant', null);
  assert.equal(refused.ok, false);
  assert.equal(refused.why, 'no_grant');
  assert.equal(captionOf(refused), 'OpenClaw: gesture (nod), refused (no_grant)');
});

test('a withheld name shows the id, a line with no fields still parses, and the viewer is marked own', () => {
  const line = "lamp-control: c_61e9 (a name the door doesn't write): stop: ok, to the door, 0.3 ms";
  const entry = parseJournalLine(line, 'c_61e9');
  assert.equal(entry.name, undefined);
  assert.equal(entry.own, true);
  assert.equal(captionOf(entry), 'c_61e9: stop');
  assert.equal(parseJournalLine('lamp-control: c_61e9: stop: ok', null).op, 'stop');
});

test('reads, subscriptions, events and other lines are not captions', () => {
  for (const line of [
    'lamp-control: c_1 (a): get (body): ok, to the door, 1.3 ms',
    'lamp-control: c_1 (a): subscribe (phrase.heard): ok, to the door, 0.2 ms',
    'lamp-control: c_1 (a): event touch sent',
    'lamp-control: c_1 (a): connection closed (touch button, 0 phrases)',
    'lamp-body: step 1 bad reads so far',
    'lamp-control: c_1: 3 more not logged',
    '',
  ]) assert.equal(parseJournalLine(line), null, line);
});

test('the asynchronous forms of the lamp\'s own journal parse in both phases and keep their outcome', () => {
  // Lines as session.rs writes them: `answered` (handed to ...) and `journal_answer` (op: answered ok / refused: CODE).
  const handed = parseJournalLine('lamp-control: c_90b1 (openclaw): listen.set (off): handed to the skill helper', null);
  assert.deepEqual(handed, { client: 'c_90b1', name: 'openclaw', op: 'listen.set', fields: 'off', ok: true, phase: 'handed', own: false });
  assert.equal(captionOf(handed), 'OpenClaw: listen.set (off)');
  const closing = parseJournalLine('lamp-control: c_90b1 (openclaw): turn.end: handed to the voice, closing', null);
  assert.equal(closing.op, 'turn.end');
  assert.equal(closing.phase, 'handed');
  const done = parseJournalLine('lamp-control: c_90b1 (openclaw): service.write: answered ok', null);
  assert.deepEqual(done, { client: 'c_90b1', name: 'openclaw', op: 'service.write', fields: '', ok: true, phase: 'answered', own: false });
  assert.equal(captionOf(done), 'OpenClaw: service.write, done');
  const refused = parseJournalLine('lamp-control: c_90b1 (openclaw): listen.set: answered refused: no_grant', null);
  assert.equal(refused.ok, false);
  assert.equal(refused.why, 'no_grant');
  assert.equal(captionOf(refused), 'OpenClaw: listen.set, refused (no_grant)');
  // A read answered later is still no caption, and an unknown tail is none either.
  assert.equal(parseJournalLine('lamp-control: c_1 (a): get: answered ok', null), null);
  assert.equal(parseJournalLine('lamp-control: c_1 (a): gesture (nod): something else', null), null);
});

test('the line that ends a run of the same command ("..., again 3 times") is not another action', () => {
  assert.equal(parseJournalLine('lamp-control: c_ab12 (openclaw): gesture (nod): ok, to the body, again 3 times', 'c_other'), null);
  assert.equal(parseJournalLine('lamp-control: c_ab12 (openclaw): gesture (nod): ok, to the body, again once', 'c_other'), null);
  assert.equal(parseJournalLine('lamp-control: c_ab12 (openclaw): gesture (nod): ok, to the body, 0.2 ms', 'c_other')?.op, 'gesture');
});
