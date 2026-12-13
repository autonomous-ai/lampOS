import test from 'node:test';
import assert from 'node:assert/strict';
import {
  mkdtempSync,
  existsSync,
  writeFileSync,
  readFileSync,
  renameSync,
  rmSync,
  symlinkSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { choice } from './choice.mjs';

function desk(t, engine) {
  const dir = mkdtempSync(join(tmpdir(), 'mind-file-'));
  t.after(() => rmSync(dir, { recursive: true }));
  const file = join(dir, 'engine-default.json');
  let id = 'a'.repeat(32);
  const c = choice(
    async (cmd, { input }) => {
      assert.equal(cmd, 'sudo -n -u lampos sh -s');
      assert.match(input, /cd \/var\/lib\/lampos-tasks\/store/);
      const script =
        'systemctl() { if [ "$1" = show ]; then echo ' +
        id +
        '; fi; }\n' +
        input
          .replaceAll('/var/lib/lampos-tasks/store', '"$PWD"')
          .replaceAll('ln -T ', 'ln ')
          .replaceAll('mv -T ', 'mv ');
      execFileSync('sh', ['-s'], { input: script, cwd: dir, stdio: ['pipe', 'ignore', 'ignore'] });
    },
    id,
    engine,
  );
  return {
    file,
    c,
    restart: () => {
      id = 'b'.repeat(32);
    },
  };
}
test('temporary choices and forced recovery return the absent baseline', async (t) => {
  const { file, c } = desk(t);
  await c.begin();
  for (const [prev, arm] of [
    ['autonomous', 'autonomous'],
    ['autonomous', 'claude'],
    ['claude', 'autonomous'],
    ['autonomous', 'autonomous'],
    ['autonomous', 'claude'],
  ]) {
    assert.equal((await c.select(prev, arm)).arm, arm);
    if (arm === 'autonomous') assert(!existsSync(file));
    else assert.deepEqual(JSON.parse(readFileSync(file)), { version: 1, engine: arm });
    await c.check(arm);
  }
  await c.restore();
  await c.restore();
  assert(!existsSync(file));
});
test('never replace a preexisting choice, foreign replacement or dangling link', async (t) => {
  const { file, c } = desk(t);
  await c.begin();
  await c.select('autonomous', 'claude');
  writeFileSync(file + '.other', readFileSync(file));
  renameSync(file + '.other', file);
  await assert.rejects(c.select('claude', 'autonomous'));
  await assert.rejects(c.restore());
  assert.equal(JSON.parse(readFileSync(file)).engine, 'claude');
  const d = desk(t);
  symlinkSync('missing', d.file);
  await assert.rejects(d.c.begin());
});
test('a tasks restart blocks the next play and leaves a failed recovery receipt', async (t) => {
  const { file, c, restart } = desk(t);
  await c.begin();
  await c.select('autonomous', 'claude');
  restart();
  await assert.rejects(c.check('claude'));
  await assert.rejects(c.restore());
  assert(!existsSync(file));
});
test('Codex selection only accepts the pinned choice and preserves foreign replacements', async (t) => {
  assert.throws(() => choice(null, 'a'.repeat(32), 'codex;true'));
  const { file, c } = desk(t, 'codex');
  await c.begin();
  await assert.rejects(c.select('autonomous', 'claude'));
  await c.select('autonomous', 'codex');
  await c.check('codex');
  assert.equal(JSON.parse(readFileSync(file)).engine, 'codex');
  await c.restore();
  assert(!existsSync(file));
  await c.begin();
  await c.select('autonomous', 'codex');
  renameSync(file, file + '.old');
  writeFileSync(file, readFileSync(file + '.old'));
  await assert.rejects(c.restore());
  assert(existsSync(file));
});
