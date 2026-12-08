// A container's page (examples/twin/server.js --no-key --publish-on IP): served on the container's own address too, because Docker's published port reaches it there,
// with the SAME Host and Origin checks as on loopback (what the host's browser sends: localhost:PORT). Not with --lan, not without --no-key.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
const freePort = () => new Promise((resolve) => { const probe = createServer(); probe.listen(0, '127.0.0.1', () => { const { port } = probe.address(); probe.close(() => resolve(port)); }); });
const run = async (t, flags) => {
  const folder = mkdtempSync(join(tmpdir(), 'publish-on-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const port = await freePort();
  const child = spawn(process.execPath, [server, '--fake', '--port', String(port), '--glb', glb, ...flags], { stdio: ['ignore', 'pipe', 'pipe'] });
  t.after(() => child.kill('SIGTERM'));
  let errors = '';
  child.stderr.on('data', (c) => { errors += c; });
  return new Promise((resolve) => {
    let text = '';
    child.stdout.on('data', (c) => { text += c; if (/the twin: http:\/\/localhost:\d+\/\S*\s/.test(text)) setTimeout(() => resolve({ port }), 200); });
    child.on('close', (code) => resolve({ code, errors }));
  });
};
const get = (host, port, headers) => new Promise((resolve, reject) => { const r = request({ host, port, path: '/', headers }, (res) => { res.resume(); resolve(res.statusCode); }); r.on('error', reject); r.end(); });

test('--publish-on serves the keyless page on that address with the loopback Host and Origin checks', async (t) => {
  const { port } = await run(t, ['--no-key', '--publish-on', '127.0.0.2']);
  assert.ok(port);
  assert.equal(await get('127.0.0.2', port, { host: `localhost:${port}` }), 200, 'the browser on the host says Host: localhost:PORT');
  assert.equal(await get('127.0.0.2', port, { host: `127.0.0.1:${port}` }), 200);
  assert.equal(await get('127.0.0.2', port, { host: `127.0.0.2:${port}` }), 403, 'the published address is not a Host the page answers to');
  assert.equal(await get('127.0.0.2', port, { host: `evil.example:${port}` }), 403, 'DNS rebinding');
  assert.equal(await get('127.0.0.2', port, { host: `localhost:${port}`, origin: 'http://evil.example' }), 403, 'another website');
});

test('--publish-on is for a keyless page only', async (t) => {
  assert.equal((await run(t, ['--publish-on', '127.0.0.2'])).code, 2);
  assert.equal((await run(t, ['--no-key', '--lan', '--publish-on', '127.0.0.2'])).code, 2);
});
