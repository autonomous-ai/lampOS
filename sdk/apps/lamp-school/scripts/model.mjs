// The lamp's model, put where the page reads it: public/lamp.glb.
//
// The model is the lamp's own CAD export (22 MB, 459,000 triangles). It is kept once, in this repository's large-file
// store (robots/lamp/hardware/cad/glb/lamp.glb at the repository's root), and not a second time in this folder:
// public/lamp.glb is not committed. This checks the copy there against its SHA-256 and, where there is none, makes one
// from the first of these that holds the right bytes:
//   PAI_SCHOOL_GLB          a file you name
//   this computer's cache    ~/.cache/lamp-school (or $XDG_CACHE_HOME), so one computer fetches it once
//   the repository itself    ../../../robots/lamp/hardware/cad/glb/lamp.glb, where a checkout holds these same bytes
//   GitHub                   the same file at the commit this page was built against (PAI_SCHOOL_GLB_URL: another
//                            address for it; PAI_SCHOOL_NO_DOWNLOAD set: never fetched)
// `pnpm dev`, `pnpm build` and `pnpm test:e2e` run it first; `pnpm model` runs it alone.

import { createHash } from 'node:crypto';
import { copyFileSync, createReadStream, createWriteStream, mkdirSync, renameSync, rmSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';
import { setting } from '../server/setting.ts';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');

/** The model the page was built against and is tested with: the repository's own, as it was on 24 August 2026. (Its
    newer one, of 18 November 2026, renames two meshes and has not been tried here.) */
export const MODEL = {
  sha256: '78cfd20d2b51c5931c0cff97161563a7b72f96aeb4757b69ab446fddf29f5c87',
  bytes: 22_453_276,
  url: 'https://media.githubusercontent.com/media/autonomous-ai/physical-ai/714a67a74572be60d61b9bff2b16dbbc6f45a1ae/robots/lamp/hardware/cad/glb/lamp.glb',
};

const sha256 = (path) => new Promise((done, failed) => {
  const hash = createHash('sha256');
  createReadStream(path).on('data', (piece) => hash.update(piece)).on('end', () => done(hash.digest('hex'))).on('error', failed);
});

/** Whether a file is the model: its size first (a large-file pointer is 133 bytes), then its SHA-256. */
export async function right(path, model = MODEL) {
  try {
    if (statSync(path).size !== model.bytes) return false;
  } catch {
    return false;
  }
  return (await sha256(path)) === model.sha256;
}

const missing = (target, url, why, model) => [
  `The lamp's model is not at ${target}, and could not be put there (${why}).`,
  `Put it there yourself: ${url}`,
  `It is ${model.bytes} bytes, SHA-256 ${model.sha256}.`,
].join('\n');

/** The model put at `target`. Answers how: 'there' (it already was), 'copied' (from a copy on this computer) or
    'fetched'. Throws, with what to do, where it could not be had. */
export async function place({ target = join(root, 'public', 'lamp.glb'), model = MODEL, env = process.env, say = console.log } = {}) {
  if (await right(target, model)) return 'there';
  const cache = join(env.XDG_CACHE_HOME || join(homedir(), '.cache'), 'lamp-school', `lamp-${model.sha256.slice(0, 16)}.glb`);
  const here = [setting('GLB', env), cache, join(root, '..', '..', '..', 'robots', 'lamp', 'hardware', 'cad', 'glb', 'lamp.glb')].filter(Boolean);
  mkdirSync(dirname(target), { recursive: true });
  for (const from of here) {
    if (!(await right(from, model))) continue;
    copyFileSync(from, target);
    say(`The lamp's model: copied from ${from}`);
    return 'copied';
  }
  const url = setting('GLB_URL', env) || model.url;
  if (setting('NO_DOWNLOAD', env)) throw new Error(missing(target, url, 'PAI_SCHOOL_NO_DOWNLOAD is set', model));
  say(`The lamp's model: fetching ${Math.round(model.bytes / 1e6)} MB from ${url}`);
  mkdirSync(dirname(cache), { recursive: true });
  const part = `${cache}.${process.pid}.part`;
  try {
    const answer = await fetch(url, { redirect: 'follow' });
    if (!answer.ok || !answer.body) throw new Error(`it answered ${answer.status}`);
    await pipeline(Readable.fromWeb(answer.body), createWriteStream(part));
    // (what came is kept only if it is the model: a page of an error, or another file, is thrown away)
    if (!(await right(part, model))) throw new Error('what came is not the model: its size or SHA-256 differs');
    renameSync(part, cache);
  } catch (error) {
    rmSync(part, { force: true });
    throw new Error(missing(target, url, error instanceof Error ? error.message : String(error), model));
  }
  copyFileSync(cache, target);
  say(`The lamp's model: fetched, and kept in ${cache}`);
  return 'fetched';
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  place().catch((error) => {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(1);
  });
}
