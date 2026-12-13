import { mkdirSync, mkdtempSync, readFileSync, writeFileSync, rmSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { sha, categories, sealHash, setHash } from './clips.mjs';

export const ids = Array.from({ length: 100 }, (_, i) => categories[Math.floor(i / 20)] + '-' + i);
export function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'mind-case-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const kit = join(root, 'kit'),
    code = join(root, 'code'),
    run = join(root, 'run');
  for (const f of [
    code,
    run,
    kit,
    join(kit, 'reply-inputs'),
    join(kit, 'reply-assets'),
    join(root, 'ram'),
  ])
    mkdirSync(f, { mode: 0o700 });
  const cases = [],
    members = {},
    slots = [[], []];
  const sound = Buffer.from('made up AIFF');
  for (const slot of [1, 2]) mkdirSync(join(kit, 'reply-assets/slot-' + slot));
  for (const [i, id] of ids.entries()) {
    const slot = i < 12 ? 1 : 2;
    cases.push({ id, slot });
    const context = i < 44 ? ['synthetic'] : [];
    slots[slot - 1].push({
      id,
      category: categories[Math.floor(i / 20)],
      prompt: 'sample test target',
      context,
    });
    for (let j = 0; j < 2 + context.length; j++) {
      const key = 'reply-assets/slot-' + slot + '/' + id + '-' + j + '.aiff';
      members[key] = sha(sound);
      writeFileSync(join(kit, key), sound);
    }
  }
  const pins = new Map();
  function put(path, data, pin) {
    const raw = JSON.stringify(data);
    writeFileSync(path, raw);
    pins.set(pin, sha(raw));
  }
  const set = join(root, 'SET-2B.json');
  put(set, { cases }, setHash);
  put(join(kit, 'CAMPAIGN-SEAL.json'), { members }, sealHash);
  for (const [i, requests] of slots.entries())
    put(
      join(kit, 'reply-inputs/slot-' + (i + 1) + '.json'),
      { requests },
      [
        '2aa633509f397917ab3d7396ab30636f1aa420f70be1b2fcd93388e3e6472ea7',
        '6c2c0fa3bfaa700201a4b9a1bba22f1a77e06942aa23488cd31864ee9cb299d2',
      ][i],
    );
  const here = fileURLToPath(new URL('.', import.meta.url));
  const gd = execFileSync('git', ['rev-parse', '--absolute-git-dir'], {
    cwd: here,
    encoding: 'utf8',
  }).trim();
  for (const file of readdirSync(here).filter((f) => f.endsWith('.mjs') && !f.includes('test'))) {
    let source = readFileSync(join(here, file), 'utf8');
    for (const [pin, digest] of pins) source = source.replace(pin, digest);
    writeFileSync(join(code, file), source);
  }
  return {
    root,
    code,
    run,
    kit,
    set,
    env: { GIT_DIR: gd, HOME: root, PATH: process.env.PATH, MIND_KIT: kit, MIND_SET: set },
  };
}
