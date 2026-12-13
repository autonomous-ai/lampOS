// Offline. Never send audio to a speaker. Never overwrite an old kit.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, isAbsolute } from 'node:path';
import { sha } from './clips.mjs';
import { prompts } from './extras.mjs';
process.umask(0o077);
const dir = process.argv[2];
assert(process.argv.length === 3 && isAbsolute(dir));
mkdirSync(dir, { mode: 0o700 });
const pins = {};
for (const [id, text] of Object.entries(prompts)) {
  const path = join(dir, id + '.aiff');
  execFileSync('/usr/bin/say', ['-v', 'Samantha', '-r', '165', '-o', path, text], {
    timeout: 12000,
    stdio: 'ignore',
  });
  const data = readFileSync(path);
  assert(data.length > 8192 && data.length < 16000000);
  pins[id] = { text: sha(text), audio: sha(data) };
}
const seal = JSON.stringify(pins, null, 2) + '\n';
writeFileSync(join(dir, 'extra-seal.json'), seal, { flag: 'wx', mode: 0o600 });
console.log(Object.keys(pins).length, sha(seal));
