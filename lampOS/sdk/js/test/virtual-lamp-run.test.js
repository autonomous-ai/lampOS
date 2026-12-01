// tools/virtual-lamp.sh: the commit it builds is the commit its cache key names (HEAD is read ONCE), and an explicit --glb stands in for a missing
// default model. Each in an isolated fixture (a temporary git repository / folder with the script copied in, a stub try.js), never the real checkout.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), '../../../tools/virtual-lamp.sh');
const linux = { skip: process.platform !== 'linux' };
const real = (cwd, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const put = (root, path, text) => { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); };

test('the commit built is the commit the cache key names, even when HEAD moves between reads', linux, () => {
  const root = mkdtempSync(join(tmpdir(), 'vl-race-'));
  try {
    real(root, 'init', '-q');
    put(root, 'crates/body/lib.rs', 'A');
    put(root, 'Cargo.lock', 'lock');
    mkdirSync(join(root, 'tools'));
    copyFileSync(script, join(root, 'tools/virtual-lamp.sh'));
    real(root, 'add', '-A');
    real(root, 'commit', '-q', '-m', 'A');
    const A = real(root, 'rev-parse', 'HEAD');
    put(root, 'crates/body/lib.rs', 'B');
    real(root, 'commit', '-q', '-a', '-m', 'B');
    const B = real(root, 'rev-parse', 'HEAD');
    real(root, 'checkout', '-q', '--detach', A);
    // A `git` that, right after the first time the script reads HEAD, checks out B: what a branch switch in another terminal does.
    const shim = mkdtempSync(join(tmpdir(), 'vl-shim-'));
    const realGit = execFileSync('which', ['git'], { encoding: 'utf8' }).trim();
    writeFileSync(join(shim, 'git'), `#!/bin/bash\n"${realGit}" "$@"; code=$?\nif [[ "$*" == *HEAD* && ! -e "${shim}/moved" ]]; then touch "${shim}/moved"; "${realGit}" -C "${root}" -c user.name=t -c user.email=t@t checkout -q --detach ${B}; fi\nexit $code\n`);
    chmodSync(join(shim, 'git'), 0o755);
    const run = spawnSync('bash', [join(root, 'tools/virtual-lamp.sh')], { cwd: root, encoding: 'utf8', env: { ...process.env, PATH: `${shim}:${process.env.PATH}`, LAMPOS_VIRTUAL_PRINT_KEY: 'commit', LAMPOS_VIRTUAL_BIN: '' } });
    assert.equal(run.status, 0, run.stderr);
    const [key, commit] = run.stdout.trim().split(' ');
    assert.equal(commit, A, 'the commit to build is the one HEAD was when the script first read it');
    assert.equal(key, real(root, 'rev-parse', `${A}^{tree}`).slice(0, 24), 'and the key is that commit\'s tree, not whatever HEAD became');
    rmSync(shim, { recursive: true, force: true });
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('an explicit --glb stands in for a missing default model; with none given the default is checked', linux, () => {
  const root = mkdtempSync(join(tmpdir(), 'vl-glb-'));
  try {
    const lampOS = join(root, 'lampOS');
    put(lampOS, 'sdk/js/examples/twin/try.js', 'console.log("ARGS " + JSON.stringify(process.argv.slice(2)));\n');
    mkdirSync(join(lampOS, 'tools'));
    copyFileSync(script, join(lampOS, 'tools/virtual-lamp.sh'));
    const bin = join(root, 'bin');
    mkdirSync(bin);
    for (const part of ['lamp-sim', 'lamp-body', 'lamp-control', 'lamp-skills']) { writeFileSync(join(bin, part), '#!/bin/sh\n'); chmodSync(join(bin, part), 0o755); }
    const mine = join(root, 'my-lamp.glb');
    writeFileSync(mine, 'glTF-not-a-pointer-just-bytes');
    const go = (...args) => spawnSync('bash', [join(lampOS, 'tools/virtual-lamp.sh'), ...args], { cwd: root, encoding: 'utf8', env: { ...process.env, LAMPOS_VIRTUAL_BIN: bin } });
    // The repository has no model at the default place (the fixture has none): an explicit file is the model.
    const withIt = go('--glb', mine);
    assert.equal(withIt.status, 0, withIt.stderr);
    assert.match(withIt.stdout, /ARGS .*--glb.*my-lamp\.glb/, 'try.js is given the explicit model');
    const withEquals = go(`--glb=${mine}`);
    assert.equal(withEquals.status, 0, withEquals.stderr, 'the --glb=PATH form too');
    // None given: the default is checked and its absence is said.
    const without = go();
    assert.equal(without.status, 2);
    assert.match(without.stderr, /3D model/);
    // An explicit file that is not there is said, naming it (not the default).
    const missing = go('--glb', join(root, 'nope.glb'));
    assert.equal(missing.status, 2);
    assert.match(missing.stderr, /nope\.glb/);
    // An explicit Git LFS pointer is refused the same way.
    const pointer = join(root, 'pointer.glb');
    writeFileSync(pointer, 'version https://git-lfs.github.com/spec/v1\noid sha256:00\nsize 1\n');
    const lfs = go('--glb', pointer);
    assert.equal(lfs.status, 2);
    assert.match(lfs.stderr, /git lfs pull|LFS/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
