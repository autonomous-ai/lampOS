// One idea a move (server/mcp.ts, LONG_TRY): a draft that runs very long is sent back to the lamp once, unplayed and
// unsaid to the person, to be cut; marked long, or sent again, it plays.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { ChatEvent } from '../src/lamp/wire.ts';
import { open } from '../server/chats.ts';
import { LONG_TRY, call } from '../server/mcp.ts';

const LONG = { parts: [{ clip: 'nod' }, { hold: LONG_TRY }] }, SHORT = { parts: [{ clip: 'nod' }] };

test('a draft past the length a try may be is sent back once, and the person is shown nothing of it', () => {
  const chat = open()!, seen: ChatEvent[] = [];
  chat.send = (event) => { seen.push(event); };
  const back = call(chat, 'try_move', LONG);
  assert.equal(back.isError, true);
  assert.match(back.content[0].text, /^Not played yet: it lasts [\d.]+ s\. A move is one idea, 12 s at most/);
  assert.match(back.content[0].text, /"long": true/);
  assert.equal(seen.length, 0);
  assert.equal(chat.count, 0);
  // (the lamp's judgement stands: sent again as it is, it plays)
  assert.equal(call(chat, 'try_move', LONG).isError, undefined);
  assert.deepEqual(seen.map((event) => event.type), ['attempt']);
  // (and after a try, the next over-long draft is sent back once again)
  assert.equal(call(chat, 'try_move', LONG).isError, true);
  assert.equal(call(chat, 'try_move', SHORT).isError, undefined);
  assert.equal(chat.count, 2);
});

test('a move the person asked to be long plays at once, and one of ordinary length is never sent back', () => {
  const chat = open()!, seen: ChatEvent[] = [];
  chat.send = (event) => { seen.push(event); };
  assert.equal(call(chat, 'try_move', { ...LONG, long: true }).isError, undefined);
  assert.equal(call(chat, 'try_move', SHORT).isError, undefined);
  assert.deepEqual(seen.map((event) => event.type), ['attempt', 'attempt']);
});
