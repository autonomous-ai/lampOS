import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import test from 'node:test';

const CLI = new URL('../src/cli.js', import.meta.url).pathname;
const run = (...args) => spawnSync(process.execPath, [CLI, ...args], { encoding: 'utf8' });

test('lamp --help, -h and help print the usage and exit 0', () => {
  for (const args of [['--help'], ['-h'], ['help']]) {
    const done = run(...args);
    assert.equal(done.status, 0, args.join(' '));
    assert.match(done.stdout, /^usage: lamp find/);
    assert.match(done.stdout, /lamp skill push FOLDER/);
    assert.equal(done.stderr, '');
  }
});

test('a misspelt option is one line and the usage, exit 2, never a stack trace', () => {
  const done = run('--bogus');
  assert.equal(done.status, 2);
  assert.match(done.stderr, /^lamp: Unknown option '--bogus'\nusage: lamp find/);
  assert.doesNotMatch(done.stderr, /node:internal|at checkOptionUsage|ERR_PARSE_ARGS/);
});

test('lamp with no command prints the usage on stderr and exits 2', () => {
  const done = run();
  assert.equal(done.status, 2);
  assert.match(done.stderr, /^usage: lamp find/);
});

// lamp unpair: forget this computer's pairing, on this computer only.
import { mkdtempSync, existsSync, statSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Keyring } from '../src/keys.js';

const pairing = (lamp) => ({ lamp, client: 'c_1', grants: ['light'], fp: 'ab'.repeat(32), host: '127.0.0.1', port: 1, name: 'x' });
const withHome = (...args) => {
  const home = mkdtempSync(join(tmpdir(), 'lamp-unpair-'));
  return { home, run: (...argv) => spawnSync(process.execPath, [CLI, ...argv], { encoding: 'utf8', env: { ...process.env, LAMPOS_HOME: home } }) };
};

test('lamp unpair with one lamp paired forgets it, its key too, and hello then says not paired', () => {
  const { home, run: lamp } = withHome();
  const ring = new Keyring(home);
  ring.key();
  ring.remember(pairing('lamp-a'));
  const done = lamp('unpair');
  assert.equal(done.status, 0, done.stderr);
  assert.match(done.stdout, /^unpaired from lamp-a on this computer; the lamp still lists this computer until its owner removes it in the app\n$/);
  assert.equal(existsSync(join(home, 'lamps.json')), false);
  assert.equal(existsSync(join(home, 'key')), false);
  const hello = lamp('hello');
  assert.equal(hello.status, 1);
  assert.match(hello.stderr, /not_paired|not paired/i);
  rmSync(home, { recursive: true, force: true });
});

test('lamp unpair with several lamps asks which, forgets one, and keeps the others, the key and the mode', () => {
  const { home, run: lamp } = withHome();
  const ring = new Keyring(home);
  ring.key();
  ring.remember(pairing('lamp-a'));
  ring.remember(pairing('lamp-b'));
  const asked = lamp('unpair');
  assert.equal(asked.status, 2);
  assert.match(asked.stderr, /say which: lamp-a, lamp-b/);
  assert.equal(lamp('unpair', 'lamp-a').status, 0);
  assert.deepEqual(Object.keys(new Keyring(home).pairings()), ['lamp-b']);
  assert.equal(existsSync(join(home, 'key')), true);
  assert.equal(statSync(join(home, 'lamps.json')).mode & 0o777, 0o600);
  const unknown = lamp('unpair', 'lamp-zzz');
  assert.equal(unknown.status, 1);
  assert.match(unknown.stderr, /not paired with lamp-zzz/);
  for (const odd of ['__proto__', 'constructor']) {
    const refused = lamp('unpair', odd);
    assert.equal(refused.status, 1, odd);
    assert.match(refused.stderr, /not paired with/);
  }
  rmSync(home, { recursive: true, force: true });
});
