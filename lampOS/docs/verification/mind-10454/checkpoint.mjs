// Offline. The holder supplies a closed chat-only log snapshot. This command
// publishes counts but has no authority to release the live child.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync, renameSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { randomUUID } from 'node:crypto';
import { sha } from './clips.mjs';
import { normalize } from './adapter.mjs';
import { credit, table } from './credit.mjs';

process.umask(0o077);
try {
  const dir = resolve(process.argv[2]),
    output = resolve(process.argv[3]);
  const get = (name) => readFileSync(join(dir, name));
  const raw = get('collection.json');
  const collection = JSON.parse(raw);
  assert.equal(collection.phase, 'paired');
  const requests = normalize(get('adapter.jsonl').toString());
  const requestBytes = Buffer.from(JSON.stringify(requests) + '\n');
  const path = join(dir, 'requests.json');
  if (existsSync(path)) assert(get('requests.json').equals(requestBytes));
  else writeFileSync(path, requestBytes, { flag: 'wx' });
  execFileSync(
    process.execPath,
    [fileURLToPath(new URL('./score.mjs', import.meta.url)), dir, output],
    { stdio: 'pipe', timeout: 90000 },
  );
  const report = JSON.parse(readFileSync(join(output, 'report.json')));
  assert(report.phase === 'paired' && report.rows.length === collection.plays.length);
  assert(get('collection.json').equals(raw) && get('requests.json').equals(requestBytes));
  const counts = { collection_sha256: sha(raw), ...credit(report.rows) };
  writeFileSync(join(output, 'routes.tsv'), table(report.rows), { flag: 'wx' });
  const dest = join(dir, 'counts.json');
  const bytes = Buffer.from(JSON.stringify(counts, null, 2) + '\n');
  if (existsSync(dest)) assert(get('counts.json').equals(bytes));
  else {
    const temp = join(dir, '.counts-' + randomUUID());
    writeFileSync(temp, bytes, { flag: 'wx' });
    renameSync(temp, dest);
  }
  console.log(JSON.stringify(counts));
} catch {
  console.error(
    'No new count. Check the closed adapter log, phase files, sealed set and output path.',
  );
  process.exitCode = 1;
}
