// A program of the user's own pairs with the virtual lamp as with a REAL lamp (`lamp pair CODE --pin PIN --host H --port N`): the line, the grants a
// code gives, and that the code and the pin are shown to whoever asked and nowhere else (no log, no file, not to another page).
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { WebSocket } from 'ws';
import { PAIR_GRANTS, PAIR_VALID_MS, mintPairing, pairingLine } from '../examples/twin/virtual-lamp.js';

const server = fileURLToPath(new URL('../examples/twin/server.js', import.meta.url));
const CODE = '48271906';
const PIN = 'ab12cd34'.repeat(8);

test('the pairing line is the command of a real lamp, and takes only a safe name and safe grants', async () => {
  const line = pairingLine({ code: CODE, pin: PIN, port: 7731, name: 'openclaw' });
  assert.equal(line, `lamp pair ${CODE} --pin ${PIN} --host 127.0.0.1 --port 7731 --name openclaw`);
  assert.match(pairingLine({ code: CODE, pin: PIN, port: 7731 }), / --name my-computer$/, 'a default name');
  assert.throws(() => pairingLine({ code: CODE, pin: PIN, port: 7731, name: 'a b; rm -rf' }));
  await assert.rejects(mintPairing('/nonexistent', '/x', [], 'body; touch /tmp/x'), /lowercase names/);
  assert.equal(PAIR_VALID_MS, 300_000, 'five minutes, as a real lamp');
  for (const never of ['camera', 'microphone', 'speaker']) assert.ok(!PAIR_GRANTS.split(',').includes(never), `${never} is asked for, not given`);
  for (const given of ['body', 'light', 'speak', 'look', 'hear', 'sound', 'skills', 'notes']) assert.ok(PAIR_GRANTS.split(',').includes(given), given);
});

const freePort = () => new Promise((resolve) => {
  const probe = createServer();
  probe.listen(0, '127.0.0.1', () => { const { port } = probe.address(); probe.close(() => resolve(port)); });
});

async function twin(t, extra) {
  const folder = mkdtempSync(join(tmpdir(), 'pairing-test-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  // A stand-in lamp-sim: `code DIR --grants G` prints the JSON a lamp-sim prints, and the arguments are written beside it.
  const stub = join(folder, 'lamp-sim');
  writeFileSync(stub, `#!/bin/sh\nfor a in "$@"; do printf '%s\\n' "$a"; done > "${join(folder, 'argv')}"\nif [ "$1" = code ]; then printf '{"code":"%s","pin":"%s"}\\n' "$LAMP_STUB_CODE" "$LAMP_STUB_PIN"; fi\n`);
  chmodSync(stub, 0o755);
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const child = spawn(process.execPath, [server, '--fake', '--port', String(await freePort()), '--glb', glb, '--stim-dir', folder, '--lamp-sim', stub, ...extra], {
    stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, LAMP_STUB_CODE: CODE, LAMP_STUB_PIN: PIN },
  });
  t.after(() => child.kill('SIGTERM'));
  let output = '';
  child.stderr.on('data', (chunk) => { output += chunk; });
  const url = await new Promise((resolve) => {
    child.stdout.on('data', (chunk) => { output += chunk; const found = /http:\/\/localhost:(\d+)\/\?t=(\S+)/.exec(output); if (found) resolve({ port: found[1], token: found[2] }); });
    child.on('close', (code) => resolve({ code }));
  });
  assert.ok(url.port, `the server ended (${url.code}): ${output}`);
  return { ...url, folder, output: () => output };
}
const page = (port, token) => new Promise((resolve, reject) => {
  const socket = new WebSocket(`ws://127.0.0.1:${port}/live?t=${token}`, { headers: { origin: `http://127.0.0.1:${port}` } });
  const messages = [];
  socket.on('message', (data) => { try { messages.push(JSON.parse(data)); } catch { /* binary */ } });
  socket.on('open', () => resolve({ socket, messages }));
  socket.on('error', reject);
});
const until = async (ready) => { for (let i = 0; i < 100 && !ready(); i++) await new Promise((r) => setTimeout(r, 50)); };

test('"add a computer" gives the page that asked a real lamp\'s command, and no other page, log or file gets the code or the pin', async (t) => {
  const { port, token, folder, output } = await twin(t, ['--door-port', '7731']);
  const table = await (await fetch(`http://127.0.0.1:${port}/try.json?t=${token}`)).json();
  assert.equal(table.addComputer, true, 'the corner draws the button');
  const asker = await page(port, token);
  const other = await page(port, token);
  t.after(() => { asker.socket.close(); other.socket.close(); });
  asker.socket.send(JSON.stringify({ type: 'add_computer' }));
  await until(() => asker.messages.some((m) => m.type === 'pairing'));
  const got = asker.messages.find((m) => m.type === 'pairing');
  assert.equal(got.line, `lamp pair ${CODE} --pin ${PIN} --host 127.0.0.1 --port 7731 --name my-computer`);
  assert.equal(got.valid_ms, PAIR_VALID_MS);
  // The lamp-sim was asked for the default grants and nothing more.
  const argv = readFileSync(join(folder, 'argv'), 'utf8').trim().split('\n');
  assert.equal(argv[0], 'code');
  assert.equal(argv[argv.indexOf('--grants') + 1], PAIR_GRANTS);
  // Nowhere else: not the other page, not this process's output, not a file the app wrote, not a result row in the log.
  await new Promise((r) => setTimeout(r, 300));
  assert.ok(!other.messages.some((m) => JSON.stringify(m).includes(CODE) || JSON.stringify(m).includes(PIN)), 'another page got the code');
  assert.ok(!asker.messages.some((m) => m.type !== 'pairing' && (JSON.stringify(m).includes(CODE) || JSON.stringify(m).includes(PIN))), 'the code is in a log row');
  assert.ok(!output().includes(CODE) && !output().includes(PIN), 'the code or pin is in the twin\'s output');
  for (const name of readdirSync(folder)) if (name !== 'lamp-sim') assert.ok(!readFileSync(join(folder, name)).includes(CODE), `${name} holds the code`);
  // One a moment: a second ask at once is told to wait, not minted.
  asker.socket.send(JSON.stringify({ type: 'add_computer' }));
  await until(() => asker.messages.filter((m) => m.type === 'pairing').length > 1);
  assert.match(asker.messages.filter((m) => m.type === 'pairing')[1].error, /wait/);
});

test('without a lamp of its own to add a computer to, the page has no button and refuses the ask', async (t) => {
  const { port, token } = await twin(t, []);
  const table = await (await fetch(`http://127.0.0.1:${port}/try.json?t=${token}`)).json();
  assert.equal(table.addComputer, false);
  const asker = await page(port, token);
  t.after(() => asker.socket.close());
  asker.socket.send(JSON.stringify({ type: 'add_computer' }));
  await until(() => asker.messages.some((m) => m.type === 'pairing'));
  const got = asker.messages.find((m) => m.type === 'pairing');
  assert.ok(got.error && !got.line);
});

test('`pair` prints ONE line, the real command, to stdout only, and writes no file', async (t) => {
  const home = mkdtempSync(join(tmpdir(), 'pair-home-'));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const lampDir = join(home, '.lampsim-try-4242');
  mkdirSync(lampDir, { mode: 0o700 });
  const stub = join(home, 'lamp-sim');
  writeFileSync(stub, `#!/bin/sh\nprintf 'noise\\n{"code":"%s","pin":"%s"}\\n' "${CODE}" "${PIN}"\n`);
  chmodSync(stub, 0o755);
  writeFileSync(join(lampDir, 'pair-info.json'), JSON.stringify({ port: 7731, lampSim: stub, binDir: null }));
  const pair = fileURLToPath(new URL('../../../tools/virtual-lamp/pair.mjs', import.meta.url));
  const run = (args) => new Promise((resolve) => {
    const child = spawn(process.execPath, [pair, ...args], { env: { ...process.env, HOME: home }, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '';
    child.stdout.on('data', (c) => { out += c; }); child.stderr.on('data', (c) => { err += c; });
    child.on('close', (code) => resolve({ code, out, err }));
  });
  const before = readdirSync(home).sort();
  const ok = await run(['--name', 'openclaw']);
  assert.equal(ok.code, 0, ok.err);
  assert.equal(ok.out, `lamp pair ${CODE} --pin ${PIN} --host 127.0.0.1 --port 7731 --name openclaw\n`, 'one line, nothing else');
  assert.ok(!ok.err.includes(CODE) && !ok.err.includes(PIN), 'the note on stderr has no code');
  assert.deepEqual(readdirSync(home).sort(), before, 'no file written');
  assert.ok(!readFileSync(join(lampDir, 'pair-info.json'), 'utf8').includes(CODE));
  assert.notEqual((await run(['--grants', 'body; ls'])).code, 0, 'unsafe grants are refused');
  assert.notEqual((await run(['--nope'])).code, 0, 'an unknown option is refused');
  rmSync(lampDir, { recursive: true });
  const none = await run([]);
  assert.equal(none.code, 1);
  assert.match(none.err, /no virtual lamp is running/);
});
