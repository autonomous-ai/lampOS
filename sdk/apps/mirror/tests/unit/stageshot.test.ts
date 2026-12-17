import assert from 'node:assert/strict';
import test from 'node:test';
import { stageShotOf } from '../../src/stageshot.ts';

test('the camera follows a playing moment, a visitor brought in by hand, and nothing stale', () => {
  assert.equal(stageShotOf({ playing: true, moment: 'late-check-in', shot: 'visit' }), 'visit');
  assert.equal(stageShotOf({ playing: false, moment: null, shot: 'visit' }), 'visit', 'Someone arrives at the counter');
  assert.equal(stageShotOf({ playing: false, moment: 'late-check-in', shot: 'visit' }), 'hero', 'a finished moment');
  assert.equal(stageShotOf({ playing: false, moment: null, shot: 'hero' }), 'hero');
  assert.equal(stageShotOf({ playing: true, moment: 'x', shot: 'sideways' }), 'hero', 'an unknown shot');
  assert.equal(stageShotOf({}), 'hero', 'an older simulator without these fields');
});
