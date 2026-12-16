// The lamp's model put where the page reads it (scripts/model.mjs): kept as it is where it is right, copied from a copy
// on this computer, fetched once and kept, and never taken where what came is not the model. A small file stands in for
// the model, and a server on this computer for GitHub.

import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

type Model = { sha256: string; bytes: number; url: string };
type Place = (options: { target: string; model: Model; env: Record<string, string | undefined>; say: (line: string) => void }) => Promise<string>;
const script: string = '../scripts/model.mjs';
const { place, right, MODEL } = (await import(script)) as { place: Place; right: (path: string, model?: Model) => Promise<boolean>; MODEL: Model };

const BYTES = Buffer.from('the lamp, drawn: five bones and a shade. '.repeat(64));
const sum = (bytes: Buffer) => createHash('sha256').update(bytes).digest('hex');

/** A folder of its own for one test, a stand-in for the model, and a server that answers with `served`. */
async function room(served: Buffer | number) {
  const folder = mkdtempSync(join(tmpdir(), 'lamp-school-model-'));
  let asked = 0;
  const server = createServer((_request, response) => {
    asked += 1;
    if (typeof served === 'number') { response.writeHead(served); response.end('no'); return; }
    response.writeHead(200, { 'Content-Type': 'application/octet-stream' });
    response.end(served);
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const address = server.address() as { port: number };
  const model: Model = { sha256: sum(BYTES), bytes: BYTES.length, url: `http://127.0.0.1:${address.port}/lamp.glb` };
  const said: string[] = [];
  return {
    folder, model, said,
    target: join(folder, 'public', 'lamp.glb'),
    env: { XDG_CACHE_HOME: join(folder, 'cache') } as Record<string, string | undefined>,
    asked: () => asked,
    say: (line: string) => { said.push(line); },
    close: async () => { await new Promise((done) => server.close(done)); rmSync(folder, { recursive: true, force: true }); },
  };
}

test('the model the page was built against is named by its size and SHA-256', () => {
  assert.match(MODEL.sha256, /^[0-9a-f]{64}$/);
  assert.ok(MODEL.bytes > 1_000_000);
  // (a fixed commit, never a branch: what is fetched cannot change under the page)
  assert.match(MODEL.url, /^https:\/\/media\.githubusercontent\.com\/media\/autonomous-ai\/physical-ai\/[0-9a-f]{40}\/robots\/lamp\/hardware\/cad\/glb\/lamp\.glb$/);
});

test('a file is the model only with its size and its SHA-256', async () => {
  const at = await room(BYTES);
  try {
    const good = join(at.folder, 'good.glb'), other = join(at.folder, 'other.glb'), pointer = join(at.folder, 'pointer.glb');
    writeFileSync(good, BYTES);
    writeFileSync(other, Buffer.from(BYTES).fill(0x41, 0, 8));          // the same size, other bytes
    writeFileSync(pointer, 'version https://git-lfs.github.com/spec/v1\n');
    assert.equal(await right(good, at.model), true);
    assert.equal(await right(other, at.model), false);
    assert.equal(await right(pointer, at.model), false);
    assert.equal(await right(join(at.folder, 'none.glb'), at.model), false);
  } finally { await at.close(); }
});

test('a model that is already there is left as it is, and nothing is asked for', async () => {
  const at = await room(BYTES);
  try {
    assert.equal(await place({ target: at.target, model: at.model, env: at.env, say: at.say }), 'fetched');
    assert.equal(await place({ target: at.target, model: at.model, env: at.env, say: at.say }), 'there');
    assert.equal(at.asked(), 1);
  } finally { await at.close(); }
});

test('it is fetched once for a computer: the next folder takes this computer\'s own copy', async () => {
  const at = await room(BYTES);
  try {
    assert.equal(await place({ target: at.target, model: at.model, env: at.env, say: at.say }), 'fetched');
    assert.deepEqual(readFileSync(at.target), BYTES);
    const second = join(at.folder, 'second', 'public', 'lamp.glb');
    assert.equal(await place({ target: second, model: at.model, env: at.env, say: at.say }), 'copied');
    assert.deepEqual(readFileSync(second), BYTES);
    assert.equal(at.asked(), 1);
  } finally { await at.close(); }
});

test('a file you name is taken where it is the model, and passed over where it is not', async () => {
  const at = await room(404);
  try {
    const mine = join(at.folder, 'mine.glb');
    writeFileSync(mine, BYTES);
    assert.equal(await place({ target: at.target, model: at.model, env: { ...at.env, LAMP_SCHOOL_GLB: mine }, say: at.say }), 'copied');
    assert.equal(at.asked(), 0);
    rmSync(at.target);
    writeFileSync(mine, 'not the model');
    await assert.rejects(place({ target: at.target, model: at.model, env: { ...at.env, LAMP_SCHOOL_GLB: mine }, say: at.say }), /could not be put there \(it answered 404\)/);
    assert.equal(existsSync(at.target), false);
  } finally { await at.close(); }
});

test('what comes is kept only if it is the model', async () => {
  const at = await room(Buffer.from('<html>a page of an error</html>'));
  try {
    await assert.rejects(place({ target: at.target, model: at.model, env: at.env, say: at.say }), /not the model: its size or SHA-256 differs/);
    assert.equal(existsSync(at.target), false);
    // (and nothing half-fetched is left in this computer's cache for the next run to take)
    assert.deepEqual(readdirSync(join(at.folder, 'cache', 'lamp-school')), []);
  } finally { await at.close(); }
});

test('told not to fetch, it says where the model is to be had and asks for nothing', async () => {
  const at = await room(BYTES);
  try {
    await assert.rejects(place({ target: at.target, model: at.model, env: { ...at.env, LAMP_SCHOOL_NO_DOWNLOAD: '1' }, say: at.say }),
      (error: Error) => error.message.includes('LAMP_SCHOOL_NO_DOWNLOAD is set') && error.message.includes(at.model.url) && error.message.includes(at.model.sha256));
    assert.equal(at.asked(), 0);
  } finally { await at.close(); }
});
