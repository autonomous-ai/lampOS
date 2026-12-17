// Each of these pack rooms is a simulator place with its picture and art on disk, so
// `pai sim scene <id>` and Mirror's gallery always agree and no room loads a missing file.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { ROOMS } from '../../src/rooms/index.ts';

const here = new URL('../../', import.meta.url);
const scenes = new URL('../../scenes/', here);
const places = new Set(readdirSync(scenes).filter(f => f.endsWith('.json'))
  .map(f => JSON.parse(readFileSync(new URL(f, scenes), 'utf8')))
  .filter(file => file.place).map(file => file.name));

test('the team desk, meeting room, kitchen, bedside table and living room are simulator places with a picture and a pack', () => {
  const packs = ROOMS.filter(room => ['open-office', 'meeting-room', 'kitchen-counter', 'bedside-table', 'living-room'].includes(room.id));
  assert.equal(packs.length, 5);
  for (const room of packs) {
    assert.ok(places.has(room.id), `${room.id} has a place in sdk/scenes`);
    assert.ok(existsSync(new URL('public/' + room.picture, here)), `${room.picture} exists`);
    assert.ok(existsSync(new URL(`public/rooms/${room.id}.glb`, here)), `${room.id}.glb exists`);
  }
});

test('the team desk, meeting room, kitchen, bedside and living room moments are in the player shape', () => {
  for (const [file, names] of [['team-desk.json', ['agent-check-in', 'ask-the-handbook', 'review-nudge']],
    ['meeting-work.json', ['fresh-air-break', 'pitch-practice', 'keep-on-time']],
    ['kitchen-counter.json', ['recipe-steps', 'onion-check', 'calorie-coach']],
    ['bedside-table.json', ['candle-story', 'sunrise-wake', 'night-light']],
    ['living-room.json', ['movie-night', 'doorbell', 'find-the-remote']]] as const) {
    const moments = JSON.parse(readFileSync(new URL(file, scenes), 'utf8')).moments;
    assert.deepEqual(moments.map((m: { name: string }) => m.name), names);
    for (const m of moments) {
      assert.ok(m.story && m.example === m.name, `${m.name} has a story and its example`);
      assert.ok(m.goals.length >= 1 && m.goals.length <= 3, `${m.name} has at most three goals`);
      for (const goal of m.goals) assert.ok(goal.say && goal.hint, `${m.name}: ${goal.say} has a hint`);
      assert.ok(Array.isArray(m.starter) && m.starter[0] === 'import pai', `${m.name} has starter lines`);
      // The simulator refuses control characters and "://" in any string.
      for (const line of m.starter) assert.ok(!/[\u0000-\u001f]|:\/\//.test(line), `${m.name}: ${line}`);
      // A learner waits for the Ready line before pressing Try my program; a TODO needs the full answer.
      assert.ok(m.starter.some((line: string) => line.includes('print("Ready')), `${m.name} prints Ready`);
      if (m.starter.some((line: string) => line.includes('TODO'))) assert.ok(m.answer?.length, `${m.name} has an answer`);
      assert.ok(['easy', 'normal', 'expert'].includes(m.level), `${m.name} has a level`);
      assert.ok(m.starter_js?.some((line: string) => line.includes('console.log("Ready')), `${m.name} has a JavaScript starter`);
      if (m.starter_js.some((line: string) => line.includes('TODO'))) assert.ok(m.answer_js?.length, `${m.name} has a JavaScript answer`);
    }
  }
});
