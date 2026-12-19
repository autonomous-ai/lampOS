import assert from 'node:assert/strict';
import test from 'node:test';
import { setting } from '../server/setting.ts';

test('a setting is PAI_SCHOOL_<name>, or for one release the older name; the new one wins, an empty one is unset', () => {
  assert.equal(setting('PORT', { PAI_SCHOOL_PORT: '9001' }), '9001');
  assert.equal(setting('PORT', { LAMP_SCHOOL_PORT: '9002' }), '9002');
  assert.equal(setting('PORT', { PAI_SCHOOL_PORT: '9001', LAMP_SCHOOL_PORT: '9002' }), '9001');
  assert.equal(setting('PORT', { PAI_SCHOOL_PORT: '', LAMP_SCHOOL_PORT: '9002' }), '9002');
  assert.equal(setting('PORT', {}), undefined);
});
