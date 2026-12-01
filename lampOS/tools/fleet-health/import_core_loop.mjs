#!/usr/bin/env node
// Offline import only: no subprocesses, model calls, device or network access.
import {readFile, writeFile, rename, realpath, stat} from 'node:fs/promises';
import {dirname, resolve, relative, isAbsolute} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';
import {normalizeReport, reportIdentity, normalizeReviews, stableStringify} from './core_loop.mjs';
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
export async function importManifest(manifestPath) {
  const base = await realpath(dirname(resolve(manifestPath)));
  const manifest = JSON.parse(await readFile(manifestPath,'utf8'));
  if (manifest.version !== 'core-loop-scoreboard-input/1' || !Array.isArray(manifest.reports) || manifest.reports.length > 1000)
    throw Error('Expected a bounded core-loop-scoreboard-input/1 manifest');
  const reports = [], seen = new Map(), contents = new Set();
  for (const entry of manifest.reports) {
    if (typeof entry.file !== 'string') throw Error('Missing report file');
    const file = await realpath(resolve(base,entry.file)), rel = relative(base,file);
    if (isAbsolute(rel) || rel === '..' || rel.startsWith('../')) throw Error('Report must stay within the manifest folder');
    if ((await stat(file)).size > 20*1024*1024) throw Error('Report exceeds 20 MiB');
    const bytes = await readFile(file);
    if (digest(bytes) !== entry.sha256) throw Error('Report SHA-256 mismatch');
    if (seen.has(entry.sha256)) {
      const previous = seen.get(entry.sha256);
      if (previous.night !== entry.night || previous.lamp !== entry.lamp) throw Error('Conflicting duplicate report metadata');
      continue;
    }
    const raw = JSON.parse(bytes);
    if (['synthetic','not_field_evidence','synthetic_fixture'].some(k=>Object.hasOwn(raw,k)))
      throw Error('Synthetic examples are not field evidence');
    const canonical = digest(stableStringify(raw));
    if (contents.has(canonical)) throw Error('Duplicate report content under different file hashes');
    contents.add(canonical);
    reports.push(normalizeReport(raw,entry,digest(reportIdentity(raw))));
    seen.set(entry.sha256,entry);
  }
  const reviews = normalizeReviews(manifest.reviews);
  if (reviews.some(r=>r.reports.some(h=>!seen.has(h)))) throw Error('Review names an absent report');
  return {version:'core-loop-scoreboard/1', imported_at:new Date().toISOString(), reports, reviews};
}
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [manifest,output] = process.argv.slice(2);
  if (!manifest || !output || process.argv.length !== 4) {
    console.error('Usage: node import_core_loop.mjs REPORT_FOLDER/manifest.json data/local/core-loop-scoreboard.json');
    process.exitCode = 2;
  } else try {
    const data = await importManifest(manifest), temporary = output+'.tmp-'+process.pid;
    await writeFile(temporary,JSON.stringify(data,null,2)+'\n',{flag:'wx'});
    await rename(temporary,output);
    console.log(`Imported ${data.reports.length} unique reports; no device access.`);
  } catch (error) { console.error('Import refused: '+error.message); process.exitCode=1; }
}
