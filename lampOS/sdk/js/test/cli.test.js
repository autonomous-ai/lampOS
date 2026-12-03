import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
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

// each lamp at its own address: one address is one lamp (a second pairing there replaces the first)
const pairing = (lamp) => ({ lamp, client: 'c_1', grants: ['light'], fp: 'ab'.repeat(32), host: '127.0.0.1', port: 7000 + [...lamp].reduce((n, c) => n + c.charCodeAt(0), 0), name: 'x' });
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

// lamp pair: a pairing at the same host and port is replaced (a lamp that restarted has a new id; the old entry would make `hello` pick a dead lamp).
import { mkdtempSync as mkHome, rmSync as rmHome } from 'node:fs';
import { tmpdir as tmp } from 'node:os';
import { join as joinPath } from 'node:path';
import { Keyring as Ring, isLoopback, oldPairingIsForgotten } from '../src/keys.js';
import { FakeLamp } from '../src/testing.js';
import { Lamp } from '../src/client.js';

const runAsync = (env, ...args) => new Promise((resolve) => {
  const child = spawn(process.execPath, [CLI, ...args], { env: { ...process.env, ...env } });
  let stdout = ''; let stderr = '';
  child.stdout.on('data', (d) => { stdout += d; });
  child.stderr.on('data', (d) => { stderr += d; });
  child.on('close', (status) => resolve({ status, stdout, stderr }));
});

test('keyring.remember keeps every lamp it is given', () => {
  const home = mkHome(joinPath(tmp(), 'lamp-replace-'));
  const ring = new Ring(home);
  const one = (lamp, host = '192.168.1.10', port = 7731) => ({ lamp, client: 'c_1', grants: ['light'], fp: 'ab'.repeat(32), host, port, name: 'x' });
  ring.remember(one('lamp-a')); ring.remember(one('lamp-b'));
  assert.deepEqual(Object.keys(ring.pairings()).sort(), ['lamp-a', 'lamp-b']);
  rmHome(home, { recursive: true, force: true });
});

test('lamp pair removes an old pairing at the address only when that lamp is another lamp now, and says which', async (t) => {
  const home = mkHome(joinPath(tmp(), 'lamp-replace-'));
  const fake = await FakeLamp.start({ lampId: 'lamp-new', grants: ['light'] });
  t.after(() => { fake.stop(); rmHome(home, { recursive: true, force: true }); });
  // another certificate at the same address: the lamp that was there is gone
  new Ring(home).remember({ lamp: 'lamp-old', client: 'c_1', grants: ['light'], fp: 'ab'.repeat(32), host: fake.host, port: fake.port, name: 'x' });
  const done = await runAsync({ LAMPOS_HOME: home }, 'pair', fake.code, '--pin', fake.pin, '--host', fake.host, '--port', String(fake.port));
  assert.equal(done.status, 0, done.stderr);
  assert.match(done.stdout, /paired with lamp-new/);
  assert.match(done.stdout, /replaced the old pairing with lamp-old/);
  assert.deepEqual(Object.keys(new Ring(home).pairings()), ['lamp-new']);
});

test('lamp pair keeps an old pairing that still answers at the address (a relay to a real lamp)', async (t) => {
  const home = mkHome(joinPath(tmp(), 'lamp-replace-'));
  const fake = await FakeLamp.start({ lampId: 'lamp-real', grants: ['light'] });
  t.after(() => { fake.stop(); rmHome(home, { recursive: true, force: true }); });
  const ring = new Ring(home);
  const first = await Lamp.pair(fake.code, fake.host, { pin: fake.pin, port: fake.port, keyring: ring });
  ring.remember({ ...first, lamp: 'relay-old' });  // the same certificate and client: it answers hello
  ring.forget('lamp-real');
  const done = await runAsync({ LAMPOS_HOME: home }, 'pair', fake.code, '--pin', fake.pin, '--host', fake.host, '--port', String(fake.port));
  assert.equal(done.status, 0, done.stderr);
  assert.match(done.stdout, /kept the old pairing with relay-old: it still answers/);
  assert.deepEqual(Object.keys(new Ring(home).pairings()).sort(), ['lamp-real', 'relay-old']);
});

test('what lets lamp pair remove an old pairing: unpaired anywhere, wrong_lamp only at a loopback host', () => {
  assert.ok(oldPairingIsForgotten('unpaired', '192.168.1.10') && oldPairingIsForgotten('unpaired', '127.0.0.1'));
  for (const loopback of ['127.0.0.1', 'localhost', '::1', '[::1]']) assert.ok(oldPairingIsForgotten('wrong_lamp', loopback), loopback);
  assert.equal(oldPairingIsForgotten('wrong_lamp', '192.168.1.10'), false); // DHCP: that lamp may have moved
  assert.equal(oldPairingIsForgotten('tls_failed', '127.0.0.1'), false);
  assert.equal(oldPairingIsForgotten('unknown', '127.0.0.1'), false);
  assert.equal(isLoopback('10.0.0.5'), false);
});
