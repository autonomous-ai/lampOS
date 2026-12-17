import test from 'node:test';
import assert from 'node:assert/strict';
import { babble, mouthAt, track } from '../../src/speech.ts';

test('a line becomes mouth shapes that open on vowels, close on m and end shut', () => {
  const line = track('Mama, how are you?');
  assert.ok(line.question && !line.exclaim);
  assert.ok(line.seconds > 1 && line.seconds < 2);
  const m = mouthAt(line, 0);
  assert.ok(m.weights.mouthPress > .5, 'm closes the lips');
  assert.ok(m.onset > .9, 'a word starts with a nod');
  const a = mouthAt(line, line.keys[1].at);
  assert.ok(a.weights.aa_02 > .5 && a.open > .3, 'a opens the mouth');
  assert.equal(mouthAt(line, line.seconds + .1).open, 0);
  assert.ok(Math.abs(track('Mama, how are you?', 3).seconds - 3) < 1e-9, 'stretched to a known length');
  const chatter = babble(4);
  assert.ok(chatter.seconds === 4 && chatter.keys.length > 20);
});
