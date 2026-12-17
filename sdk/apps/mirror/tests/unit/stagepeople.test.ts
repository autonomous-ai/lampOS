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
