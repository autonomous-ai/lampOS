import {test} from 'node:test';
import assert from 'node:assert/strict';
import {prepare} from '../../src/rooms/transition.ts';
import {roomBytes} from '../../src/rooms/bytes.ts';
import type {Room} from '../../src/rooms/index.ts';

test('hover and selection share downloads, progress counts completed work, a failed fetch retries', async t => {
  const calls = t.mock.method(globalThis,'fetch',async () => new Response('data'));
  const room: Room = {id:'demo', order:1, label:'Demo', picture:'demo.jpg',
    load: async () => ({build:async () => { throw Error('No GPU work during prefetch'); }})};
  const values: number[] = [];
  await Promise.all([prepare(room, () => {}, true), prepare(room, v => values.push(v))]);
  assert.deepEqual(values,[20,40,60]);
  assert.equal(calls.mock.callCount(),2);
  calls.mock.mockImplementationOnce(async () => new Response(null,{status:404}));
  await assert.rejects(roomBytes('retry'), /unavailable/);
  assert.equal((await roomBytes('retry')).byteLength,4);
});
