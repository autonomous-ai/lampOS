// The virtual lamp's page needs no `?t=` key (examples/twin/server.js --no-key): loopback only, the Host check, and the page's own Origin on every
// link and on any request that names one. A page on the network (--lan) or for a real lamp (--real) keeps its key, and --no-key refuses to start with either.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { request } from 'node:http';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { WebSocket } from 'ws';

const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
const freePort = () => new Promise((resolve) => { const probe = createServer(); probe.listen(0, '127.0.0.1', () => { const { port } = probe.address(); probe.close(() => resolve(port)); }); });

async function twin(t, flags) {
  const folder = mkdtempSync(join(tmpdir(), 'no-key-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  for (let attempt = 1; ; attempt += 1) {
    const port = await freePort();
    const child = spawn(process.execPath, [server, '--fake', '--port', String(port), '--glb', glb, ...flags], { stdio: ['ignore', 'pipe', 'pipe'] });
    t.after(() => child.kill('SIGTERM'));
    let errors = '';
    child.stderr.on('data', (chunk) => { errors += chunk; });
    const said = await new Promise((resolve) => {
      let text = '';
      child.stdout.on('data', (chunk) => { text += chunk; if (/the twin: http:\/\/localhost:\d+\/\S*\s/.test(text)) resolve({ text }); });
      child.on('close', (code) => resolve({ code, errors }));
    });
    if (said.text) return { port, text: said.text };
    if (/EADDRINUSE/.test(errors) && attempt < 5) continue;
    return said;
  }
}
const get = (port, path, headers = {}) => new Promise((resolve, reject) => {
  const asked = request({ host: '127.0.0.1', port, path, headers }, (response) => { response.resume(); resolve(response.statusCode); });
  asked.on('error', reject); asked.end();
});
const opens = (port, path, origin, host) => new Promise((resolve) => {
  const ws = new WebSocket(`ws://127.0.0.1:${port}${path}`, { ...(origin ? { origin } : {}), ...(host ? { headers: { host } } : {}) });
  ws.on('open', () => { ws.close(); resolve('open'); });
  ws.on('error', () => resolve('refused'));
  ws.on('unexpected-response', () => resolve('refused'));
});

test('--no-key: the page and its live link answer on loopback with no key, and print the plain URL', async (t) => {
  const { port, text } = await twin(t, ['--no-key']);
  assert.match(text, new RegExp(`the twin: http://localhost:${port}/\\s`), 'no ?t= in what it prints');
  assert.equal(await get(port, '/'), 200);
  assert.equal(await get(port, '/model.json'), 200);
  assert.equal(await opens(port, '/live', `http://127.0.0.1:${port}`), 'open');
  assert.equal(await opens(port, '/live', `http://localhost:${port}`), 'open');
});

test('--no-key still refuses another website (Origin), another name (Host) and a client with no Origin on the live link', async (t) => {
  const { port } = await twin(t, ['--no-key']);
  assert.equal(await get(port, '/model.json', { origin: 'https://evil.example' }), 403, 'a foreign Origin on a request');
  assert.equal(await get(port, '/model.json', { origin: 'null' }), 403);
  assert.equal(await get(port, '/model.json', { origin: `http://127.0.0.1:${port}` }), 200, 'its own origin is fine');
  assert.equal(await get(port, '/camera.jpg', { 'sec-fetch-site': 'cross-site', 'sec-fetch-dest': 'image' }), 403, 'another website\'s image or script (it names no Origin)');
  assert.equal(await get(port, '/', { 'sec-fetch-site': 'cross-site', 'sec-fetch-dest': 'document' }), 200, 'opening the page from a link is only a page');
  assert.equal(await get(port, '/', { host: `evil.example:${port}` }), 403, 'a wrong Host (DNS rebinding)');
  assert.equal(await get(port, '/', { host: '127.0.0.1:1' }), 403, 'a wrong port in the Host');
  assert.equal(await opens(port, '/live', 'https://evil.example'), 'refused');
  assert.equal(await opens(port, '/live', `http://localhost:${port + 1}`), 'refused');
  assert.equal(await opens(port, '/live', undefined), 'refused');
  assert.equal(await opens(port, '/live', `http://127.0.0.1:${port}`, `evil.example:${port}`), 'refused', 'a wrong Host on the live link');
});

test('without --no-key (a real lamp, the network, or the plain twin) the key is still asked', async (t) => {
  const { port, text } = await twin(t, []);
  assert.match(text, /\?t=\S+/);
  assert.equal(await get(port, '/'), 403);
  assert.equal(await opens(port, '/live', `http://127.0.0.1:${port}`), 'refused');
});

test('--no-key does not start with --lan or --real', async (t) => {
  for (const other of ['--lan', '--real']) {
    const said = await twin(t, ['--no-key', other]);
    assert.equal(said.code, 2, `${other}: ${said.errors}`);
    assert.match(said.errors, /--no-key is for the virtual lamp on this computer only/);
  }
});
