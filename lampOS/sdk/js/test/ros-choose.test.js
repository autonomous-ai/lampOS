// Which pairing `lampos/ros` connects with: a kit program names a lamp by its host, ours are paired by id (the Python port's test_choose.py).
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { Keyring } from '../src/keys.js';
import { choose } from '../src/ros/door.js';

const pairing = (lamp, host, port = 7731) => ({ lamp, client: 'c_1', grants: ['bus'], fp: 'ab'.repeat(32), host, port, name: 'x' });

function ring(t, ...pairings) {
  const folder = mkdtempSync(join(tmpdir(), 'ros-choose-'));
  const saved = process.env.LAMP;
  delete process.env.LAMP;
  t.after(() => { rmSync(folder, { recursive: true, force: true }); if (saved === undefined) delete process.env.LAMP; else process.env.LAMP = saved; });
  const keyring = new Keyring(folder);
  for (const each of pairings) keyring.remember(each);
  return keyring;
}
const two = (t) => ring(t, pairing('lamp-a', 'lamp-a.local'), pairing('lamp-b', '192.168.1.11', 7741));

test("a pairing's id or its kept host names it", (t) => {
  const keyring = two(t);
  assert.equal(choose(keyring, 'lamp-b', null)[0].lamp, 'lamp-b');
  assert.equal(choose(keyring, 'lamp-a.local', null)[0].lamp, 'lamp-a');
  assert.equal(choose(keyring, '192.168.1.11:7741', null)[0].lamp, 'lamp-b');
});

test('an unknown name with two pairings is not paired, and neither is no name', (t) => {
  const keyring = two(t);
  assert.equal(choose(keyring, 'lamp-zzzz.local', null)[0], null);
  assert.equal(choose(keyring, null, null)[0], null);
});

test("one pairing is the only lamp, and a name is its address", (t) => {
  const keyring = ring(t, pairing('lamp-a', 'lamp-a.local'));
  assert.equal(choose(keyring, null, null)[0].lamp, 'lamp-a');
  const [found, address] = choose(keyring, '10.0.0.5', null);
  assert.equal(found.lamp, 'lamp-a');
  assert.equal(address, '10.0.0.5');   // the pin still says it is that lamp
});

test("the LAMP variable is the kit programs' way of naming one, unless a host is given", (t) => {
  const keyring = two(t);
  process.env.LAMP = 'lamp-a.local';
  assert.equal(choose(keyring, null, null)[0].lamp, 'lamp-a');
  assert.equal(choose(keyring, null, '10.0.0.9')[0], null, 'a host given: LAMP is not read, two pairings, none named');
});
