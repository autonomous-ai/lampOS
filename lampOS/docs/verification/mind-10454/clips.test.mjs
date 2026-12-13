import test from 'node:test';
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { writeFileSync } from 'node:fs';
import { fixture, ids } from './fixture.test-helper.mjs';
import { inventory } from './clips.mjs';
test('sealed Saturday order, substitutions, contexts and file recheck', async (t) => {
  const { env, code, set } = fixture(t);
  const synthetic = await import(join(code, 'clips.mjs'));
  const bank = synthetic.inventory(env);
  assert.deepEqual(
    bank.map((c) => c.id),
    ids,
  );
  assert.equal(bank.filter((c) => c.context).length, 44);
  assert.match(bank[0].target.file, /slot-1\/facts-0-2.aiff$/);
  assert.match(bank[99].target.file, /slot-2\/social-99-1.aiff$/);
  assert.throws(() => inventory(env));
  writeFileSync(bank[3].wake.file, 'substitution');
  assert.throws(() => synthetic.verifyFile(bank[3].wake));
  assert.throws(() => synthetic.inventory(env));
  writeFileSync(set, '{}');
  assert.throws(() => synthetic.inventory(env));
});
