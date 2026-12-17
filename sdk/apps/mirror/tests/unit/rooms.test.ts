import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { HOME, ROOMS, roomOf } from '../../src/rooms/index.ts';

const here = (path: string) => new URL('../../' + path, import.meta.url);

test('every room has a unique simulator place, a gallery picture and its own lazy pack', () => {
  assert.equal(new Set(ROOMS.map(room => room.id)).size, ROOMS.length);
  assert.equal(ROOMS[0].id, HOME);
  assert.deepEqual(ROOMS.map(room => room.order), [...ROOMS.map(room => room.order)].sort((a, b) => a - b));
  for (const room of ROOMS) {
    assert.ok(existsSync(here('public/' + room.picture)), room.picture);
    const scene = JSON.parse(readFileSync(here(`../../scenes/${room.id}.json`), 'utf8'));
    assert.equal(scene.name, room.id);
    if (room.id === HOME) continue;
    assert.ok(room.load, room.id);
    for (const file of [`${room.id}.glb`, `${room.id}.hdr`]) assert.ok(existsSync(here('public/rooms/' + file)), file);
  }
  assert.equal(roomOf('live'), undefined);
  assert.equal(roomOf(null), undefined);
});

test('the rooms B moments use the player shape', () => {
  for (const id of ['hotel-front-desk', 'office-reception', 'music-corner', 'photo-booth', 'cat-desk', 'shop-counter']) {
    const scene = JSON.parse(readFileSync(here(`../../scenes/${id}.json`), 'utf8'));
    assert.equal(scene.moments.length, 3);
    for (const moment of scene.moments) {
      assert.ok(moment.story && moment.example && moment.starter.length > 5, moment.name);
      const groups = new Set(moment.goals.map((goal: { group: string }) => goal.group));
      assert.ok(groups.size >= 1 && groups.size <= 3, moment.name);
      for (const goal of moment.goals) assert.ok(goal.hint, `${moment.name}: ${goal.say}`);
      for (const step of moment.steps) if (['door', 'sound', 'event', 'screen'].includes(step.do)) assert.ok(step.caption, moment.name);
    }
  }
});
