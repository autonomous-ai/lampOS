import assert from 'node:assert/strict';
import test from 'node:test';
import { previewPlan } from '../../src/preview.ts';

const plan = (query: string) => previewPlan(new URLSearchParams(query));

test('a desk preview keeps the asked look', () => {
  assert.deepEqual(plan('person=stand&look=teen'), { at: 'desk', action: 'stand', look: 'teen', shot: 'wide' });
  assert.deepEqual(plan('person=type&look=ren'), { at: 'desk', action: 'type', look: 'ren', shot: 'two' });
  assert.deepEqual(plan('person='), { at: 'desk', action: 'type', look: undefined, shot: 'two' }, 'the default is the owner typing');
});

test('a floor preview keeps the asked look, the plank too', () => {
  const plank = plan('person=plank&floor&look=teen');
  assert.equal(plank.at, 'floor');
  if (plank.at === 'floor') assert.deepEqual([plank.options.action, plank.options.look, plank.options.at], ['plank', 'teen', { x: 1.75, y: -.73, z: .5 }]);
  const read = plan('person=read&floor&look=teen');
  if (read.at === 'floor') assert.deepEqual([read.options.action, read.options.look, read.shot], ['read', 'teen', 'wide']);
  const dance = plan('person=dance');
  assert.equal(dance.at, 'floor', 'a standing scene move goes to the floor without &floor');
});

test('an unknown look falls back to the default', () => {
  assert.equal((plan('person=stand&look=nobody') as { look?: string }).look, undefined);
  const floor = plan('person=squat&look=nobody');
  if (floor.at === 'floor') assert.equal(floor.options.look, undefined);
});
