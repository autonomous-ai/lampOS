// Offline, once on the holder. Only synthetic questions from the shipped tests.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { resolve, join } from 'node:path';
import { pcm, sha } from './clips.mjs';
import assert from 'node:assert/strict';

process.umask(0o077);
try {
  const dir = resolve(process.argv[2]);
  const source = execFileSync(
    'git',
    ['show', '72e839f1831f1398ff2116857da69ea369056f88:lampOS/crates/voice/src/look_asked.rs'],
    { cwd: fileURLToPath(new URL('.', import.meta.url)), stdio: ['ignore', 'pipe', 'ignore'] },
  );
  assert.equal(sha(source), '85975bd54e30a2609b4d400edace709f3eedd17e95cdbce9e98e2ad96274b444');
  const lines = source.toString().split('\n');
  mkdirSync(dir);
  const rows = ['wav\tpcm_sha256'];
  const opts = { stdio: ['pipe', 'ignore', 'ignore'], timeout: 20000 };
  for (const [i, line] of [929, 930, 932, 933, 935].entries()) {
    const input = JSON.parse(lines[line - 1].trim().slice(0, -1));
    const file = 'L' + i + '.wav';
    const aiff = join(dir, 'L' + i + '.aiff');
    execFileSync('say', ['-v', ['Samantha', 'Daniel', 'Karen', 'Moira', 'Fred'][i], '-o', aiff], {
      ...opts,
      input: input + '\n',
    });
    execFileSync(
      'ffmpeg',
      [
        '-nostdin',
        '-n',
        '-i',
        aiff,
        '-ar',
        '16000',
        '-ac',
        '1',
        '-c:a',
        'pcm_s16le',
        join(dir, file),
      ],
      opts,
    );
    rows.push(file + '\t' + pcm(readFileSync(join(dir, file))));
  }
  const inventory = rows.join('\n') + '\n';
  writeFileSync(join(dir, 'look.tsv'), inventory, { flag: 'wx' });
  console.log(sha(inventory));
} catch {
  console.error('Look render incomplete');
  process.exitCode = 1;
}
