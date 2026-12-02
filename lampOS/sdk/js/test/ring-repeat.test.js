// A change of the ring file re-sends the old body state to the page; it is marked `again`, so the page's playback does not take it for a new report.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { WebSocket } from 'ws';
import { onFreePort } from './free-port.js';

const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
const until = async (ready) => { for (let i = 0; i < 100 && !ready(); i++) await new Promise((r) => setTimeout(r, 50)); };

// The try-it server on the SDK's fake lamp with a stand-in lamp-sim, and a ring file the test writes.
async function started(t) {
  const folder = mkdtempSync(join(tmpdir(), 'try-pixels-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  writeFileSync(stub, '#!/bin/sh\nexit 0\n');
  chmodSync(stub, 0o755);
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const found = await onFreePort(async (port) => {
    const child = spawn(process.execPath, [server, '--fake', '--port', String(port), '--glb', glb, '--stim-dir', folder, '--lamp-sim', stub, '--ring-file', join(folder, 'ring.json')], { stdio: ['ignore', 'pipe', 'pipe'] });
    t.after(() => child.kill('SIGTERM'));
    let errors = '';
    child.stderr.on('data', (chunk) => { errors += chunk; process.stderr.write(chunk); });
    return new Promise((resolve, reject) => {
      let text = '';
      child.stdout.on('data', (chunk) => { text += chunk; const m = /http:\/\/localhost:(\d+)\/\?t=(\S+)/.exec(text); if (m) resolve({ port: m[1], token: m[2] }); });
      child.on('close', (code) => reject(new Error(`the server ended (${code}): ${errors}`)));
    });
  });
  return { ...found, folder };
}

test('a ring-file change re-sends the body state marked again, a body report is not', async (t) => {
  const { port, token, folder } = await started(t);
  writeFileSync(join(folder, 'ring.json'), JSON.stringify({ pixels: Array(32).fill('#123456') }));
  const socket = new WebSocket(`ws://127.0.0.1:${port}/live?t=${token}`, { headers: { origin: `http://127.0.0.1:${port}` } });
  const states = [];
  socket.on('message', (data) => { const m = JSON.parse(data); if (m.type === 'state') states.push(m); });
  await new Promise((resolve, reject) => { socket.on('open', resolve); socket.on('error', reject); });
  t.after(() => socket.close());
  await until(() => states.length > 0);
  assert.ok(states.some((m) => !m.again), 'the body\'s own report is not marked');
  writeFileSync(join(folder, 'ring.json'), JSON.stringify({ pixels: Array(32).fill('#654321') }));
  await until(() => states.some((m) => m.again));
  assert.ok(states.some((m) => m.again === true), 'the ring change is marked again');
});
