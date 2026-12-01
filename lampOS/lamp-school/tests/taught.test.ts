// The skills taught at the school itself (src/lamp/taught.json), which every visitor starts with: each is a draft the
// lamp wrote in a chat, and must go on making a move the real lamp would take.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { HOME, JOINTS, LIMITS, MAX_COG_MM, MAX_SPEED, speedBetween, worstFrame } from '../src/lamp/body.ts';
import { CLIPS, made, seconds, toCSV, type Draft } from '../src/lamp/moves.ts';
import { FITS, MARKS, RECORDED, lampsOwn, wordOf } from '../src/lamp/skills.ts';

const taught = JSON.parse(readFileSync(new URL('../src/lamp/taught.json', import.meta.url), 'utf8')) as { name: string; label: string; title: string; mark: string; draft: Draft }[];

test('every skill taught at the school is among the skills, under a name of its own that fits the row', () => {
  const all = lampsOwn();
  assert.equal(all.length, RECORDED + taught.length);
  assert.equal(new Set(all.map((one) => one.id)).size, all.length);
  for (const one of taught) {
    const skill = all.find((other) => other.id === `lamp:${one.name}`);
    assert.ok(skill, `${one.label} is among the skills`);
    assert.equal(one.name, wordOf(one.label));
    assert.equal(CLIPS[one.name], undefined, `${one.name} is not the name of one of the lamp's own recordings`);
    assert.ok(one.label.length <= FITS, `"${one.label}" fits the row`);
    assert.ok((MARKS as readonly string[]).includes(one.mark), `${one.label}: "${one.mark}" is a drawing there is`);
    assert.ok(one.title.length > 8 && one.title.length <= 110, `${one.label} says what it is`);
  }
});

test('each one makes a move the real lamp would take: inside every limit, never faster than the lamp turns, never leaning past its base', () => {
  for (const one of taught) {
    const { move, report } = made(one.draft);
    assert.ok(move && report.ok, `${one.label}: ${report.problems.join(' ')}`);
    for (const frame of move.frames) JOINTS.forEach((joint, i) => assert.ok(frame[i] >= LIMITS[joint][0] - 1e-6 && frame[i] <= LIMITS[joint][1] + 1e-6, `${one.label}: ${joint} at ${frame[i]}`));
    let fastest = 0;
    for (let i = 1; i < move.frames.length; i += 1) fastest = Math.max(fastest, speedBetween(move.frames[i - 1], move.frames[i], 1 / move.fps));
    assert.ok(fastest <= MAX_SPEED + 0.5, `${one.label}: ${fastest.toFixed(1)} degrees a second`);
    assert.ok(worstFrame(move.frames).mm <= MAX_COG_MM, `${one.label} leans ${worstFrame(move.frames).mm.toFixed(1)} mm`);
    assert.ok(seconds(move) >= 2.5 && seconds(move) <= 12, `${one.label} lasts ${seconds(move)} s`);
    // (it ends where the lamp sits, unless it is one that holds its last pose)
    if (!move.held) JOINTS.forEach((_, i) => assert.ok(Math.abs(move.frames[move.frames.length - 1][i] - HOME[i]) < 0.01, `${one.label} ends at home`));
    // (and it goes out as a recording HAL's upload takes: a header of the five joints, a row a pose)
    const rows = toCSV(move).trim().split('\n');
    assert.equal(rows[0], `timestamp,${JOINTS.map((joint) => `${joint}.pos`).join(',')}`);
    assert.equal(rows.length, move.frames.length + 1);
  }
});
