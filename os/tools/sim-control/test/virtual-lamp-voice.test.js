// tools/virtual-lamp-voice.sh from a clean checkout: the SDK's `ws` (the twin's page server imports it) is installed before anything is built or started,
// and a failed or impossible install stops there with a plain line. An isolated fixture: the script copied in, stand-ins for the commands and the binaries.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), '../../../tools/virtual-lamp-voice.sh');
const posix = { skip: process.platform === 'win32' };
const command = (path, body) => { writeFileSync(path, `#!/bin/sh\n${body}\n`); chmodSync(path, 0o755); };

// npm: 'works', 'fails', or null for a computer without it. PATH holds the stand-ins and the one real tool the script needs, so no real npm or node is reached.
function checkout(npm) {
  const root = mkdtempSync(join(tmpdir(), 'vl-voice-'));
  const lampOS = join(root, 'os');
  const bin = join(root, 'bin');
  const log = join(root, 'ran.log');
  for (const dir of ['tools', 'target/release', 'tools/sim-control']) mkdirSync(join(lampOS, dir), { recursive: true });
  mkdirSync(bin);
  copyFileSync(script, join(lampOS, 'tools/virtual-lamp-voice.sh'));
  for (const part of ['lamp-body', 'lamp-control', 'lamp-skills', 'lamp-voice', 'lamp-controls']) command(join(lampOS, 'target/release', part), ':');
  command(join(lampOS, 'target/release/lamp-sim'), 'echo "relay.key: set (a stand-in)"');
  symlinkSync('/usr/bin/dirname', join(bin, 'dirname'));
  symlinkSync('/usr/bin/grep', join(bin, 'grep'));
  command(join(bin, 'uname'), 'echo Linux');
  command(join(bin, 'node'), `[ -d tools/sim-control/node_modules/ws ] && echo "node with ws" >> "${log}" || echo "node WITHOUT ws" >> "${log}"`);
  if (npm) command(join(bin, 'npm'), `echo "npm $*" >> "${log}"\n${npm === 'works' ? '/bin/mkdir -p tools/sim-control/node_modules/ws' : 'exit 1'}`);
  const run = () => spawnSync('/bin/bash', [join(lampOS, 'tools/virtual-lamp-voice.sh')], { cwd: root, encoding: 'utf8', env: { PATH: bin, BUILD: 'no' } });
  const ran = () => (existsSync(log) ? readFileSync(log, 'utf8').trim().split('\n') : []);
  return { run, ran, done: () => rmSync(root, { recursive: true, force: true }) };
}

test('a clean checkout installs the SDK once, before the start', posix, () => {
  const fixture = checkout('works');
  try {
    const first = fixture.run();
    assert.equal(first.status, 0, first.stderr);
    assert.deepEqual(fixture.ran(), ['npm install --prefix tools/sim-control --no-audit --no-fund --loglevel=error', 'node with ws']);
    const second = fixture.run();
    assert.equal(second.status, 0, second.stderr);
    assert.deepEqual(fixture.ran().slice(2), ['node with ws'], 'an installed SDK is not installed again');
  } finally {
    fixture.done();
  }
});

test('a failed install stops before the start and says what to run', posix, () => {
  const fixture = checkout('fails');
  try {
    const run = fixture.run();
    assert.equal(run.status, 2, run.stderr);
    assert.match(run.stderr, /npm install --prefix tools\/sim-control failed/);
    assert.deepEqual(fixture.ran().filter((line) => line.startsWith('node')), []);
  } finally {
    fixture.done();
  }
});

test('without npm it stops before the start and says what is missing', posix, () => {
  const fixture = checkout(null);
  try {
    const run = fixture.run();
    assert.equal(run.status, 2, run.stderr);
    assert.match(run.stderr, /npm is not installed/);
    assert.deepEqual(fixture.ran(), []);
  } finally {
    fixture.done();
  }
});
