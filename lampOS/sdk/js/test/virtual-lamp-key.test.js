// tools/virtual-lamp.sh's cache key: it names the build, so it must change with any change in the lampOS folder (the crates embed files from all
// over it: deploy/, fixtures/, docs/ ...), not only crates/ and the lock, and stay the same for the same commit.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), '../../../tools/virtual-lamp.sh');
const git = (cwd, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd, stdio: 'pipe' });

test('the virtual lamp cache key follows every file of the folder', { skip: process.platform !== 'linux' }, () => {
  const repo = mkdtempSync(join(tmpdir(), 'vl-key-'));
  try {
    git(repo, 'init', '-q');
    const put = (path, text) => { mkdirSync(dirname(join(repo, path)), { recursive: true }); writeFileSync(join(repo, path), text); };
    for (const path of ['crates/body/lib.rs', 'vendor/tough/lib.rs', 'third_party/sonora/lib.rs', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', '.cargo/config.toml', 'docs/a.md', 'deploy/a.service', 'sdk/a.js']) put(path, 'one');
    mkdirSync(join(repo, 'tools'));
    copyFileSync(script, join(repo, 'tools/virtual-lamp.sh'));
    git(repo, 'add', '-A');
    git(repo, 'commit', '-q', '-m', 'base');
    const key = () => execFileSync('bash', [join(repo, 'tools/virtual-lamp.sh')], { cwd: repo, encoding: 'utf8', env: { ...process.env, LAMPOS_VIRTUAL_PRINT_KEY: '1', LAMPOS_VIRTUAL_BIN: '' } }).trim();
    const after = (path) => { put(path, 'two'); git(repo, 'commit', '-q', '-a', '-m', path); return key(); };
    const base = key();
    assert.match(base, /^[0-9a-f]{24}$/);
    const seen = new Set([base]);
    for (const path of ['crates/body/lib.rs', 'vendor/tough/lib.rs', 'third_party/sonora/lib.rs', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', '.cargo/config.toml', 'docs/a.md', 'deploy/a.service', 'sdk/a.js']) {
      const next = after(path);
      assert.ok(!seen.has(next), `${path} changes the key`);
      seen.add(next);
    }
    assert.equal(key(), key(), 'the same commit gives the same key');
  } finally {
    rmSync(repo, { recursive: true, force: true });
  }
});
