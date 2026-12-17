import {test} from 'node:test';
import assert from 'node:assert/strict';
import {prepare} from '../../src/rooms/transition.ts';
import {roomBytes} from '../../src/rooms/bytes.ts';
import {HOME, ROOMS, type Room} from '../../src/rooms/index.ts';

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

test('a procedural room loads its module and panorama without requesting a model', async t => {
  const requests: string[] = [];
  t.mock.method(globalThis, 'fetch', async (url: string) => {
    requests.push(url);
    return new Response(null, {status: url.endsWith('.hdr') ? 200 : 404});
  });
  const room: Room = {
    id: 'museum-exhibit', label: 'Museum', order: 1, picture: 'museum.jpg', procedural: true,
    load: async () => ({build: async () => { throw Error('No GPU work during prefetch'); }}),
  };
  const values: number[] = [];
  await prepare(room, value => values.push(value));
  assert.deepEqual(requests, ['rooms/museum-exhibit.hdr']);
  assert.deepEqual(values, [30, 60]);
});

test('each gallery room imports its builder before a stage exists', async () => {
  for (const room of ROOMS) {
    if (room.id === HOME) continue;
    assert.ok(room.load, room.id);
    const module = await room.load();
    assert.equal(typeof module.build, 'function', room.id);
  }
});
