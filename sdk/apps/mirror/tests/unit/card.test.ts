// The simulated camera's test card is told from a real picture by its JPEG comment (`npm test`).

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { isTestPicture } from '../../src/card.ts';

const header = [0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00];
const picture = (comment: string) => {
  const text = [...comment].map((c) => c.charCodeAt(0));
  const bytes = comment ? [...header, 0xff, 0xfe, 0x00, text.length + 2, ...text, 0xff, 0xdb] : [...header, 0xff, 0xdb];
  return Buffer.from(bytes).toString('base64');
};

test('only a picture with the simulated-camera comment is the test card', () => {
  assert.equal(isTestPicture(picture('simulated camera')), true);
  assert.equal(isTestPicture(picture('')), false);
  assert.equal(isTestPicture(picture('lamp-look 7')), false);
  assert.equal(isTestPicture('not base64 !!'), false);
  assert.equal(isTestPicture(''), false);
});

test("the python kit's own card is the test card", () => {
  const source = readFileSync(new URL('../../../../python/src/pai/sim_senses.py', import.meta.url), 'utf8');
  const body = source.split('\nCARD = (')[1]!.split('\n)')[0]!;
  const data = [...body.matchAll(/"([^"]+)"/g)].map((m) => m[1]).join('');
  assert.equal(isTestPicture(data), true);
});
