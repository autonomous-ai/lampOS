import test from 'node:test';
import assert from 'node:assert/strict';
import { Scene, Object3D } from 'three';
import { StagePeople, actionOf, headingOf, type StagePerson } from '../../src/stagepeople.ts';

test('stage poses become person actions; walking faces along the move', () => {
  const at: [number, number, number] = [0.5, 0.82, 194];
  assert.equal(actionOf({ id: 'a', at, pose: 'sit' }, false), 'sit');
  assert.equal(actionOf({ id: 'a', at, pose: 'drink' }, false), 'toast');
  assert.equal(actionOf({ id: 'a', at, pose: 'sit', speaking: true }, true), 'talk');
  assert.equal(actionOf({ id: 'a', at, pose: 'stand', move: { from: [0, 0], to: [1, 0], t0: 0, takes: 2 } }, false), 'stroll');
  assert.equal(actionOf({ id: 'a', at, pose: 'somersault' }, false), 'stand');
  // A yawn, a laugh, a clap and a stretch are their own moves of the upper body; a seated one speaking stays seated.
  for (const pose of ['clap', 'laugh', 'yawn', 'stretch', 'nod']) assert.equal(actionOf({ id: 'a', at, pose }, true), pose);
  assert.equal(actionOf({ id: 'a', at, pose: 'laugh', speaking: true }, true), 'talk');
  assert.equal(actionOf({ id: 'a', at, pose: 'laugh', speaking: true }, false), 'gesture');
  assert.ok(Math.abs(headingOf({ id: 'a', at, move: { from: [0, 0], to: [1, 0], t0: 0, takes: 1 } }) - Math.PI / 2) < 1e-9);
  assert.ok(Math.abs(headingOf({ id: 'a', at }) - 194 * Math.PI / 180) < 1e-9);
});

test('people come, move, sit on the nearest chair and leave with the stage', async () => {
  const scene = new Scene();
  const chair = new Object3D();
  chair.name = 'dining_chair_02_prop';
  chair.position.set(0.19, -0.73, 0.69);
  scene.add(chair);
  const log: string[] = [];
  const heights: number[] = [];
  const host = {
    async addPerson(options: { at: { x: number; z: number } }) {
      log.push(`add ${options.at.x},${options.at.z}`);
      return {
        play: (a: string) => log.push('play ' + a),
        setSpot: (p: { x: number; y: number; z: number }) => { log.push(`spot ${p.x},${p.z}`); heights.push(p.y); },
        walkSpeed: (v: number) => log.push(`speed ${v.toFixed(2)}`),
        lookAt: () => {},
        dispose: () => log.push('dispose'),
      };
    },
  };
  const stage = new StagePeople(host as never, () => scene);
  const you: StagePerson = { id: 'you', at: [0.5, 0.82, 194], pose: 'sit' };
  stage.show([you]);
  await new Promise(done => setTimeout(done, 0));
  assert.deepEqual(log.slice(0, 3), ['add 0.5,0.82', 'play sit', 'spot 0.5,0.82']);
  assert.deepEqual([chair.position.x, chair.position.z], [0.5, 0.82]);
  stage.show([{ ...you, at: [1, 1, 200], pose: 'stand', move: { from: [0.5, 0.82], to: [2, 1], t0: 0, takes: 3 } }]);
  assert.ok(log.includes('play stroll'));
  assert.ok(log.includes('speed 0.50'), 'strides at the stage walk: 1.5 m in 3 s');
  stage.show([]);
  assert.equal(log.at(-1), 'dispose');
  // A kitchen with a bar stool and a lower floor: the seated person is lifted by the stool's extra height.
  const stool = new Object3D();
  stool.name = 'bar_stool';
  stool.position.set(0.3, -0.9, 0.7);
  scene.add(stool);
  stage.floor = -0.9;
  stage.show([{ id: 'you', at: [0.25, 0.72, 190], pose: 'sit' }], 'kitchen-counter');
  await new Promise(done => setTimeout(done, 0));
  assert.equal(log.at(-1), 'spot 0.25,0.72');
  assert.deepEqual([stool.position.x, stool.position.z], [0.25, 0.72]);
  assert.ok(Math.abs(heights.at(-1)! - (-0.9 + 0.33)) < 1e-9, 'lifted onto the stool');
});

test('a group turns to whoever speaks nearby, and back when they stop', async () => {
  const looks: Record<string, (string | null)[]> = {};
  const host = {
    async addPerson(options: { at: { x: number; z: number } }) {
      const model = new Object3D();
      const head = new Object3D();
      head.name = 'head';
      model.add(head);
      model.position.set(options.at.x, 0, options.at.z);
      model.updateMatrixWorld(true);
      const key = `${options.at.x}`;
      looks[key] = [];
      return { model, play() {}, setSpot() {}, say() {}, walkSpeed() {}, dispose() {},
        lookAt: (v: { x: number } | null) => looks[key].push(v ? `x${v.x}` : null) };
    },
  };
  const stage = new StagePeople(host as never, () => new Scene());
  const ana: StagePerson = { id: 'ana', name: 'Ana', at: [0, 0, 0], pose: 'stand' };
  const ben: StagePerson = { id: 'ben', name: 'Ben', at: [1, 0, 0], pose: 'stand' };
  const far: StagePerson = { id: 'far', name: 'Far', at: [9, 0, 0], pose: 'stand' };
  stage.show([ana, ben, far], 'party');
  await new Promise(done => setTimeout(done, 0));
  stage.show([ana, { ...ben, speaking: true }, far], 'party', ['Ben says: Cheers, everyone!']);
  assert.equal(looks['0'].at(-1), 'x1', 'Ana turns to Ben');
  assert.equal(looks['9'].length, 0, 'someone far away keeps to themselves');
  stage.show([ana, ben, far], 'party');
  assert.equal(looks['0'].at(-1), null, 'and back when he stops');
});

test('a late model is discarded when the next room reuses the same person ID', async () => {
  const disposed: number[] = [];
  const placed: number[] = [];
  const arrivals: (() => void)[] = [];
  const host = {
    addPerson() {
      const id = arrivals.length;
      return new Promise(resolve => arrivals.push(() => resolve({
        play() {},
        setSpot: () => placed.push(id),
        dispose: () => disposed.push(id),
      })));
    },
  };
  const stage = new StagePeople(host as never, () => undefined);
  stage.show([{ id: 'you', at: [0.5, 0.82, 194] }], 'home-office-morning');
  stage.show([{ id: 'you', at: [0.9, 1.4, 215] }], 'home-gym');
  arrivals[1]();
  await Promise.resolve();
  arrivals[0]();
  await Promise.resolve();
  assert.deepEqual(placed, [1]);
  assert.deepEqual(disposed, [0]);
  stage.show([]);
  assert.deepEqual(disposed, [0, 1]);
});
