// Render only two synthetic clips. Never play either from the renderer.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pcm, sha } from './clips.mjs';

process.umask(0o077);
try {
  const dir = resolve(process.argv[2]);
  mkdirSync(dir);
  const rows = ['wav\tpcm_sha256'];
  for (const [id, text] of [
    ['T0', 'Hey Lamp, start a task on the lamp. Calculate seventeen plus twenty six.'],
    ['T1', 'Yes, please.'],
  ]) {
    const wav = join(dir, id + '.wav'),
      source = join(dir, id + '.aiff');
    const opts = { stdio: ['pipe', 'ignore', 'ignore'], timeout: 20000 };
    execFileSync('say', ['-v', 'Samantha', '-o', source], { ...opts, input: text + '\n' });
    execFileSync(
      'ffmpeg',
      ['-nostdin', '-n', '-i', source, '-ar', '16000', '-ac', '1', '-c:a', 'pcm_s16le', wav],
      opts,
    );
    rows.push(id + '.wav\t' + pcm(readFileSync(wav)));
  }
  const inventory = rows.join('\n') + '\n';
  writeFileSync(join(dir, 'task.tsv'), inventory, { flag: 'wx' });
  console.log(sha(inventory));
} catch {
  console.error('Task render incomplete');
  process.exitCode = 1;
}
