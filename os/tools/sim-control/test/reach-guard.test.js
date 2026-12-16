// The try-it page's reach guard (examples/twin/reach-guard.js): a goal for the arm or the head checked against the reach map
// (reach-map-4ace.json, from tools/reach) before it is sent; the page only.
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { WebSocket } from 'ws';
import { CONTROLS, checked } from '../examples/twin/controls.js';
import { countsOf, DEG_A_COUNT, distance, forUnit, isSafe, limits, loadReachMap, mapCountsOf, rangesDeg, restrict, restrictAll, turnLimits, turnOutside } from '../examples/twin/reach-guard.js';
import { startTwin } from './twin-start.js';

// The page's own clamp, taken out of index.html between its markers (as try-panel-load.test.js does for the loader).
const pageHtml = readFileSync(new URL('../examples/twin/index.html', import.meta.url), 'utf8');
const { clampToRange } = new Function(`${/\/\/ <reach-clamp>\n([\s\S]*?)\/\/ <\/reach-clamp>/.exec(pageHtml)[1]}\nreturn { clampToRange };`)();

const mapFile = fileURLToPath(new URL('../../../crates/body/fixtures/reach-map-4ace.json', import.meta.url));
const heavyFile = fileURLToPath(new URL('../../../crates/body/fixtures/reach-map-4ace-base-heavy.json', import.meta.url));
const map = loadReachMap(mapFile);
const heavy = loadReachMap(heavyFile);
// body.state's joints, degrees from home: standing (49.5 / 46.1 are the arm's stand angles of the model), folded, head level.
const standing = { shoulder: { deg: 49.5 }, elbow: { deg: 46.1 }, pitch: { deg: 0 }, yaw: { deg: 0 } };
const folded = { shoulder: { deg: 0 }, elbow: { deg: 0 }, pitch: { deg: -10 }, yaw: { deg: 0 } };

test('a map that is not one, or does not fit its axes, is refused at load', () => {
  const dir = mkdtempSync(join(tmpdir(), 'reach-'));
  const bad = (name, value) => { const p = join(dir, name); writeFileSync(p, JSON.stringify(value)); return p; };
  assert.throws(() => loadReachMap(bad('a.json', {})), /not a reach map/);
  const good = JSON.parse(readFileSync(mapFile, 'utf8'));
  assert.throws(() => loadReachMap(bad('b.json', { ...good, safe_pitch_runs: good.safe_pitch_runs.slice(1) })), /do not fit/);
  assert.equal(loadReachMap(mapFile).axes.shoulder.length, 46);
});

test('the map reads as the study did: the stand is safe, the folded pose is not, the head tips far down standing and little up', () => {
  const stand = countsOf({ shoulder: 49.5, elbow: 46.1, pitch: 0 });
  assert.ok(isSafe(map, stand, 0));
  assert.equal(distance(map, stand), 0);
  const fold = countsOf({ shoulder: 0, elbow: 0, pitch: -10 });
  assert.ok(!isSafe(map, fold, 0));
  assert.ok(distance(map, fold) > 0);
  // The head's pitch at the stand: about 77 deg down, about 27 up (README.md), in counts the grid's own edges.
  const [low, high] = limits(map, stand, 'pitch', 0);
  assert.ok((high - stand.pitch) * (360 / 4096) > 70, `${high}`);
  assert.ok((stand.pitch - low) * (360 / 4096) > 20, `${low}`);
});

test('a goal inside the safe poses goes as asked; one past them is held at the edge, with the reason', () => {
  assert.deepEqual(restrict(map, standing, 'pitch', -40), { deg: -40 });
  const up = restrict(map, standing, 'pitch', 60);
  assert.ok(up.deg < 60 && up.deg > 15, JSON.stringify(up));
  assert.match(up.note, /pitch 60 is past what the other joints allow here: held at /);
  const down = restrict(map, standing, 'pitch', -89);
  assert.ok(down.deg > -89 && down.deg < -65, JSON.stringify(down));
  // The edge keeps a margin of counts off the map's own edge: a larger shrink holds earlier.
  assert.ok(restrict(map, standing, 'pitch', 60, { shrink: 96 }).deg < up.deg);
  assert.ok(restrict(map, standing, 'pitch', 60, { shrink: 0 }).deg > up.deg);
  // The held value is itself safe, and a goal a hair past it is held there again.
  assert.deepEqual(restrict(map, standing, 'pitch', up.deg), { deg: up.deg });
});

test('the other joints count: the same head pitch is held with the arm in another pose', () => {
  const halfUp = { shoulder: { deg: 24 }, elbow: { deg: 23 }, pitch: { deg: 0 }, yaw: { deg: 0 } };
  const a = restrict(map, standing, 'pitch', -60);
  const b = restrict(map, halfUp, 'pitch', -60);
  assert.deepEqual(a, { deg: -60 });
  assert.ok(b.deg > -60, `half way up the head may not tip that far: ${JSON.stringify(b)}`);
});

test('from a pose the map calls unsafe the guard lets the lamp move toward safe and not away, and never traps it', () => {
  // Folded: the head rests on its arm. Raising the arm is the way out; tipping the head further down is not.
  assert.deepEqual(restrict(map, folded, 'shoulder', 30), { deg: 30 });
  const worse = restrict(map, folded, 'pitch', -14);
  assert.equal(worse.deg, -10);
  assert.match(worse.note, /further from its safe poses: not sent/);
  assert.deepEqual(restrict(map, folded, 'pitch', -4), { deg: -4 });
  // The elbow's goal that is the arm's own fold is not refused at the stand either.
  assert.deepEqual(restrict(map, standing, 'elbow', 40), { deg: 40 });
});

test('a joint the map does not hold, a number that is not one, or a lamp that has not said its pose passes as it is', () => {
  assert.deepEqual(restrict(map, standing, 'yaw', 170), { deg: 170 });
  assert.deepEqual(restrict(map, standing, 'roll', 3), { deg: 3 });
  assert.deepEqual(restrict(map, standing, 'pitch', Number.NaN).note, undefined);
  assert.deepEqual(restrict(map, undefined, 'pitch', 80), { deg: 80 });
  assert.deepEqual(restrict(map, { shoulder: { deg: 1 } }, 'pitch', 80), { deg: 80 });
});

test('a set of goals is checked together: yaw as asked, pitch held, one note', () => {
  const out = restrictAll(map, standing, { yaw: 25, pitch: 70 });
  assert.equal(out.targets.yaw, 25);
  assert.ok(out.targets.pitch < 70);
  assert.equal(out.notes.length, 1);
  assert.deepEqual(restrictAll(map, standing, { yaw: 10, pitch: 5 }), { targets: { yaw: 10, pitch: 5 }, notes: [] });
});

test('the ranges the page shows are the ones the guard holds to, and none where the pose is unsafe', () => {
  const r = rangesDeg(map, standing);
  assert.deepEqual(Object.keys(r), ['shoulder', 'elbow', 'pitch']);
  assert.ok(r.pitch[0] < -70 && r.pitch[0] > -80 && r.pitch[1] > 15 && r.pitch[1] < 27, JSON.stringify(r));
  // A goal at either end is sent as it is, and one a hair past is held at it.
  assert.deepEqual(restrict(map, standing, 'pitch', r.pitch[0]), { deg: r.pitch[0] });
  assert.ok(restrict(map, standing, 'pitch', r.pitch[0] - 3).deg >= r.pitch[0] - 0.1);
  // Other joints move the range, and the goals (not where the joint is now) are what it is read at.
  const lower = rangesDeg(map, { ...standing, shoulder: { deg: 24, goal_deg: 24 }, elbow: { deg: 23, goal_deg: 23 } });
  assert.notDeepEqual(lower.pitch, r.pitch);
  // Folded: every joint's range is none.
  assert.deepEqual(rangesDeg(map, folded), { shoulder: null, elbow: null, pitch: null });
  assert.equal(rangesDeg(map, undefined), null);
  assert.equal(rangesDeg(map, { shoulder: { deg: 1 } }), null);
});

test('a joint\'s range is the same wherever in it the joint is, so the page\'s shading does not drift as it moves', () => {
  const at = (joint, deg) => rangesDeg(map, { ...standing, [joint]: { deg, goal_deg: deg } });
  for (const deg of [-60, -30, 0, 10, 20]) assert.deepEqual(at('pitch', deg).pitch, at('pitch', 0).pitch, `pitch at ${deg}`);
  for (const deg of [44, 46.1, 52, 60]) assert.deepEqual(at('elbow', deg).elbow, at('elbow', 46.1).elbow, `elbow at ${deg}`);
  for (const deg of [40, 49.5, 60]) assert.deepEqual(at('shoulder', deg).shoulder, at('shoulder', 49.5).shoulder, `shoulder at ${deg}`);
});

test('the joints row sends what the guard returns, and says it', async () => {
  const control = CONTROLS.find((c) => c.id === 'joints');
  const sent = [];
  const lamp = { withLease: async (_scope, run) => run('lease'), joints: async (_lease, ms, targets) => { sent.push([ms, targets]); } };
  const said = await control.run({ lamp, release: async () => {}, reach: (t) => restrictAll(map, standing, t).targets }, checked(control.fields, { yaw: 5, pitch: 70, within_ms: 800 }));
  assert.equal(sent.length, 1);
  assert.equal(sent[0][1].yaw, 5);
  assert.ok(sent[0][1].pitch < 70);
  assert.match(said, /joints\(lease, 800, \{"yaw":5,"pitch":\d+(\.\d+)?\}/);
  // Without a map the row is as it was.
  sent.length = 0;
  await control.run({ lamp, release: async () => {} }, checked(control.fields, { yaw: 5, pitch: 70, within_ms: 800 }));
  assert.deepEqual(sent, [[800, { yaw: 5, pitch: 70 }]]);
});

const glb = new URL('../../../../robots/lamp/hardware/cad/glb/lamp.glb', import.meta.url);
const hasCad = existsSync(glb) && readFileSync(glb).toString('latin1', 0, 4) === 'glTF';

test('the running twin, standing: the head goes far down as far as the map allows and no further, with the reason', { skip: !hasCad && 'lamp.glb is not here (Git LFS not pulled)' }, async (t) => {
  const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
  const { port, token } = await startTwin(t, server, (p) => ['--fake', '--port', String(p), '--reach-map', mapFile, '--fake-arm', '49.5,46.1']);
  const ws = new WebSocket(`ws://127.0.0.1:${port}/live?t=${token}`, { origin: `http://127.0.0.1:${port}` });
  t.after(() => ws.close());
  const said = [];
  let pose = null;
  let reach = null;
  ws.on('message', (data) => {
    const m = JSON.parse(data);
    if (m.type === 'said') said.push(m.text);
    if (m.type === 'state') { pose = m.state?.joints ?? pose; reach = m.state?.reach ?? reach; }
  });
  await new Promise((resolve, reject) => { ws.once('open', resolve); ws.once('error', reject); });
  const until = async (ok, ms = 8000) => { const end = Date.now() + ms; while (Date.now() < end) { if (ok()) return true; await new Promise((r) => setTimeout(r, 50)); } return false; };
  assert.ok(await until(() => pose?.pitch), 'the twin says a pose');
  assert.equal(pose.shoulder.deg, 49.5);
  assert.ok(await until(() => reach), 'the state carries the reach map');
  assert.equal(reach.virtual, true);
  assert.equal(reach.on, true);
  assert.ok(reach.ranges.pitch[0] < -70 && reach.ranges.pitch[1] > 15, JSON.stringify(reach.ranges));
  // 70 deg down (up is positive): inside what the map allows standing, so as asked.
  ws.send(JSON.stringify({ type: 'drag', joint: 'pitch', deg: -70 }));
  assert.ok(await until(() => pose.pitch.goal_deg === -70), `the head goes 70 deg down: ${pose.pitch.goal_deg} ${said.join(' | ')}`);
  // 89 deg down: past it, held at the edge, said.
  said.length = 0;
  ws.send(JSON.stringify({ type: 'drag', joint: 'pitch', deg: -89 }));
  assert.ok(await until(() => said.some((s) => /reach map: pitch -89 is past what the other joints allow here: held at -7\d/.test(s))), said.join(' | '));
  const held = Number(/held at (-?[\d.]+)/.exec(said.find((s) => /reach map: pitch -89/.test(s)))[1]);
  assert.ok(held <= -70 && held > -80, `${held}`);
  assert.ok(await until(() => pose.pitch.goal_deg === held), `the head goes to the held ${held}, not ${pose.pitch.goal_deg}`);
  // A yaw is not in the map and goes as asked.
  ws.send(JSON.stringify({ type: 'drag', joint: 'yaw', deg: 25 }));
  assert.ok(await until(() => pose.yaw.goal_deg === 25));
});

test('the page holds a slider inside the range the map allows: past either end it stops at the end; no range, as it is', () => {
  assert.equal(clampToRange(-90, [-71.3, 21.5]), -71.3);
  assert.equal(clampToRange(40, [-71.3, 21.5]), 21.5);
  assert.equal(clampToRange(5, [-71.3, 21.5]), 5);
  assert.equal(clampToRange(-71.3, [-71.3, 21.5]), -71.3);
  assert.equal(clampToRange(33, null), 33);
  assert.equal(clampToRange(33, undefined), 33);
  assert.equal(clampToRange(33, [Number.NaN, 5]), 33);
});

test('the running virtual lamp moves its arm, and the others\' ranges follow: nothing is sent outside what the map allows', { skip: !hasCad && 'lamp.glb is not here (Git LFS not pulled)' }, async (t) => {
  const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
  const { port, token } = await startTwin(t, server, (p) => ['--fake', '--port', String(p), '--reach-map', mapFile, '--fake-arm', '49.5,46.1']);
  const ws = new WebSocket(`ws://127.0.0.1:${port}/live?t=${token}`, { origin: `http://127.0.0.1:${port}` });
  t.after(() => ws.close());
  const said = [];
  let pose = null;
  let reach = null;
  ws.on('message', (data) => {
    const m = JSON.parse(data);
    if (m.type === 'said') said.push(m.text);
    if (m.type === 'state') { pose = m.state?.joints ?? pose; reach = m.state?.reach ?? reach; }
  });
  await new Promise((resolve, reject) => { ws.once('open', resolve); ws.once('error', reject); });
  const until = async (ok, ms = 8000) => { const end = Date.now() + ms; while (Date.now() < end) { if (ok()) return true; await new Promise((r) => setTimeout(r, 50)); } return false; };
  const drag = (joint, deg) => ws.send(JSON.stringify({ type: 'drag', joint, deg }));
  assert.ok(await until(() => reach?.ranges?.pitch));
  const standingPitch = [...reach.ranges.pitch];
  // The arm moves (the virtual lamp simulates it) and pitch's range changes with it.
  // Toward half way up, a step at a time (each joint is held where the others still allow it).
  for (const [joint, deg] of [['elbow', 32], ['shoulder', 34], ['elbow', 24], ['shoulder', 26], ['elbow', 20]]) {
    drag(joint, deg);
    await new Promise((r) => setTimeout(r, 1500));
  }
  assert.ok(pose.shoulder.goal_deg < 40 && pose.elbow.goal_deg < 30, `the arm came down: ${pose.shoulder.goal_deg} ${pose.elbow.goal_deg} ${said.join(' | ')}`);
  assert.ok(await until(() => reach.ranges.pitch && reach.ranges.pitch[0] > standingPitch[0] + 10), `pitch's range follows the arm: ${JSON.stringify(standingPitch)} -> ${JSON.stringify(reach.ranges.pitch)}`);
  // Tip the head to the far end of what is allowed now, then ask the shoulder past what that head allows: it stops at its edge.
  drag('pitch', reach.ranges.pitch[0]);
  assert.ok(await until(() => pose.pitch.goal_deg === reach.ranges.pitch[0] || Math.abs(pose.pitch.goal_deg - reach.ranges.pitch[0]) < 0.2));
  const [low, high] = reach.ranges.shoulder;
  said.length = 0;
  drag('shoulder', high + 25);
  assert.ok(await until(() => said.some((s) => /reach map: shoulder/.test(s))), said.join(' | '));
  assert.ok(await until(() => pose.shoulder.goal_deg <= high + 0.1), `${pose.shoulder.goal_deg} past ${high}`);
  assert.ok(pose.shoulder.goal_deg >= low - 0.1);
  // After every move the head is still inside its own range: nothing the page sent left the safe poses.
  assert.ok(await until(() => reach.ranges.pitch && pose.pitch.goal_deg >= reach.ranges.pitch[0] - 0.3 && pose.pitch.goal_deg <= reach.ranges.pitch[1] + 0.3), `${pose.pitch.goal_deg} in ${JSON.stringify(reach.ranges.pitch)}`);
});

test('the base-heavy map is plainly an estimate, opens the shoulder where tipping stops binding, and still stops at contacts', () => {
  assert.match(map.label, /^V1 masses/);
  assert.match(heavy.label, /^ESTIMATE, not measured: base 6\.0 kg/);
  const [v1, wide] = [rangesDeg(map, standing), rangesDeg(heavy, standing)];
  // Tipping no longer closes the arm: the shoulder and the elbow reach far past the V1 ends.
  assert.ok(wide.shoulder[0] < v1.shoulder[0] - 15 && wide.shoulder[1] > v1.shoulder[1] + 20, `${JSON.stringify(v1.shoulder)} ${JSON.stringify(wide.shoulder)}`);
  assert.ok(wide.elbow[1] > v1.elbow[1] + 10);
  // The head still stops at the shade meeting the arm: tipping never set that end, so it is the same.
  assert.ok(Math.abs(wide.pitch[0] - v1.pitch[0]) < 3, `${JSON.stringify(v1.pitch)} ${JSON.stringify(wide.pitch)}`);
  // And the ends are the map's own grid ends (a servo's span, a contact): never past the grid.
  const grid = (joint, counts) => counts.map((c) => (joint === 'pitch' ? (1772 - c) : (c - (joint === 'shoulder' ? 2048 : 2047))) * (360 / 4096)).sort((a, b) => a - b);
  for (const joint of ['shoulder', 'elbow', 'pitch']) {
    const ends = [heavy.axes[joint][0], heavy.axes[joint].at(-1)];
    const [lo, hi] = grid(joint, ends);
    assert.ok(wide[joint][0] >= lo - 0.2 && wide[joint][1] <= hi + 0.2, `${joint} ${JSON.stringify(wide[joint])} inside ${lo}..${hi}`);
  }
  // Goals past a contact are still held with the heavy map: the head cannot go past -77 standing.
  assert.ok(restrict(heavy, standing, 'pitch', -89).deg >= -78);
});

test('the running virtual lamp offers both maps, says which masses the limits come from, and switches', { skip: !hasCad && 'lamp.glb is not here (Git LFS not pulled)' }, async (t) => {
  const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
  const { port, token } = await startTwin(t, server, (p) => ['--fake', '--port', String(p), '--reach-map', `${mapFile},${heavyFile}`, '--fake-arm', '49.5,46.1']);
  const ws = new WebSocket(`ws://127.0.0.1:${port}/live?t=${token}`, { origin: `http://127.0.0.1:${port}` });
  t.after(() => ws.close());
  let reach = null;
  ws.on('message', (data) => { const m = JSON.parse(data); if (m.type === 'state') reach = m.state?.reach ?? reach; });
  await new Promise((resolve, reject) => { ws.once('open', resolve); ws.once('error', reject); });
  const until = async (ok, ms = 8000) => { const end = Date.now() + ms; while (Date.now() < end) { if (ok()) return true; await new Promise((r) => setTimeout(r, 50)); } return false; };
  assert.ok(await until(() => reach?.ranges?.shoulder));
  assert.equal(reach.choices.length, 2);
  assert.equal(reach.name, 'reach-map-4ace');
  assert.match(reach.label, /^V1 masses/);
  const narrow = [...reach.ranges.shoulder];
  ws.send(JSON.stringify({ type: 'reach_map', name: 'reach-map-4ace-base-heavy' }));
  assert.ok(await until(() => reach.name === 'reach-map-4ace-base-heavy'));
  assert.match(reach.label, /^ESTIMATE, not measured/);
  assert.ok(await until(() => reach.ranges.shoulder[0] < narrow[0] - 15), `${JSON.stringify(narrow)} -> ${JSON.stringify(reach.ranges.shoulder)}`);
  // An unknown name changes nothing.
  ws.send(JSON.stringify({ type: 'reach_map', name: 'nope' }));
  await new Promise((r) => setTimeout(r, 300));
  assert.equal(reach.name, 'reach-map-4ace-base-heavy');
});

// The shared table (tools/reach/pose-table.json): the answers every reader of the map must give; tools/reach/test_reach.py checks the
// same file against its own port, and the body's reader (#7513) is to check it too.
const table = JSON.parse(readFileSync(new URL('../../../tools/reach/pose-table.json', import.meta.url), 'utf8'));
const round = (range) => (range ? range.map((v) => Math.round(v * 1000) / 1000) : null);

test('the guard gives the shared pose table\'s answers: safe or not, and each joint\'s range at 0 and at 48 counts of margin', () => {
  assert.ok(table.cases.length >= 12);
  for (const c of table.cases) {
    assert.equal(isSafe(map, c.pose, 0), c.safe, `${c.name}: safe`);
    assert.equal(isSafe(map, c.pose, table.margin_counts), c.safe_with_margin_48, `${c.name}: safe with the margin`);
    for (const joint of ['shoulder', 'elbow', 'pitch']) {
      assert.deepEqual(round(limits(map, c.pose, joint, 0)), c.ranges_shrink_0[joint], `${c.name}: ${joint} range`);
      assert.deepEqual(round(limits(map, c.pose, joint, 48)), c.ranges_shrink_48[joint], `${c.name}: ${joint} range at the margin`);
    }
  }
  // The table is not all one answer: it holds safe and unsafe poses, ranges and none.
  assert.ok(table.cases.some((c) => c.safe) && table.cases.some((c) => !c.safe));
});

test('a per-lamp map names its lamp and lays the lamp\'s counts on the map\'s: counts minus the frame\'s offset, only for that unit', () => {
  for (const f of table.frame_cases) {
    const perLamp = { ...map, unit: f.unit, frame: { offset: { shoulder: f.folded[0] - 2048, elbow: f.folded[1] - 2047, pitch: f.head_home - 1772 } } };
    assert.deepEqual(mapCountsOf(perLamp, f.lamp), f.map, f.unit);
    assert.ok(forUnit(perLamp, f.unit));
    assert.ok(!forUnit(perLamp, 'lamp-other'));
  }
  // 75c9's stand is a safe pose on the map once laid on it; a map with no frame is the map's own lamp and moves nothing.
  const f = table.frame_cases[0];
  assert.ok(isSafe(map, mapCountsOf({ ...map, frame: { offset: { shoulder: f.folded[0] - 2048, elbow: f.folded[1] - 2047, pitch: 0 } } }, f.lamp), 0));
  assert.deepEqual(mapCountsOf(map, f.lamp), f.lamp);
  assert.ok(!forUnit(map, 'lamp-75c9'));
});

test('the guard gives the shared table\'s restrict answers: sent as asked, held at the edge, unsafe-closer allowed, unsafe-further refused', () => {
  const kindOf = (note) => (!note ? null : /past what the other joints allow/.test(note) ? 'held_at_edge' : /further from its safe poses/.test(note) ? 'refused_further' : 'other');
  const joints = (d) => ({ shoulder: { deg: d.shoulder }, elbow: { deg: d.elbow }, pitch: { deg: d.pitch }, yaw: { deg: 0 } });
  assert.ok(table.restrict_cases.length >= 8);
  for (const c of table.restrict_cases) {
    const r = restrict(map, joints(c.pose_deg), c.joint, c.goal_deg);
    assert.equal(r.deg, c.deg, c.name);
    assert.equal(kindOf(r.note), c.kind, c.name);
  }
  for (const k of ['held_at_edge', 'refused_further']) assert.ok(table.restrict_cases.some((c) => c.kind === k), k);
  for (const c of table.restrict_all_cases) {
    const r = restrictAll(map, joints(c.pose_deg), c.targets);
    assert.deepEqual(r.targets, c.out, c.name);
    assert.deepEqual(r.notes.map(kindOf), c.notes, c.name);
  }
  // The 48-count margin changes an answer: a pose that is safe is not safe with it (the table's edge pose).
  const edge = table.cases.find((c) => c.name === 'stand_head_at_edge');
  assert.ok(edge.safe && !edge.safe_with_margin_48);
});

// PR 2 of #7513: a version 2 map's `turn` block gives the base's yaw and the head's roll per pose (each with the other at home).
const v2 = (() => {
  const good = JSON.parse(readFileSync(mapFile, 'utf8'));
  const cell = (k) => (k === 2 ? [[1500, 1980], [2120, 2500]] : [[1500, 2500]]);
  const grid = (f) => [0, 1, 2].map(() => [0, 1, 2].map(() => [0, 1, 2].map(f)));
  const dir = mkdtempSync(join(tmpdir(), 'reach-v2-'));
  const p = join(dir, 'v2.json');
  writeFileSync(p, JSON.stringify({ ...good, version: 2, turn: {
    axes: { shoulder: [2400, 2656, 2912], elbow: [2400, 2592, 2784], pitch: [1500, 1772, 2044], yaw: [1500, 1564, 1628], roll: [1800, 1864, 1928] },
    home: { yaw: 2015, roll: 2043 }, safe_yaw_runs: grid(cell), safe_roll_runs: grid(() => [[1800, 2300]]),
    note: 'yaw with the roll at home, roll with the yaw at home: their coupling is not in the map' } }));
  return { path: p, dir, good };
})();

test('a version 1 map holds no turn; a version 2 map gives the yaw and the roll per pose, the margin off each end, and is refused when its runs do not fit', () => {
  const stand = { shoulder: 2657, elbow: 2602, pitch: 1772 };
  const turn = { yaw: 2015, roll: 2043 };
  assert.equal(map.turn, undefined);
  assert.equal(turnLimits(map, stand, turn, 'yaw', 0), null);
  assert.equal(turnOutside(map, stand, turn, 48), false);
  const two = loadReachMap(v2.path);
  assert.deepEqual(turnLimits(two, stand, turn, 'yaw', 0), [1500, 2500]);
  assert.deepEqual(turnLimits(two, stand, turn, 'yaw', 48), [1548, 2452]);
  assert.deepEqual(turnLimits(two, stand, turn, 'roll', 48), [1848, 2252]);
  assert.equal(turnOutside(two, stand, turn, 48), false);
  assert.equal(turnOutside(two, stand, { ...turn, yaw: 2600 }, 48), true);
  assert.equal(turnLimits(two, stand, { ...turn, yaw: 2600 }, 'yaw', 0), null);
  assert.deepEqual(turnLimits(two, stand, { ...turn, yaw: 2600 }, 'roll', 0), [1800, 2300]);
  const high = { ...stand, pitch: 2044 };
  assert.equal(turnLimits(two, high, turn, 'yaw', 0), null, '2015 lies in the gap 1980..2120');
  assert.equal(turnOutside(two, high, turn, 0), true);
  assert.deepEqual(turnLimits(two, high, { ...turn, yaw: 2300 }, 'yaw', 0), [2120, 2500]);
  assert.deepEqual(turnLimits(two, high, { ...turn, yaw: 1700 }, 'yaw', 0), [1500, 1980]);
  assert.equal(turnOutside(two, stand, { ...turn, yaw: 1520 }, 48), true);
  assert.equal(turnOutside(two, stand, { ...turn, yaw: 1520 }, 0), false);
  const folded = { shoulder: 2048, elbow: 2047, pitch: 1950 };
  assert.equal(turnLimits(two, folded, turn, 'yaw', 0), null);
  assert.equal(turnOutside(two, folded, turn, 0), true);
  const broken = JSON.parse(readFileSync(v2.path, 'utf8'));
  broken.turn.safe_yaw_runs.pop();
  const bad = join(v2.dir, 'bad.json');
  writeFileSync(bad, JSON.stringify(broken));
  assert.throws(() => loadReachMap(bad), /turn/);
});

test('with a version 2 map the guard holds a yaw or a roll at the edge of its run, in words; a version 1 map passes them as they are', () => {
  const two = loadReachMap(v2.path);
  const joints = { ...standing, roll: { deg: 0 }, yaw: { deg: 0 } };
  // The stand's cell: yaw 1500..2500 (home 2015, 48 off each end: -467 .. +437 counts = -41.0 .. +38.4 deg).
  assert.deepEqual(restrict(two, joints, 'yaw', 30), { deg: 30 });
  const held = restrict(two, joints, 'yaw', 60);
  assert.equal(held.deg, 38.4);
  assert.match(held.note, /yaw 60 is past what the other joints allow here/);
  // The roll 1800..2300 round its home 2043: -243 .. +257 counts, 48 off: -17.1 .. +18.4 deg.
  assert.equal(restrict(two, joints, 'roll', -40).deg, -17.1);
  assert.deepEqual(restrict(map, joints, 'yaw', 60), { deg: 60 });
  assert.deepEqual(restrict(map, joints, 'roll', -40), { deg: -40 });
});

test('the guard gives the shared table\'s turn answers (version 2): the yaw and the roll outside or not, and their runs, at 0 and 48 counts of margin', () => {
  const map = loadReachMap(fileURLToPath(new URL('../../../crates/body/fixtures/reach-map-4ace-v2.json', import.meta.url)));
  assert.ok(map.turn, 'reach-map-4ace-v2.json is a version 2 map (query5.py --export)');
  assert.ok(Array.isArray(table.turn_cases) && table.turn_cases.length >= 20, 'pose-table.json has its turn_cases (turn_table.py)');
  for (const c of table.turn_cases) {
    assert.equal(turnOutside(map, c.pose, c.turn, 0), c.outside_0, `${c.name}: outside at 0`);
    assert.equal(turnOutside(map, c.pose, c.turn, 48), c.outside_48, `${c.name}: outside at 48`);
    for (const joint of ['yaw', 'roll']) for (const s of [0, 48]) assert.deepEqual(turnLimits(map, c.pose, c.turn, joint, s), c[`${joint}_${s}`], `${c.name}: ${joint} at ${s}`);
  }
  assert.ok(table.turn_cases.some((c) => c.outside_48) && table.turn_cases.some((c) => !c.outside_48), 'the cases hold both answers');
});

test('the turn clamp rounds inward: the goal it returns is inside its run on the real version 2 map (the Reviewer\'s P3 on #8997)', () => {
  const v2 = loadReachMap(fileURLToPath(new URL('../../../crates/body/fixtures/reach-map-4ace-v2.json', import.meta.url)));
  const joints = { ...standing, roll: { deg: 0 }, yaw: { deg: 0 } };
  const stand = countsOf({ shoulder: 49.5, elbow: 46.1, pitch: 0 });
  for (const [joint, asks] of [['yaw', [200, -200, 150]], ['roll', [200, -200]]]) {
    for (const shrink of [0, 48]) {
      for (const ask of asks) {
        const r = restrict(v2, joints, joint, ask, { shrink });
        const counts = v2.turn.home[joint] + r.deg / DEG_A_COUNT;
        const run = turnLimits(v2, stand, { yaw: v2.turn.home.yaw, roll: v2.turn.home.roll }, joint, shrink);
        assert.ok(run, `${joint}: a run at the stand`);
        assert.ok(counts >= run[0] && counts <= run[1], `${joint} ${ask} at ${shrink}: returned ${r.deg} (${counts.toFixed(3)} counts) is outside its run ${run}`);
      }
    }
  }
});

test('on a version 2 map the page also shows the yaw and the roll its turn runs allow at the pose; without the turn joints said, only the three', () => {
  const two = loadReachMap(v2.path);
  const r = rangesDeg(two, { ...standing, yaw: { deg: 0 }, roll: { deg: 0 } });
  assert.deepEqual(Object.keys(r), ['shoulder', 'elbow', 'pitch', 'yaw', 'roll']);
  const deg = (joint, counts) => (counts - two.turn.home[joint]) * DEG_A_COUNT;
  // The default margin of 48 counts off each end of the run, rounded inward to a tenth.
  assert.deepEqual(r.yaw, [Math.ceil(deg('yaw', 1548) * 10) / 10, Math.floor(deg('yaw', 2452) * 10) / 10]);
  assert.deepEqual(r.roll, [Math.ceil(deg('roll', 1848) * 10) / 10, Math.floor(deg('roll', 2252) * 10) / 10]);
  // A yaw outside every run here: none, as the guard holds it (only moves toward safe go).
  assert.equal(rangesDeg(two, { ...standing, yaw: { deg: (2600 - 2015) * DEG_A_COUNT }, roll: { deg: 0 } }).yaw, null);
  // No yaw or roll said: the three mapped joints only, as before.
  assert.deepEqual(Object.keys(rangesDeg(two, standing)), ['shoulder', 'elbow', 'pitch']);
  // Folded (outside the map, the head resting on its arm): the three say none, and the turns are left out, as the guard lets them go.
  const folded2 = { shoulder: { deg: 0 }, elbow: { deg: 0 }, pitch: { deg: 0 }, yaw: { deg: -25.4 }, roll: { deg: 0 } };
  assert.deepEqual(rangesDeg(two, folded2), { shoulder: null, elbow: null, pitch: null });
  assert.equal(restrict(two, folded2, 'yaw', -40).deg, -40);
});
