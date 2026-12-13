// Read-only block evidence for #10454 c7673427327. No gate writes.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { sha } from './clips.mjs';
import { normalize } from './adapter.mjs';

export function fallback(raw, log, voice) {
  const c = JSON.parse(raw);
  assert(c.phase === 'paired' && c.blocks.length === 2 && c.plays.length === 20);
  const [a, b] = c.blocks;
  assert(a.block === 1 && a.arm === 'autonomous' && b.block === 2 && b.arm === 'claude');
  assert(b.ids.length === 10 && new Set(b.ids).size === 10);
  assert.deepEqual(a.ids, b.ids);
  for (const [i, p] of c.plays.entries())
    assert(p.block === 1 + Math.floor(i / 10) && p.id === b.ids[i % 10]);
  for (const x of [a, b])
    assert(
      Number.isSafeInteger(x.start_ms) && Number.isSafeInteger(x.end_ms) && x.start_ms < x.end_ms,
    );
  assert(a.end_ms <= b.start_ms);
  const within = (at) => at >= b.start_ms && at < b.end_ms;
  const rows = normalize(log).filter((r) => within(r.at));
  for (const line of log.split('\n').filter((s) => s.trim())) {
    const x = JSON.parse(line);
    if (within(x.time * 1000)) assert(x.engine === 'claude' && typeof x.resume === 'boolean');
  }
  const questions = rows.filter((r) => !r.resume);
  const n = questions.length,
    answered = questions.filter((r) => r.status === 200).length;
  assert(Array.isArray(voice));
  for (const v of voice)
    assert(Number.isFinite(v.at) && Number.isInteger(v.status) && v.status >= 0 && v.status <= 999);
  const markers = voice.filter((v) => within(v.at));
  const ok = markers.filter((v) => v.status === 200).length;
  // The voice marks successes per HTTP request, including tool resumes.
  // Only original question turns contribute to the answer fraction.
  const successes = rows.filter((r) => r.status === 200).length;
  const eligible = n >= 5 && answered * 5 >= 4 * n && Math.abs(ok - successes) <= 1;
  return {
    basis: 'block-level',
    authority: 'c7673427327',
    collection_sha256: sha(raw),
    adapter_sha256: sha(log),
    questions: n,
    answered,
    resumes: rows.length - n,
    resumes_answered: successes - answered,
    request_successes: successes,
    voice_answered: ok,
    voice_fallback: markers.length - ok,
    eligible,
  };
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    assert(process.argv.length === 3);
    const read = (name) => readFileSync(join(process.argv[2], name), 'utf8');
    const raw = read('collection.json'),
      log = read('adapter.jsonl'),
      voice = read('voice.json');
    const result = fallback(raw, log, JSON.parse(voice));
    assert(
      raw === read('collection.json') &&
        log === read('adapter.jsonl') &&
        voice === read('voice.json'),
    );
    console.log(JSON.stringify({ ...result, voice_sha256: sha(voice) }));
  } catch {
    console.error('No block count. Check the closed through-2 inputs.');
    process.exitCode = 1;
  }
}
